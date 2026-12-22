use super::super::ranking::{Hit, matches_in};
use super::*;
use grep_regex::RegexMatcher as Regex;
use std::{collections::BinaryHeap, fs};

struct Query<'a> {
    approved: &'a str,
    query: &'a str,
    lower: String,
    regex: Option<Regex>,
    context: usize,
    hits: Vec<String>,
    ranked: BinaryHeap<Hit>,
    truncated: bool,
}

// Share only the directory walk and file bytes. Each approved search keeps
// its own match mode, ranking and truncation, in the original request order.
pub(in crate::tools) fn search(
    dir: &Path,
    root: &Path,
    name: &str,
    requests: &[(&Value, &str)],
) -> Result<Vec<String>, String> {
    let content = name == "grep";
    let (first, _) = *requests.first().ok_or("Missing search")?;
    let start = if content {
        scope(root, dir, first)?.0
    } else {
        public_file(root, dir)?
    };
    let mut queries = Vec::new();
    for &(args, approved) in requests {
        if args.get("path") != first.get("path") {
            return Err("Search scopes differ".into());
        }
        let query = arg(args, "query")?;
        queries.push(Query {
            approved,
            query,
            lower: if content {
                String::new()
            } else {
                query.to_lowercase()
            },
            regex: if content { pattern(args, query)? } else { None },
            context: if content { context_lines(args)? } else { 0 },
            hits: Vec::new(),
            ranked: BinaryHeap::new(),
            truncated: false,
        });
    }
    let mut stack = vec![start.path.clone()];
    let mut skipped = 0;
    let mut inspected = 0;
    let mut remaining = 32 * 1024 * 1024;
    let mut truncated = false;
    while let Some(path) = stack.pop() {
        let Ok(local) = public_file(&path, dir) else {
            skipped += 1;
            continue;
        };
        let Ok(file) = local.open() else {
            skipped += 1;
            continue;
        };
        if content && path == start.path {
            for q in &queries {
                crate::tools::confirm(
                    q.approved,
                    &description(&path, &file, q.query, q.regex.is_some(), q.context)?,
                )?;
            }
        }
        if file.metadata().map_err(|e| e.to_string())?.is_file() {
            if !content {
                skipped += 1;
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .map_err(|e| e.to_string())?
                .to_string_lossy();
            match source(file, &mut remaining) {
                Ok(text) => {
                    for q in &mut queries {
                        q.truncated |= matches_in(
                            &text,
                            &rel,
                            q.query,
                            q.regex.as_ref(),
                            q.context,
                            &mut q.ranked,
                        );
                    }
                }
                Err(_) => skipped += 1,
            }
        } else {
            let Ok(entries) = fs::read_dir(&path) else {
                skipped += 1;
                continue;
            };
            for item in entries {
                if inspected >= 4096 || queries.iter().all(|q| q.hits.len() >= 100) {
                    truncated = true;
                    break;
                }
                inspected += 1;
                let Ok(entry) = item else {
                    skipped += 1;
                    continue;
                };
                let child = entry.path();
                let rel = child
                    .strip_prefix(root)
                    .map_err(|e| e.to_string())?
                    .to_string_lossy();
                let Ok(kind) = entry.file_type() else {
                    skipped += 1;
                    continue;
                };
                if kind.is_symlink()
                    || rel.len() > 4096
                    || !content && target(root, &rel, dir).and_then(|x| x.open()).is_err()
                {
                    skipped += 1;
                    continue;
                }
                if content {
                    if excluded(&entry.file_name().to_string_lossy()) {
                        skipped += 1;
                        continue;
                    }
                } else {
                    let path = rel.to_lowercase();
                    for q in &mut queries {
                        if q.hits.len() >= 100 {
                            q.truncated = true;
                        } else if path.contains(&q.lower) {
                            q.hits.push(rel.to_string());
                        }
                    }
                }
                if kind.is_dir() || content && kind.is_file() {
                    stack.push(child);
                }
            }
        }
        if content && remaining == 0 {
            truncated = true;
            break;
        }
    }
    Ok(queries
        .into_iter()
        .map(|q| q.output(content, skipped, truncated))
        .collect())
}

impl Query<'_> {
    fn output(self, content: bool, skipped: usize, incomplete: bool) -> String {
        let Self {
            mut hits,
            ranked,
            truncated,
            ..
        } = self;
        for hit in ranked.into_sorted_vec() {
            hits.push(format!("{}:{}: {}", hit.path, hit.line, hit.snippet));
        }
        if truncated || incomplete {
            hits.push("[Truncated. Narrow the search path or query.]".into());
        }
        if hits.is_empty() {
            let hint = if content {
                "No matching lines. Try a shorter query, use regex=false for literal text or omit path.".to_owned()
            } else {
                "No paths found. Search code with grep using only query.".to_owned()
            };
            hits.push(hint);
        }
        hits.push(format!(
            "[Skipped {skipped} excluded, oversized or unavailable entries]"
        ));
        hits.join("\n")
    }
}
