mod scan;
use super::ranking::pattern;
use super::{change::SOURCE, public_file, revision, target};
use crate::tools::arg;
pub(in crate::tools) use scan::search;
use serde_json::Value;
use std::{fs::File, io::Read, path::Path};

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
    excerpt(&text, start, end)
}

pub(in crate::tools) fn excerpts(
    file: File,
    ranges: &[(usize, usize)],
) -> Result<Vec<Result<String, String>>, String> {
    let mut budget = SOURCE;
    let text = source(file, &mut budget)?;
    Ok(ranges
        .iter()
        .map(|&(start, end)| excerpt(&text, start, end))
        .collect())
}

fn excerpt(text: &str, start: usize, end: usize) -> Result<String, String> {
    let mut out = String::new();
    for (i, line) in text.split_inclusive('\n').enumerate().skip(start - 1) {
        if i >= end || out.len() + line.len() > 16 * 1024 {
            if out.is_empty() {
                return Err("Line exceeds 16 KiB. Refine with grep.".into());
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
        return Err("Dot-prefixed and build paths are excluded from grep".into());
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
        context_lines(args)?,
    )
}

fn context_lines(args: &Value) -> Result<usize, String> {
    match args.get("context_lines") {
        None => Ok(0),
        Some(v) => v
            .as_u64()
            .filter(|n| *n <= 8)
            .map(|n| n as usize)
            .ok_or_else(|| "context_lines must be between 0 and 8".into()),
    }
}

fn description(
    path: &Path,
    file: &File,
    query: &str,
    regex: bool,
    context: usize,
) -> Result<String, String> {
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
    let nearby = if context == 0 {
        String::new()
    } else {
        format!(" with {context} surrounding lines on each side")
    };
    Ok(format!(
        "Search {scope} {} for {mode} {query:?} and send matching UTF-8 lines{nearby} to the model",
        path.display()
    ))
}
