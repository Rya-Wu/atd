//! The system dispatches low-level callbacks on the installing thread. Keep
//! them off the WebView thread, which can be busy decoding an image or painting.
use super::{Gesture, TRIGGER};
use std::{
    cell::Cell,
    io,
    ptr::null_mut,
    sync::{Mutex, mpsc},
    thread,
};
use windows_sys::Win32::{
    Foundation::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

thread_local! {
    static HOST: Cell<HWND> = const {Cell::new(null_mut())};
    static CLAIMED: Cell<bool> = const {Cell::new(false)};
}
static REQUEST: Mutex<Option<Gesture>> = Mutex::new(None);

pub(super) fn take() -> Option<Gesture> {
    REQUEST.lock().ok()?.take()
}

pub struct Guard {
    id: u32,
    thread: Option<thread::JoinHandle<()>>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        // SAFETY: the worker creates its message queue before publishing its id.
        if unsafe { PostThreadMessageW(self.id, WM_QUIT, 0, 0) } != 0
            && let Some(thread) = self.thread.take()
        {
            let _ = thread.join();
        }
    }
}

pub fn install(h: HWND) -> io::Result<Guard> {
    let host = h as usize;
    let (tx, rx) = mpsc::channel();
    let thread = thread::Builder::new()
        .name("selection-gesture".into())
        .spawn(move || {
            HOST.set(host as HWND);
            // SAFETY: the callback lives for the module lifetime. Installation,
            // dispatch and removal all run on this one thread.
            unsafe {
                let mut msg = MSG::default();
                PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
                let hook =
                    SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), GetModuleHandleW(null_mut()), 0);
                if hook.is_null() {
                    let _ = tx.send(Err(io::Error::last_os_error()));
                    return;
                }
                if tx.send(Ok(GetCurrentThreadId())).is_ok() {
                    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                        DispatchMessageW(&msg);
                    }
                }
                UnhookWindowsHookEx(hook);
            }
        })?;
    let id = rx.recv().map_err(io::Error::other)??;
    Ok(Guard {
        id,
        thread: Some(thread),
    })
}

fn request(gesture: Gesture) -> bool {
    let Ok(mut request) = REQUEST.try_lock() else {
        return false;
    };
    *request = Some(gesture);
    // SAFETY: the message notifies the host and carries no pointers.
    if unsafe { PostMessageW(HOST.get(), TRIGGER, 0, 0) } != 0 {
        return true;
    }
    *request = None;
    false
}

unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: only HC_ACTION supplies an MSLLHOOKSTRUCT valid for this callback.
    // Do not wait on the host, perform accessibility queries or copy other input.
    unsafe {
        if code == HC_ACTION as i32
            && matches!(w as u32, WM_RBUTTONDOWN | WM_RBUTTONUP)
            && (*(l as *const MSLLHOOKSTRUCT)).flags & LLMHF_INJECTED == 0
        {
            if w as u32 == WM_RBUTTONUP && CLAIMED.replace(false) {
                return 1;
            }
            let point = (*(l as *const MSLLHOOKSTRUCT)).pt;
            if w as u32 == WM_RBUTTONDOWN
                && GetAsyncKeyState(VK_MENU as i32) < 0
                && GetAsyncKeyState(VK_CONTROL as i32) >= 0
            {
                let source = GetForegroundWindow();
                if !source.is_null()
                    && source != HOST.get()
                    && request(Gesture {
                        source: source as usize,
                        point,
                        at: std::time::Instant::now(),
                    })
                {
                    CLAIMED.set(true);
                    return 1;
                }
            }
        }
        CallNextHookEx(null_mut(), code, w, l)
    }
}
