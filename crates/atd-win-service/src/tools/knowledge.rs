//! One replaceable, user-approved workspace index. Never return cached text.
mod vector;
use super::{arg, confirm, document, files, revision, target};
use rusqlite::{Connection, OpenFlags, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, time::Instant};
use vector::Vector;

pub(super) fn schema() -> Value {
    super::schema(
        "knowledge",
        "Index or replace the one local knowledge base from this workspace, search by lexical vector similarity, or clear the index. Use empty query except for search.",
        json!({"action":{"type":"string","enum":["index","search","clear"]},"query":{"type":"string"}}),
    )
}

pub(super) fn preview(dir: &Path, root: &Path, args: &Value) -> Result<String, String> {
    let folder = files::public_file(root, dir)?.open()?;
    if !folder.metadata().map_err(error)?.is_dir() || root.parent().is_none() {
        return Err("Choose a workspace folder below the drive root".into());
    }
    let query = arg(args, "query")?;
    let action = match arg(args,"action")? {
        "index" if query.is_empty() => "Replace the current knowledge base. Recursively read up to 128 text, PDF and Office files. Store local paths and lexical vectors. Send counts only.".to_string(),
        "search" if !query.trim().is_empty() && query.len() <= 512 =>
            format!("Find {query:?} and send up to 5 matching source excerpts and relative paths to the model."),
        "clear" if query.is_empty() => "Delete the single local knowledge index, including any other previously selected workspace.".to_string(),
        _ => return Err("Invalid knowledge action or query (maximum 512 bytes)".into())
    };
    Ok(format!("{}\n{action}", root.display()))
}

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub(super) fn execute(
    dir: &Path,
    root: &Path,
    args: &Value,
    approved: &str,
) -> Result<String, String> {
    confirm(approved, &preview(dir, root, args)?)?;
    let cache = dir.join("tool-output");
    let local = files::Local::new(&cache)?;
    if !cache.try_exists().map_err(error)? {
        fs::create_dir(&cache).map_err(error)?;
    }
    let _guard = local.open()?;
    let path = cache.join("knowledge.sqlite");
    match arg(args, "action")? {
        "index" => {
            let tmp = tempfile::NamedTempFile::new_in(&cache).map_err(error)?;
            let mut db = Connection::open(tmp.path()).map_err(error)?;
            db.execute_batch("PRAGMA journal_mode=OFF; PRAGMA cache_size=-512;
              CREATE TABLE chunks(root TEXT, path TEXT, rev TEXT, start INTEGER, stop INTEGER, vector BLOB);").map_err(error)?;
            let tx = db.transaction().map_err(error)?;
            let report = build(dir, root, &tx)?;
            tx.commit().map_err(error)?;
            drop(db);
            tmp.persist(path).map_err(error)?;
            Ok(report)
        }
        "clear" => {
            if path.try_exists().map_err(error)? {
                fs::remove_file(path).map_err(error)?;
            }
            Ok("Local index cleared".into())
        }
        "search" => {
            let _file = files::Local::new(&path)?
                .open()
                .map_err(|_| "Index the workspace first")?;
            let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(error)?;
            search(dir, root, &db, arg(args, "query")?)
        }
        _ => Err("Unknown action".into()),
    }
}

fn workspace(root: &Path) -> String {
    format!("{:x}", Sha256::digest(root.to_string_lossy().as_bytes()))
}

fn source(
    dir: &Path,
    root: &Path,
    relative: &str,
    expected: Option<&str>,
) -> Result<(String, String), String> {
    let local = target(root, relative, dir)?;
    let file = local.open()?;
    let rev = revision(&file)?;
    if expected.is_some_and(|v| v != rev) {
        return Err("Source changed".into());
    }
    Ok((rev, document::read(&local.path, file)?))
}

fn build(dir: &Path, root: &Path, db: &Connection) -> Result<String, String> {
    let mut stack = vec![root.to_path_buf()];
    let mut visited = 0;
    let mut indexed = 0;
    let mut skipped = 0;
    let mut size = 0;
    let mut chunks = 0;
    let mut limited = false;
    let key = workspace(root);
    let start_time = Instant::now();
    let mut insert = db
        .prepare("INSERT INTO chunks VALUES(?,?,?,?,?,?)")
        .map_err(error)?;
    'scan: while let Some(folder) = stack.pop() {
        let Ok(_guard) = files::public_file(&folder, dir).and_then(|f| f.open()) else {
            skipped += 1;
            continue;
        };
        let Ok(entries) = fs::read_dir(folder) else {
            skipped += 1;
            continue;
        };
        for entry in entries {
            if visited >= 4096
                || indexed + skipped >= 128
                || stack.len() >= 256
                || start_time.elapsed().as_secs() >= 30
            {
                limited = true;
                break 'scan;
            }
            visited += 1;
            let Ok(entry) = entry else {
                skipped += 1;
                continue;
            };
            let path = entry.path();
            let Some(relative) = path.strip_prefix(root).ok().and_then(Path::to_str) else {
                skipped += 1;
                continue;
            };
            if relative.len() > 2048 {
                skipped += 1;
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                skipped += 1;
                continue;
            };
            if kind.is_dir() {
                stack.push(path);
                continue;
            }
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if !kind.is_file()
                || !matches!(
                    ext.as_str(),
                    "txt" | "md" | "csv" | "tsv" | "pdf" | "docx" | "pptx" | "xlsx"
                )
            {
                continue;
            }
            let Ok((rev, text)) = source(dir, root, relative, None) else {
                skipped += 1;
                continue;
            };
            let mut offset = 0;
            while offset < text.len() {
                let stop = text.floor_char_boundary((offset + 1024).min(text.len()));
                let vector = Vector::from_text(&text[offset..stop]).encode();
                size += vector.len() + relative.len() + 256;
                if size > 4 * 1024 * 1024 || chunks >= 2048 {
                    limited = true;
                    break 'scan;
                }
                insert
                    .execute(params![key, relative, rev, offset, stop, vector])
                    .map_err(error)?;
                offset = stop;
                chunks += 1;
            }
            indexed += 1;
        }
    }
    Ok(format!(
        "Indexed {indexed} complete file extractions, {chunks} chunks. Skipped {skipped} unreadable entries. Extraction capped at 48 KiB per file. Scan limit reached: {limited}."
    ))
}

struct Hit {
    path: String,
    rev: String,
    start: usize,
    stop: usize,
    score: f64,
}

fn search(dir: &Path, root: &Path, db: &Connection, query: &str) -> Result<String, String> {
    let q = Vector::from_text(query);
    let mut stmt = db
        .prepare("SELECT path,rev,start,stop,vector FROM chunks WHERE root=? LIMIT 2048")
        .map_err(error)?;
    let mut rows = stmt.query([workspace(root)]).map_err(error)?;
    let mut hits = Vec::new();
    let mut seen = false;
    while let Some(row) = rows.next().map_err(error)? {
        seen = true;
        let vector: Vec<u8> = row.get(4).map_err(error)?;
        let score = q.cosine(&vector);
        if score > 0. {
            hits.push(Hit {
                path: row.get(0).map_err(error)?,
                rev: row.get(1).map_err(error)?,
                start: row.get(2).map_err(error)?,
                stop: row.get(3).map_err(error)?,
                score,
            });
            hits.sort_by(|a, b| b.score.total_cmp(&a.score));
            hits.truncate(5);
        }
    }
    if !seen {
        return Err("No indexed chunks for this workspace. Index it first.".into());
    }
    let mut results = vec![];
    let mut stale = 0;
    for hit in hits {
        let Ok((_, text)) = source(dir, root, &hit.path, Some(&hit.rev)) else {
            stale += 1;
            continue;
        };
        let Some(fragment) = text.get(hit.start..hit.stop) else {
            stale += 1;
            continue;
        };
        results.push(json!({"path":hit.path,"extracted_byte_offset":hit.start,"cosine":hit.score,"text":fragment}));
    }
    Ok(json!({"matches":results,"stale_or_inaccessible":stale}).to_string())
}
