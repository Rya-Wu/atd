//! A launcher popup and its input share one HWND. Clip the gap so the desktop
//! remains visible and clickable around the narrower menu.
use super::*;
use std::cell::Cell;

#[derive(Clone, Copy, Default, PartialEq)]
struct Menu {
    height: i32,
    right: bool,
    below: bool,
}
thread_local! { static MENU: Cell<Menu> = Cell::new(Menu::default()); }

pub(super) fn configure(app: &App, v: &serde_json::Value) {
    if !matches!(v["text"].as_str(), Some("launcher" | "compact" | "expand")) {
        return;
    }
    let mut menu = Menu::default();
    if v["text"] == "launcher"
        && let Some(height) = v["menuHeight"].as_i64()
    {
        menu.height = frame::pixels(app.h, height.clamp(0, 360) as i32);
        menu.right = v["modelMenu"] == true;
        // SAFETY: all geometry is for the host's own live HWND.
        unsafe {
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(
                MonitorFromWindow(app.h, MONITOR_DEFAULTTONEAREST),
                &mut info,
            ) != 0
            {
                menu.below = frame::bar_top() - info.rcWork.top < menu.height;
            }
        }
    }
    if MENU.replace(menu) != menu {
        app.post(serde_json::json!({"type":"popupSide","below":menu.below}));
        web::reset_shape();
    }
}

pub(super) fn offset() -> i32 {
    let menu = MENU.get();
    if menu.below { 0 } else { menu.height }
}

pub(super) fn region(h: HWND, width: i32, height: i32, radius: i32) -> HRGN {
    let menu = MENU.get();
    // SAFETY: the caller transfers the returned region to the OS. The temporary
    // region is only used during CombineRgn and remains ours.
    unsafe {
        let bottom = height - if menu.below { menu.height } else { 0 };
        let bar = CreateRoundRectRgn(0, offset(), width + 1, bottom + 1, radius, radius);
        if menu.height > 0 {
            let left = if menu.right {
                width - frame::pixels(h, 288)
            } else {
                frame::pixels(h, 16)
            };
            let y = if menu.below {
                bottom + frame::pixels(h, 8)
            } else {
                0
            };
            let w = frame::pixels(h, if menu.right { 240 } else { 272 });
            let popup = CreateRoundRectRgn(
                left,
                y,
                left + w + 1,
                y + menu.height - frame::pixels(h, 8) + 1,
                radius,
                radius,
            );
            CombineRgn(bar, bar, popup, RGN_OR);
            DeleteObject(popup);
        }
        bar
    }
}
