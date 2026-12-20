use super::*;
use std::cell::Cell;

thread_local! {
    static INITIAL:Cell<Option<RECT>>=const { Cell::new(None) };
}

pub(super) fn begin(h: HWND) {
    let mut rect = RECT::default();
    // SAFETY: the sizing loop owns a live top-level window on this STA.
    INITIAL.set((unsafe { GetWindowRect(h, &mut rect) } != 0).then_some(rect));
}

pub(super) fn corner(h: HWND, edge: u32, proposed: &mut RECT) {
    let Some(start) = INITIAL.get() else { return };
    let (left, top) = match edge {
        WMSZ_TOPLEFT => (true, true),
        WMSZ_TOPRIGHT => (false, true),
        WMSZ_BOTTOMLEFT => (true, false),
        WMSZ_BOTTOMRIGHT => (false, false),
        _ => return,
    };
    let x = if left {
        start.right - proposed.left
    } else {
        proposed.right - start.left
    };
    let y = if top {
        start.bottom - proposed.top
    } else {
        proposed.bottom - start.top
    };
    let mut limits = MINMAXINFO::default();
    frame::limits(h, &mut limits);
    let Some((w, h)) = fit(
        (start.right - start.left, start.bottom - start.top),
        (x, y),
        (limits.ptMinTrackSize.x, limits.ptMinTrackSize.y),
        (limits.ptMaxSize.x, limits.ptMaxSize.y),
    ) else {
        return;
    };
    // Anchor the diagonally opposite corner, even after the minimum clamp.
    *proposed = RECT {
        left: if left { start.right - w } else { start.left },
        right: if left { start.right } else { start.left + w },
        top: if top { start.bottom - h } else { start.top },
        bottom: if top { start.bottom } else { start.top + h },
    };
}

fn fit(
    start: (i32, i32),
    size: (i32, i32),
    min: (i32, i32),
    max: (i32, i32),
) -> Option<(i32, i32)> {
    if start.0 <= 0 || start.1 <= 0 {
        return None;
    }
    let (w, h) = (f64::from(start.0), f64::from(start.1));
    let low = (f64::from(min.0) / w).max(f64::from(min.1) / h);
    let high = (f64::from(max.0) / w).min(f64::from(max.1) / h).max(low);
    // Project the moving pointer onto the original diagonal. Using the initial
    // size avoids accumulating aspect-ratio drift from intermediate rounding.
    let scale =
        ((w * f64::from(size.0) + h * f64::from(size.1)) / (w * w + h * h)).clamp(low, high);
    Some(((w * scale).round() as i32, (h * scale).round() as i32))
}
