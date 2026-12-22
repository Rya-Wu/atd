use super::*;

// The WebView covers the client area. Use the edge at pointer-down, since the
// cursor may already have moved away when the queued message reaches the host.
pub(super) fn begin(h: HWND, direction: &str) {
    let hit = match direction {
        "n" => HTTOP,
        "s" => HTBOTTOM,
        "w" => HTLEFT,
        "e" => HTRIGHT,
        "nw" => HTTOPLEFT,
        "ne" => HTTOPRIGHT,
        "sw" => HTBOTTOMLEFT,
        "se" => HTBOTTOMRIGHT,
        _ => return,
    };
    // SAFETY: forward only a fixed non-client hit on our visible, resizable window.
    unsafe {
        if frame::launcher() || !frame::visible(h) || IsZoomed(h) != 0 {
            return;
        }
        ReleaseCapture();
        PostMessageW(h, WM_NCLBUTTONDOWN, hit as usize, GetMessagePos() as isize);
    }
}
