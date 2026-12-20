use super::{desktop::dialog, payload::check_path};
use std::{
    ffi::OsString,
    fs, io,
    os::windows::ffi::OsStringExt,
    path::{Component, Path, PathBuf, Prefix},
    ptr::null_mut,
};
use windows::{
    Win32::{System::Com::*, UI::Shell::*},
    core::{HRESULT, HSTRING},
};
use windows_sys::{
    Win32::{
        Foundation::*, Storage::FileSystem::GetDriveTypeW, System::Registry::*,
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

pub const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\AtdWin";

fn registered() -> io::Result<Option<PathBuf>> {
    let mut path = vec![0u16; 32768];
    let mut bytes = std::mem::size_of_val(path.as_slice()) as u32;
    let key: Vec<u16> = UNINSTALL.encode_utf16().chain([0]).collect();
    // SAFETY: All inputs are terminated. The buffer size is supplied in bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            w!("InstallLocation"),
            RRF_RT_REG_SZ,
            null_mut(),
            path.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status == ERROR_FILE_NOT_FOUND || status == ERROR_PATH_NOT_FOUND {
        return Ok(None);
    }
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    let len = path.iter().position(|&c| c == 0).unwrap_or(path.len());
    let active = PathBuf::from(OsString::from_wide(&path[..len]));
    if !active
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("current"))
    {
        return Err(io::Error::other("安装记录中的程序目录无效。"));
    }
    Ok(active.parent().map(Path::to_path_buf))
}

fn choose_parent(ui: Option<&super::surface::Surface>) -> windows::core::Result<Option<PathBuf>> {
    // SAFETY: Called on the setup STA. The dialog owns its controls and the
    // caller frees the shell-allocated path before uninitializing COM.
    unsafe {
        let picker: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        picker.SetOptions(
            FOS_PICKFOLDERS
                | FOS_FORCEFILESYSTEM
                | FOS_PATHMUSTEXIST
                | FOS_NOCHANGEDIR
                | FOS_DONTADDTORECENT,
        )?;
        picker.SetTitle(&HSTRING::from("选择安装位置，将使用其中的 Atd 文件夹"))?;
        picker.SetOkButtonLabel(&HSTRING::from("选择位置"))?;
        match picker.Show(ui.map(|u| windows::Win32::Foundation::HWND(u.handle()))) {
            Err(e) if e.code() == HRESULT::from_win32(ERROR_CANCELLED) => return Ok(None),
            result => result?,
        }
        let raw = picker.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let mut path = PathBuf::from(raw.to_hstring().to_os_string());
        CoTaskMemFree(Some(raw.0.cast()));
        if !path
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("Atd") || n.eq_ignore_ascii_case("AtdWin"))
        {
            path.push("Atd");
        }
        Ok(Some(path))
    }
}

fn pick(ui: Option<&super::surface::Surface>) -> io::Result<Option<PathBuf>> {
    // SAFETY: Every successful initialization is balanced on this same thread.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(io::Error::other)?;
        let result = choose_parent(ui);
        CoUninitialize();
        result.map_err(io::Error::other)
    }
}

pub fn validate(root: &Path, local: &Path) -> io::Result<()> {
    let invalid = || io::Error::other("请选择本机固定磁盘上的独立安装目录。");
    let mut parts = root.components();
    let Some(Component::Prefix(p)) = parts.next() else {
        return Err(invalid());
    };
    let Prefix::Disk(drive) = p.kind() else {
        return Err(invalid());
    };
    let drive = [drive as u16, 58, 92, 0];
    // SAFETY: drive is the NUL-terminated root of a DOS volume.
    if unsafe { GetDriveTypeW(drive.as_ptr()) } != 3
        || !root.is_absolute()
        || root.file_name().is_none()
        || root
            .components()
            .any(|part| matches!(part, Component::ParentDir))
        || root.to_string_lossy()[2..].contains(':')
    {
        return Err(invalid());
    }
    let folded = PathBuf::from(root.to_string_lossy().to_lowercase());
    for dir in ["AtdWin", "AtdWin-Backups", "AtdWin-Work"] {
        let reserved = PathBuf::from(local.join(dir).to_string_lossy().to_lowercase());
        if folded.starts_with(&reserved) || reserved.starts_with(&folded) {
            return Err(io::Error::other(
                "安装目录不能与用户数据、工作目录或备份目录重叠。",
            ));
        }
    }
    for parent in root.ancestors() {
        check_path(parent)?;
    }
    let active = root.join("current");
    if check_path(&active)? {
        if !check_path(&active.join("manifest.json"))? {
            return Err(io::Error::other("此目录含有其他文件，请更改安装位置。"));
        }
    } else if root.is_dir() {
        for entry in fs::read_dir(root)? {
            let name = entry?.file_name();
            if ![
                "install.lock",
                "snapshots",
                "gateway-policy.json",
                "desktop.ini",
                "Thumbs.db",
            ]
            .iter()
            .any(|allowed| name.eq_ignore_ascii_case(allowed))
            {
                return Err(io::Error::other("此目录已有其他文件，请选择空目录。"));
            }
        }
    }
    Ok(())
}

pub fn destination(
    local: &Path,
    ui: Option<&super::surface::Surface>,
) -> io::Result<Option<PathBuf>> {
    let programs = local.join("Programs");
    let legacy = programs.join("AtdWin");
    let default = if legacy.join("current").is_dir() {
        legacy
    } else {
        programs.join("Atd")
    };
    let mut root = registered()?.unwrap_or(default);
    loop {
        if let Err(error) = validate(&root, local) {
            dialog(
                &format!("无法使用 {}\n{error}", root.display()),
                MB_ICONWARNING,
            );
            let Some(selected) = pick(ui)? else {
                return Ok(None);
            };
            root = selected;
            continue;
        }
        match super::wizard::welcome(&root, ui) {
            super::wizard::Choice::Install => return Ok(Some(root)),
            super::wizard::Choice::Browse => {
                if let Some(selected) = pick(ui)? {
                    root = selected;
                }
            }
            super::wizard::Choice::Exit => return Ok(None),
        }
    }
}
