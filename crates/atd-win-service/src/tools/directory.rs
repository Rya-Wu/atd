//! Enumerate names only. Resolving Windows known folders avoids guessing the
//! profile path when Desktop or Documents is redirected to OneDrive.
use super::{arg, files, pages};
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::{
    Win32::{System::Com::CoTaskMemFree, UI::Shell::*},
    core::GUID,
};

type Result<T> = std::result::Result<T, String>;

pub(super) fn schema() -> Value {
    super::schema(
        "list_directory",
        "List immediate files and folders, without reading contents. For the Windows desktop use path=desktop (includes shared desktop). Also accepts documents, downloads, a local absolute directory, or . for the workspace. No shell needed.",
        json!({"path":{"type":"string"}}),
    )
}
fn known(id: &GUID) -> Result<PathBuf> {
    let mut raw = null_mut();
    // SAFETY: the shell owns the allocation until success. Copy the full
    // NUL-terminated known folder path before releasing it with the COM allocator.
    unsafe {
        let hr = SHGetKnownFolderPath(id, 0, null_mut(), &mut raw);
        if hr < 0 {
            return Err(format!("无法定位 Windows 文件夹 ({hr:#x})"));
        }
        let mut len = 0;
        while *raw.add(len) != 0 {
            len += 1;
        }
        let path = OsString::from_wide(std::slice::from_raw_parts(raw, len));
        CoTaskMemFree(raw.cast());
        Ok(path.into())
    }
}
fn resolve(root: &Path, args: &Value) -> Result<Vec<PathBuf>> {
    let path = arg(args, "path")?.trim();
    if path.is_empty() || path.contains(char::is_control) {
        return Err("请指定目录。".into());
    }
    match path.to_ascii_lowercase().as_str() {
        "desktop" | "桌面" => {
            let mut paths = vec![known(&FOLDERID_Desktop)?];
            if let Ok(shared) = known(&FOLDERID_PublicDesktop)
                && shared != paths[0]
            {
                paths.push(shared);
            }
            Ok(paths)
        }
        "documents" | "文档" => Ok(vec![known(&FOLDERID_Documents)?]),
        "downloads" | "下载" => Ok(vec![known(&FOLDERID_Downloads)?]),
        _ => Ok(vec![root.join(path)]),
    }
}
fn describe(paths: &[PathBuf]) -> String {
    format!(
        "列出以下目录并将文件名和类型发送给模型（不读取文件内容）：\n{}",
        paths
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    )
}
pub(super) fn preview(root: &Path, args: &Value) -> Result<String> {
    Ok(describe(&resolve(root, args)?))
}
fn entries(dir: &Path, path: &Path) -> Result<Value> {
    let local = files::public_file(path, dir)?;
    let _guard = local.open()?;
    let mut rows = Vec::new();
    let mut size = 0;
    let mut truncated = false;
    for entry in std::fs::read_dir(&local.path).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.eq_ignore_ascii_case("desktop.ini") {
            continue;
        }
        size += name.len() + 40;
        if size > 160 * 1024 {
            truncated = true;
            break;
        }
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        rows.push((
            name,
            if kind.is_dir() {
                "folder"
            } else if kind.is_symlink() {
                "link"
            } else {
                "file"
            },
        ));
    }
    rows.sort_by_cached_key(|(name, _)| name.to_lowercase());
    Ok(json!({"directory":path,"entries":rows,"truncated":truncated}))
}
pub(super) fn execute(
    dir: &Path,
    root: &Path,
    args: &Value,
    approved: &str,
    task: u64,
) -> Result<String> {
    let paths = resolve(root, args)?;
    super::confirm(approved, &describe(&paths))?;
    let mut result = Vec::new();
    for path in paths {
        match entries(dir, &path) {
            Ok(info) => result.push(info),
            Err(reason) if !result.is_empty() => {
                result.push(json!({"directory":path,"error":reason}))
            }
            Err(reason) => return Err(reason),
        }
    }
    pages::spill(dir, task, Value::Array(result).to_string())
}
