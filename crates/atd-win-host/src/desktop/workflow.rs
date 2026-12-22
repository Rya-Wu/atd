use super::*;
use windows_sys::Win32::UI::Controls::Dialogs::*;

impl App {
    pub fn read_clipboard(&mut self) {
        if !self.visible_or_opening() {
            return;
        }
        if import::enabled()
            && let Some(item) = import::take(self.drafts.last_quick)
        {
            self.forward(item);
        }
    }
    pub fn reveal(&mut self) {
        self.drafts.quick_image = None;
        if self.loaded {
            self.request_quick();
        } else {
            self.open();
            if self.web.is_some() {
                self.pending_reveal = web::Reveal::Quick;
            }
        }
    }

    pub fn click(&mut self, id: u16) {
        match id {
            tray::HELP => {
                let result = std::env::current_exe().and_then(|exe| {
                    let system =
                        std::env::var_os("SystemRoot").ok_or(io::Error::other("SystemRoot"))?;
                    std::process::Command::new(
                        std::path::PathBuf::from(system).join("System32/notepad.exe"),
                    )
                    .arg(exe.with_file_name("README.md"))
                    .spawn()
                });
                if let Err(e) = result {
                    alert(self.h, &e.to_string());
                }
            }
            tray::OPEN => self.open(),
            tray::STARTUP => {
                if let Err(e) = tray::toggle_startup() {
                    alert(self.h, &e.to_string());
                }
            }
            tray::KEY..=906 => self.choose_key(id),
            _ => {}
        }
    }
    pub(super) fn receive_files(&mut self, v: &serde_json::Value, paths: Vec<String>) {
        if self.materials_locked()
            || self.drafts.opening.is_some()
            || v["quick"] != self.drafts.last_quick
            || v["task"] != self.task.map(|id| id.to_string()).unwrap_or_default()
        {
            self.notice("当前对话已变化或正在处理任务，请重新添加文件。");
        } else if paths.is_empty() {
            self.notice("无法接收文件，请从资源管理器拖入本地文件或使用「添加附件」。");
        } else {
            self.attach_paths(paths);
        }
    }

    pub(super) fn attach_paths(&mut self, paths: impl IntoIterator<Item = String>) {
        let (images, documents): (Vec<_>, Vec<_>) = paths
            .into_iter()
            .partition(|path| shell_image::is_image(path));
        if self.drafts.automatic_image && (!images.is_empty() || !documents.is_empty()) {
            self.remove_image();
        }
        if !documents.is_empty() {
            self.files.extend(documents);
            self.web_files();
        }
        if images.len() > 1 || (!images.is_empty() && self.image.is_some()) {
            self.notice("每条消息可附一张图片，请移除已有图片后单独添加。");
        } else if let Some(path) = images.into_iter().next() {
            shell_image::attach(self, path);
        }
    }

    pub fn drop_files(&mut self, drop: HDROP) {
        let mut paths = Vec::new();
        // SAFETY: Windows transfers ownership of WM_DROPFILES data until DragFinish.
        unsafe {
            if !self.materials_locked() {
                for i in 0..DragQueryFileW(drop, u32::MAX, null_mut(), 0).min(32) {
                    let len = DragQueryFileW(drop, i, null_mut(), 0) + 1;
                    let mut path = vec![0; len as usize];
                    let n = DragQueryFileW(drop, i, path.as_mut_ptr(), len);
                    if n > 0
                        && let Ok(path) = String::from_utf16(&path[..n as usize])
                    {
                        paths.push(path);
                    }
                }
            }
            DragFinish(drop);
        }
        self.attach_paths(paths);
    }
}
pub(super) fn pick(owner: HWND) -> Option<String> {
    pick_file(owner, null())
}
pub(super) fn pick_skill(owner: HWND, archive: bool) -> Option<String> {
    if archive {
        pick_file(owner, w!("SKILL ZIP (*.zip)\0*.zip\0"))
    } else {
        pick_folder(
            owner,
            tr(
                "Select the folder containing SKILL.md",
                "选择包含 SKILL.md 的文件夹",
            ),
        )
    }
}
fn pick_file(owner: HWND, filter: *const u16) -> Option<String> {
    let mut file = vec![0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: filter,
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_DONTADDTORECENT,
        ..Default::default()
    };
    // SAFETY: the dialog receives a live UTF-16 buffer of nMaxFile characters.
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        return None;
    }
    String::from_utf16(&file[..file.iter().position(|&c| c == 0)?]).ok()
}

pub(super) fn folder(h: HWND) -> Option<String> {
    pick_folder(
        h,
        tr(
            "Select a working folder for this task",
            "选择当前任务的工作目录",
        ),
    )
}

fn pick_folder(h: HWND, title: &str) -> Option<String> {
    use windows_sys::Win32::System::Com::*;
    let title = wide(title);
    let mut display = [0u16; 260];
    let spec = BROWSEINFOW {
        hwndOwner: h,
        pszDisplayName: display.as_mut_ptr(),
        lpszTitle: title.as_ptr(),
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_NONEWFOLDERBUTTON,
        ..Default::default()
    };
    let mut path = vec![0u16; 32768];
    // SAFETY: the STA is active for the modal picker. Free the task-allocated
    // item identifier after conversion and balance each successful COM init.
    unsafe {
        if CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) < 0 {
            return None;
        }
        let item = SHBrowseForFolderW(&spec);
        let ok = !item.is_null()
            && SHGetPathFromIDListEx(item, path.as_mut_ptr(), path.len() as u32, 0) != 0;
        CoTaskMemFree(item.cast());
        CoUninitialize();
        if !ok {
            return None;
        }
    }
    let count = path.iter().position(|&c| c == 0)?;
    String::from_utf16(&path[..count]).ok()
}
