use super::payload::{self, HOST, check_path};
use super::{location, wizard};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    ptr::{null, null_mut},
};
use windows::{
    Win32::{System::Com::*, UI::Shell::*},
    core::{HSTRING, Interface},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{Registry::*, Threading::CreateMutexW},
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

pub(super) fn dialog(message: &str, flags: u32) -> i32 {
    let text: Vec<u16> = message.encode_utf16().chain([0]).collect();
    // SAFETY: the string is terminated and live through the modal call.
    unsafe {
        MessageBoxW(
            null_mut(),
            text.as_ptr(),
            w!("Atd · 安装程序"),
            flags | MB_SETFOREGROUND,
        )
    }
}

struct Guard(HANDLE);
impl Drop for Guard {
    fn drop(&mut self) {
        // SAFETY: the guard owns this single non-null handle.
        unsafe {
            CloseHandle(self.0);
        }
    }
}

fn exclusive() -> io::Result<Guard> {
    // SAFETY: same named mutex as the client. A live guard blocks a competing launch.
    unsafe {
        let h = CreateMutexW(null(), 0, w!("Local\\Atd.Win.Host"));
        if h.is_null() {
            return Err(io::Error::last_os_error());
        }
        let guard = Guard(h);
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "请先右键系统托盘里的 Atd 图标，选择「退出」，再点击重试。",
            ));
        }
        Ok(guard)
    }
}

fn shortcut(exe: &Path) -> windows::core::Result<()> {
    // SAFETY: Shell allocates the returned path with CoTaskMemAlloc. Interfaces stay on the setup STA.
    unsafe {
        let folder = SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_CREATE, None)?;
        let path = PathBuf::from(folder.to_hstring().to_os_string()).join("Atd.lnk");
        CoTaskMemFree(Some(folder.0.cast()));
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(exe.as_os_str()))?;
        link.SetWorkingDirectory(&HSTRING::from(exe.parent().unwrap().as_os_str()))?;
        link.cast::<IPersistFile>()?
            .Save(&HSTRING::from(path.as_os_str()), true)?;
        let old = path.with_file_name("Atd Win.lnk");
        if old.is_file() && points_to(&old, exe).unwrap_or(false) {
            let _ = fs::remove_file(old);
        }
        Ok(())
    }
}

fn points_to(shortcut: &Path, exe: &Path) -> windows::core::Result<bool> {
    use std::os::windows::ffi::OsStringExt;
    // SAFETY: the shell link is read on the initialized STA without resolving or launching it.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?
            .Load(&HSTRING::from(shortcut.as_os_str()), STGM_READ)?;
        let mut target = vec![0u16; 32768];
        link.GetPath(&mut target, null_mut(), SLGP_RAWPATH.0 as u32)?;
        let len = target.iter().position(|n| *n == 0).unwrap_or(target.len());
        Ok(std::ffi::OsString::from_wide(&target[..len]) == exe.as_os_str())
    }
}

fn register(exe: &Path, version: &str) -> io::Result<()> {
    let active = exe.parent().unwrap();
    let ps =
        PathBuf::from(std::env::var_os("SystemRoot").ok_or(io::Error::other("缺少 SystemRoot"))?)
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let uninstall = format!(
        r#""{}" -NoProfile -ExecutionPolicy RemoteSigned -File "{}" -Action Uninstall -Development"#,
        ps.display(),
        active.join("install.ps1").display()
    );
    for (name, value) in [
        ("DisplayName", "Atd".to_string()),
        ("DisplayVersion", version.into()),
        ("DisplayIcon", exe.display().to_string()),
        ("InstallLocation", active.display().to_string()),
        ("UninstallString", uninstall),
    ] {
        set_string(location::UNINSTALL, name, &value)?;
    }
    Ok(())
}

fn set_string(key: &str, name: &str, value: &str) -> io::Result<()> {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    let (key, name, value) = (wide(key), wide(name), wide(value));
    // SAFETY: buffers are NUL terminated, byte size includes the terminating WCHAR.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            value.as_ptr().cast(),
            (value.len() * 2) as u32,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    Ok(())
}

fn register_menus(exe: &Path) -> io::Result<()> {
    let exe = exe.display().to_string().replace('/', "\\");
    let images = ["png", "jpg", "jpeg", "webp"];
    let text = [
        "txt", "md", "markdown", "json", "csv", "tsv", "log", "xml", "yaml", "yml", "js", "ts",
        "jsx", "tsx", "py", "rs", "sql", "html", "css",
    ];
    let key = r"Software\Classes\*\shell\AtdWin.ProcessFile";
    set_string(
        &format!(r"{key}\command"),
        "",
        &format!(r#""{exe}" --selection-file "%1""#),
    )?;
    set_string(key, "MultiSelectModel", "Single")?;
    set_string(key, "Icon", &format!(r#""{exe}",0"#))?;
    set_string(key, "MUIVerb", "Atd")?;
    // The wildcard verb supersedes the old extension-specific registrations.
    for (suffix, extensions) in [
        ("TranslateImage", images.as_slice()),
        ("ProcessText", text.as_slice()),
    ] {
        for extension in extensions {
            let path = HSTRING::from(format!(
                r"Software\Classes\SystemFileAssociations\.{extension}\shell\AtdWin.{suffix}"
            ));
            // SAFETY: only the former product verb in HKCU is removed.
            unsafe {
                RegDeleteTreeW(HKEY_CURRENT_USER, path.as_ptr());
            }
        }
    }
    // SAFETY: SHCNE_ASSOCCHANGED carries no item pointers.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(())
}
fn install(
    local: &Path,
    root: &Path,
    stage: &mut dyn FnMut(&str),
    warnings: &mut Vec<String>,
) -> io::Result<PathBuf> {
    stage("检查程序占用");
    let _guard = exclusive()?;
    location::validate(root, local)?;
    fs::create_dir_all(root)?;
    let lock_path = root.join("install.lock");
    check_path(&lock_path)?;
    use std::os::windows::fs::OpenOptionsExt;
    let _lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .share_mode(0)
        .open(lock_path)?;
    payload::deploy(root, &local.join("AtdWin"), &mut *stage)?;
    let exe = root.join("current").join(HOST);
    let [a, b, c] = payload::version(payload::MANIFEST)?;

    stage("添加开始菜单快捷方式");
    // SAFETY: every successful STA initialization has a matching uninitialize.
    let link = unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .and_then(|()| {
                let result = shortcut(&exe);
                CoUninitialize();
                result
            })
    };
    if let Err(e) = link {
        warnings.push(format!("快捷方式创建失败 {e}"))
    }
    stage("注册卸载入口");
    if let Err(e) = register(&exe, &format!("{a}.{b}.{c}")) {
        warnings.push(format!("卸载入口注册失败 {e}"))
    }
    stage("添加文件右键菜单");
    if let Err(e) = register_menus(&exe) {
        warnings.push(format!("文件右键菜单注册失败 {e}"))
    }
    stage("连接 Chrome 和 Edge");
    let manifest = root.join("current").join(payload::BROWSER_HOST);
    for vendor in [r"Google\Chrome", r"Microsoft\Edge"] {
        let key = format!(r"Software\{vendor}\NativeMessagingHosts\com.junerdd.atd.windows");
        if let Err(e) = set_string(&key, "", &manifest.to_string_lossy()) {
            warnings.push(format!("无法注册 {vendor} 浏览器连接 {e}"));
        }
    }
    Ok(exe)
}

pub fn run() {
    // SAFETY: the complete installer and all Shell interfaces live on this STA.
    unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            dialog("无法初始化 Windows 安装界面。", MB_ICONERROR);
            return;
        }
        run_setup();
        CoUninitialize();
    }
}
fn run_setup() {
    let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else {
        dialog("无法定位当前用户目录 LOCALAPPDATA", MB_ICONERROR);
        return;
    };
    let log_path = local.join("AtdWin-install.log");
    let mut log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .ok();
    let ui = super::surface::Surface::open()
        .inspect_err(|error| {
            if let Some(file) = &mut log {
                let _ = writeln!(
                    file,
                    "{}  WebView2 初始化失败，改用兼容安装界面  {error}",
                    wizard::timestamp()
                );
            }
        })
        .ok();
    let root = match location::destination(&local, ui.as_ref()) {
        Ok(Some(root)) => root,
        Ok(None) => return,
        Err(e) => {
            dialog(&format!("无法确定安装位置。\n{e}"), MB_ICONERROR);
            return;
        }
    };
    let mut stage = String::new();
    loop {
        let mut warnings = Vec::new();
        let mut work = |notify: &mut dyn FnMut(&str)| {
            install(
                &local,
                &root,
                &mut |name| {
                    stage = name.into();
                    notify(name);
                    if let Some(file) = &mut log {
                        let _ = writeln!(file, "{}  {name}", wizard::timestamp());
                    }
                },
                &mut warnings,
            )
        };
        let result = if let Some(u) = &ui {
            u.work(work)
        } else {
            let progress = wizard::Progress::start(&root).ok();
            work(&mut |name| {
                if let Some(p) = &progress {
                    p.stage(name)
                }
            })
        };
        match result {
            Ok(exe) => {
                if let Some(file) = &mut log {
                    for warning in &warnings {
                        let _ = writeln!(file, "{}  {warning}", wizard::timestamp());
                    }
                    let _ = writeln!(file, "{}  安装完成", wizard::timestamp());
                }
                if wizard::finish(&exe, &warnings, ui.as_ref())
                    && let Err(e) = Command::new(&exe)
                        .current_dir(exe.parent().unwrap())
                        .spawn()
                {
                    if let Some(u) = &ui {
                        u.ask(serde_json::json!({
                            "title": "无法启动 Atd",
                            "sub": "安装已完成。请从开始菜单重新打开应用。",
                            "label": "程序位置",
                            "path": exe.display().to_string(),
                            "details": e.to_string(),
                            "primary": "关闭"
                        }));
                    } else {
                        dialog(
                            &format!("已安装，启动失败。\n{}\n{e}", exe.display()),
                            MB_ICONERROR,
                        );
                    }
                }
                break;
            }
            Err(e) => {
                let mut details = format!("{stage}\n{e}");
                if let Some(file) = &mut log
                    && writeln!(file, "{}  安装未完成  {details}", wizard::timestamp()).is_ok()
                {
                    details.push_str(&format!("\n日志文件 {}", log_path.display()));
                }
                if !wizard::retry(&stage, &e, &details, ui.as_ref()) {
                    drop(ui);
                    std::process::exit(1);
                }
            }
        }
    }
}
