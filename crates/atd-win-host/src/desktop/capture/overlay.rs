use super::*;
use std::cell::Cell;
mod buffer;
use windows_sys::Win32::Graphics::Dwm::DwmFlush;

const NAME: *const u16 = w!("Atd.Snip");
const ABORT: u32 = WM_APP + 1;
// The key is used only for the transparent interior, never as a visible color.
const CLEAR: u32 = 0x00ff00ff;

#[derive(Clone, Copy)]
enum Gesture {
    Ready,
    Drag { anchor: POINT, pointer: POINT },
}

impl Gesture {
    fn bounds(self) -> Option<RECT> {
        let Self::Drag { anchor, pointer } = self else {
            return None;
        };
        Some(RECT {
            left: anchor.x.min(pointer.x),
            top: anchor.y.min(pointer.y),
            right: anchor.x.max(pointer.x),
            bottom: anchor.y.max(pointer.y),
        })
    }
}

thread_local! {
    // Painting may reenter the window procedure while the modal loop owns input.
    static GESTURE: Cell<Gesture> = const { Cell::new(Gesture::Ready) };
}

pub fn select() -> io::Result<Option<RECT>> {
    // SAFETY: the class and temporary popup are owned by this UI thread. No
    // desktop pixels are copied until the user commits the selection.
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: GetModuleHandleW(null()),
            hCursor: LoadCursorW(null_mut(), IDC_CROSS),
            lpszClassName: NAME,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(io::Error::last_os_error());
        }
        GESTURE.set(Gesture::Ready);
        let h = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            NAME,
            w!("Piu"),
            WS_POPUP,
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
            null_mut(),
            null_mut(),
            class.hInstance,
            null(),
        );
        let result = if h.is_null()
            || SetLayeredWindowAttributes(h, CLEAR, 136, LWA_ALPHA | LWA_COLORKEY) == 0
        {
            Err(io::Error::last_os_error())
        } else {
            buffer::start(h);
            ShowWindow(h, SW_SHOW);
            SetForegroundWindow(h);
            SetFocus(h);
            SetCursor(class.hCursor);
            UpdateWindow(h);
            track(h)
        };
        if !h.is_null() {
            if GetCapture() == h {
                ReleaseCapture();
            }
            buffer::end();
            DestroyWindow(h);
        }
        UnregisterClassW(NAME, class.hInstance);
        DwmFlush();
        result
    }
}

unsafe extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: the OS supplies callback arguments for this window. Cancellation
    // can arrive synchronously, so wake the filtered GetMessage loop.
    unsafe {
        match m {
            WM_NCHITTEST => return HTCLIENT as isize,
            WM_MOUSEACTIVATE => return MA_ACTIVATE as isize,
            // An Alt release must not enter the system menu and cancel a drag.
            WM_SYSKEYUP if w == VK_MENU as usize => return 0,
            WM_SYSCOMMAND if w as u32 & 0xfff0 == SC_KEYMENU => return 0,
            WM_PAINT => paint(h),
            WM_ERASEBKGND => return 1,
            WM_CLOSE | WM_CANCELMODE | WM_CAPTURECHANGED | WM_DISPLAYCHANGE => {
                PostMessageW(h, ABORT, 0, 0);
            }
            WM_ACTIVATE if w as u16 == WA_INACTIVE as u16 => {
                PostMessageW(h, ABORT, 0, 0);
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
        0
    }
}

fn track(h: HWND) -> io::Result<Option<RECT>> {
    // SAFETY: dispatch only this popup's messages. Host replies, tray and
    // hotkey events stay queued for the outer loop. MSG.pt is signed and
    // screen-relative, unlike the packed 16-bit client coordinates in lParam.
    unsafe {
        let mut msg = MSG::default();
        loop {
            match GetMessageW(&mut msg, h, 0, 0) {
                -1 => return Err(io::Error::last_os_error()),
                0 => {
                    PostQuitMessage(msg.wParam as i32);
                    return Ok(None);
                }
                _ => {}
            }
            match msg.message {
                WM_RBUTTONDOWN | ABORT => return Ok(None),
                WM_KEYDOWN | WM_SYSKEYDOWN if msg.wParam == VK_ESCAPE as usize => return Ok(None),
                WM_LBUTTONDOWN => {
                    SetCapture(h);
                    if GetCapture() != h {
                        return Err(io::Error::other(tr(
                            "Cannot start selection",
                            "无法开始拖选",
                        )));
                    }
                    GESTURE.set(Gesture::Drag {
                        anchor: msg.pt,
                        pointer: msg.pt,
                    });
                }
                WM_MOUSEMOVE | WM_LBUTTONUP => {
                    let Gesture::Drag { anchor, .. } = GESTURE.get() else {
                        continue;
                    };
                    if GetCapture() != h {
                        return Ok(None);
                    }
                    let drag = Gesture::Drag {
                        anchor,
                        pointer: msg.pt,
                    };
                    if msg.message == WM_LBUTTONUP {
                        return Ok(drag.bounds());
                    }
                    GESTURE.set(drag);
                }
                _ => {
                    DispatchMessageW(&msg);
                    continue;
                }
            }
            InvalidateRect(h, null(), 0);
        }
    }
}

fn paint(h: HWND) {
    // SAFETY: only called for WM_PAINT. The DC is clipped to this popup.
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        let mut window = RECT::default();
        GetWindowRect(h, &mut window);
        buffer::paint(dc, &ps.rcPaint, |target| {
            draw(h, target, window, &ps.rcPaint)
        });
        EndPaint(h, &ps);
    }
}

fn draw(h: HWND, dc: HDC, window: RECT, dirty: &RECT) {
    // SAFETY: the selected buffer and all GDI calls are confined to WM_PAINT.
    unsafe {
        let stroke = (GetDpiForWindow(h) as i32 / 48).max(1);
        let gesture = GESTURE.get();
        if let Some(mut r) = gesture.bounds() {
            let size = format!("{} × {} px", r.right - r.left, r.bottom - r.top);
            let point = POINT {
                x: r.right,
                y: r.top,
            };
            OffsetRect(&mut r, -window.left, -window.top);
            // Fill only outside the cutout, including in the allocation-failure
            // path. The selection interior must never be temporarily black.
            let state = SaveDC(dc);
            if state != 0 {
                ExcludeClipRect(dc, r.left, r.top, r.right, r.bottom);
                FillRect(dc, dirty, GetStockObject(BLACK_BRUSH));
                RestoreDC(dc, state);
            }
            SetDCBrushColor(dc, CLEAR);
            FillRect(dc, &r, GetStockObject(DC_BRUSH));
            for _ in 0..stroke {
                InflateRect(&mut r, 1, 1);
                FrameRect(dc, &r, GetStockObject(WHITE_BRUSH));
            }
            label(dc, window, point, &size);
        } else {
            FillRect(dc, dirty, GetStockObject(BLACK_BRUSH));
        }
    }
}

fn label(dc: HDC, window: RECT, pointer: POINT, text: &str) {
    // SAFETY: use the system's message font and monitor bounds for the hint.
    unsafe {
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let handle = MonitorFromPoint(pointer, MONITOR_DEFAULTTONEAREST);
        if GetMonitorInfoW(handle, &mut monitor) == 0 {
            return;
        }
        let bounds = monitor.rcMonitor;
        let mut metrics = NONCLIENTMETRICSW {
            cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
            ..Default::default()
        };
        let mut dpi = 96;
        let mut vertical = 96;
        GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical);
        let font = if SystemParametersInfoForDpi(
            SPI_GETNONCLIENTMETRICS,
            metrics.cbSize,
            (&raw mut metrics).cast(),
            0,
            dpi,
        ) != 0
        {
            CreateFontIndirectW(&metrics.lfMessageFont)
        } else {
            null_mut()
        };
        let old = SelectObject(
            dc,
            if font.is_null() {
                GetStockObject(DEFAULT_GUI_FONT)
            } else {
                font
            },
        );
        let text = wide(text);
        let mut r = RECT::default();
        DrawTextW(dc, text.as_ptr(), -1, &mut r, DT_CALCRECT | DT_SINGLELINE);
        let gap = (dpi as i32 / 8).max(8);
        let width = r.right + gap * 2;
        let height = r.bottom + gap;
        let x = (pointer.x - width)
            .max(bounds.left)
            .min(bounds.right - width);
        let y = if pointer.y - height - gap >= bounds.top {
            pointer.y - height - gap
        } else {
            pointer.y + gap
        };
        let mut label = RECT {
            left: x - window.left,
            top: y - window.top,
            right: x - window.left + width,
            bottom: y - window.top + height,
        };
        FillRect(dc, &label, GetStockObject(BLACK_BRUSH));
        SetTextColor(dc, 0xffffff);
        SetBkMode(dc, TRANSPARENT as i32);
        DrawTextW(
            dc,
            text.as_ptr(),
            -1,
            &mut label,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        SelectObject(dc, old);
        if !font.is_null() {
            DeleteObject(font);
        }
    }
}
