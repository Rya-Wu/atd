//! Quiesce only this installation and logon. The host's tray exit drains
//! active turns and closes its kill-on-close jobs, including worker descendants.
use crate::{
    payload::{BROWSER_HOST, HOST, check_path},
    progress::Progress,
};
use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    io,
    os::windows::{
        ffi::OsStringExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    thread::sleep,
    time::Duration,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_STATISTICS, TokenStatistics},
        Storage::FileSystem::FILE_SHARE_DELETE,
        System::{Diagnostics::ToolHelp::*, Threading::*},
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

const SERVICE: &str = "atd-win-service.exe";
// Compatible with installed builds: desktop/tray.rs EXIT. WM_CLOSE only hides Piu.
const TRAY_EXIT: usize = 901;

fn logon(process: HANDLE) -> io::Result<(u32, i32)> {
    let mut token = null_mut();
    let mut info = TOKEN_STATISTICS::default();
    let mut size = 0;
    // SAFETY: the process handle is live and both token outputs have the declared sizes.
    unsafe {
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = OwnedHandle::from_raw_handle(token);
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenStatistics,
            (&raw mut info).cast(),
            size_of::<TOKEN_STATISTICS>() as u32,
            &mut size,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    let id = info.AuthenticationId;
    Ok((id.LowPart, id.HighPart))
}

// Keep the verified handle through the wait. A basename or a stale parent
// PID is never sufficient to stop a task.
fn process(pid: u32, expected: &Path, extra: u32) -> io::Result<Option<OwnedHandle>> {
    let mut path = vec![0u16; 32768];
    let mut len = path.len() as u32;
    // SAFETY: OpenProcess creates a new owned handle. The output buffer contains len wide chars.
    unsafe {
        let raw = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | extra,
            0,
            pid,
        );
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        let handle = OwnedHandle::from_raw_handle(raw);
        if QueryFullProcessImageNameW(raw, 0, path.as_mut_ptr(), &mut len) == 0 {
            return Err(io::Error::last_os_error());
        }
        let actual = PathBuf::from(OsString::from_wide(&path[..len as usize]));
        if logon(raw)? != logon(GetCurrentProcess())? || actual.canonicalize()? != expected {
            return Ok(None);
        }
        Ok(Some(handle))
    }
}

fn claim() -> io::Result<Option<OwnedHandle>> {
    // SAFETY: same session-local instance mutex used by desktop::run. Only
    // keep a newly created mutex, never extend the life of the running app's.
    unsafe {
        let raw = CreateMutexW(null(), 0, w!(r"Local\Atd.Win.Host"));
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        let exists = GetLastError() == ERROR_ALREADY_EXISTS;
        let handle = OwnedHandle::from_raw_handle(raw);
        Ok((!exists).then_some(handle))
    }
}

fn exited(process: &OwnedHandle, timeout_ms: u32) -> io::Result<bool> {
    // SAFETY: the borrowed handle was opened with PROCESS_SYNCHRONIZE.
    match unsafe { WaitForSingleObject(process.as_raw_handle(), timeout_ms) } {
        WAIT_OBJECT_0 => Ok(true),
        WAIT_TIMEOUT => Ok(false),
        _ => Err(io::Error::last_os_error()),
    }
}

pub fn close_host(active: &Path, notify: &mut dyn FnMut(Progress)) -> io::Result<OwnedHandle> {
    notify(Progress::step("检查 Piu 运行状态"));
    if let Some(guard) = claim()? {
        return Ok(guard);
    }
    let other = || io::Error::other("另一个位置的 Piu 或安装程序正在运行。请先退出后重试。");
    let exe = active.join(HOST);
    if !check_path(&exe)? {
        return Err(other());
    }
    let expected = exe.canonicalize()?;
    // A starting or exiting host can hold the mutex without a window.
    for _ in 0..20 {
        if let Some(guard) = claim()? {
            return Ok(guard);
        }
        let mut pid = 0;
        // SAFETY: the class name is static and the PID output is writable.
        let window = unsafe { FindWindowW(w!("Atd.ReactWindow"), null()) };
        // SAFETY: the window is only queried and the PID is checked before posting.
        if window.is_null() || unsafe { GetWindowThreadProcessId(window, &mut pid) } == 0 {
            sleep(Duration::from_millis(100));
            continue;
        }
        let Some(host) = process(pid, &expected, 0)? else {
            return Err(other());
        };
        notify(Progress::step("正在退出 Piu，请留意文档或任务的确认提示"));
        // SAFETY: recheck the owner after the image lookup. The existing tray
        // command carries no pointers and honors the host's unsaved-work prompt.
        unsafe {
            let mut owner = 0;
            GetWindowThreadProcessId(window, &mut owner);
            if owner != pid {
                continue;
            }
            AllowSetForegroundWindow(pid);
            if PostMessageW(window, WM_COMMAND, TRAY_EXIT, 0) == 0 {
                return Err(io::Error::last_os_error());
            }
        }
        if !exited(&host, 30_000)? {
            return Err(io::Error::other(
                "Piu 尚未退出。请在 Piu 中保存文档或确认停止任务，再点击重试。",
            ));
        }
        return claim()?.ok_or_else(other);
    }
    Err(other())
}

fn helpers(expected: &Path) -> io::Result<Vec<OwnedHandle>> {
    let mut found = Vec::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: the returned snapshot is owned here and the initialized entry
    // remains writable until enumeration completes.
    unsafe {
        let raw = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if raw == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let _snapshot = OwnedHandle::from_raw_handle(raw);
        let mut more = Process32FirstW(raw, &mut entry);
        while more != 0 {
            let name = entry
                .szExeFile
                .split(|&c| c == 0)
                .next()
                .unwrap_or_default();
            // Other logons may have inaccessible processes with the same
            // name. Never request termination rights during discovery.
            if OsString::from_wide(name).eq_ignore_ascii_case(SERVICE)
                && let Ok(Some(handle)) = process(entry.th32ProcessID, expected, 0)
            {
                found.push(handle);
            }
            more = Process32NextW(raw, &mut entry);
        }
        if GetLastError() != ERROR_NO_MORE_FILES {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(found)
}

// Chrome/Edge can start the native messaging helper independently of the
// host's job. Block new reads of its registration while the backup runs.
pub fn stop_helpers(active: &Path, notify: &mut dyn FnMut(Progress)) -> io::Result<Option<File>> {
    notify(Progress::step("正在关闭 Piu 后台服务和浏览器助手"));
    let manifest = active.join(BROWSER_HOST);
    let gate = if check_path(&manifest)? {
        Some(
            OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_DELETE)
                .open(manifest)?,
        )
    } else {
        None
    };
    let service = active.join(SERVICE);
    if check_path(&service)? {
        let expected = service.canonicalize()?;
        let remaining = helpers(&expected)?;
        if !remaining.is_empty() {
            sleep(Duration::from_millis(400));
        }
        for helper in remaining {
            if exited(&helper, 0)? {
                continue;
            }
            // SAFETY: the verified handle pins the process object while we
            // check the image and logon again on the termination handle.
            let pid = unsafe { GetProcessId(helper.as_raw_handle()) };
            let control = match process(pid, &expected, PROCESS_TERMINATE) {
                Ok(Some(control)) => control,
                _ if exited(&helper, 0)? => continue,
                _ => {
                    return Err(io::Error::other(
                        "无法关闭当前安装的 Piu 后台服务。请检查运行权限并断开浏览器助手后重试。",
                    ));
                }
            };
            // SAFETY: only the verified helper is signalled, after the host
            // has finished draining active turns and closed its jobs.
            let stopped = unsafe { TerminateProcess(control.as_raw_handle(), 1) };
            if stopped == 0 && !exited(&helper, 0)? {
                return Err(io::Error::other(
                    "无法关闭 Piu 后台服务，请断开浏览器助手后重试。",
                ));
            }
            if !exited(&helper, 3000)? {
                return Err(io::Error::other("Piu 后台服务仍在退出，请稍后重试。"));
            }
        }
    }
    Ok(gate)
}
