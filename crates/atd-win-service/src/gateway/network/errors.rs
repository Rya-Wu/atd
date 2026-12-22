use super::Result;
use std::io;
use windows_sys::Win32::Networking::WinHttp::*;

pub(super) fn check(ok: i32, mcp: bool) -> Result<()> {
    if ok != 0 {
        return Ok(());
    }
    let code = io::Error::last_os_error()
        .raw_os_error()
        .unwrap_or_default();
    if mcp {
        let cause = match code as u32 {
            ERROR_WINHTTP_TIMEOUT => "连接超时，请检查服务是否可用",
            ERROR_WINHTTP_NAME_NOT_RESOLVED => "无法解析域名，请检查地址和 DNS",
            ERROR_WINHTTP_CANNOT_CONNECT => "无法连接，请检查服务是否启动、地址、端口和网络设置",
            ERROR_WINHTTP_CONNECTION_ERROR => "连接中断，请检查网络及 HTTP/HTTPS 协议",
            ERROR_WINHTTP_SECURE_FAILURE => "TLS 验证失败，请检查主机名和证书",
            _ => "连接失败，请检查地址和网络",
        };
        return Err(format!("MCP {cause}（WinHTTP {code}）"));
    }
    Err(match code as u32 {
        ERROR_WINHTTP_TIMEOUT => "连接超时，请检查网关地址和网络。".into(),
        ERROR_WINHTTP_NAME_NOT_RESOLVED => {
            "无法解析网关域名，请检查地址、DNS 或公司内网连接。".into()
        }
        ERROR_WINHTTP_CANNOT_CONNECT => {
            "无法直连网关，请检查服务、端口和网络。当前连接不使用系统代理。".into()
        }
        ERROR_WINHTTP_CONNECTION_ERROR => "与网关的连接已中断，请检查网络后重试。".into(),
        ERROR_WINHTTP_SECURE_FAILURE => {
            "Gateway TLS verification failed. Check the hostname and Windows CA store.".into()
        }
        _ => format!("无法连接网关，请检查地址和网络。WinHTTP 错误 {code}"),
    })
}
