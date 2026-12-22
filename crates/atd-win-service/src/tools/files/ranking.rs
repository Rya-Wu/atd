use grep_matcher::Matcher;
use grep_regex::{RegexMatcher as Regex, RegexMatcherBuilder};
use serde_json::Value;
use std::{collections::BinaryHeap, path::Path};

pub(super) fn pattern(args: &Value, query: &str) -> Result<Option<Regex>, String> {
    match args.get("regex") {
        Some(Value::Bool(false)) => Ok(None),
        None | Some(Value::Bool(true)) => RegexMatcherBuilder::new()
            .size_limit(128 * 1024)
            .dfa_size_limit(1024 * 1024)
            .build(query)
            .map(Some)
            .map_err(|_| {
                "Invalid or oversized regular expression. Simplify it or set regex=false.".into()
            }),
        _ => Err("Expected a boolean regex flag".into()),
    }
}

// A full page of references from the first large file can hide the
// definition entirely. Rank declarations first and interleave source files.
#[derive(Eq, PartialEq, Ord, PartialOrd)]
pub(super) struct Hit {
    documentation: bool,
    partial: bool,
    reference: bool,
    group: usize,
    other_file: bool,
    pub(super) path: String,
    pub(super) line: usize,
    pub(super) snippet: String,
}

pub(super) fn matches_in(
    text: &str,
    rel: &str,
    query: &str,
    pattern: Option<&Regex>,
    context: usize,
    hits: &mut BinaryHeap<Hit>,
) -> bool {
    let filename = Path::new(rel)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let folded = query.to_ascii_lowercase();
    let other_file = !filename.contains(&folded);
    let documentation = matches!(
        Path::new(rel).extension().and_then(|s| s.to_str()),
        Some("md" | "rst" | "txt" | "adoc")
    );
    let identifier = |c: char| c.is_alphanumeric() || c == '_';
    let symbol = pattern.is_none() && query.chars().all(identifier);
    let mut count = [[0, 0]; 2];
    let mut truncated = false;
    let insensitive = pattern.is_none() && folded == query;
    let lower = insensitive.then(|| text.to_ascii_lowercase());
    let searchable = lower.as_deref().unwrap_or(text);
    for (i, (line, haystack)) in text.lines().zip(searchable.lines()).enumerate() {
        let position = match pattern {
            None => haystack.find(query),
            Some(regex) => regex
                .find(haystack.as_bytes())
                .expect("infallible ripgrep matcher")
                .map(|m| haystack.floor_char_boundary(m.start())),
        };
        let Some(pos) = position else {
            continue;
        };
        let reference = ![
            "class ",
            "struct ",
            "fn ",
            "def ",
            "function ",
            "trait ",
            "enum ",
            "interface ",
            "type ",
            "const ",
        ]
        .iter()
        .any(|kw| haystack[..pos].trim_start().ends_with(kw));
        let partial = symbol
            && (haystack[..pos].ends_with(identifier)
                || haystack[pos + query.len()..].starts_with(identifier));
        let index = &mut count[usize::from(partial)][usize::from(reference)];
        if *index >= 50 {
            truncated = true;
            continue;
        }
        let a = line.ceil_char_boundary(pos.saturating_sub(100));
        let b = line.floor_char_boundary((pos + query.len() + 160).min(line.len()));
        hits.push(Hit {
            documentation,
            partial,
            reference,
            group: *index,
            other_file,
            path: rel.to_owned(),
            line: i + 1,
            snippet: snippet(text, line, &line[a..b], i, context),
        });
        *index += 1;
        if hits.len() > 50 {
            hits.pop();
            truncated = true;
        }
    }
    truncated
}

// Only copy a bounded excerpt around each hit. Find neighbours in the
// already verified buffer, without indexing or reopening the whole file.
fn snippet(text: &str, line: &str, hit: &str, index: usize, context: usize) -> String {
    if context == 0 {
        return hit.to_owned();
    }
    let start = line.as_ptr().addr() - text.as_ptr().addr();
    let before = text[..start]
        .lines()
        .rev()
        .take(context)
        .collect::<Vec<_>>();
    let after = text[start..].lines().skip(1).take(context);
    let mut result = format!("{hit}\n");
    let first = index + 1 - before.len();
    for (i, part) in before
        .into_iter()
        .rev()
        .chain([line])
        .chain(after)
        .enumerate()
    {
        if first + i == index + 1 {
            continue;
        }
        let end = part.floor_char_boundary(part.len().min(256));
        let suffix = if end < part.len() { "…" } else { "" };
        result.push_str(&format!("  {} | {}{suffix}\n", first + i, &part[..end]));
    }
    result.pop();
    result
}
