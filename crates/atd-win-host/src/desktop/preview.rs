//! Explicit user navigation only. Remote markup never enters the privileged WebView as a page.
use super::*;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use windows::{
    Foundation::Uri,
    Storage::Streams::{Buffer, DataReader, InputStreamOptions},
    System::Launcher,
    Web::Http::{
        Filters::{HttpBaseProtocolFilter, HttpCookieUsageBehavior},
        HttpClient, HttpCompletionOption,
    },
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::HSTRING,
};

const LIMIT: u32 = 1024 * 1024;
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

fn load(url: &str, external: bool) -> Result<String, String> {
    let uri = Uri::CreateUri(&HSTRING::from(url)).map_err(|_| "网址无效")?;
    if !matches!(
        uri.SchemeName().ok().map(|v| v.to_string()).as_deref(),
        Some("http" | "https")
    ) || !uri.Host().is_ok_and(|v| !v.is_empty())
        || !uri.UserName().is_ok_and(|v| v.is_empty())
        || !uri.Password().is_ok_and(|v| v.is_empty())
    {
        return Err("仅支持普通 HTTP 或 HTTPS 网址".into());
    }
    if external {
        return Launcher::LaunchUriAsync(&uri)
            .and_then(|v| v.join())
            .ok()
            .filter(|ok| *ok)
            .map(|_| String::new())
            .ok_or_else(|| "浏览器打开失败".into());
    }
    fetch(&uri).map_err(|_| "无法预览此网页，请在浏览器中打开。".into())
}

fn fetch(uri: &Uri) -> windows::core::Result<String> {
    let filter = HttpBaseProtocolFilter::new()?;
    filter.SetAllowUI(false)?;
    filter.SetAllowAutoRedirect(false)?;
    filter.SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies)?;
    let client = HttpClient::Create(&filter)?;
    let response = client
        .GetWithOptionAsync(uri, HttpCompletionOption::ResponseHeadersRead)?
        .join()?;
    response.EnsureSuccessStatusCode()?;
    let headers = response.Headers()?;
    if headers.HasKey(&HSTRING::from("X-Frame-Options"))?
        || headers
            .Lookup(&HSTRING::from("Content-Security-Policy"))
            .is_ok_and(|policy| {
                policy
                    .to_string()
                    .to_ascii_lowercase()
                    .contains("frame-ancestors")
            })
    {
        return Err(windows::core::Error::empty());
    }
    let content = response.Content()?;
    let mime = content.Headers()?.ContentType()?.MediaType()?.to_string();
    if !mime.eq_ignore_ascii_case("text/html") {
        return Err(windows::core::Error::empty());
    }
    let stream = content.ReadAsInputStreamAsync()?.join()?;
    let buffer = Buffer::Create(LIMIT + 1)?;
    let data = stream
        .ReadAsync(&buffer, LIMIT + 1, InputStreamOptions::None)?
        .join()?;
    if data.Length()? > LIMIT {
        return Err(windows::core::Error::empty());
    }
    let mut bytes = vec![0; data.Length()? as usize];
    DataReader::FromBuffer(&data)?.ReadBytes(&mut bytes)?;
    String::from_utf8(bytes).map_err(|_| windows::core::Error::empty())
}

pub(super) fn request(app: &App, op: &str, v: &Value) {
    let Some(request) = v["request"].as_u64() else {
        return;
    };
    let url = v["text"].as_str().unwrap_or_default();
    if url.len() > 8192
        || ACTIVE
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                (n < 4).then_some(n + 1)
            })
            .is_err()
    {
        app.post(json!({"type":"query","request":request,"error":"暂时无法打开，请稍后重试。"}));
        return;
    }
    let sender = app.replies.clone();
    let window = app.h as usize;
    let external = op == "openWebsite";
    let url = url.to_owned();
    let job = std::thread::Builder::new().spawn(move || {
        // SAFETY: initialize and release WinRT on this dedicated worker.
        let result = unsafe {
            if RoInitialize(RO_INIT_MULTITHREADED).is_ok() {
                let result = load(&url, external);
                RoUninitialize();
                result
            } else {
                Err("无法初始化网页预览".into())
            }
        };
        ACTIVE.fetch_sub(1, Ordering::Relaxed);
        let reply = match result {
            Ok(info) => json!({"type":"query","request":request,"info":info}),
            Err(error) => json!({"type":"query","request":request,"error":error}),
        };
        if sender
            .send(Reply::Query(HSTRING::from(reply.to_string())))
            .is_ok()
        {
            // SAFETY: only wake the owning UI thread, without passing pointers.
            unsafe { PostMessageW(window as HWND, RESPONSE, 0, 0) };
        }
    });
    if job.is_err() {
        ACTIVE.fetch_sub(1, Ordering::Relaxed);
    }
}
