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

// Only the active slash command or an assigned Bot can access this package.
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
    let bytes = crate::library::skills::file(s, skill, path)?;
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
    // Decode the exact bytes bound to the approved preview, never execute scripts.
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
