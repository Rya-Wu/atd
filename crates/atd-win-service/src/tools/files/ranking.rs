use regex_automata::meta::Regex;
use serde_json::Value;
use std::{collections::BinaryHeap, path::Path};

pub(super) fn pattern(args: &Value, query: &str) -> Result<Option<Regex>, String> {
    match args.get("regex") {
        None | Some(Value::Bool(false)) => Ok(None),
        Some(Value::Bool(true)) => {
            let config = Regex::config()
                .nfa_size_limit(Some(128 * 1024))
                .hybrid_cache_capacity(1024 * 1024);
            let regex=Regex::builder().configure(config).build(query)
                .map_err(|_|"Invalid or oversized regular expression. Use a simpler Rust regex or set regex=false.")?;
            if regex.is_match("") {
                return Err("The expression must not match empty text.".into());
            }
            Ok(Some(regex))
        }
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
            Some(regex) => regex.find(haystack).map(|m| m.start()),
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
            snippet: line[a..b].to_owned(),
        });
        *index += 1;
        if hits.len() > 50 {
            hits.pop();
            truncated = true;
        }
    }
    truncated
}
