use super::*;
use serde_json::{Value, json};
use std::path::{Component, Path, Prefix};
use windows_sys::Win32::{Storage::FileSystem::GetLogicalDrives, System::Com::CoTaskMemFree};

fn places() -> Vec<Value> {
    let mut rows = Vec::new();
    for (label, id) in [
        ("个人目录", FOLDERID_Profile),
        ("桌面", FOLDERID_Desktop),
        ("文档", FOLDERID_Documents),
        ("下载", FOLDERID_Downloads),
    ] {
        let mut raw = null_mut();
        // SAFETY: Shell returns a task-allocated, NUL-terminated string on success.
        unsafe {
            if SHGetKnownFolderPath(&id, 0, null_mut(), &mut raw) >= 0 {
                let path = windows::core::PCWSTR(raw).to_string();
                CoTaskMemFree(raw.cast());
                if let Ok(path) = path {
                    rows.push(json!({"label":label,"path":path}));
                }
            }
        }
    }
    // SAFETY: no input or returned pointer.
    let drives = unsafe { GetLogicalDrives() };
    for index in 0..26 {
        if drives & (1 << index) != 0 {
            let drive = format!("{}:", char::from(b'A' + index));
            rows.push(json!({"label":drive,"path":format!("{drive}\\")}));
        }
    }
    rows
}
pub(super) fn local(path: &str) -> bool {
    let p = Path::new(path);
    p.is_absolute()
        && path.len() <= 32767
        && !path.contains(char::is_control)
        && matches!(p.components().next(),Some(Component::Prefix(prefix)) if matches!(prefix.kind(),Prefix::Disk(_)))
        && !p.components().any(|c| matches!(c, Component::ParentDir))
}
fn list(path: &str) -> io::Result<Value> {
    if !local(path) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let root = Path::new(path);
    let mut dirs = Vec::new();
    for item in std::fs::read_dir(root)? {
        let item = item?;
        if item.file_type()?.is_dir()
            && let Ok(name) = item.file_name().into_string()
        {
            dirs.push(name);
        }
    }
    dirs.sort_by_cached_key(|name| name.to_lowercase());
    Ok(json!({"path":path,"parent":root.parent(),"dirs":dirs}))
}
impl App {
    pub(super) fn browse(&self, request: u64, path: String) {
        let sender = self.replies.clone();
        let window = self.h as usize;
        std::thread::spawn(move || {
            let mut result = if path.is_empty() {
                let items = places();
                json!({"places":items})
            } else {
                list(&path).unwrap_or_else(|e| {
                    json!({"error":match e.kind(){
                        io::ErrorKind::PermissionDenied=>"没有读取权限，请选择其他文件夹。",
                        io::ErrorKind::InvalidInput=>"请输入本机的完整文件夹路径。",
                        _=>"无法打开此目录，请检查路径或驱动器。"
                    }})
                })
            };
            result["type"] = json!("folders");
            result["request"] = json!(request);
            if sender.send(Reply::Folders(result)).is_ok() {
                // SAFETY: no pointer crosses the worker boundary.
                unsafe {
                    PostMessageW(window as HWND, RESPONSE, 0, 0);
                }
            }
        });
    }
}
