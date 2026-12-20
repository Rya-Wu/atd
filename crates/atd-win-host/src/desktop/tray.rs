use super::*;
use windows_sys::Win32::System::Registry::*;

pub const EXIT: u16 = 901;
pub const HELP: u16 = 911;
pub const OPEN: u16 = 902;
pub const STARTUP: u16 = 903;
pub const KEY: u16 = 904;
const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
pub(super) const PREFS: *const u16 = w!("Software\\Atd\\Win");
pub(super) const KEYS: [(&str, u32); 3] = [
    ("Ctrl + Alt + Space", VK_SPACE as u32),
    ("Ctrl + Alt + A", 65),
    ("Ctrl + Alt + Q", 81),
];

pub fn saved_hotkey() -> u32 {
    let mut key = 0u32;
    // SAFETY: DWORD destination matches its declared size.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PREFS,
            w!("Hotkey"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut key).cast(),
            &mut 4,
        );
    }
    key.min(2)
}

fn autostart() -> bool {
    // SAFETY: a size-only registry query does not read the value.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            w!("Atd"),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            &mut 0,
        ) == 0
    }
}

pub fn toggle_startup() -> io::Result<()> {
    // SAFETY: both values and registry keys are NUL-terminated, bytes include final NUL.
    let status = unsafe {
        if autostart() {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Atd"))
        } else {
            let command = wide(&format!(
                "\"{}\" --tray",
                std::env::current_exe()?.display()
            ));
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                w!("Atd"),
                REG_SZ,
                command.as_ptr().cast(),
                (command.len() * 2) as u32,
            )
        }
    };
    if status != 0 {
        Err(io::Error::from_raw_os_error(status as i32))
    } else {
        Ok(())
    }
}

impl App {
    pub fn tray(&self, op: u32, notice: Option<&str>) {
        // SAFETY: application icon belongs to the registered window class and the notification data is copied by the shell.
        unsafe {
            let mut data = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.h,
                uID: 1,
                uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
                uCallbackMessage: SHELL_EVENT,
                hIcon: GetClassLongPtrW(self.h, GCLP_HICON) as HICON,
                ..Default::default()
            };
            data.szTip[..4].copy_from_slice(&wide("Atd"));
            if let Some(info) = notice {
                data.uFlags |= NIF_INFO;
                data.szInfoTitle[..4].copy_from_slice(&wide("Atd"));
                for (slot, c) in data.szInfo.iter_mut().take(255).zip(info.encode_utf16()) {
                    *slot = c
                }
            }
            if Shell_NotifyIconW(op, &data) == 0 && op == NIM_ADD {
                alert(
                    self.h,
                    tr(
                        "Tray unavailable. Use the hotkey to reopen.",
                        "系统托盘不可用，请用快捷键重新打开。",
                    ),
                );
            }
        }
    }

    pub fn register_key(&mut self) {
        // SAFETY: hotkey registered to a live UI-thread window with an application ID.
        self.backup_registered = unsafe {
            RegisterHotKey(
                self.h,
                1,
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                KEYS[self.hotkey as usize].1,
            ) != 0
        };
        if !self.backup_registered {
            let notice = if self.shortcuts.primary() {
                tr(
                    "Backup shortcut unavailable. Use the primary shortcut.",
                    "备用快捷键被占用，仍可使用主快捷键。",
                )
            } else {
                tr(
                    "Shortcuts unavailable. Choose another in the tray menu.",
                    "唤起快捷键都被占用，请在托盘菜单中另选快捷键。",
                )
            };
            self.tray(NIM_MODIFY, Some(notice));
        }
    }

    pub fn choose_key(&mut self, id: u16) {
        if self.shortcuts.uses(KEYS[(id - KEY) as usize].1) {
            self.tray(NIM_MODIFY, Some("与已设置的快捷键冲突。"));
            return;
        }
        // SAFETY: hotkeys are owned by this UI thread, key points to a DWORD.
        unsafe {
            UnregisterHotKey(self.h, 1);
            let previous = self.hotkey;
            self.hotkey = (id - KEY).into();
            self.register_key();
            if self.backup_registered {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    PREFS,
                    w!("Hotkey"),
                    REG_DWORD,
                    (&raw const self.hotkey).cast(),
                    4,
                );
            } else if previous != self.hotkey {
                self.hotkey = previous;
                self.register_key();
            }
        }
        self.send_shortcuts(None);
    }

    pub fn menu(&self) {
        // SAFETY: all strings are copied on insertion. We destroy the menu after tracking.
        unsafe {
            let menu = CreatePopupMenu();
            let add = |id: u16, title: &str, checked: bool| {
                AppendMenuW(
                    menu,
                    if checked { MF_CHECKED } else { 0 },
                    id as usize,
                    wide(title).as_ptr(),
                );
            };
            add(OPEN, tr("Open Atd", "打开 Atd"), false);
            let label = if self.shortcuts.primary() {
                tr("Show or hide Atd", "显示或隐藏 Atd")
            } else {
                tr("Shortcut unavailable", "快捷键已被占用")
            };
            let label = format!("{label}    {}", self.shortcuts.launcher());
            AppendMenuW(menu, MF_DISABLED, 0, wide(&label).as_ptr());
            add(automation::MENU, tr("Automations…", "自动化…"), false);
            add(STARTUP, tr("Start at sign-in", "登录时启动"), autostart());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            for (i, (name, _)) in KEYS.iter().enumerate() {
                add(
                    KEY + i as u16,
                    name,
                    self.backup_registered && i == self.hotkey as usize,
                );
            }
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            add(HELP, tr("Quick guide", "使用说明"), false);
            add(EXIT, tr("Exit", "退出"), false);
            let mut p = POINT::default();
            GetCursorPos(&mut p);
            SetForegroundWindow(self.h);
            let id = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                p.x,
                p.y,
                0,
                self.h,
                null(),
            );
            DestroyMenu(menu);
            if id > 0 {
                PostMessageW(self.h, CLICK, id as usize, 0);
            }
        }
    }
}
