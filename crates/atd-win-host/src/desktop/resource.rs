use super::*;
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::Foundation::E_OUTOFMEMORY,
    Win32::UI::Shell::SHCreateMemStream,
    core::{PWSTR, w},
};

pub const URL: &str = "https://atd.invalid/index.html";
const HEADERS: windows::core::PCWSTR = w!(
    "Content-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff"
);
const HTML: &[u8] = include_bytes!("../../../../apps/windows/ui/workbench.html");

pub fn register(
    view: &ICoreWebView2,
    env: ICoreWebView2Environment,
    h: HWND,
) -> windows::core::Result<()> {
    // SAFETY: WebView2 owns the handlers on the controller's STA. Only the exact
    // packaged page can get a response. No filesystem mapping or gateway access.
    unsafe {
        let mut token = 0;
        view.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
        view.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                if let Some(a) = args {
                    let mut uri = PWSTR::null();
                    a.Request()?.Uri(&mut uri)?;
                    let response = if CoTaskMemPWSTR::from(uri).to_string() == URL {
                        let stream = SHCreateMemStream(Some(HTML)).ok_or(E_OUTOFMEMORY)?;
                        env.CreateWebResourceResponse(&stream, 200, w!("OK"), HEADERS)?
                    } else {
                        env.CreateWebResourceResponse(None, 403, w!("Forbidden"), w!(""))?
                    };
                    a.SetResponse(&response)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        view.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                if let Some(a) = args {
                    let mut ok = windows::core::BOOL::default();
                    a.IsSuccess(&mut ok)?;
                    if !ok.as_bool() {
                        let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                        a.WebErrorStatus(&mut status)?;
                        PostMessageW(h, web::FAILED, status.0 as usize, 0);
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        Ok(())
    }
}
