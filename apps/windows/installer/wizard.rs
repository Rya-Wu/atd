use super::surface::Surface;
use serde_json::json;
use std::{
    io,
    path::Path,
    ptr::{null, null_mut},
};
use windows::{
    Win32::{System::Com::*, UI::Shell::*},
    core::HSTRING,
};
use windows_sys::Win32::{
    Foundation::SYSTEMTIME,
    System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime},
    UI::{Controls::*, WindowsAndMessaging::*},
};

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain([0]).collect()
}

pub fn timestamp() -> String {
    let mut t = SYSTEMTIME::default();
    // SAFETY: t is writable for the whole call.
    unsafe {
        GetLocalTime(&mut t);
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

// Use Windows command links, with the system's keyboard, DPI and contrast handling.
fn page(title: &str, description: &str, choices: &[&str], details: &str) -> i32 {
    let title = wide(title);
    let body = wide(description);
    let footer = wide(&format!(
        "Piu  {}    ·    Windows x64    ·    未签名开发版",
        env!("CARGO_PKG_VERSION")
    ));
    let labels: Vec<_> = choices.iter().map(|s| wide(s)).collect();
    let buttons: Vec<_> = labels
        .iter()
        .enumerate()
        .map(|(i, s)| TASKDIALOG_BUTTON {
            nButtonID: 100 + i as i32,
            pszButtonText: s.as_ptr(),
        })
        .collect();
    let extra = wide(details);
    let mut selected = IDCANCEL;
    // SAFETY: all text buffers and the button array outlive the modal call.
    // The main icon is resource 101 in this executable's common-controls v6 manifest.
    let hr = unsafe {
        let config = TASKDIALOGCONFIG {
            cbSize: std::mem::size_of::<TASKDIALOGCONFIG>() as u32,
            hInstance: GetModuleHandleW(null()),
            dwFlags: TDF_USE_COMMAND_LINKS | TDF_ALLOW_DIALOG_CANCELLATION | TDF_CAN_BE_MINIMIZED,
            pszWindowTitle: windows_sys::core::w!("Piu"),
            pszMainInstruction: title.as_ptr(),
            pszContent: body.as_ptr(),
            Anonymous1: TASKDIALOGCONFIG_0 {
                pszMainIcon: 101usize as *const u16,
            },
            cButtons: buttons.len() as u32,
            pButtons: buttons.as_ptr(),
            nDefaultButton: 100,
            pszFooter: footer.as_ptr(),
            pszExpandedInformation: if details.is_empty() {
                null()
            } else {
                extra.as_ptr()
            },
            pszExpandedControlText: windows_sys::core::w!("收起详情"),
            pszCollapsedControlText: windows_sys::core::w!("查看详情"),
            cxWidth: 285,
            ..Default::default()
        };
        TaskDialogIndirect(&config, &mut selected, null_mut(), null_mut())
    };
    if hr < 0 {
        let message = format!(
            "{description}\n{details}\n\n{}？",
            choices[0].lines().next().unwrap_or_default()
        );
        return if super::desktop::dialog(&message, MB_YESNO | MB_ICONINFORMATION) == IDYES {
            100
        } else {
            IDCANCEL
        };
    }
    selected
}

pub enum Choice {
    Install,
    Browse,
    Exit,
}
pub fn welcome(root: &Path, ui: Option<&Surface>) -> Choice {
    let current = root.join("current");
    let path = root.display().to_string();
    let selected = if current.is_dir() {
        let existing = std::fs::read(current.join("manifest.json"))
            .ok()
            .and_then(|data| super::payload::version(&data).ok());
        let target = super::payload::version(super::payload::MANIFEST).ok();
        let version = existing
            .map(|[a, b, c]| format!("{a}.{b}.{c}"))
            .unwrap_or_default();
        if existing.is_some() && existing > target {
            if let Some(ui) = ui {
                ui.ask(json!({
                    "title": "已安装更新的版本",
                    "sub": format!("当前版本 {version}。为保护已有数据，本次不会降级。"),
                    "label": "安装位置",
                    "path": path,
                    "primary": "关闭"
                }));
                return Choice::Exit;
            }
            page(
                "已安装更新的版本",
                &format!("当前版本 {version}。为保护已有数据，本次不会降级。"),
                &["关闭"],
                "",
            );
            return Choice::Exit;
        }
        let repair = existing.is_some() && existing == target;
        let (action, backup) = if repair {
            (
                "修复",
                "只替换程序文件，保留旧程序副本，不重复备份用户数据。",
            )
        } else {
            ("更新", "先备份对话和设置，再替换程序文件。")
        };
        if let Some(ui) = ui {
            let sub = if repair {
                format!("当前版本 {version}。对话、设置和工作区保持不变。")
            } else if version.is_empty() {
                "重新安装 Piu，保留对话、设置和工作区。".into()
            } else {
                format!(
                    "从 {version} 更新至 {}，保留对话、设置和工作区。",
                    env!("CARGO_PKG_VERSION")
                )
            };
            ui.ask(json!({
                "title": format!("{action} Piu"),
                "verb": action,
                "sub": sub,
                "label": "安装位置",
                "path": path,
                "note": format!("安装程序会自动退出 Piu 并断开浏览器助手。{backup}"),
                "primary": format!("立即{action}"),
                "secondary": "稍后再说"
            }))
        } else {
            page(
                &format!("{action} Piu"),
                &format!(
                    "当前版本 {version}   →   {}\n{path}\n\n安装程序会自动退出 Piu 并断开浏览器助手。请留意未保存文档或运行中任务的确认提示。",
                    env!("CARGO_PKG_VERSION")
                ),
                &[&format!("立即{action}\n{backup}"), "稍后再说"],
                "",
            )
        }
    } else if let Some(ui) = ui {
        ui.ask(json!({
            "title": "安装 Piu",
            "verb": "安装",
            "hint": true,
            "label": "安装位置",
            "path": path,
            "browse": true,
            "note": "仅为当前用户安装，无需管理员权限。将添加开始菜单快捷方式和浏览器连接支持。",
            "primary": "立即安装",
            "secondary": "取消"
        }))
    } else {
        page(
            "安装 Piu",
            &format!("为当前用户安装，无需管理员权限。\n\n安装位置\n{path}"),
            &[
                "安装\n添加开始菜单快捷方式和浏览器连接支持",
                "更改位置\n选择本机磁盘上的文件夹",
                "取消",
            ],
            "",
        )
    };
    match selected {
        100 => Choice::Install,
        101 if !current.is_dir() => Choice::Browse,
        _ => Choice::Exit,
    }
}
pub fn finish(exe: &Path, warnings: &[String], ui: Option<&Surface>) -> bool {
    if let Some(ui) = ui {
        let ok = warnings.is_empty();
        return ui.ask(json!({
            "title": "Piu 已就绪",
            "hint": true,
            "label": if ok{"安装完成"}else{"部分系统集成未完成"},
            "tone": if ok{"good"}else{"warn"},
            "note": if ok{"打开 Piu 后，可在「设置 → 模型」中配置模型连接。"}else{"可以先打开应用，稍后重新运行安装程序修复。"},
            "details": format!("{}\n{}",exe.display(),warnings.join("\n")),
            "primary": "打开 Piu",
            "secondary": "完成"
        }))==100;
    }

    let description = if warnings.is_empty() {
        "已完成安装。可在「设置 → 浏览器」连接 Chrome 或 Edge。"
    } else {
        "程序已安装，部分系统集成未完成。展开详情查看，可稍后重新运行安装程序修复。"
    };
    page(
        "Piu 已准备就绪",
        description,
        &["打开 Piu", "完成"],
        &format!("{}\n{}", exe.display(), warnings.join("\n")),
    ) == 100
}
pub fn retry(stage: &str, error: &io::Error, details: &str, ui: Option<&Surface>) -> bool {
    let message = match error.raw_os_error() {
        Some(32 | 33) => "文件仍被占用。请关闭使用该文件的程序，再点击重试。".to_owned(),
        Some(5) => "访问被拒绝。请检查文件权限、程序占用情况和安全软件的拦截记录。".to_owned(),
        Some(112 | 39) => "磁盘空间不足。请为程序和用户数据备份腾出空间，然后重试。".to_owned(),
        _ => error.to_string(),
    };
    if let Some(ui) = ui {
        return ui.ask(json!({
            "title": "安装已暂停",
            "sub": "解决以下问题后，可以继续安装。",
            "label": stage,
            "tone": "warn",
            "note": message,
            "details": details,
            "primary": "重试",
            "secondary": "退出安装"
        })) == 100;
    }
    page(
        "安装已暂停",
        &format!("{stage}\n\n{message}"),
        &["重试", "退出安装"],
        details,
    ) == 100
}

pub struct Progress(IProgressDialog);
impl Progress {
    pub fn start(root: &Path) -> windows::core::Result<Self> {
        // SAFETY: the setup thread is an initialized STA. The shell owns its progress window.
        unsafe {
            let dialog: IProgressDialog =
                CoCreateInstance(&CLSID_ProgressDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetTitle(&HSTRING::from("正在安装 Piu"))?;
            dialog.SetLine(2, &HSTRING::from(root.as_os_str()), true, None)?;
            dialog.StartProgressDialog(
                None,
                None,
                PROGDLG_NOCANCEL | PROGDLG_NOTIME | PROGDLG_MARQUEEPROGRESS,
                None,
            )?;
            Ok(Self(dialog))
        }
    }
    pub fn stage(&self, name: &str) {
        // SAFETY: all progress operations stay on the owning apartment.
        unsafe {
            let _ = self.0.SetLine(1, &HSTRING::from(name), false, None);
        }
    }
}
impl Drop for Progress {
    fn drop(&mut self) {
        // SAFETY: stop once before releasing the COM instance.
        unsafe {
            let _ = self.0.StopProgressDialog();
        }
    }
}
