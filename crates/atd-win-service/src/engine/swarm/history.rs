use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Message {
    role: String,
    kind: String,
    text: String,
    revision: usize,
    at: u64,
}

impl Worker {
    fn record(&mut self, role: &str, kind: &str, text: String) {
        self.history.push(Message {
            role: role.into(),
            kind: kind.into(),
            text,
            revision: self.revision,
            at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        });
    }

    pub(super) fn assigned(&mut self) {
        if self.history.is_empty() {
            self.record("user", "assignment", self.task.clone());
        }
    }

    pub(super) fn guide(&mut self, note: &str) {
        self.assigned();
        self.revision += 1;
        self.record("user", "guidance", note.into());
    }

    pub(super) fn answer(&mut self) {
        if self.state == "error" {
            self.record("error", "error", self.result.clone());
        } else {
            self.record("assistant", "reply", self.result.clone());
        }
    }

    pub(super) fn previous_answer(&self) -> Option<&str> {
        self.history
            .iter()
            .rev()
            .find(|m| m.kind == "reply" && m.revision < self.revision)
            .map(|m| m.text.as_str())
    }

    pub(super) fn can_steer(&self, fixed: bool) -> bool {
        if fixed {
            self.bot.is_some() && matches!(self.state.as_str(), "working" | "queued" | "approved")
        } else {
            matches!(
                self.state.as_str(),
                "working" | "queued" | "done" | "approved"
            )
        }
    }
}
