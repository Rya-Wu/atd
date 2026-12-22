use super::*;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Metrics {
    model: String,
    window: usize,
    total: Option<u64>,
    hit: Option<u64>,
    write: Option<u64>,
    out: Option<u64>,
    streamed: Option<bool>,
    first_token_ms: Option<f64>,
    seconds: Option<f64>,
    estimated: bool,
    request_time: bool,
    pub(crate) live: bool,
    speed: Option<f64>,
    rate: Option<f64>,
}

impl Metrics {
    pub(crate) fn has_live_output(&self) -> bool {
        self.live && self.out.is_some_and(|count| count > 0)
    }

    // Older snapshots only stored the raw counters. Normalize them at the
    // service boundary too, so live and restored requests use the same math.
    pub(crate) fn encode(mut self) -> String {
        self.speed = self
            .seconds
            .filter(|s| *s > 0.0)
            .zip(self.out.filter(|n| *n > 0))
            .map(|(seconds, out)| out as f64 / seconds)
            .filter(|v| v.is_finite());
        self.rate = self
            .total
            .filter(|n| *n > 0)
            .zip(self.hit)
            .filter(|(total, hit)| hit <= total)
            .map(|(total, hit)| 100.0 * hit as f64 / total as f64);
        json!(self).to_string()
    }
}

#[derive(Default)]
pub(super) struct Meter {
    started: Option<Instant>,
    first: Option<Instant>,
    last: Option<Instant>,
    sent: Option<Instant>,
    bytes: usize,
    counters: Metrics,
    input: Option<u64>,
    miss: Option<u64>,
    cache_read: Option<u64>,
    cache_created: Option<u64>,
}

// Count only generated fields. Never persist providers' reasoning, tool
// arguments or image data in the statistics row.
fn text_bytes(value: &Value) -> usize {
    if let Some(text) = value.as_str() {
        return text.len();
    }
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| part.as_str().or_else(|| part["text"].as_str()))
        .map(str::len)
        .sum()
}

pub(super) fn reasoning_bytes(delta: &Value) -> usize {
    text_bytes(&delta["reasoning_content"]).max(text_bytes(&delta["reasoning"]))
}

impl Meter {
    pub(super) fn start(&mut self) {
        self.started = Some(Instant::now());
    }

    pub(super) fn observe(&mut self, u: &Value, d: &Value, streamed: bool) {
        let m = &mut self.counters;
        m.streamed = Some(streamed);
        // A stream can report input and output in different chunks. These
        // counters are cumulative and must never be summed across events.
        if u.is_object() {
            self.cache_read = u["cache_read_input_tokens"].as_u64().or(self.cache_read);
            self.cache_created = u["cache_creation_input_tokens"]
                .as_u64()
                .or(self.cache_created);
            m.write = u["prompt_tokens_details"]["cache_write_tokens"]
                .as_u64()
                .or_else(|| u["input_tokens_details"]["cache_write_tokens"].as_u64())
                .or(self.cache_created)
                .or(m.write);
            m.hit = u["prompt_tokens_details"]["cached_tokens"]
                .as_u64()
                .or_else(|| u["prompt_cache_hit_tokens"].as_u64())
                .or_else(|| u["input_tokens_details"]["cached_tokens"].as_u64())
                .or_else(|| u["cached_tokens"].as_u64())
                .or(self.cache_read)
                .or(m.hit);
            m.total = u["prompt_tokens"].as_u64().or(m.total);
            self.input = u["input_tokens"].as_u64().or(self.input);
            self.miss = u["prompt_cache_miss_tokens"].as_u64().or(self.miss);
            m.out = u["completion_tokens"]
                .as_u64()
                .or_else(|| u["output_tokens"].as_u64())
                .or(m.out);
        }
        let mut bytes = text_bytes(&d["content"]) + reasoning_bytes(d);
        for call in d["tool_calls"].as_array().into_iter().flatten() {
            let f = &call["function"];
            bytes += text_bytes(&f["name"]);
            bytes += match &f["arguments"] {
                v @ Value::Object(_) => v.to_string().len(),
                v => text_bytes(v),
            };
        }
        // A complete JSON response gives no information about when generation
        // began. SSE role announcements and usage-only frames aren't tokens.
        if streamed
            && m.first_token_ms.is_none()
            && (bytes > 0
                || text_bytes(&d["summary_text"]) > 0
                || text_bytes(&d["reasoning_summary"]) > 0
                || text_bytes(&d["reasoning_summary"]["text"]) > 0)
        {
            m.first_token_ms = self.started.map(|t| t.elapsed().as_secs_f64() * 1000.0);
        }
        if bytes > 0 {
            let now = Instant::now();
            self.first.get_or_insert(now);
            self.last = Some(now);
            self.bytes += bytes;
        }
    }

    pub(super) fn report(&mut self, p: &Profile, live: bool) -> Option<Metrics> {
        let now = Instant::now();
        if live
            && self
                .sent
                .is_some_and(|t| now.duration_since(t) < Duration::from_millis(250))
        {
            return None;
        }
        let mut m = self.counters.clone();
        if self.first.is_none()
            && m.first_token_ms.is_none()
            && m.out.is_none()
            && m.hit.is_none()
            && m.total.is_none()
            && self.input.is_none()
        {
            return None;
        }
        // Chat Completions includes cached input in prompt_tokens. With a
        // separate cache_read_input_tokens counter, input_tokens excludes it.
        m.total = m
            .total
            .or_else(|| {
                self.input?
                    .checked_add(self.cache_read.unwrap_or(0))?
                    .checked_add(self.cache_created.unwrap_or(0))
            })
            .or_else(|| m.hit?.checked_add(self.miss?));
        if m.hit.is_none()
            && let (Some(total), Some(miss)) = (m.total, self.miss)
        {
            m.hit = total.checked_sub(miss);
        }
        if self.bytes > 0 && m.out.is_none_or(|out| out == 0) {
            m.out = Some(self.bytes.div_ceil(3) as u64);
            m.estimated = true;
        }
        let span = self.last.zip(self.first).map(|(last, first)| last - first);
        let duration = match span.filter(|span| *span >= Duration::from_millis(50)) {
            Some(span) => Some(span),
            None => {
                m.request_time = true;
                self.started.map(|start| self.last.unwrap_or(now) - start)
            }
        };
        m.seconds = duration
            .filter(|d| !d.is_zero() && m.out.is_some())
            .map(|d| d.as_secs_f64());
        m.model.clone_from(&p.model);
        m.window = p.context_limit;
        m.live = live;
        self.sent = Some(now);
        Some(m)
    }
}
