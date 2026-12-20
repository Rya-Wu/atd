use super::ranking::{matches_in, pattern};
use super::{change::SOURCE, public_file, revision, target};
use crate::tools::arg;
use serde_json::Value;
use std::{
    collections::BinaryHeap,
    fs::{self, File},
    io::Read,
    path::Path,
};

type Lines = Option<(usize, usize)>;

pub(in crate::tools) fn ranges(args: &Value) -> Result<Lines, String> {
    if args.get("offset").is_some() || args.get("limit").is_some() {
        return Err("read_file uses start_line and end_line, not offset or limit. Use 1-based inclusive line numbers, for example start_line=80 and end_line=120.".into());
    }
    let Some(from) = args.get("start_line") else {
        return if args.get("end_line").is_some() {
            Err("Provide start_line with end_line".into())
        } else {
            Ok(None)
        };
    };
    let start = from
        .as_u64()
        .filter(|n| (1..=SOURCE as u64).contains(n))
        .ok_or("Expected a positive start_line within the file")?;
    let end = match args.get("end_line") {
        Some(n) => n
            .as_u64()
            .filter(|n| *n >= start && *n < start + 400)
            .ok_or("Read 1 to 400 lines per call, inclusive")?,
        None => start + 79,
    };
    Ok(Some((start as usize, end as usize)))
}

fn source(file: File, remaining: &mut usize) -> Result<String, String> {
    let limit = SOURCE.min(*remaining);
    if file.metadata().map_err(|e| e.to_string())?.len() > limit as u64 {
        return Err("Text exceeds the remaining read budget".into());
    }
    let mut bytes = Vec::new();
    let result = file.take(limit as u64 + 1).read_to_end(&mut bytes);
    *remaining = remaining.saturating_sub(bytes.len());
    result.map_err(|e| e.to_string())?;
    if bytes.len() > limit || bytes.contains(&0) {
        return Err("Expected UTF-8 text up to 2 MiB without NUL".into());
    }
    String::from_utf8(bytes).map_err(|_| "Expected UTF-8 text".into())
}

pub(in crate::tools) fn read_lines(file: File, start: usize, end: usize) -> Result<String, String> {
    let mut budget = SOURCE;
    let text = source(file, &mut budget)?;
    let mut out = String::new();
    for (i, line) in text.split_inclusive('\n').enumerate().skip(start - 1) {
        if i >= end || out.len() + line.len() > 16 * 1024 {
            if out.is_empty() {
                return Err("Line exceeds 16 KiB. Refine with search_text.".into());
            }
            out.push_str(&format!("\n[More lines from {}]", i + 1));
            break;
        }
        out.push_str(line);
    }
    if out.is_empty() {
        return Err(format!(
            "Start is beyond the last line ({})",
            text.lines().count()
        ));
    }
    Ok(out)
}

fn excluded(name: &str) -> bool {
    name.starts_with('.')
        || matches!(
            name.to_ascii_lowercase().as_str(),
            "node_modules" | "target" | "build" | "dist" | "__pycache__" | "venv"
        )
}

fn scope<'a>(root: &Path, dir: &Path, args: &'a Value) -> Result<(super::Local, &'a str), String> {
    let query = arg(args, "query")?;
    if query.trim().is_empty() || query.len() > 256 || query.contains(['\n', '\r', '\0']) {
        return Err("Provide a single nonempty query up to 256 bytes".into());
    }
    let path = if args.get("path").is_some() {
        arg(args, "path")?
    } else {
        ""
    };
    let local = target(root, path, dir)?;
    if local
        .path
        .strip_prefix(root)
        .map_err(|e| e.to_string())?
        .iter()
        .any(|s| excluded(&s.to_string_lossy()))
    {
        return Err("Dot-prefixed and build paths are excluded from search_text".into());
    }
    let _guard = local.open().map_err(|e| {
        format!("{e}. Check the path with find_files, or omit path to search the whole workspace.")
    })?;
    Ok((local, query))
}

pub(in crate::tools) fn search_preview(
    root: &Path,
    dir: &Path,
    args: &Value,
) -> Result<String, String> {
    let (local, query) = scope(root, dir, args)?;
    description(
        &local.path,
        &local.open()?,
        query,
        pattern(args, query)?.is_some(),
    )
}

fn description(path: &Path, file: &File, query: &str, regex: bool) -> Result<String, String> {
    let scope = if file.metadata().map_err(|e| e.to_string())?.is_dir() {
        "directory recursively".into()
    } else {
        format!("file ({})", revision(file)?)
    };
    let mode = if regex {
        "regular expression"
    } else {
        "literal (lowercase queries ignore ASCII case)"
    };
    Ok(format!(
        "Search {scope} {} for {mode} {query:?} and send matching UTF-8 lines to the model",
        path.display()
    ))
}

pub(in crate::tools) fn search(
    dir: &Path,
    root: &Path,
    name: &str,
    args: &Value,
    approved: &str,
) -> Result<String, String> {
    let content = name == "search_text";
    let (start, query) = if content {
        scope(root, dir, args)?
    } else {
        (public_file(root, dir)?, arg(args, "query")?)
    };
    let regex = if content { pattern(args, query)? } else { None };
    let lower = query.to_lowercase();
    let mut hits = Vec::new();
    let mut ranked = BinaryHeap::new();
    let mut truncated = false;
    let mut stack = vec![start.path.clone()];
    let mut skipped = 0;
    let mut inspected = 0;
    let mut remaining = 32 * 1024 * 1024;
    while let Some(path) = stack.pop() {
        // Keep the verified directory chain alive until enumeration finishes.
        let Ok(local) = public_file(&path, dir) else {
            skipped += 1;
            continue;
        };
        let Ok(file) = local.open() else {
            skipped += 1;
            continue;
        };
        if content && path == start.path {
            crate::tools::confirm(
                approved,
                &description(&path, &file, query, regex.is_some())?,
            )?;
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
                    truncated |= matches_in(&text, &rel, query, regex.as_ref(), &mut ranked)
                }
                Err(_) => skipped += 1,
            }
        } else {
            let Ok(entries) = fs::read_dir(&path) else {
                skipped += 1;
                continue;
            };
            for item in entries {
                if inspected >= 4096 || hits.len() >= 100 {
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
                } else if rel.to_lowercase().contains(&lower) {
                    hits.push(rel.into_owned())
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
    for hit in ranked.into_sorted_vec() {
        hits.push(format!("{}:{}: {}", hit.path, hit.line, hit.snippet));
    }
    if truncated {
        hits.push("[Truncated. Narrow the search path or query.]".into());
    }
    if hits.is_empty() {
        let hint = if content
            && regex.is_none()
            && query.contains(".*")
            && args.get("regex").is_none()
        {
            // Suggest a fresh request. The approved literal search cannot silently
            // become a regular expression, or search a wider directory.
            let mut example = serde_json::json!({"query": query, "regex": true});
            if let Some(path) = args.get("path") {
                example["path"] = path.clone();
            }
            format!(
                "No literal matches. For a pattern, request search_text with {example}. Otherwise use a single identifier."
            )
        } else if content {
            "No matching lines. Try a shorter query or omit path.".to_owned()
        } else {
            "No paths found. Search code with search_text using only query.".to_owned()
        };
        hits.push(hint);
    }
    hits.push(format!(
        "[Skipped {skipped} excluded, oversized or unavailable entries]"
    ));
    Ok(hits.join("\n"))
}
