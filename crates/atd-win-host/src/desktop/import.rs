//! Take a single clipboard snapshot on activation, never watch it in the background.
use super::{HWND, PostMessageW, WM_APP, capture};
use serde_json::{Value, json};
use std::sync::Mutex;
use windows_sys::Win32::System::{DataExchange::*, Memory::*};

pub const READY: u32 = WM_APP + 55;
const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;

struct State {
    requested: Option<(u32, u32)>,
    active: Option<u32>,
    delivered: Option<(u32, u32)>,
    running: bool,
    ready: Option<(u32, Value)>,
}
static STATE: Mutex<State> = Mutex::new(State {
    active: None,
    requested: None,
    delivered: None,
    running: false,
    ready: None,
});

fn sequence() -> u32 {
    // SAFETY: reading the clipboard version does not open it or access its data.
    unsafe { GetClipboardSequenceNumber() }
}

pub fn mark_current() {
    if let Ok(mut state) = STATE.lock() {
        state.active = None;
        state.requested = None;
        state.ready = None;
    }
}

// A snip is attached directly. Do not import it a second time after dismissal.
pub fn captured(version: u32) {
    mark_current();
    if let Ok(mut state) = STATE.lock() {
        state.delivered = Some((version, 0));
    }
}

pub fn take(request: u32) -> Option<Value> {
    let mut state = STATE.lock().ok()?;
    let (version, value) = state.ready.take()?;
    if version != sequence() || state.active != Some(request) {
        return None;
    }
    state.active = None;
    state.delivered = Some((version, request));
    Some(value)
}

pub fn clear_import(h: HWND, request: u32) -> bool {
    let Some((version, owner)) = STATE.lock().ok().and_then(|state| state.delivered) else {
        return true;
    };
    if owner != request || version != sequence() {
        return true;
    }
    // SAFETY: hold the clipboard open across the final version check and clear.
    unsafe {
        if OpenClipboard(h) == 0 {
            return false;
        }
        let ok = sequence() != version || EmptyClipboard() != 0;
        CloseClipboard();
        ok
    }
}

pub fn start(h: HWND, request: u32) {
    let Ok(mut state) = STATE.lock() else { return };
    let version = sequence();
    state.ready = None;
    state.requested = None;
    state.active = None;
    // A fresh copy has a new sequence even when its contents are identical.
    if version == 0 || state.delivered.is_some_and(|(last, _)| last == version) {
        return;
    }
    state.active = Some(request);
    state.requested = Some((version, request));
    if state.running {
        return;
    }
    state.running = true;
    let owner = h as usize;
    if std::thread::Builder::new()
        .spawn(move || worker(owner as HWND))
        .is_err()
    {
        state.running = false;
    }
}

fn worker(h: HWND) {
    loop {
        let (version, request) = {
            let Ok(mut state) = STATE.lock() else { return };
            let Some(version) = state.requested.take() else {
                state.running = false;
                return;
            };
            version
        };
        let result = snapshot(version).and_then(|item| match item {
            Item::Text(text, source) => {
                Some(json!({"type":"clipboard","request":request,"text":text,"source":source}))
            }
            Item::Image(rgb, width, height) => {
                let image = capture::encode(&rgb, width, height).ok()?;
                Some(json!({"type":"clipboard","request":request,"image":image}))
            }
        });
        let Ok(mut state) = STATE.lock() else { return };
        if version != sequence() || state.active != Some(request) {
            continue;
        }
        if let Some(value) = result {
            state.ready = Some((version, value));
            // SAFETY: the message carries no pointers. A destroyed window rejects the post.
            unsafe {
                PostMessageW(h, READY, 0, 0);
            }
        }
    }
}

enum Item {
    Text(String, String),
    Image(Vec<u8>, i32, i32),
}

fn snapshot(version: u32) -> Option<Item> {
    // SAFETY: only read formats backed by HGLOBAL. All borrows end before
    // GlobalUnlock and CloseClipboard, including when the format is malformed.
    unsafe {
        if sequence() != version || OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let mut item = None;
        for format in [CF_DIB, CF_UNICODETEXT] {
            if IsClipboardFormatAvailable(format) == 0 {
                continue;
            }
            let handle = GetClipboardData(format);
            if handle.is_null() {
                continue;
            }
            let size = GlobalSize(handle);
            if size == 0 || size > 128 * 1024 * 1024 {
                continue;
            }
            let ptr = GlobalLock(handle);
            if ptr.is_null() {
                continue;
            }
            let data = std::slice::from_raw_parts(ptr.cast::<u8>(), size);
            item = if format == CF_DIB {
                bitmap(data)
            } else {
                text(data).map(|text| Item::Text(text, web_source().unwrap_or_default()))
            };
            GlobalUnlock(handle);
            if item.is_some() {
                break;
            }
        }
        CloseClipboard();
        item
    }
}

// The HTML payload may contain private browsing data. Keep only the public
// hostname for the local reference label and never render clipboard HTML.
fn web_source() -> Option<String> {
    // SAFETY: snapshot owns the open clipboard. Borrow only the format header
    // while the returned global is locked, releasing it before any parsing.
    let prefix = unsafe {
        let format = RegisterClipboardFormatW(windows_sys::core::w!("HTML Format"));
        if format == 0 || IsClipboardFormatAvailable(format) == 0 {
            return None;
        }
        let h = GetClipboardData(format);
        if h.is_null() {
            return None;
        }
        let size = GlobalSize(h).min(2048);
        let data = GlobalLock(h);
        if data.is_null() {
            return None;
        }
        let prefix = std::slice::from_raw_parts(data.cast::<u8>(), size).to_vec();
        GlobalUnlock(h);
        prefix
    };
    let header = String::from_utf8_lossy(&prefix);
    let source = header
        .lines()
        .take_while(|l| !l.contains('<'))
        .find_map(|l| l.strip_prefix("SourceURL:"))?;
    let rest = source
        .strip_prefix("https://")
        .or_else(|| source.strip_prefix("http://"))?;
    let host = rest.split(['/', ':', '?', '#']).next()?;
    (!host.is_empty()
        && host.len() <= 253
        && !rest.split('/').next()?.contains('@')
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.')))
    .then(|| host.to_owned())
}
fn text(data: &[u8]) -> Option<String> {
    let mut units = Vec::new();
    for &[a, b] in data.as_chunks::<2>().0.iter().take(131073) {
        let unit = u16::from_le_bytes([a, b]);
        if unit == 0 {
            let value = String::from_utf16(&units).ok()?;
            return (!value.trim().is_empty()).then_some(value);
        }
        units.push(unit);
    }
    None
}

fn bitmap(data: &[u8]) -> Option<Item> {
    let word = |i: usize| Some(u32::from_le_bytes(data.get(i..i + 4)?.try_into().ok()?));
    let header = word(0)? as usize;
    if !matches!(header, 40 | 52 | 56 | 108 | 124) || word(32)? != 0 {
        return None;
    }
    let width = word(4)? as i32;
    let height = word(8)? as i32;
    let pixel = match word(12)? {
        0x00180001 => 3,
        0x00200001 => 4,
        _ => return None,
    };
    if width <= 0 || height == 0 || width > 32768 || height.unsigned_abs() > 32768 {
        return None;
    }
    let offset = match word(16)? {
        0 => header,
        3 if pixel == 4 && word(40)? == 0xff0000 && word(44)? == 0xff00 && word(48)? == 0xff => {
            header.max(52)
        }
        _ => return None,
    };
    let w = width as usize;
    let h = height.unsigned_abs() as usize;
    let stride = (w * pixel).next_multiple_of(4);
    let source = data.get(offset..offset + h * stride)?;
    // Bound even incompressible PNGs to the host's 4 MB attachment budget.
    let scale = ((w * h) as f64 / 1_250_000.0).sqrt().max(1.0);
    let cols = ((w as f64 / scale) as usize).max(1);
    let rows = ((h as f64 / scale) as usize).max(1);
    let mut rgb = Vec::with_capacity(cols * rows * 3);
    for y in 0..rows {
        let row = y * h / rows;
        let start = if height < 0 { row } else { h - 1 - row } * stride;
        for x in 0..cols {
            let p = start + (x * w / cols) * pixel;
            rgb.extend([source[p + 2], source[p + 1], source[p]]);
        }
    }
    Some(Item::Image(rgb, cols as i32, rows as i32))
}

pub(super) fn enabled() -> bool {
    atd_win_contracts::config::read()
        .is_ok_and(|v| v.get("clipboardImport").is_none_or(|value| value == true))
}
pub(super) fn recommendations() -> bool {
    super::preferences::get("modelRecommendations").is_some_and(|v| v == true)
}
pub(super) fn save_enabled(enabled: bool) -> bool {
    mark_current();
    super::preferences::save("clipboardImport", enabled.into())
}
pub(super) fn save_recommendations(enabled: bool) -> bool {
    super::preferences::save("modelRecommendations", enabled.into())
}
