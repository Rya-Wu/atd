//! Bounded spill files. A digest alone never grants access to another task.
use super::files::Local;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
};

const PAGE: usize = 16 * 1024;
const MAX_OUTPUT: usize = 512 * 1024;
const QUOTA: u64 = 16 * 1024 * 1024;

fn prefix(task: u64) -> String {
    format!("{task}-")
}

pub(super) fn available(dir: &Path, task: u64) -> bool {
    let cache = dir.join("tool-output");
    let Ok(_guard) = Local::new(&cache).and_then(|c| c.open()) else {
        return false;
    };
    fs::read_dir(cache).is_ok_and(|mut entries| {
        entries.any(|e| e.is_ok_and(|x| x.file_name().to_string_lossy().starts_with(&prefix(task))))
    })
}

fn page(text: &str, id: &str, index: usize) -> Result<String, String> {
    let start = index
        .checked_mul(PAGE)
        .filter(|i| *i < text.len())
        .ok_or("No such page")?;
    let end = text.floor_char_boundary((start + PAGE).min(text.len()));
    let content = &text[text.floor_char_boundary(start)..end];
    Ok(format!(
        "Output {id}, page {index} (0-based, {} pages)\n{content}",
        text.len().div_ceil(PAGE)
    ))
}

pub(super) fn spill(dir: &Path, task: u64, text: String) -> Result<String, String> {
    if text.len() <= PAGE {
        return Ok(text);
    }
    if text.len() > MAX_OUTPUT {
        return Err("Result exceeds output limit".into());
    }
    // Concurrent reads share the quota and the same content-addressed cache.
    static SPILL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _lock = SPILL.lock().map_err(|_| "Tool output cache unavailable")?;
    let cache = dir.join("tool-output");
    let cache_dir = Local::new(&cache)?;
    if !cache.exists() {
        fs::create_dir(&cache).map_err(|e| e.to_string())?
    }
    let _guard = cache_dir.open()?;
    let mut bytes = text.len() as u64;
    for entry in fs::read_dir(&cache).map_err(|e| e.to_string())? {
        bytes = bytes.saturating_add(
            entry
                .and_then(|e| e.metadata())
                .map_err(|e| e.to_string())?
                .len(),
        );
        if bytes > QUOTA {
            return Ok(format!(
                "{}\n[Remaining output omitted: clear the 16 MiB tool cache]",
                &text[..text.floor_char_boundary(PAGE)]
            ));
        }
    }
    let id = format!("{:x}", Sha256::digest(text.as_bytes()));
    let mut tmp = tempfile::NamedTempFile::new_in(&cache).map_err(|e| e.to_string())?;
    tmp.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    tmp.persist(cache.join(format!("{task}-{id}.txt")))
        .map_err(|e| e.error.to_string())?;
    page(&text, &id, 0)
}

pub(super) fn read(dir: &Path, task: u64, args: &Value) -> Result<String, String> {
    let id = args["id"]
        .as_str()
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("Expected an output ID")?;
    let index = args["page"].as_u64().ok_or("Expected a page index")? as usize;
    let target = Local::new(&dir.join("tool-output").join(format!("{task}-{id}.txt")))?;
    let mut content = String::new();
    target
        .open()?
        .take((MAX_OUTPUT + 1) as u64)
        .read_to_string(&mut content)
        .map_err(|e| e.to_string())?;
    if content.len() > MAX_OUTPUT || format!("{:x}", Sha256::digest(content.as_bytes())) != id {
        return Err("Invalid cached output".into());
    }
    page(&content, id, index)
}
