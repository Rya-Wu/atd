use super::*;

// These signals change the next proposal, never the identity of an effect or
// the approval required for it. In particular, similar commands are distinct.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Recovery {
    failures: u8,
    probes: u8,
    silent: u8,
    discovered_tests: bool,
    test_query: Option<String>,
    diagnostic_match: Option<DiagnosticMatch>,
    revisited: bool,
    signature: String,
    pub(super) empty_queries: u8,
    pub(super) pivot: bool,
}

#[derive(Clone, Serialize, Deserialize)]
struct DiagnosticMatch {
    phrase: String,
    test: Option<String>,
}

impl DiagnosticMatch {
    fn from_search(args: &Value, result: &str, pytest: bool) -> Option<Self> {
        let phrase = args["query"].as_str()?;
        if args["regex"] == true
            || phrase.len() > 256
            || phrase.split_whitespace().count() < 3
            || !result.contains(phrase)
        {
            return None;
        }
        let paths = result
            .lines()
            .filter(|line| line.contains(phrase))
            .filter_map(|line| line.split_once(':').map(|(path, _)| path));
        let test = if pytest {
            validation::pytest_target(paths).map(str::to_owned)
        } else {
            None
        };
        Some(Self {
            phrase: phrase.to_owned(),
            test,
        })
    }
}

// Prefer a test quoting the changed diagnostic over a filename resemblance.
// Confirm either candidate through the usual find_files approval flow.
fn test_query(args: &Value, hit: Option<DiagnosticMatch>) -> Option<String> {
    if let Some(DiagnosticMatch {
        phrase,
        test: Some(path),
    }) = hit
        && args["old_text"]
            .as_str()
            .is_some_and(|old| old.contains(&phrase))
    {
        return Some(path);
    }
    let stem = std::path::Path::new(args["path"].as_str()?)
        .file_stem()?
        .to_str()?;
    ((3..=100).contains(&stem.len())
        && !matches!(stem, "__init__" | "index" | "mod" | "lib" | "main"))
    .then(|| stem.to_owned())
}

fn diagnostic(text: &str) -> Option<String> {
    let (_, body) = text.split_once("\nstderr:\n")?;
    let detail = body
        .split_whitespace()
        .take(80)
        .collect::<Vec<_>>()
        .join(" ");
    (detail.len() >= 24).then(|| format!("{:x}", Sha256::digest(detail.as_bytes())))
}

impl Recovery {
    pub(super) fn guidance(&self) -> &'static str {
        if self.silent >= 2 {
            "\nTwo commands returned no evidence. The patch still needs verification. Use find_files to locate actual test files by filename. Do not invent test paths or run more empty probes."
        } else if self.pivot {
            "\nRepeated shell attempts made no progress. Stop running command variants. Use the existing diagnostic to fix the source, inspect a specific missing fact with a file tool, or explain the blocker."
        } else if self.empty_queries >= 2 {
            "\nRecent searches had no matches. Drop path filters. Look for one shorter identifier or find the module by filename. Do not search again for the same literal."
        } else {
            ""
        }
    }
}

impl Run {
    pub(in crate::engine) fn observe_result(
        &mut self,
        name: &str,
        args: &Value,
        state: &str,
        exit: Option<i32>,
        result: &str,
    ) {
        self.work.observe(name, args, state, exit, result);
        if !self.work.implementation {
            return;
        }
        let awaiting_check = self.work.touched && self.work.pending();
        let recovery = &mut self.work.recovery;
        if name == "search_text" {
            recovery.diagnostic_match = if state == "done" {
                DiagnosticMatch::from_search(args, result, self.work.validation.pytest)
            } else {
                None
            };
        }
        let revisit = self.work.source_seen
            && !recovery.revisited
            && recovery
                .diagnostic_match
                .as_ref()
                .is_some_and(|hit| result.contains(&hit.phrase));
        self.work.propose = name == "read_file"
            && state == "done"
            && self.work.edits == 0
            && (!self.work.source_seen || revisit)
            && result.len() >= 200
            && args["path"].as_str().is_some_and(|path| {
                !matches!(
                    path.rsplit('.').next(),
                    Some("md" | "txt" | "rst" | "pdf" | "docx" | "xlsx" | "pptx")
                )
            });
        recovery.revisited |= revisit && self.work.propose;
        self.work.source_seen |= self.work.propose;
        if self.work.reads > 0 && matches!(name, "edit_file" | "write_file") && state == "done" {
            recovery.test_query = test_query(args, recovery.diagnostic_match.take());
        }
        let empty = name == "search_text"
            && (result.starts_with("No matching lines.")
                || result.starts_with("No literal matches."));
        recovery.empty_queries = if empty {
            recovery.empty_queries.saturating_add(1)
        } else {
            0
        };
        if recovery.empty_queries >= 2 {
            self.calls.clear();
        }

        let Some(code) = exit else {
            recovery.failures = 0;
            recovery.probes = 0;
            recovery.silent = 0;
            recovery.signature.clear();
            recovery.pivot = false;
            self.work.missing_commands = 0;
            return;
        };
        self.work.missing_commands = if name == "bash" && code == 127 {
            self.work.missing_commands.saturating_add(1)
        } else {
            0
        };
        if self.work.missing_commands >= 2 {
            self.work.alternate = true;
            self.calls.clear();
            return;
        }

        let failed = code != 0;
        recovery.failures = if failed {
            recovery.failures.saturating_add(1)
        } else {
            0
        };
        // Empty searches can lead to a long chain of successful listings
        // without the model ever opening a source file.
        let probe = !self.work.touched && self.work.observations > 0;
        recovery.probes = if probe {
            recovery.probes.saturating_add(1)
        } else {
            0
        };
        // Empty command lookups often exit successfully. The process header
        // and stream delimiters are added by the shell adapter.
        let silent = code == 0
            && result
                .split_once("\nstderr:\n")
                .and_then(|(_, streams)| streams.split_once("\nstdout:\n"))
                .is_some_and(|(err, out)| err.trim().is_empty() && out.trim().is_empty());
        recovery.silent = if awaiting_check && silent {
            recovery.silent.saturating_add(1)
        } else {
            0
        };
        let signature = diagnostic(result)
            .map(|digest| format!("{code}:{digest}"))
            .unwrap_or_default();
        recovery.pivot = recovery.failures >= 3
            || recovery.probes >= 3
            || recovery.silent >= 2
            || (failed && !signature.is_empty() && signature == recovery.signature);
        recovery.signature = signature;
        if recovery.pivot {
            self.calls.clear();
        }
    }
}

impl Work {
    pub(in crate::engine) fn restricted(&self) -> bool {
        self.implementation
            && (self.alternate || self.recovery.pivot || self.recovery.empty_queries >= 2)
    }
}

impl Run {
    // Look up sibling test names once after a change. A stalled shell can
    // still request the broader fallback. Both use normal tool approval.
    pub(in crate::engine::runner) fn discover_tests(
        &mut self,
        op: Id,
        tools: &[Value],
        stalled: bool,
    ) -> bool {
        let allowed = |name| tools.iter().any(|t| label(t) == name);
        let work = &self.work;
        if !work.implementation
            || !work.validation.tests_required
            || work.recovery.discovered_tests
            || !allowed("find_files")
            || !allowed("edit_file")
            || work.touched && !work.pending()
        {
            return false;
        }
        let query = if stalled && work.recovery.pivot {
            "test"
        } else if !stalled
            && work.touched
            && work.check == Check::Pending
            && self.failed_edits.is_empty()
            && let Some(query) = &work.recovery.test_query
        {
            query
        } else {
            return false;
        };
        self.calls.push(json!({
            "id": format!("atd_tests_{:x}_{}", op.get(), self.steps),
            "type":"function",
            "function":{"name":"find_files","arguments":json!({"query":query}).to_string()}
        }));
        self.work.recovery.discovered_tests = true;
        true
    }
}
