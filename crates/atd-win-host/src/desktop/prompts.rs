use super::*;
pub(super) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub(super) fn tr<'a>(en: &'a str, zh: &'a str) -> &'a str {
    // SAFETY: read-only query with no pointer arguments.
    if unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff == 4 {
        zh
    } else {
        en
    }
}

use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::sync::Mutex;
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2, ICoreWebView2Controller};
type Page = (HWND, ICoreWebView2, ICoreWebView2Controller);
thread_local! {
    static PAGE:RefCell<Option<Page>>=const{RefCell::new(None)};
    static ANSWER:Cell<Option<i32>>=const{Cell::new(None)};
    static ID:Cell<u32>=const{Cell::new(0)};
    static ASKING:Cell<bool>=const{Cell::new(false)};
}
pub const SHOW_PROMPT: u32 = WM_APP + 57;
const RESIZE_PROMPT: u32 = WM_APP + 58;
struct Query {
    text: String,
    choice: bool,
    response: mpsc::Sender<i32>,
}
static QUERY: Mutex<Option<Query>> = Mutex::new(None);

pub fn connect(page: Option<Page>) {
    PAGE.set(page);
}
fn send(view: &ICoreWebView2, value: Value) -> bool {
    // SAFETY: this controller is only accessed on its STA.
    unsafe {
        view.PostWebMessageAsJson(&windows::core::HSTRING::from(value.to_string()))
            .is_ok()
    }
}

pub fn alert(hwnd: HWND, text: &str) {
    if PAGE.with_borrow(|page| {
        page.as_ref()
            .is_some_and(|(_, view, _)| send(view, json!({"type":"notice","text":text})))
    }) {
        return;
    }
    // SAFETY: startup failures can occur before a React page exists.
    unsafe {
        MessageBoxW(hwnd, wide(text).as_ptr(), w!("Atd"), MB_ICONINFORMATION);
    }
}

pub fn answer(v: &Value) {
    if v["id"] == ID.get() {
        ANSWER.set(Some(if v["answer"] == true {
            IDYES
        } else if v["answer"] == "other" {
            IDNO
        } else {
            IDCANCEL
        }));
    }
}

// The prompt pumps its own message loop. Allow just its size to pass through
// instead of waiting for the answer inside a single-line launcher.
pub fn queue_resize(h: HWND, v: &Value) -> bool {
    if !ASKING.get() || ANSWER.get().is_some() || v["op"] != "window" || v["text"] != "launcher" {
        return false;
    }
    // SAFETY: the active modal loop receives a bounded height, never a pointer.
    unsafe { PostMessageW(h, RESIZE_PROMPT, frame::height(v) as usize, 0) != 0 }
}

// A foreground accessibility operation must remain on its own COM worker.
pub fn request(host: HWND, text: &str, choice: bool) -> i32 {
    let (tx, rx) = mpsc::channel();
    *QUERY.lock().unwrap() = Some(Query {
        text: text.into(),
        choice,
        response: tx,
    });
    // SAFETY: no pointers cross threads.
    unsafe {
        PostMessageW(host, SHOW_PROMPT, 0, 0);
    }
    rx.recv_timeout(std::time::Duration::from_secs(120))
        .unwrap_or(IDCANCEL)
}
pub fn show() {
    let Some(q) = QUERY.lock().unwrap().take() else {
        return;
    };
    let _ = q.response.send(ask(&q.text, q.choice));
}
pub fn confirm(_: HWND, text: &str) -> bool {
    ask(text, false) == IDYES
}
fn ask(text: &str, choice: bool) -> i32 {
    let Some((h, view, controller)) = PAGE.with_borrow(Clone::clone) else {
        return IDCANCEL;
    };
    let id = ID.get().wrapping_add(1);
    ID.set(id);
    ANSWER.set(None);
    let mut message = json!({"type":"ask","id":id,"title":"请确认","text":text});
    if choice {
        message["other"] = json!("查看激活");
        message["action"] = json!("加入草稿");
    }
    if !send(&view, message) {
        return IDCANCEL;
    }
    let before = frame::launcher_height();
    ASKING.set(true);
    // SAFETY: keep the browser STA responsive. Defer host commands until the
    // modal closes so a nested dispatch never borrows App a second time.
    unsafe {
        let _ = controller.SetIsVisible(true);
        let hidden = IsWindowVisible(h) == 0;
        ShowWindow(h, SW_SHOW);
        SetForegroundWindow(h);
        let mut msg = MSG::default();
        let mut pending = Vec::new();
        let timer = SetTimer(h, 8494, 110000, None);
        while ANSWER.get().is_none() && timer != 0 {
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                PostQuitMessage(0);
                break;
            }
            if msg.hwnd == h {
                if msg.message == WM_HOTKEY && matches!(msg.wParam, 1 | 4) {
                    // Closing a synchronous foreground prompt denies that action.
                    // A replayed toggle would reopen a previously hidden window.
                    PostMessageW(h, CLOSE, 0, 0);
                    break;
                }
                if msg.message == RESIZE_PROMPT {
                    frame::resize_prompt(h, msg.wParam.clamp(52, 760) as i32);
                    continue;
                }
                if msg.message == WM_TIMER && msg.wParam == timer
                    || matches!(msg.message, CLOSE | WM_CLOSE)
                {
                    break;
                }
                if msg.message >= WM_APP || msg.message == WM_HOTKEY {
                    pending.push(msg);
                    continue;
                }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        ASKING.set(false);
        KillTimer(h, timer);
        if ANSWER.get().is_none() {
            send(&view, json!({"type":"dismiss"}));
        }
        if hidden {
            let _ = controller.SetIsVisible(false);
            ShowWindow(h, SW_HIDE);
        }
        if let Some(height) = before {
            frame::resize_prompt(h, height);
        }
        for m in pending {
            PostMessageW(h, m.message, m.wParam, m.lParam);
        }
    }
    ANSWER.get().unwrap_or(IDCANCEL)
}
