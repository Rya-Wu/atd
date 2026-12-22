use super::*;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Validation {
    pub tests_required: bool,
    pub(super) pytest: bool,
    pub(super) passed: BTreeSet<String>,
    pub(super) stale: BTreeSet<String>,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(super) enum Check {
    // A legacy zero exit alone did not distinguish a test from a listing.
    #[default]
    #[serde(alias = "Exited")]
    Pending,
    MissingTarget,
    Checked,
    Tested,
    Failed,
}

// This is a conservative receipt classifier, never a command parser or an
// authorization path. Unknown commands remain usable but cannot close a gate.
fn classify(command: &str, exit: i32, result: &str) -> Option<Check> {
    let command = command.trim();
    let simple = match command.split_once("&&") {
        Some((cd, cmd))
            if cd.split_whitespace().next() == Some("cd")
                && cd.split_whitespace().count() == 2
                && !composite(cd) =>
        {
            cmd.trim()
        }
        _ => command,
    };
    // A trailing stderr merge preserves the runner's exit status. Pipes,
    // chained commands and other redirects still fail the composite check.
    let simple = simple.strip_suffix(" 2>&1").unwrap_or(simple);
    if composite(simple) {
        return None;
    }
    let mut words = simple.split_ascii_whitespace();
    let executable = words.next()?.rsplit(['/', '\\']).next()?;
    let exe = executable.strip_suffix(".exe").unwrap_or(executable);
    let args: Vec<_> = words.collect();
    if args.iter().any(|s| {
        let option = s.split_once('=').map_or(*s, |(key, _)| key);
        matches!(
            option,
            "-h" | "--help"
                | "--version"
                | "--collect-only"
                | "--co"
                | "--collectonly"
                | "--list"
                | "--no-run"
                | "--dry-run"
                | "--listTests"
                | "--showConfig"
                | "--fixtures"
                | "--fixtures-per-test"
                | "--markers"
                | "--setup-only"
                | "--setup-plan"
                | "--if-present"
                | "--list-tests"
                | "--passWithNoTests"
                | "--show-only"
                | "--list-only"
                | "--listFilesOnly"
                | "--showConfigOnly"
                | "-V"
                | "-N"
                | "--just-print"
                | "--no-execute"
                | "-DskipTests"
                | "-Dmaven.test.skip"
        )
    }) {
        return None;
    }
    if matches!(exe, "make" | "go" | "cargo") && args.contains(&"-n")
        || args.contains(&"list") && matches!(exe, "vitest" | "pnpm" | "npx")
        || args.contains(&"help")
        || args.contains(&"-list")
    {
        return None;
    }
    // A nonexistent pytest path cannot pass on a rerun. Require a real
    // replacement check without forgiving any earlier failed test.
    if exit == 4
        && matches!(
            (exe, args.as_slice()),
            ("pytest" | "py.test", _)
                | ("python" | "python3" | "py", ["-m", "pytest", ..])
                | ("uv", ["run", "pytest", ..])
        )
        && result.lines().any(|line| {
            let line = line.trim();
            if let Some(path) = line.strip_prefix("ERROR: file or directory not found: ") {
                return args.contains(&path);
            }
            // Pytest reports missing node IDs as absolute paths even when
            // invoked with a relative selector. A test failure exits with 1.
            line.strip_prefix("ERROR: not found: ").is_some_and(|path| {
                args.iter().any(|arg| {
                    arg.contains("::")
                        && (path == *arg
                            || path
                                .strip_suffix(*arg)
                                .is_some_and(|prefix| prefix.ends_with(['/', '\\'])))
                })
            })
        })
    {
        return Some(Check::MissingTarget);
    }
    match (exe, args.as_slice()) {
        ("pytest" | "py.test" | "jest" | "vitest" | "ctest", _)
        | ("python" | "python3" | "py", ["-m", "pytest" | "unittest", ..])
        | (
            "cargo" | "go" | "swift" | "dotnet" | "npm" | "pnpm" | "yarn" | "bun" | "make"
            | "gradle" | "gradlew" | "mvn",
            ["test", ..],
        )
        | ("node", ["--test", ..])
        | ("npm" | "pnpm" | "yarn" | "bun", ["run", "test", ..])
        | ("npx" | "pnpm", ["jest" | "vitest", ..])
        | ("uv", ["run", "pytest", ..])
        | ("run" | "just" | "task" | "make", ["checks" | "tests", ..]) => Some(Check::Tested),
        ("cargo", ["check" | "clippy" | "build", ..])
        | ("go" | "swift" | "dotnet", ["build", ..])
        | ("tsc", _)
        | ("make" | "pnpm" | "yarn", ["check" | "typecheck" | "lint" | "build", ..])
        | (
            "npm" | "pnpm" | "yarn" | "bun",
            ["run", "check" | "typecheck" | "lint" | "build", ..],
        ) => Some(Check::Checked),
        _ => None,
    }
}

fn composite(text: &str) -> bool {
    text.contains([
        '\n', '\r', '|', ';', '&', '$', '#', '>', '<', '(', ')', '\x60', '"', '\'',
    ])
}

pub(super) fn command<'a>(name: &str, args: &'a Value) -> &'a str {
    let key = if name != "powershell" {
        "command"
    } else {
        "script"
    };
    args[key].as_str().unwrap_or_default()
}

impl Work {
    pub(super) fn invalidate(&mut self) {
        self.touched = true;
        self.check = Check::Pending;
        self.reconsidered = false;
        self.validation.stale.append(&mut self.validation.passed);
    }

    pub(super) fn verify(&mut self, name: &str, args: &Value, exit: i32, result: &str) {
        if !self.implementation {
            return;
        }
        let key = effect_key(name, args);
        let raw = command(name, args);
        let argv = serde_json::from_str::<Vec<String>>(raw)
            .ok()
            .filter(|words| {
                words
                    .iter()
                    .all(|w| !w.is_empty() && !w.contains(char::is_whitespace))
            })
            .map(|words| words.join(" "));
        let receipt = classify(argv.as_deref().unwrap_or(raw), exit, result);
        self.validation.stale.remove(&key);
        if !self.touched {
            // A passing baseline must be runnable again after an edit, but
            // it cannot establish that the resulting patch works.
            if receipt.is_some() && exit == 0 {
                self.validation.passed.insert(key);
            }
            return;
        }
        if exit != 0 {
            if receipt == Some(Check::MissingTarget) {
                self.check = Check::MissingTarget;
            } else if receipt.is_some() {
                self.unverified.insert(key);
                self.check = Check::Failed;
            }
            return;
        }
        let Some(check) = receipt else { return };
        self.validation.passed.insert(key.clone());
        // Output may disqualify an otherwise successful process. Never use it
        // to manufacture a receipt in the absence of a trusted exit status.
        if check == Check::Tested
            && result.lines().map(str::trim).any(|line| {
                line.starts_with("Ran 0 tests in ")
                    || line.starts_with("no tests ran in ")
                    || line.starts_with("No tests found")
                    || line == "No tests were found!!!"
            })
        {
            return;
        }
        self.unverified.remove(&key);
        if self.check != Check::Tested {
            self.check = check;
        }
    }

    pub(super) fn pending(&self) -> bool {
        self.check == Check::MissingTarget
            || self.needs_check
                && (self.check == Check::Pending
                    || (self.validation.tests_required && self.check == Check::Checked))
    }
}

impl Run {
    pub(in crate::engine) fn recheck(&self, name: &str, args: &Value) -> bool {
        matches!(name, "run_terminal" | "bash" | "powershell")
            && self.work.validation.stale.contains(&effect_key(name, args))
    }

    pub(in crate::engine) fn invalidate_checks(&mut self) {
        self.work.invalidate();
        // A later edit makes old checks stale, but never authorizes re-execution.
        // A fresh call must pass the current approval policy.
        for key in &self.work.validation.stale {
            self.writes.remove(key);
        }
    }
}

// A suggestion in the tool observation, never a shell dispatch. Only use
// a single unambiguous, shell-safe path from the approved lookup.
pub(super) fn pytest_target<'a>(paths: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let mut paths = paths.filter(|line| {
        let file = line.rsplit(['/', '\\']).next().unwrap_or_default();
        (file.starts_with("test_") || file.ends_with("_test.py"))
            && file.ends_with(".py")
            && line.len() <= 256
            && line.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
            && line
                .split(['/', '\\'])
                .all(|part| !part.starts_with('.') && !part.is_empty())
            && line
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-./\\".contains(&b))
    });
    let first = paths.next()?;
    paths.all(|other| other == first).then_some(first)
}
