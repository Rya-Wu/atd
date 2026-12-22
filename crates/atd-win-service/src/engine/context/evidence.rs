use super::*;
use gateway::agents::excerpt;
use serde::{Deserialize, Serialize};

// Only offsets travel with the summary. Original questions, plans and results
// stay in the committed log and are subject to the same omission filter as chat.
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Evidence {
    first: Option<u64>,
    latest: Option<u64>,
    steer: Option<u64>,
    plan: Option<u64>,
    result: Option<u64>,
}

const PREFIX: &str = "\u{1e}atd-positions-v1 ";

// The history JSON is itself the content string in a JSON request. Count
// both rounds of escaping, especially for source code and Windows paths.
fn wire_size(value: &Value) -> usize {
    Value::String(value.to_string()).to_string().len()
}

fn quoted_excerpt(text: &str, budget: usize) -> Value {
    let mut size = budget;
    loop {
        let part = Value::String(excerpt(text, size));
        let cost = wire_size(&part);
        if cost <= budget || size == 0 {
            return part;
        }
        size = size * budget / cost;
    }
}

fn question(message: &Value) -> Option<&str> {
    if message["role"] != "user" || message["atd_internal"] == true {
        return None;
    }
    // A display prompt is the actual question. The expanded body can include
    // clipboard contents, Bot/skill text and attachments, even with no question.
    let raw = match message.get("atd_display") {
        Some(display) => display["prompt"].as_str(),
        None => message["content"].as_str(),
    };
    raw.map(str::trim).filter(|q| !q.is_empty())
}

fn activity(message: &Value) -> Option<(&str, &str, &str)> {
    let meta = &message["atd_activity"];
    if message["role"] != "tool" || meta["id"].as_str()? != message["tool_call_id"].as_str()? {
        return None;
    }
    Some((
        activity::tool_name(meta["name"].as_str()?),
        meta["state"].as_str()?,
        message["content"].as_str()?,
    ))
}

impl Evidence {
    // Leave at least three quarters of the input window for the system
    // prompt, tools and recent (unabridged) exchanges.
    pub(super) fn budget(input_tokens: usize) -> usize {
        input_tokens * 3 / 4
    }

    // Legacy checkpoints are plain text. Rebuild their offsets on the next
    // compaction, without resending their original records to the summarizer.
    pub(super) fn decode(raw: String) -> (String, Option<Self>) {
        if let Some((header, text)) = raw.strip_prefix(PREFIX).and_then(|v| v.split_once('\n'))
            && let Ok(evidence) = serde_json::from_str(header)
        {
            return (text.to_owned(), Some(evidence));
        }
        (raw, None)
    }

    pub(super) fn encode(&self, summary: &str) -> Result<String> {
        let header = serde_json::to_string(self).map_err(error)?;
        Ok(format!("{PREFIX}{header}\n{summary}"))
    }

    pub(super) fn observe(&mut self, start: u64, message: &Value) {
        if question(message).is_some() {
            self.first.get_or_insert(start);
            if message["atd_steer"] == true {
                self.steer = Some(start);
            } else {
                self.latest = Some(start);
            }
        } else if let Some((name, state, _)) = activity(message) {
            if matches!(name, "todo_plan" | "update_plan") && state == "done" {
                self.plan = Some(start);
            } else {
                self.result = Some(start);
            }
        }
    }

    // At most five exact lookups. Use chronological order so a later correction
    // can supersede the original goal even if the summary dropped that fact.
    pub(super) fn history(
        &self,
        s: &Store,
        task: Id,
        through: u64,
        summary: &str,
        budget: usize,
    ) -> Result<String> {
        let mut offsets: Vec<u64> = [self.first, self.latest, self.steer, self.plan, self.result]
            .into_iter()
            .flatten()
            .filter(|pos| *pos < through)
            .collect();
        offsets.sort_unstable();
        offsets.dedup();
        let abstract_text = quoted_excerpt(summary, budget * 2 / 3);
        let render = |lines: &[Value]| json!({"历史摘要":abstract_text, "原始记录节选（位置、来源、原文）":lines});
        let room = budget.saturating_sub(wire_size(&render(&[])));
        let per_record = room / offsets.len().max(1);
        let mut lines = vec![];
        for pos in offsets {
            let (rows, _) = s.page(task, pos, pos + 1)?;
            let Some(record) = rows.first().filter(|m| m["atd_omitted"] != true) else {
                continue;
            };
            let (label, text) = if let Some(q) = question(record) {
                let label = if Some(pos) == self.first {
                    "初始要求"
                } else if record["atd_steer"] == true {
                    "用户补充"
                } else {
                    "最近要求"
                };
                (label.to_owned(), q)
            } else if let Some((tool, state, output)) = activity(record) {
                (
                    format!("工具 {} {}", excerpt(tool, 64), excerpt(state, 16)),
                    output,
                )
            } else {
                continue;
            };
            let overhead = wire_size(&json!([pos, label, ""]));
            let size = per_record.saturating_sub(overhead).min(1024);
            if size > 0 {
                lines.push(json!([pos, label, quoted_excerpt(text, size)]));
            }
        }
        Ok(render(&lines).to_string())
    }
}
