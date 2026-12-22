mod intent;
mod recovery;
mod validation;
use super::*;
use validation::{Check, Validation};

// Only the user's own instruction can focus the catalogue. This hint never
// grants a capability. In particular, file contents cannot select an action.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::engine) struct Work {
    pub(in crate::engine) request_text: String,
    implementation: bool,
    read_only: bool,
    needs_check: bool,
    observations: usize,
    reads: usize,
    source_seen: bool,
    propose: bool,
    edits: usize,
    touched: bool,
    check: Check,
    validation: Validation,
    recovery: recovery::Recovery,
    unverified: BTreeSet<String>,
    redirected: bool,
    missing_commands: u8,
    alternate: bool,
    reconsidered: bool,
    correction: bool,
}

fn label(tool: &Value) -> &str {
    tool["function"]["name"].as_str().unwrap_or_default()
}

impl Work {
    pub(in crate::engine) fn observe(
        &mut self,
        name: &str,
        args: &Value,
        state: &str,
        exit: Option<i32>,
        result: &str,
    ) {
        if !matches!(name, "run_terminal" | "bash" | "powershell") {
            self.alternate = false;
        }
        self.correction = false;
        match name {
            "edit_file" | "write_file" => self.edits += 1,
            "read_file" | "grep" | "find_files" | "read_tool_page" => {
                self.observations += 1;
                if name == "read_file" && state == "done" {
                    self.reads += 1;
                }
            }
            "run_terminal" | "bash" | "powershell" if let Some(code) = exit => {
                self.verify(name, args, code, result)
            }
            _ => {}
        }
    }

    pub(in crate::engine) fn implementation(&self) -> bool {
        self.implementation
    }

    pub(in crate::engine) fn propose(&self) -> bool {
        self.propose && !self.correction && !self.alternate && !self.touched
    }

    pub(in crate::engine) fn focus(&self) -> bool {
        self.implementation
            && self.edits == 0
            && self.reads > 0
            && (self.reads >= 2 || self.observations >= 5)
    }

    pub(in crate::engine) fn select(&self, tools: &mut [Value]) {
        if !tools.iter().any(|t| label(t) == "grep") {
            return;
        }
        if !self.implementation || !tools.iter().any(|t| label(t) == "edit_file") {
            return;
        }
        tools.sort_by_key(|tool| match label(tool) {
            "run_terminal" | "bash" | "powershell" if self.alternate || self.recovery.pivot => 3,
            "grep" if self.recovery.empty_queries >= 2 => 3,
            "code_mode" | "code_wait" | "batch_read" | "edit_file" | "read_file" | "grep"
            | "find_files" => 0,
            "run_terminal" | "bash" | "powershell" | "write_file" | "read_tool_page" => 1,
            _ => 2,
        });
    }

    // Local models often continue the previous tool pattern even after the
    // available catalogue changes. Keep live state next to the last observation,
    // without injecting a user message or changing the saved evidence.
    pub(in crate::engine) fn annotate(
        &self,
        messages: &mut [Value],
        tools: &[Value],
        repair: bool,
    ) {
        let Some(last) = messages.last_mut().filter(|m| m["role"] == "tool") else {
            return;
        };
        let available = |name: &str| tools.iter().any(|t| label(t) == name);
        if self.validation.pytest
            && self.pending()
            && available("run_terminal")
            && !repair
            && last["tool_call_id"]
                .as_str()
                .is_some_and(|id| id.starts_with("atd_tests_"))
            && let Value::String(body) = &mut last["content"]
            && let Some(path) = validation::pytest_target(body.lines())
        {
            let path = path.replace('\\', "/");
            body.push_str(&format!("\n[Piu workspace status] If relevant and authorized, use this exact run_terminal command to test the change: pytest -q {path}\nRun it directly without filtering or piping output. Then report the result."));
            return;
        }
        let note = if self.alternate {
            self.guidance()
        } else if !self.implementation || !available("edit_file") {
            return;
        } else if repair {
            "No new operation ran. Use only the current tool names and their exact JSON schemas."
        } else if self.focus() && (self.reads == 2 || self.observations.is_multiple_of(5)) {
            "Source inspected. No patch yet. If the target is known, call edit_file now with path, old_text (one unique literal) and new_text. Use the smallest replacement. Otherwise identify the specific missing fact. Reread when the source changes or evidence is missing."
        } else if self.touched || !self.recovery.guidance().is_empty() {
            self.guidance()
        } else {
            return;
        };
        if !note.is_empty()
            && let Value::String(body) = &mut last["content"]
        {
            body.push_str("\n\n[Piu workspace status] ");
            body.push_str(note.trim());
        }
    }

    pub(in crate::engine) fn guidance(&self) -> &'static str {
        if self.alternate && self.missing_commands >= 2 {
            "\nTwo consecutive terminal attempts exited with code 127. A command may be unavailable. Use the available file tools to inspect source and changes directly. Do not retry variants of the unavailable command."
        } else if self.alternate {
            "\nThe duplicate command was blocked. Do not rerun it or rephrase it. Use a dedicated read tool to obtain new evidence or report the blocker."
        } else if !self.recovery.guidance().is_empty() {
            self.recovery.guidance()
        } else if self.touched && self.check == Check::MissingTarget {
            "\nPytest could not find the requested path. No tests ran for it. Run pytest on the relevant test path shown in the workspace results. If unknown, locate it with find_files first."
        } else if self.touched && !self.unverified.is_empty() {
            "\nA failed check remains unresolved. Inspect its exit status and output, fix the cause and rerun the same check if authorized. A different passing check cannot clear it."
        } else if self.touched && self.pending() && self.validation.tests_required {
            "\nThe latest change still needs tests. After required edits, run the project's test runner directly on the relevant existing test file. No cd, pipes, redirects, head, or verbose flags. A listing or a check before the edit does not count."
        } else if self.touched && self.pending() {
            "\nThe workspace changed. Check the user's exact example against the change, then verify related regressions if authorized. A previous check cannot verify a later edit."
        } else if self.touched && self.check == Check::Tested && self.implementation {
            "\nA test command succeeded after the last edit. If the requested work is complete and the relevant cases ran, finish now. Report the change, exact test command, result and any limitations."
        } else if self.correction {
            "\nDelivery review: no successful file change is recorded. The full tool set is available again. If a fact is missing, look it up now. Finish the request if possible, otherwise explain the specific blocker."
        } else {
            ""
        }
    }
}

pub(super) enum Delivery {
    Retry,
    Complete,
    Unconfirmed(&'static str),
}

impl Run {
    pub(in crate::engine) fn for_request(mut self, instruction: &str) -> Self {
        self.work = Work::request(instruction);
        self
    }
    pub(in crate::engine) fn steer(&mut self, note: &str) {
        self.code.cancel();
        let mut next = Work::request(note);
        if next.read_only {
            next.implementation = false;
        } else if !next.implementation {
            next.implementation = self.work.implementation;
        }
        next.touched = self.work.touched;
        next.check = self.work.check;
        next.unverified = std::mem::take(&mut self.work.unverified);
        next.validation.tests_required |= self.work.validation.tests_required;
        next.validation.stale = std::mem::take(&mut self.work.validation.stale);
        next.validation.passed = std::mem::take(&mut self.work.validation.passed);
        next.needs_check |= self.work.needs_check;
        self.work = next;
    }

    pub(super) fn redirect(&mut self, name: &str, tools: &[Value]) -> bool {
        if self.work.redirected
            || !self.work.implementation
            || !matches!(name, "run_terminal" | "bash" | "powershell")
            || !tools.iter().any(|t| label(t) == "grep")
        {
            return false;
        }
        self.calls.clear();
        self.work.redirected = true;
        self.work.alternate = true;
        true
    }

    pub(super) fn review_delivery(
        &mut self,
        op: Id,
        reply: &mut Value,
        can_edit: bool,
        emit: &mut Sink<'_>,
    ) -> Result<Delivery> {
        let work = &mut self.work;
        let active = work.implementation && can_edit && !reply["atd_images"].is_array();
        if !active && work.unverified.is_empty() {
            return Ok(Delivery::Complete);
        }
        let gap = if !self.failed_edits.is_empty() {
            "仍有未生效的文件编辑。"
        } else if !work.touched {
            "本轮文件工具没有记录到生效的修改。"
        } else if matches!(work.check, Check::Failed) {
            "最近一次修改后的命令未成功。"
        } else if !work.unverified.is_empty() {
            "修改后仍有失败的命令未经重新验证。"
        } else if work.pending() && work.validation.tests_required {
            "最近一次修改后，未记录到可确认成功退出的测试命令。请核对测试是否实际运行及其覆盖范围。"
        } else if work.pending() {
            "最近一次修改后缺少有效的验证记录。查看文件或目录不能证明修改已通过测试。"
        } else {
            return Ok(Delivery::Complete);
        };
        if active && !work.reconsidered && !work.alternate {
            work.reconsidered = true;
            work.correction = true;
            status(emit, op, "replace", gap)?;
            return Ok(Delivery::Retry);
        }
        let note = format!("\n\n> Piu 执行记录 · {gap}");
        let body = reply["content"].as_str().unwrap_or_default();
        reply["content"] = Value::String(format!("{body}{note}"));
        emit(Event::Delta { text: note })?;
        Ok(Delivery::Unconfirmed(gap))
    }
}
