use super::{confirm, document, files, pages};
use crate::{
    library::bot::Bot,
    store::{Result, Store, error},
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    io::{Seek, Write},
    path::Path,
};

// The URI is a database key, never a disk path. A skill cannot name another
// package unless the user explicitly assigned that package to this Bot.
pub(crate) fn skill_file(
    s: &Store,
    bot: Option<&Bot>,
    request: &str,
    args: &Value,
    task: u64,
    approved: Option<&str>,
) -> Result<String> {
    let uri = super::arg(args, "path")?;
    let (skill, path) = uri
        .strip_prefix("skill://")
        .and_then(|p| p.split_once('/'))
        .ok_or("请使用 skill://技能名称/相对路径")?;
    let allowed = match bot {
        Some(b) => b.skills.iter().any(|name| name == skill),
        None => {
            request
                .split_whitespace()
                .next()
                .and_then(|word| word.strip_prefix('/'))
                == Some(skill)
        }
    };
    if !allowed {
        return Err("当前任务未启用这个 SKILL。".into());
    }
    let bytes: Vec<u8> =
        s.db.query_row(
            "SELECT content FROM skill_files WHERE skill=? AND path=?",
            [skill, path],
            |r| r.get(0),
        )
        .map_err(|_| "没有找到该技能文件，请核对相对路径。")?;
    let range = files::ranges(args)?;
    let preview = format!(
        "读取技能文件 {uri}（{} 字节，{:x}）",
        bytes.len(),
        Sha256::digest(&bytes)
    );
    let Some(approved) = approved else {
        return Ok(preview);
    };
    confirm(approved, &preview)?;
    // Reuse the bounded text and document readers, without extracting an
    // executable tree or ever running package scripts.
    let mut file = tempfile::tempfile().map_err(error)?;
    file.write_all(&bytes).map_err(error)?;
    file.rewind().map_err(error)?;
    let text = if let Some((start, end)) = range {
        files::read_lines(file, start, end)?
    } else {
        document::read(Path::new(path), file)?
    };
    pages::spill(&s.dir, task, text)
}
