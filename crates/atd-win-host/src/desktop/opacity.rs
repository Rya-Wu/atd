use super::*;
use windows_sys::Win32::System::Registry::*;

const MAX: u32 = 204;
const NAME: *const u16 = w!("Transparency");

pub(super) fn saved() -> u32 {
    let mut value = 0u32;
    // SAFETY: destination size matches REG_DWORD.
    unsafe {
        if RegGetValueW(
            HKEY_CURRENT_USER,
            tray::PREFS,
            NAME,
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut value).cast(),
            &mut 4,
        ) != 0
        {
            return 0;
        }
    }
    value.min(MAX)
}

fn update_surface(h: HWND, value: u32) -> bool {
    // The parent HWND composites the entire WebView and all its popup surfaces
    // once. Keep opaque rendering on the default path when the slider is at zero.
    // SAFETY: operations target only our own top-level window on its UI thread.
    unsafe {
        let style = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        if value == 0 && style & WS_EX_LAYERED == 0 {
            return true;
        }
        if style & WS_EX_LAYERED == 0 {
            SetWindowLongW(h, GWL_EXSTYLE, (style | WS_EX_LAYERED) as i32);
        }
        let applied =
            SetLayeredWindowAttributes(h, 0, (255 - value.min(MAX)) as u8, LWA_ALPHA) != 0;
        if !applied || value == 0 {
            SetWindowLongW(h, GWL_EXSTYLE, (style & !WS_EX_LAYERED) as i32);
            RedrawWindow(
                h,
                null(),
                null_mut(),
                RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
            );
        }
        applied
    }
}

pub(super) fn apply(app: &App, value: u32, commit: bool) {
    if !update_surface(app.h, value) {
        app.post(serde_json::json!({"type":"opacity","value":0,"unavailable":true}));
        return;
    }
    if !commit {
        return;
    }
    // SAFETY: RegSetKeyValueW copies exactly one DWORD during this call.
    if unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            tray::PREFS,
            NAME,
            REG_DWORD,
            (&raw const value).cast(),
            4,
        )
    } != 0
    {
        app.post(
            serde_json::json!({"type":"notice","text":"窗口透明度未能保存，当前设置仅本次有效。"}),
        );
    }
}
