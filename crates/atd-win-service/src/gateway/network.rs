//! Only remote MCP connections use system proxy settings. No automatic authentication,
//! cookies, redirect following or custom certificate validation callbacks.
use super::{Profile, Result};
use std::{
    ffi::c_void,
    net::{IpAddr, ToSocketAddrs},
    ptr::{null, null_mut},
};
use windows_sys::{Win32::Networking::WinHttp::*, core::w};

struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: each non-null WinHTTP handle has exactly one owner.
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

mod errors;

impl Handle {
    fn new(raw: *mut c_void, mcp: bool) -> Result<Self> {
        errors::check(i32::from(!raw.is_null()), mcp)?;
        Ok(Self(raw))
    }
}

fn wide(input: &str) -> Vec<u16> {
    input.encode_utf16().chain([0]).collect()
}

struct Endpoint {
    secure: bool,
    host: String,
    port: u16,
    path: String,
}

fn intranet(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v) => v.is_private(),
        IpAddr::V6(v) => v.is_unique_local(),
    }
}

fn endpoint(profile: &Profile, local: bool, resolve: bool) -> Result<Endpoint> {
    let base = &profile.base_url;
    if base.len() > 2048
        || !base.bytes().all(|b| b.is_ascii_graphic())
        || base.contains(['@', '%', '?', '#', '\\'])
    {
        return Err("Invalid gateway URL".into());
    }
    let input = wide(base);
    let mut parts = URL_COMPONENTS {
        dwStructSize: size_of::<URL_COMPONENTS>() as u32,
        dwHostNameLength: u32::MAX,
        dwUrlPathLength: u32::MAX,
        ..Default::default()
    };
    // SAFETY: the input stays alive while copying the parsed substrings.
    unsafe {
        errors::check(WinHttpCrackUrl(input.as_ptr(), 0, 0, &mut parts), false)?;
    }
    let copy = |ptr: *mut u16, n: u32| -> Result<String> {
        if n == 0 {
            return Ok(String::new());
        }
        if ptr.is_null() || n as usize >= input.len() {
            return Err("Invalid URL component".into());
        }
        // SAFETY: WinHttpCrackUrl returns a substring of input for each requested component.
        String::from_utf16(unsafe { std::slice::from_raw_parts(ptr, n as usize) })
            .map_err(|_| "Invalid URL".into())
    };
    let host = copy(parts.lpszHostName, parts.dwHostNameLength)?;
    let path = copy(parts.lpszUrlPath, parts.dwUrlPathLength)?;
    if host.is_empty()
        || parts.nPort == 0
        || path.split('/').any(|part| matches!(part, "." | ".."))
        || path.contains("//")
    {
        return Err("Invalid gateway host, port or path".into());
    }
    let secure = base.starts_with("https://");
    let host = if host.eq_ignore_ascii_case("localhost") {
        "127.0.0.1".to_owned()
    } else {
        host
    };
    let address = host.parse::<IpAddr>().ok();
    if !secure && !base.starts_with("http://") {
        return Err("Unsupported scheme".into());
    }
    if !address.is_some_and(|ip| ip.to_canonical().is_loopback()) {
        if local {
            return Err("当前仅允许本机网关，请检查连接设置".into());
        }
        if !profile.allow_public {
            if let Some(ip) = address {
                if !intranet(ip) {
                    return Err("该地址属于公网，请在模型设置中允许公网访问".into());
                }
            } else if resolve {
                let mut addresses = (host.as_str(), parts.nPort)
                    .to_socket_addrs()
                    .map_err(|_| "Gateway DNS lookup failed")?
                    .peekable();
                if addresses.peek().is_none() || !addresses.all(|a| intranet(a.ip())) {
                    return Err("该域名解析到公网，请在模型设置中允许公网访问".into());
                }
            }
        }
    }
    Ok(Endpoint {
        host,
        port: parts.nPort,
        secure,
        path,
    })
}

pub(super) fn validate(profile: &Profile, local: bool) -> Result<()> {
    endpoint(profile, local, false).map(drop)
}

pub(super) fn request(
    profile: &Profile,
    local: bool,
    supplied: Option<&str>,
    route: &str,
    body: &[u8],
    mut read: impl FnMut(&[u8]) -> Result<()>,
) -> Result<()> {
    round_trip(profile, local, supplied, route, body, None, |chunk| {
        read(chunk).map(|_| true)
    })
}

pub(super) fn round_trip(
    profile: &Profile,
    local: bool,
    supplied: Option<&str>,
    route: &str,
    body: &[u8],
    session: Option<&mut super::connectors::Mcp>,
    mut read: impl FnMut(&[u8]) -> Result<bool>,
) -> Result<()> {
    super::check_policy(profile, local)?;
    let endpoint = endpoint(profile, local, true)?;
    let mcp = session.is_some();
    let check = |ok| errors::check(ok, mcp);
    let handle = |raw| Handle::new(raw, mcp);
    let direct = endpoint
        .host
        .parse::<IpAddr>()
        .is_ok_and(|ip| ip.to_canonical().is_loopback() || intranet(ip) || ip.is_unspecified());
    let access = if mcp && !direct && endpoint.host.contains('.') {
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY
    } else {
        WINHTTP_ACCESS_TYPE_NO_PROXY
    };
    let mut headers = String::from("Content-Type: application/json\r\n");
    let secret = match supplied {
        Some(key) if super::vault::valid(key) => Some(key.to_owned()),
        Some(_) => return Err("请检查 API 密钥中是否有空格或无效字符".into()),
        None => super::vault::read(profile)?,
    };
    if let Some(secret) = secret {
        headers.push_str(&format!(
            "{}: {}{}\r\n",
            profile.auth_header, profile.auth_prefix, secret
        ));
    }
    if let Some(mcp) = &session {
        mcp.headers(&mut headers);
    }
    let headers = wide(&headers);
    let server = wide(&endpoint.host);
    let path = match (session.is_some(), endpoint.path.as_str()) {
        (true, "") => wide("/"),
        (true, path) => wide(path),
        (false, base) => wide(&format!("{}/{}", base.trim_end_matches('/'), route)),
    };
    let timeout = profile.timeout_ms as i32;
    let length = u32::try_from(body.len()).map_err(|_| "Request too large")?;
    // SAFETY: synchronous WinHTTP retains request body until ReceiveResponse.
    // Handles drop in reverse creation order. All wide strings are NUL terminated.
    unsafe {
        let transport = handle(WinHttpOpen(w!("AtdWin"), access, null(), null(), 0))?;
        check(WinHttpSetTimeouts(
            transport.0,
            timeout,
            timeout,
            timeout,
            timeout,
        ))?;
        let connection = handle(WinHttpConnect(
            transport.0,
            server.as_ptr(),
            endpoint.port,
            0,
        ))?;
        let request = handle(WinHttpOpenRequest(
            connection.0,
            if body.is_empty() {
                w!("GET")
            } else {
                w!("POST")
            },
            path.as_ptr(),
            null(),
            null(),
            null(),
            if endpoint.secure {
                WINHTTP_FLAG_SECURE
            } else {
                0
            },
        ))?;
        let disable =
            WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION;
        check(WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&raw const disable).cast(),
            4,
        ))?;
        check(WinHttpSendRequest(
            request.0,
            headers.as_ptr(),
            u32::MAX,
            body.as_ptr().cast(),
            length,
            length,
            0,
        ))?;
        check(WinHttpReceiveResponse(request.0, null_mut()))?;
        let mut status = 0u32;
        let mut size = 4;
        check(WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut status).cast(),
            &mut size,
            null_mut(),
        ))?;
        if !(200..300).contains(&status) {
            if matches!(status, 400 | 413 | 422)
                && route == "chat/completions"
                && let Some(reason) = rejection(&request)
            {
                return Err(reason.into());
            }
            if mcp {
                return Err(format!(
                    "MCP 服务返回 HTTP {status}，请检查服务地址、路径和访问权限"
                ));
            }
            let cause = match status {
                401 | 403 if route == "models" => "请检查 API 密钥和模型列表访问权限。",
                401 | 403 => "连接被拒绝，请检查 API 密钥和模型访问权限。",
                404 | 405 if route == "models" => {
                    "网关未提供 /models，请检查地址或手动填写模型 ID。"
                }
                404 => "未找到接口或模型，请检查网关地址和模型 ID。",
                429 => "请求受限，请检查模型额度或稍后重试。",
                300..=399 => "网关要求重定向，请直接填写最终接口地址。",
                500..=599 => "网关服务暂时不可用，请稍后重试。",
                _ => "网关未接受请求，请检查接口和模型设置。",
            };
            return Err(format!("{cause}（HTTP {status}）"));
        }
        if let Some(mcp) = session {
            mcp.capture(request.0)?;
        }
        let mut buffer = [0; 8192];
        let mut total = 0;
        loop {
            // A fixed-size ReadData can wait for the buffer to fill across
            // multiple SSE events. Read only what's ready, and let ReadData
            // (not QueryDataAvailable) confirm EOF.
            let mut capacity = buffer.len() as u32;
            if route == "chat/completions" {
                let mut available = 0;
                check(WinHttpQueryDataAvailable(request.0, &mut available))?;
                if available != 0 {
                    capacity = capacity.min(available);
                }
            }
            let mut count = 0;
            check(WinHttpReadData(
                request.0,
                buffer.as_mut_ptr().cast(),
                capacity,
                &mut count,
            ))?;
            if count == 0 {
                break;
            }
            total += count;
            if total > 8 * 1024 * 1024 {
                return Err("Gateway response limit exceeded".into());
            }
            if !read(&buffer[..count as usize])? {
                break;
            }
        }
    }
    Ok(())
}

use rejection::rejection_reason;
mod rejection;

// Admit a retry only for a structured provider rejection before the first delta.
// The error body can echo private prompts. Never forward it or add it to logs.
fn rejection(request: &Handle) -> Option<&'static str> {
    let mut buf = [0u8; 16384];
    let mut used = 0;
    while used < buf.len() {
        let mut n = 0;
        let remaining = &mut buf[used..];
        // SAFETY: the live request fills up to the remaining writable bytes.
        if unsafe {
            WinHttpReadData(
                request.0,
                remaining.as_mut_ptr().cast(),
                remaining.len() as u32,
                &mut n,
            )
        } == 0
        {
            return None;
        }
        if n == 0 {
            let doc = serde_json::from_slice::<serde_json::Value>(&buf[..used]).ok()?;
            return rejection_reason(&doc["error"]);
        }
        used += n as usize;
    }
    None
}
