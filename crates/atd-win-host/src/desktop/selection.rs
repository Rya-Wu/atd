//! Only Alt + right-click requests the selection. Leave normal clicks untouched.
mod hook;

use super::App;
pub use hook::install;
use std::{
    cell::RefCell,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use windows::Win32::{
    System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    },
    UI::Accessibility::*,
};
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    UI::WindowsAndMessaging::*,
};

pub const TRIGGER: u32 = WM_APP + 62;
pub const READY: u32 = WM_APP + 63;
const MAX_TEXT: i32 = 8192;

#[derive(Clone, Copy)]
struct Gesture {
    source: usize,
    point: POINT,
    at: Instant,
}

struct Pending {
    source: usize,
    at: Instant,
    generation: u64,
    result: mpsc::Receiver<Option<String>>,
}

thread_local! {
    static PENDING: RefCell<Option<Pending>> = const { RefCell::new(None) };
}

pub fn start(app: &mut App) {
    let Some(gesture) = hook::take() else { return };
    // A native modal loop can consume a posted READY notification. A later
    // gesture may replace its completed result, never an active worker.
    if PENDING.with_borrow(|slot| {
        slot.as_ref().is_some_and(|pending| {
            matches!(pending.result.try_recv(), Err(mpsc::TryRecvError::Empty))
        })
    }) {
        return;
    }
    let host = app.h as usize;
    let source = gesture.source;
    let at = gesture.at;
    let (tx, result) = mpsc::channel();
    let worker = thread::Builder::new()
        .name("selection-read".into())
        .spawn(move || {
            let text = read(gesture);
            if tx.send(text).is_ok() {
                // SAFETY: the host receives a notification, never a pointer.
                unsafe {
                    PostMessageW(host as HWND, READY, 0, 0);
                }
            }
        });
    if worker.is_ok() {
        PENDING.set(Some(Pending {
            source,
            at,
            generation: app.drafts.generation,
            result,
        }));
    }
}

pub fn finish(app: &mut App) {
    let text = PENDING.with_borrow_mut(|slot| {
        let pending = slot.as_ref()?;
        let result = pending.result.try_recv();
        if matches!(result, Err(mpsc::TryRecvError::Empty)) {
            return None;
        }
        let current = pending.generation == app.drafts.generation
            && pending.at.elapsed() <= Duration::from_secs(3)
            && available(pending.source as HWND);
        *slot = None;
        result.ok().flatten().filter(|_| current)
    });
    if let Some(text) = text {
        app.open();
        app.forward(serde_json::json!({"type":"selectionMenu","text":text}));
    }
}

fn available(window: HWND) -> bool {
    let mut owner = 0;
    let mut affinity = WDA_NONE;
    // SAFETY: the HWND is an OS value, both output pointers are stack locals.
    // Display affinity isn't reported on every desktop or type of window.
    unsafe {
        GetForegroundWindow() == window
            && GetWindowThreadProcessId(window, &mut owner) != 0
            && owner != std::process::id()
            && (GetWindowDisplayAffinity(window, &mut affinity) == 0 || affinity == WDA_NONE)
    }
}

fn read(gesture: Gesture) -> Option<String> {
    let window = gesture.source as HWND;
    // SAFETY: on this fresh MTA all UIA interfaces are released before
    // CoUninitialize. Only the selected string can leave this worker.
    unsafe {
        if gesture.at.elapsed() > Duration::from_millis(750)
            || !available(window)
            || GetAncestor(WindowFromPoint(gesture.point), GA_ROOT) != window
        {
            return None;
        }
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().ok()?;
        let text = selected(window).unwrap_or_else(|_| Some(String::new()));
        CoUninitialize();
        text
    }
}

fn selected(window: HWND) -> windows::core::Result<Option<String>> {
    // SAFETY: UIA calls are bounded and performed in the worker apartment.
    // A missing text pattern offers manual region selection. A password field
    // or a changed target cancels this gesture altogether.
    unsafe {
        let auto: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        auto.SetConnectionTimeout(1000)?;
        auto.SetTransactionTimeout(750)?;
        let element = auto.GetFocusedElement()?;
        if element.CurrentIsPassword()?.as_bool() || !available(window) {
            return Ok(None);
        }
        if element.CurrentIsOffscreen()?.as_bool()
            || !element.CurrentIsEnabled()?.as_bool()
            || !element.CurrentHasKeyboardFocus()?.as_bool()
        {
            return Ok(Some(String::new()));
        }
        let pattern = element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)?;
        let ranges = pattern.GetSelection()?;
        if ranges.Length()? != 1 {
            return Ok(Some(String::new()));
        }
        let range = ranges.GetElement(0)?;
        if !visible(&pattern, &range)? {
            return Ok(Some(String::new()));
        }
        let text = range.GetText(MAX_TEXT + 1)?;
        if !auto
            .CompareElements(&element, &auto.GetFocusedElement()?)?
            .as_bool()
            || element.CurrentIsPassword()?.as_bool()
            || !available(window)
        {
            return Ok(None);
        }
        if text.len() > MAX_TEXT as usize || text.contains(&0) {
            return Ok(Some(String::new()));
        }
        Ok(Some(text.to_string().trim().to_owned()))
    }
}

fn visible(
    pattern: &IUIAutomationTextPattern,
    selection: &IUIAutomationTextRange,
) -> windows::core::Result<bool> {
    use windows::Win32::UI::Accessibility::{
        TextPatternRangeEndpoint_End as END, TextPatternRangeEndpoint_Start as START,
    };
    // SAFETY: these ranges belong to the same provider and COM apartment.
    unsafe {
        let visible = pattern.GetVisibleRanges()?;
        for i in 0..visible.Length()?.min(16) {
            let span = visible.GetElement(i)?;
            if span.CompareEndpoints(START, selection, START)? <= 0
                && span.CompareEndpoints(END, selection, END)? >= 0
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}
