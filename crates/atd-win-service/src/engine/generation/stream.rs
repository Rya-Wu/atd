use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const PREFIX: &str = "【思考】";
static NEXT: AtomicU64 = AtomicU64::new(1);

pub(super) struct Stream {
    id: String,
    pub text: String,
    summary: String,
    last: Option<Instant>,
    prefix: Option<String>,
    in_line: bool,
    method: bool,
}

impl Stream {
    pub fn new(op: Id, method: bool) -> Self {
        Self {
            id: format!("summary:{op}:{}", NEXT.fetch_add(1, Ordering::Relaxed)),
            text: String::new(),
            summary: String::new(),
            last: None,
            prefix: method.then(String::new),
            in_line: false,
            method: false,
        }
    }

    fn publish(&self, state: &str, emit: &mut Sink<'_>) -> Result<()> {
        emit(Event::Activity {
            id: self.id.clone(),
            name: "summary".into(),
            state: state.into(),
            input: String::new(),
            output: self.summary.clone(),
            steps: vec![],
        })
    }

    pub fn summary(&mut self, part: &str, emit: &mut Sink<'_>) -> Result<()> {
        let room = 16384usize.saturating_sub(self.summary.len());
        self.summary
            .push_str(&part[..part.floor_char_boundary(room)]);
        if !self.summary.is_empty()
            && self
                .last
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(55))
        {
            self.last = Some(Instant::now());
            self.publish("working", emit)?;
        }
        Ok(())
    }

    // A provider without summary fields may send a short, user-facing method
    // line. Only recognize the instructed prefix at the start of the response.
    pub fn delta(&mut self, mut part: String, emit: &mut Sink<'_>) -> Result<()> {
        if let Some(mut pending) = self.prefix.take() {
            pending.push_str(&part);
            if PREFIX.starts_with(&pending) && pending != PREFIX {
                self.prefix = Some(pending);
                return Ok(());
            }
            if let Some(rest) = pending.strip_prefix(PREFIX) {
                self.method = true;
                self.in_line = true;
                part = rest.to_owned();
            } else {
                part = pending;
            }
        }
        if self.in_line {
            if let Some((line, rest)) = part.split_once('\n') {
                self.summary(line.trim_end_matches('\r'), emit)?;
                self.in_line = false;
                part = rest.to_owned();
            } else {
                return self.summary(&part, emit);
            }
        }
        if !part.is_empty() {
            self.text.push_str(&part);
            emit(Event::Delta { text: part })?;
        }
        Ok(())
    }

    pub fn finish(&mut self, result: &mut Result<Value>, emit: &mut Sink<'_>) -> Result<()> {
        if let Some(tail) = self.prefix.take() {
            self.delta(tail, emit)?;
        }
        if let Ok(reply) = result
            && self.method
        {
            if self.text.trim().is_empty()
                && !reply["tool_calls"].is_array()
                && !reply["atd_images"].is_array()
            {
                *result = Err("No model output".into());
            } else {
                if !reply["atd_images"].is_array() || !self.text.is_empty() {
                    reply["content"] = json!(self.text);
                }
                reply["atd_summary"] = json!(self.summary);
            }
        }
        if self.last.is_some() {
            self.publish(if result.is_ok() { "done" } else { "stopped" }, emit)?;
        }
        Ok(())
    }

    pub fn partial(&self) -> Value {
        let mut message = json!({"role":"assistant","content":self.text,"atd_partial":true});
        if !self.summary.is_empty() {
            message["atd_summary"] = json!(self.summary);
        }
        message
    }
}
