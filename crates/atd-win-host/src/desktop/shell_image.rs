//! Explorer actions and composer attachments share a single bounded local reader.
mod decode;
mod file;
use super::{App, CLASS};
pub(super) use file::is_image;
use serde_json::{Value, json};
use std::{
    path::Path,
    ptr::{null, null_mut},
    sync::Mutex,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_STATISTICS, TokenStatistics},
        System::{DataExchange::COPYDATASTRUCT, Threading::*},
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

pub(super) const READY: u32 = WM_APP + 64;
const IMAGE_PATH: usize = 0x41544449;
const TEXT_PATH: usize = 0x41544454;
const BUSY: &str = "正在读取上一个文件，请稍后再试。";

fn argument() -> Option<(usize, String)> {
    let mut args = std::env::args_os().skip(1);
    let kind = match args.next()?.to_str()? {
        "--selection-image" => IMAGE_PATH,
        "--selection-text" | "--selection-file" => TEXT_PATH,
        _ => return None,
    };
    let path = args.next().and_then(|arg| arg.into_string().ok());
    Some((
        kind,
        path.filter(|_| args.next().is_none()).unwrap_or_default(),
    ))
}

fn logon(process: HANDLE) -> Option<(u32, i32)> {
    let mut token = null_mut();
    let mut info = TOKEN_STATISTICS::default();
    let mut bytes = 0;
    // SAFETY: the process is open for queries. The token is closed after the fixed-size query.
    unsafe {
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let ok = GetTokenInformation(
            token,
            TokenStatistics,
            (&raw mut info).cast(),
            size_of::<TOKEN_STATISTICS>() as u32,
            &mut bytes,
        );
        CloseHandle(token);
        let id = info.AuthenticationId;
        (ok != 0).then_some((id.LowPart, id.HighPart))
    }
}

fn peer(window: HWND) -> Option<u32> {
    let mut pid = 0;
    let mut path = vec![0u16; 32768];
    let mut len = path.len() as u32;
    let exe = std::env::current_exe().ok()?;
    // SAFETY: HWND is only queried, the process handle is closed on all paths after opening.
    unsafe {
        if GetWindowThreadProcessId(window, &mut pid) == 0 || pid == GetCurrentProcessId() {
            return None;
        }
        let session = logon(GetCurrentProcess())?;
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let ok = logon(process) == Some(session)
            && QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) != 0;
        CloseHandle(process);
        if !ok || Path::new(&String::from_utf16(&path[..len as usize]).ok()?) != exe {
            return None;
        }
    }
    Some(pid)
}

pub(super) fn handoff(mut target: HWND) -> bool {
    let Some((kind, path)) = argument() else {
        return false;
    };
    // SAFETY: the temporary sender window and path buffer outlive synchronous WM_COPYDATA.
    unsafe {
        for _ in 0..20 {
            if !target.is_null() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
            target = FindWindowW(CLASS, null());
        }
        let Some(pid) = peer(target) else { return true };
        let sender = CreateWindowExW(
            0,
            w!("STATIC"),
            null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            null_mut(),
            null(),
        );
        if sender.is_null() {
            PostMessageW(target, READY, 0, 0);
            return true;
        }
        let packet = COPYDATASTRUCT {
            dwData: kind,
            cbData: path.len() as u32,
            lpData: path.as_ptr().cast_mut().cast(),
        };
        AllowSetForegroundWindow(pid);
        let mut result = 0;
        SendMessageTimeoutW(
            target,
            WM_COPYDATA,
            sender as usize,
            &raw const packet as LPARAM,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            3000,
            &mut result,
        );
        DestroyWindow(sender);
        if result == 0 {
            PostMessageW(target, READY, 0, 0);
        }
    }
    true
}

pub(super) unsafe fn on_copy(h: HWND, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: only a cross-thread sent WM_COPYDATA provides a system-marshaled packet.
    // Its bytes are copied into owned storage before this window procedure returns.
    unsafe {
        if l == 0 || InSendMessageEx(null()) & ISMEX_SEND == 0 || peer(w as HWND).is_none() {
            return 0;
        }
        let packet = &*(l as *const COPYDATASTRUCT);
        if !matches!(packet.dwData, IMAGE_PATH | TEXT_PATH)
            || packet.lpData.is_null()
            || !(1..=98304).contains(&packet.cbData)
        {
            return 0;
        }
        let bytes = std::slice::from_raw_parts(packet.lpData.cast::<u8>(), packet.cbData as usize);
        let Ok(path) = std::str::from_utf8(bytes) else {
            return 0;
        };
        begin(h, path.to_owned(), packet.dwData, None);
        1
    }
}

pub(super) fn startup(app: &mut App) -> bool {
    let Some((kind, path)) = argument() else {
        return false;
    };
    app.open();
    begin(app.h, path, kind, None);
    true
}

// A generation binds a composer import to its initiating draft. Explorer
// actions open the quick menu independently of any draft.
enum Import {
    Idle,
    Reading(Option<u64>),
    Ready(Option<u64>, Value),
}

static IMPORT: Mutex<Import> = Mutex::new(Import::Idle);

pub(super) fn attach(app: &App, path: String) {
    if !begin(app.h, path, IMAGE_PATH, Some(app.drafts.generation)) {
        app.notice(BUSY);
    }
}

pub(super) fn attaching(current: u64) -> bool {
    IMPORT.lock().is_ok_and(|pending| {
        matches!(*pending, Import::Reading(Some(id)) | Import::Ready(Some(id), _) if id == current)
    })
}

fn begin(h: HWND, path: String, kind: usize, draft: Option<u64>) -> bool {
    let Ok(mut pending) = IMPORT.lock() else {
        return false;
    };
    if !matches!(*pending, Import::Idle) {
        if draft.is_none() {
            // SAFETY: no borrowed memory crosses the window queue.
            unsafe {
                PostMessageW(h, READY, 0, 0);
            }
        }
        return false;
    }
    *pending = Import::Reading(draft);
    let owner = h as usize;
    let result = std::thread::Builder::new().spawn(move || {
        let value =
            file::read(&path, kind).unwrap_or_else(|text| json!({"type":"notice","text":text}));
        if let Ok(mut pending) = IMPORT.lock() {
            *pending = Import::Ready(draft, value);
            // SAFETY: the UI thread owns the HWND and consumes the value under this lock.
            unsafe {
                PostMessageW(owner as HWND, READY, 0, 0);
            }
        }
    });
    if result.is_err() {
        *pending = Import::Ready(
            draft,
            json!({"type":"notice","text":"无法启动文件读取，请重试。"}),
        );
        // SAFETY: no borrowed memory crosses the queue.
        unsafe {
            PostMessageW(h, READY, 0, 0);
        }
    }
    true
}

pub(super) fn finish(app: &mut App) {
    let (draft, mut value) = {
        let Ok(mut pending) = IMPORT.lock() else {
            return;
        };
        match std::mem::replace(&mut *pending, Import::Idle) {
            Import::Idle => (
                None,
                json!({"type":"notice","text":"无法接收文件，请稍后重新选择。"}),
            ),
            Import::Reading(id) => {
                *pending = Import::Reading(id);
                (None, json!({"type":"notice","text":BUSY}))
            }
            Import::Ready(id, value) => (id, value),
        }
    };
    if let Some(generation) = draft {
        if generation != app.drafts.generation {
            return;
        }
        if app.materials_locked() || app.image.is_some() {
            app.notice("当前无法添加图片，请检查任务或已有附件。");
            return;
        }
        if value["type"] == "fileImage" {
            value["type"] = json!("attachmentImage");
            value["generation"] = json!(generation.to_string());
            // Invalidate sends queued before the worker receives the picture.
            app.web_files();
        }
    } else {
        app.open();
    }
    app.forward(value);
}

pub(super) fn selected_file(app: &App, path: String) {
    if !begin(app.h, path, TEXT_PATH, None) {
        app.notice(BUSY);
    }
}
