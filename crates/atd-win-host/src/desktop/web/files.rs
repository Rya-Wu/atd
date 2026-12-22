//! Resolve only WebView2's File objects, never paths supplied as message text.
use super::*;
use windows::core::Interface;

pub(super) fn paths(args: &ICoreWebView2WebMessageReceivedEventArgs) -> Option<Vec<String>> {
    let args = args
        .cast::<ICoreWebView2WebMessageReceivedEventArgs2>()
        .ok()?;
    // SAFETY: called synchronously on the WebView STA. Copy each COM-owned
    // string before the event ends and release it with CoTaskMemFree.
    unsafe {
        let objects = args.AdditionalObjects().ok()?;
        let mut count = 0;
        objects.Count(&mut count).ok()?;
        let mut paths = Vec::new();
        let mut bytes = 0;
        for i in 0..count {
            let file = objects
                .GetValueAtIndex(i)
                .ok()?
                .cast::<ICoreWebView2File>()
                .ok()?;
            let mut raw = PWSTR::null();
            file.Path(&mut raw).ok()?;
            let path = CoTaskMemPWSTR::from(raw).to_string();
            bytes += path.len();
            if bytes > atd_win_contracts::MAX_PAYLOAD || !std::path::Path::new(&path).is_absolute()
            {
                return None;
            }
            paths.push(path);
        }
        Some(paths)
    }
}
