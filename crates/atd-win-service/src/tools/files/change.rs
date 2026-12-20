use super::{Local, target};
use crate::tools::{arg, confirm};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
};

const CHUNK: usize = 32 * 1024;
pub(super) const SOURCE: usize = 2 * 1024 * 1024;

fn current(target: &Local, limit: usize) -> Result<Option<String>, String> {
    match fs::symlink_metadata(&target.path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
        Ok(_) => {}
    }
    let mut text = String::new();
    target
        .open()?
        .take((limit + 1) as u64)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    if text.contains('\0') || text.len() > limit {
        return Err(format!(
            "Expected UTF-8 without NUL, at most {} KiB",
            limit / 1024
        ));
    }
    Ok(Some(text))
}

pub(in crate::tools) struct Change {
    target: Local,
    previous: Option<String>,
    text: String,
    edit: Option<String>,
}

fn replace(source: &str, old: &str, new: &str) -> Result<(String, String), String> {
    if old.is_empty() || old.len() > CHUNK || new.len() > CHUNK {
        return Err("Provide a nonempty old_text and changes up to 32 KiB each".into());
    }
    // Text rendered in chat uses LF. Adapt only in uniformly CRLF files.
    let crlf = source.contains("\r\n") && !source.replace("\r\n", "").contains('\n');
    let normalize = |text: &str| {
        if crlf {
            text.replace("\r\n", "\n").replace('\n', "\r\n")
        } else {
            text.to_owned()
        }
    };
    let old = normalize(old);
    let new = normalize(new);
    if old.len() > CHUNK || new.len() > CHUNK {
        return Err("Edit exceeds 32 KiB after adapting line endings".into());
    }
    let position=source.find(&old).ok_or(
        "Edit rejected. The file did not match old_text. Locate the symbol with search_text. Copy just one unique line or substring exactly, then use separate edits for other changes.",
    )?;
    if old == new || Some(position) != source.rfind(&old) {
        return Err(
            "Provide one unique old_text with surrounding context and a different replacement"
                .into(),
        );
    }
    let line = source[..position].bytes().filter(|&b| b == b'\n').count() + 1;
    let digest = Sha256::digest(source.as_bytes());
    let preview = format!(
        "Line {line} · original {} bytes · SHA-256 {digest:x}\n--- original\n{old}\n+++ replacement\n{new}",
        source.len()
    );
    Ok((source.replacen(&old, &new, 1), preview))
}

impl Change {
    pub(in crate::tools) fn plan(
        root: &Path,
        dir: &Path,
        name: &str,
        args: &serde_json::Value,
    ) -> Result<Self, String> {
        let target = target(root, arg(args, "path")?, dir)?;
        let limit = if name == "edit_file" { SOURCE } else { CHUNK };
        let previous = current(&target, limit)?;
        let (text, edit) = match name {
            "write_file" => (arg(args, "text")?.to_owned(), None),
            "edit_file" => {
                let (text, preview) = replace(
                    previous.as_deref().ok_or("File does not exist")?,
                    arg(args, "old_text")?,
                    arg(args, "new_text")?,
                )?;
                (text, Some(preview))
            }
            _ => return Err("Unknown file change".into()),
        };
        if text.contains('\0') || text.len() > limit {
            return Err(format!(
                "Write limited to {} KiB UTF-8 without NUL",
                limit / 1024
            ));
        }
        Ok(Self {
            target,
            previous,
            text,
            edit,
        })
    }
    pub(in crate::tools) fn preview(&self) -> String {
        if let Some(edit) = &self.edit {
            return format!("{}\n{edit}", self.target.path.display());
        }
        format!(
            "{}\n--- {}\n{}\n+++ replacement\n{}",
            self.target.path.display(),
            self.previous.as_ref().map_or_else(
                || "new file".into(),
                |s| format!("original ({} bytes)", s.len())
            ),
            self.previous.as_deref().unwrap_or_default(),
            self.text
        )
    }

    pub(in crate::tools) fn apply(self, approved: &str) -> Result<String, String> {
        confirm(approved, &self.preview())?;
        let Self {
            target,
            previous,
            text,
            edit,
        } = self;
        let parent = target.path.parent().ok_or("Missing destination")?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
        tmp.write_all(text.as_bytes())
            .and_then(|()| tmp.as_file().sync_all())
            .map_err(|e| e.to_string())?;
        if current(&target, if edit.is_some() { SOURCE } else { CHUNK })? != previous {
            return Err("Destination changed. Request approval again.".into());
        }
        if previous.is_some() {
            tmp.persist(&target.path)
        } else {
            tmp.persist_noclobber(&target.path)
        }
        .map_err(|e| e.error.to_string())?;
        Ok(format!(
            "Wrote {} bytes. SHA-256: {:x}",
            text.len(),
            Sha256::digest(text.as_bytes())
        ))
    }
}
