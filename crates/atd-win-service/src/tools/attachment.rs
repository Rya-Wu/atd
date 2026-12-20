use super::{arg, confirm, files::public_file};
use atd_win_contracts::MAX_ATTACHMENT;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{io::Read, path::Path};

pub(crate) fn schema() -> Value {
    super::schema(
        "attach_image",
        "Attach an existing local PNG, JPEG or WebP (max 20 MiB) to this chat when the user requests the picture. Use its absolute Windows path. The model receives only a receipt.",
        json!({"path":{"type":"string"}}),
    )
}

pub(super) fn read(dir: &Path, args: &Value, approved: Option<&str>) -> Result<String, String> {
    let local = public_file(Path::new(arg(args, "path")?), dir)?;
    let file = local.open()?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > MAX_ATTACHMENT as u64 {
        return Err("请选择不超过 20 MiB 的图片文件".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_ATTACHMENT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 != meta.len() {
        return Err("文件已变更，请重新选择".into());
    }
    let kind = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "jpeg"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "webp"
    } else {
        return Err("仅支持 PNG、JPEG、WebP".into());
    };
    let preview = format!(
        "将图片附在当前对话并保存到历史记录\n{}\n{} bytes · SHA256 {:x}",
        local.path.display(),
        bytes.len(),
        Sha256::digest(&bytes)
    );
    let Some(approved) = approved else {
        return Ok(preview);
    };
    confirm(approved, &preview)?;
    Ok(format!(
        "data:image/{kind};base64,{}",
        STANDARD.encode(bytes)
    ))
}
