use super::*;

impl Run {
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
        matches!(name, "run_terminal" | "bash" | "powershell")
            && self.failed_commands.contains(&effect_key(name, args))
    }
    pub(in crate::engine) fn workspace_changed(&mut self) {
        // A nonzero exit doesn't prove the absence of side effects. Keep
        // these keys for a fresh policy check before retrying.
        for key in &self.failed_commands {
            self.writes.remove(key);
        }
    }
}
