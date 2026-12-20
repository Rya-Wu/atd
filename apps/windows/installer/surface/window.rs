use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller;
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Dwm::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::GetDpiForSystem, WindowsAndMessaging::*},
    },
    core::w,
};

thread_local! {
 pub static ACTION:Cell<i32>=const{Cell::new(0)};
 pub static BUSY:Cell<bool>=const{Cell::new(false)};
 pub static CONTROLLER:RefCell<Option<ICoreWebView2Controller>>=const{RefCell::new(None)};
}

pub fn resize(h: HWND) {
    CONTROLLER.with(|slot| {
        let controller = slot.borrow().clone();
        if let Some(c) = controller {
            // SAFETY: the setup STA owns both the live window and controller.
            unsafe {
                let mut rect = RECT::default();
                GetClientRect(h, &mut rect);
                let _ = c.SetBounds(windows::Win32::Foundation::RECT {
                    left: 0,
                    top: 0,
                    right: rect.right,
                    bottom: rect.bottom,
                });
            }
        }
    })
}

unsafe extern "system" fn proc(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    // SAFETY: Windows delivers the matching arguments to this registered window procedure.
    unsafe {
        match msg {
            WM_CLOSE => {
                if !BUSY.get() {
                    ACTION.set(2)
                }
                0
            }
            WM_TIMER if w == 42 => {
                ACTION.set(2);
                0
            }
            WM_SIZE if w != SIZE_MINIMIZED as usize => {
                resize(h);
                0
            }
            WM_MOVE => {
                CONTROLLER.with(|slot| {
                    let c = slot.borrow().clone();
                    if let Some(c) = c {
                        let _ = c.NotifyParentWindowPositionChanged();
                    }
                });
                0
            }
            WM_DPICHANGED => {
                let r = &*(l as *const RECT);
                SetWindowPos(
                    h,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                0
            }
            _ => DefWindowProcW(h, msg, w, l),
        }
    }
}
pub struct Window(pub HWND);
impl Window {
    pub fn new() -> std::io::Result<Self> {
        // SAFETY: class resources are static and the window is owned by this thread until Drop.
        unsafe {
            let module = GetModuleHandleW(null());
            let class = w!("AtdSetup");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: module,
                hIcon: LoadIconW(module, 101usize as _),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                lpszClassName: class,
                ..Default::default()
            };
            RegisterClassW(&wc);
            let dpi = GetDpiForSystem() as i32;
            let mut area = RECT::default();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
            let width = (652 * dpi / 96).min(area.right - area.left);
            let height = (476 * dpi / 96).min(area.bottom - area.top);
            let h = CreateWindowExW(
                0,
                class,
                w!("Atd"),
                WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU,
                (area.left + area.right - width) / 2,
                (area.top + area.bottom - height) / 2,
                width,
                height,
                null_mut(),
                null_mut(),
                module,
                null(),
            );
            if h.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            let corner = DWMWCP_ROUND;
            DwmSetWindowAttribute(
                h,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&corner as *const i32).cast(),
                4,
            );
            Ok(Self(h))
        }
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: close the child before releasing its parent on the owning STA.
        unsafe {
            let old = CONTROLLER.with(|slot| slot.take());
            if let Some(c) = old {
                let _ = c.Close();
            }
            DestroyWindow(self.0);
        }
    }
}
pub fn pump() {
    // SAFETY: the initialized MSG is used only on successful retrieval on this STA.
    unsafe {
        let mut msg = MSG::default();
        if GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        } else {
            ACTION.set(2)
        }
    }
}
