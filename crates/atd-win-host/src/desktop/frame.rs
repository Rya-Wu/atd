use super::*;
use std::cell::Cell;
use windows_sys::Win32::{Graphics::Dwm::*, System::Registry::*};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Panel {
    Launcher(i32),
    Compact,
    Workspace,
}

const BAR_HEIGHT: i32 = 60;
const INITIAL: Panel = Panel::Launcher(BAR_HEIGHT);
pub const QUICK_TIMEOUT: usize = 8495;

thread_local! {
    static PANEL:Cell<Panel>=const{Cell::new(INITIAL)};
    static BAR_TOP:Cell<i32>=const{Cell::new(0)};
    static PLACING:Cell<bool>=const{Cell::new(false)};
}

pub fn visible(h: HWND) -> bool {
    // SAFETY: a visible window remains open when focus moves to another application.
    unsafe { IsWindowVisible(h) != 0 && IsIconic(h) == 0 }
}

pub fn bar_top() -> i32 {
    BAR_TOP.get()
}

pub fn launcher() -> bool {
    launcher_height().is_some()
}

pub fn launcher_height() -> Option<i32> {
    match PANEL.get() {
        Panel::Launcher(height) => Some(height),
        _ => None,
    }
}

pub fn initial(h: HWND) {
    place(h, INITIAL, true);
}

pub fn height(v: &serde_json::Value) -> i32 {
    v["height"]
        .as_i64()
        .unwrap_or(BAR_HEIGHT.into())
        .clamp(52, 760) as i32
}

pub fn resize_prompt(h: HWND, height: i32) {
    if launcher() {
        place(h, Panel::Launcher(height), false);
    }
}

pub fn cloak(h: HWND, hidden: bool) {
    // SAFETY: DWMWA_CLOAK copies a BOOL while our handle is alive.
    unsafe {
        let cloak = i32::from(hidden);
        DwmSetWindowAttribute(h, DWMWA_CLOAK as u32, (&raw const cloak).cast(), 4);
        if hidden {
            SetTimer(h, QUICK_TIMEOUT, 5000, None);
        } else {
            KillTimer(h, QUICK_TIMEOUT);
        }
    }
}

pub fn pixels(h: HWND, units: i32) -> i32 {
    // SAFETY: all callers run on the owner thread while the window is live.
    let dpi = unsafe { GetDpiForWindow(h) }.max(96) as i32;
    (units * dpi + 95) / 96
}

pub fn limits(h: HWND, info: &mut MINMAXINFO) {
    // SAFETY: the OS owns this window and supplies a valid tracking structure.
    unsafe {
        info.ptMinTrackSize = POINT {
            x: pixels(h, 368),
            y: pixels(h, if launcher() { 52 } else { 328 }),
        };
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut monitor) != 0 {
            let r = monitor.rcWork;
            info.ptMaxPosition = POINT {
                x: r.left - monitor.rcMonitor.left,
                y: r.top - monitor.rcMonitor.top,
            };
            info.ptMaxSize = POINT {
                x: r.right - r.left,
                y: r.bottom - r.top,
            };
        }
    }
}

fn preference(panel: Panel) -> (Option<*const u16>, [i32; 2]) {
    match panel {
        Panel::Launcher(height) => (None, [560, height]),
        Panel::Compact => (Some(w!("QuickSize")), [468, 468]),
        Panel::Workspace => (Some(w!("WorkspaceSize")), [1100, 740]),
    }
}

pub fn remember(h: HWND) {
    // SAFETY: store the user's logical dimensions, never a temporary maximize or programmatic resize.
    unsafe {
        if IsZoomed(h) != 0 || IsIconic(h) != 0 || PLACING.get() {
            return;
        }
        let mut r = RECT::default();
        if GetWindowRect(h, &mut r) == 0 {
            return;
        }
        let (Some(key), _) = preference(PANEL.get()) else {
            BAR_TOP.set(r.top);
            return;
        };
        let dpi = GetDpiForWindow(h).max(96) as i32;
        let size = [(r.right - r.left) * 96 / dpi, (r.bottom - r.top) * 96 / dpi];
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            tray::PREFS,
            key,
            REG_BINARY,
            size.as_ptr().cast(),
            8,
        );
    }
}

fn dimensions(panel: Panel) -> [i32; 2] {
    let (key, initial) = preference(panel);
    let Some(key) = key else { return initial };
    let mut size = [0i32; 2];
    let mut length = 8;
    // SAFETY: RegGetValueW may only fill the two allocated integers.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            tray::PREFS,
            key,
            RRF_RT_REG_BINARY,
            null_mut(),
            size.as_mut_ptr().cast(),
            &mut length,
        )
    };
    if result == 0
        && length == 8
        && (368..=16384).contains(&size[0])
        && (328..=16384).contains(&size[1])
    {
        size
    } else {
        initial
    }
}

pub fn dpi_changed(h: HWND, r: &RECT) {
    if PLACING.get() {
        return;
    }
    if launcher() {
        BAR_TOP.set(r.top);
    }
    // SAFETY: apply the WM_DPICHANGED suggestion during a user drag.
    unsafe {
        SetWindowPos(
            h,
            null_mut(),
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }
}

fn place(h: HWND, panel: Panel, fresh: bool) {
    let previous = PANEL.replace(panel);
    if !fresh && panel == previous && !launcher() {
        return;
    }
    // SAFETY: all positioning calls target the host on the window thread.
    unsafe {
        // A minimized workspace can restore into its maximized state first.
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        }
        if IsZoomed(h) != 0 {
            if panel == Panel::Workspace {
                return;
            }
            ShowWindow(h, SW_RESTORE);
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mut pointer = POINT::default();
        let monitor = if fresh && launcher() && GetCursorPos(&mut pointer) != 0 {
            MonitorFromPoint(pointer, MONITOR_DEFAULTTONEAREST)
        } else {
            MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)
        };
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return;
        }
        let dpi = GetDpiForWindow(h);
        PLACING.set(true);
        position(h, panel, info.rcWork, fresh);
        // The window's effective DPI changes only after crossing monitors.
        if dpi != GetDpiForWindow(h) {
            position(h, panel, info.rcWork, fresh);
        }
        web::size_changed(h);
        PLACING.set(false);
    }
}

fn position(h: HWND, panel: Panel, r: RECT, fresh: bool) {
    // SAFETY: the parent and target monitor belong to this placement operation.
    unsafe {
        let [width, height] = dimensions(panel);
        let height = pixels(h, height);
        let w = pixels(h, width).min(r.right - r.left);
        let height = height.min(r.bottom - r.top);
        let mut old = RECT::default();
        GetWindowRect(h, &mut old);
        let (x, y) = if launcher() && fresh {
            BAR_TOP.set(r.top + (r.bottom - r.top - pixels(h, BAR_HEIGHT)) / 3);
            ((r.left + r.right - w) / 2, BAR_TOP.get())
        } else if launcher() {
            (old.left, BAR_TOP.get() - popup::offset())
        } else if old.right > old.left + 10 {
            (
                (old.left + old.right - w) / 2,
                (old.top + old.bottom - height) / 2,
            )
        } else {
            ((r.left + r.right - w) / 2, (r.top + r.bottom - height) / 2)
        };
        SetWindowPos(
            h,
            null_mut(),
            x.clamp(r.left, r.right - w),
            y.clamp(r.top, r.bottom - height),
            w,
            height,
            SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED,
        );
    }
}

pub fn command(app: &mut App, action: &str, height: i32) {
    let h = app.h;
    // SAFETY: only fixed commands on our own window are accepted.
    unsafe {
        match action {
            "hide" => app.hide(),
            "minimize" if visible(h) => {
                ShowWindow(h, SW_MINIMIZE);
            }
            "maximize" if visible(h) && !launcher() => {
                ShowWindow(
                    h,
                    if IsZoomed(h) != 0 {
                        SW_RESTORE
                    } else {
                        SW_MAXIMIZE
                    },
                );
            }
            "launcher" => place(
                h,
                Panel::Launcher(height),
                matches!(app.pending_reveal, web::Reveal::Quick),
            ),
            "expand" => place(h, Panel::Workspace, false),
            "compact" => place(h, Panel::Compact, false),
            "drag" | "resize" if visible(h) => {
                let position = GetMessagePos() as isize;
                let hit = if action == "drag" {
                    HTCAPTION as isize
                } else {
                    edges(h, position)
                };
                if hit == HTCLIENT as isize {
                    return;
                }
                ReleaseCapture();
                PostMessageW(h, WM_NCLBUTTONDOWN, hit as usize, position);
            }
            _ => {}
        }
    }
}

pub fn edges(h: HWND, l: LPARAM) -> LRESULT {
    // SAFETY: both native and WebView edge hits use screen coordinates.
    unsafe {
        if IsZoomed(h) != 0 {
            return HTCLIENT as isize;
        }
        let mut r = RECT::default();
        GetWindowRect(h, &mut r);
        let x = i32::from(l as i16);
        let y = i32::from((l >> 16) as i16);
        let inset = pixels(h, 6);
        let corner = pixels(h, 18);
        let band = if y < r.top + inset || y >= r.bottom - inset {
            corner
        } else {
            inset
        };
        let column = if x < r.left + band {
            0
        } else if x >= r.right - band {
            2
        } else {
            1
        };
        let band = if column == 1 { inset } else { corner };
        let row = if y < r.top + band {
            0
        } else if y >= r.bottom - band {
            2
        } else {
            1
        };
        if launcher() && (column != 1 || row != 1) {
            return HTCAPTION as isize;
        }
        [
            [HTTOPLEFT, HTTOP, HTTOPRIGHT],
            [HTLEFT, HTCLIENT, HTRIGHT],
            [HTBOTTOMLEFT, HTBOTTOM, HTBOTTOMRIGHT],
        ][row][column] as isize
    }
}
