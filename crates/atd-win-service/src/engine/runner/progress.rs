use super::*;

impl Run {
    pub(super) fn limit(&self) -> Option<&'static str> {
        if self.repeats >= 3 {
            Some("连续三次没有新进展，已暂停。")
        } else if self.steps >= 64 {
            Some("本轮已完成 64 步，请核对进度后继续。")
        } else {
            None
        }
    }
    pub(in crate::engine) fn protect_effect(&mut self, name: &str, args: &Value) {
        if review::effect(name, args) {
            let key = effect_key(name, args);
            self.failed_commands.remove(&key);
            self.writes.insert(key);
        }
    }
    pub(in crate::engine) fn command_failed(&mut self, name: &str, args: &Value) {
        self.failed_commands.insert(effect_key(name, args));
    }
    pub(in crate::engine) fn retry(&self, name: &str, args: &Value) -> bool {
        matches!(name, "bash" | "powershell")
            && self.failed_commands.contains(&effect_key(name, args))
    }
    pub(in crate::engine) fn workspace_changed(&mut self) {
        // A nonzero exit doesn't prove the absence of side effects. Keep
        // these keys for a fresh policy check before retrying.
        for key in &self.failed_commands {
            self.writes.remove(key);
        }
    }
    pub(in crate::engine) fn reset_repetitions(&mut self) {
        self.repeats = 0;
        self.recent_steps.clear();
        self.last.clear();
    }
    pub(in crate::engine) fn record(&mut self, name: &str, args: &Value, result: &str) {
        let digest = format!("{:x}", Sha256::digest(format!("{name}{args}{result}")));
        self.repeats = if self.last == digest {
            self.repeats + 1
        } else {
            1
        };
        // A failed edit, lookup and reread can cycle without any two
        // consecutive observations matching. Require three complete cycles.
        if self.recent_steps.len() == 12 {
            self.recent_steps.remove(0);
        }
        self.recent_steps.push(digest.clone());
        for period in 2..=4 {
            let mut groups = self.recent_steps.rchunks_exact(period);
            if let Some(first) = groups.next()
                && groups.next() == Some(first)
                && groups.next() == Some(first)
            {
                self.repeats = 3;
            }
        }
        self.last = digest;
        self.steps += 1;
    }
}
