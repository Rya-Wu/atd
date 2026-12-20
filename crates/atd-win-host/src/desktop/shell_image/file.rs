use super::{IMAGE_PATH, TEXT_PATH};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    fs::{self, OpenOptions},
    io::Read,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};
use windows_sys::Win32::Storage::FileSystem::*;

const UNSUPPORTED: u32 = FILE_ATTRIBUTE_REPARSE_POINT
    | FILE_ATTRIBUTE_OFFLINE
    | FILE_ATTRIBUTE_RECALL_ON_OPEN
    | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
const INVALID: &str = "请选择支持的本地文件，不支持网络位置、链接和仅联机文件。";

pub(super) fn read(input: &str, kind: usize) -> Result<Value, &'static str> {
    let [drive, b':', b'\\', ..] = input.as_bytes() else {
        return Err(INVALID);
    };
    if !drive.is_ascii_alphabetic() || input[2..].contains([':', '\0', '/']) {
        return Err(INVALID);
    }
    let root = [*drive as u16, 58, 92, 0];
    // SAFETY: a terminated drive root. Accept only removable and fixed local disks.
    if !matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3) {
        return Err(INVALID);
    }
    let path = Path::new(input);
    let name = path.file_name().and_then(|n| n.to_str()).ok_or(INVALID)?;
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let document = matches!(extension.as_str(), "pdf" | "docx" | "xlsx" | "pptx");
    let native = matches!(
        extension.as_str(),
        "gif"
            | "bmp"
            | "dib"
            | "ico"
            | "tif"
            | "tiff"
            | "heic"
            | "heif"
            | "jxr"
            | "wdp"
            | "dng"
            | "cr2"
            | "nef"
            | "arw"
            | "rw2"
            | "orf"
    );
    let kind = if native
        || matches!(
            extension.as_str(),
            "png" | "apng" | "jpg" | "jpeg" | "jfif" | "jpe" | "webp" | "avif"
        ) {
        IMAGE_PATH
    } else {
        kind
    };
    let (limit, too_large) = if kind == IMAGE_PATH {
        (
            atd_win_contracts::MAX_ATTACHMENT as u64,
            "图片超过 20 MiB，请先缩小。",
        )
    } else if document {
        (12 * 1024 * 1024, "文档超过 12 MiB。")
    } else {
        (512 * 1024, "此文件过大，请选择部分文字或使用会话附件。")
    };
    let mut current = std::path::PathBuf::new();
    for part in path.components() {
        if matches!(part, std::path::Component::ParentDir) {
            return Err(INVALID);
        }
        current.push(part);
        if !current.is_absolute() {
            continue;
        }
        let meta = fs::symlink_metadata(&current).map_err(|_| INVALID)?;
        if meta.file_attributes() & UNSUPPORTED != 0 {
            return Err(INVALID);
        }
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| INVALID)?;
    let meta = file.metadata().map_err(|_| INVALID)?;
    if !meta.is_file() || meta.file_attributes() & UNSUPPORTED != 0 {
        return Err(INVALID);
    }
    if meta.len() > limit {
        return Err(too_large);
    }
    if document && kind == TEXT_PATH {
        let service = std::env::current_exe()
            .map_err(|_| INVALID)?
            .with_file_name("atd-win-service.exe");
        let text = atd_win_contracts::document::read_document(&service, &extension, file)
            .map_err(|_| "文档无法读取，请检查文件格式、大小或加密状态。")?;
        if text.trim().is_empty() {
            return Err("没有可用文字，请使用框选识字。");
        }
        return Ok(json!({"type":"selectionMenu","text":text,"name":name}));
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() as u64 > limit {
        return Err(INVALID);
    }
    if kind == TEXT_PATH {
        let text = if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
            if !bytes.len().is_multiple_of(2) {
                return Err("UTF-16 文件不完整。");
            }
            let words = bytes[2..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| {
                    if bytes[0] == 0xff {
                        u16::from_le_bytes([pair[0], pair[1]])
                    } else {
                        u16::from_be_bytes([pair[0], pair[1]])
                    }
                })
                .collect::<Vec<_>>();
            String::from_utf16(&words).map_err(|_| "无法读取 UTF-16 文本。")?
        } else {
            std::str::from_utf8(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes))
                .map_err(|_| "无法直接读取此格式，请使用框选识字或选择 UTF-8 文本。")?
                .to_owned()
        };
        if text.trim().is_empty() || text.contains('\0') {
            return Err("文件为空或包含非文本内容。");
        }
        return Ok(json!({"type":"selectionMenu","text":text,"name":name}));
    }
    let mut multiple = false;
    let mime = if native {
        (bytes, multiple) = super::decode::first_frame(&bytes)?;
        "image/png"
    } else {
        match extension.as_str() {
            "png" | "apng" if bytes.starts_with(b"\x89PNG\r\n\x1a\n") => "image/png",
            "jpg" | "jpeg" | "jfif" | "jpe" if bytes.starts_with(b"\xff\xd8\xff") => "image/jpeg",
            "avif"
                if bytes.get(4..8) == Some(b"ftyp")
                    && matches!(bytes.get(8..12), Some(b"avif" | b"avis")) =>
            {
                "image/avif"
            }
            "webp" if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") => {
                "image/webp"
            }
            _ => return Err("图片内容与扩展名不符或文件已损坏。"),
        }
    };
    let mut event = json!({"type":"fileImage","name":name,"mime":mime,"multiple":multiple});
    event["data"] = Value::String(STANDARD.encode(bytes));
    Ok(event)
}
