//! User-triggered foreground assistance only. No clipboard polling or model route.
use super::{App, alert, prompts, tr};
use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use windows::Win32::{
    System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    },
    UI::Accessibility::*,
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

pub(super) const READY: u32 = WM_APP + 29;
static BUSY: AtomicBool = AtomicBool::new(false);
static RESULT: Mutex<Option<(u64, Outcome)>> = Mutex::new(None);

enum Outcome {
    Cancelled,
    Text(String),
    Invoked,
    Failed,
}

pub(super) fn start(app: &mut App) {
    if app.cancel.is_some() || app.approval.is_some() {
        alert(
            app.h,
            tr("Return to an idle chat first.", "请先返回空闲的对话面板。"),
        );
        return;
    }
    // SAFETY: snapshot the current foreground window, then revalidate on the worker.
    let window = unsafe { GetForegroundWindow() } as usize;
    if window == 0 || window == app.h as usize || BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let host = app.h as usize;
    let generation = app.drafts.generation;
    let worker = std::thread::Builder::new().spawn(move || {
        let outcome = run(window as HWND, host as HWND).unwrap_or(Outcome::Failed);
        *RESULT.lock().unwrap() = Some((generation, outcome));
        // SAFETY: no pointers or data are transferred through the message.
        if unsafe { PostMessageW(host as HWND, READY, 0, 0) } == 0 {
            RESULT.lock().unwrap().take();
            BUSY.store(false, Ordering::Release);
        }
    });
    if worker.is_err() {
        BUSY.store(false, Ordering::Release);
        alert(app.h, tr("Cannot start assistance.", "无法启动辅助操作。"));
    }
}

pub(super) fn finish(app: &mut App) {
    let Some((generation, outcome)) = RESULT.lock().unwrap().take() else {
        return;
    };
    BUSY.store(false, Ordering::Release);
    match outcome {
        Outcome::Cancelled => (),
        Outcome::Invoked => app.notice(tr("One activation requested.", "已请求激活一次。")),
        Outcome::Failed => alert(
            app.h,
            tr(
                "The target changed, is protected or unsupported, or did not respond. Check its state before retrying.",
                "目标已变化、受保护、不支持或未响应。重试前请先检查目标状态。",
            ),
        ),
        Outcome::Text(text) => {
            if generation != app.drafts.generation || app.cancel.is_some() || app.approval.is_some()
            {
                alert(
                    app.h,
                    tr(
                        "Chat changed. Selection discarded.",
                        "对话状态已变化，已丢弃选区。",
                    ),
                );
                return;
            }
            app.open();
            app.forward(serde_json::json!({"type":"selection","text":text}));
        }
    }
}

fn run(window: HWND, host: HWND) -> windows::core::Result<Outcome> {
    // SAFETY: fresh worker thread, COM objects are dropped before uninitializing.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let result = perform(window, host);
        CoUninitialize();
        result
    }
}

fn label(value: &str) -> String {
    value
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(*c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        .take(128)
        .collect()
}

fn foreground(window: HWND) -> Option<(u32, String)> {
    let mut pid = 0;
    let mut title = [0u16; 256];
    // SAFETY: process ID and title are written to local storage of the declared size.
    unsafe {
        if GetForegroundWindow() != window
            || GetWindowThreadProcessId(window, &mut pid) == 0
            || pid == std::process::id()
        {
            return None;
        }
        let n = GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32);
        (n > 0).then(|| (pid, String::from_utf16_lossy(&title[..n as usize])))
    }
}

fn allowed(element: &IUIAutomationElement) -> windows::core::Result<bool> {
    // SAFETY: all UIA interfaces are live in this worker's COM apartment.
    unsafe {
        Ok(!element.CurrentIsPassword()?.as_bool()
            && element.CurrentIsEnabled()?.as_bool()
            && element.CurrentHasKeyboardFocus()?.as_bool()
            && !element.CurrentIsOffscreen()?.as_bool())
    }
}

fn perform(window: HWND, host: HWND) -> windows::core::Result<Outcome> {
    let confirm = |text: &str| prompts::request(host, text, false) == IDYES;
    let Some(target) = foreground(window) else {
        return Ok(Outcome::Failed);
    };
    // SAFETY: all COM references stay on this initialized MTA worker. The worker
    // owns its prompt and never transfers element handles to the message loop.
    unsafe {
        let auto: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        auto.SetConnectionTimeout(2000)?;
        auto.SetTransactionTimeout(2000)?;
        let element = auto.GetFocusedElement()?;
        if !allowed(&element)? || foreground(window).as_ref() != Some(&target) {
            return Ok(Outcome::Failed);
        }
        let pid = element.CurrentProcessId()?;
        let name = element.CurrentName()?.to_string();
        let text = element
            .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            .ok();
        let invoke = element
            .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
            .ok();
        let title = format!(
            "{} (PID {})\n{} (PID {})",
            label(&target.1),
            target.0,
            label(&name),
            pid
        );
        let read = match (text.is_some(), invoke.is_some()) {
            (true, true) => match prompts::request(host, &title, true) {
                IDYES => true,
                IDNO => false,
                _ => return Ok(Outcome::Cancelled),
            },
            (true, false) => {
                if !confirm(&format!(
                    "{title}\n\n{}",
                    tr(
                        "Copy selection into the draft without sending?",
                        "将选区加入草稿，不发送？"
                    )
                )) {
                    return Ok(Outcome::Cancelled);
                }
                true
            }
            (false, true) => false,
            _ => return Ok(Outcome::Failed),
        };
        if !read
            && (label(&name).trim().is_empty()
                || !confirm(&format!(
                    "{title}\n\n{}",
                    tr(
                        "Activate this control once? This can submit a form or change data.",
                        "激活该控件一次？这可能提交表单或更改数据。"
                    )
                )))
        {
            return Ok(Outcome::Cancelled);
        }
        // Do not restore focus programmatically. Require the original target
        // to regain foreground naturally when the confirmation closes.
        let deadline = Instant::now() + Duration::from_millis(750);
        while GetForegroundWindow() != window && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(25));
        }
        if foreground(window).as_ref() != Some(&target)
            || !auto
                .CompareElements(&element, &auto.GetFocusedElement()?)?
                .as_bool()
            || !allowed(&element)?
            || element.CurrentProcessId()? != pid
            || element.CurrentName()? != name
            || GetForegroundWindow() != window
        {
            return Ok(Outcome::Failed);
        }
        if read && let Some(pattern) = text {
            let ranges = pattern.GetSelection()?;
            if ranges.Length()? != 1 {
                return Ok(Outcome::Failed);
            }
            let value = ranges.GetElement(0)?.GetText(8193)?.to_string();
            if value.trim().is_empty()
                || value.contains('\0')
                || value.encode_utf16().count() > 8192
                || GetForegroundWindow() != window
            {
                return Ok(Outcome::Failed);
            }
            return Ok(Outcome::Text(value));
        }
        if !read && let Some(pattern) = invoke {
            pattern.Invoke()?;
            return Ok(Outcome::Invoked);
        }
        Ok(Outcome::Failed)
    }
}
