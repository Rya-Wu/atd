use super::{Profile, Result, network, vault};
use atd_win_contracts::Id;
use serde_json::{Value, json};
use std::ffi::c_void;
use windows_sys::{Win32::Networking::WinHttp::*, core::w};

const FEISHU: &str = "https://open.feishu.cn/open-apis";

fn profile(base: &str) -> Profile {
    Profile {
        base_url: base.to_owned(),
        allow_public: true,
        timeout_ms: 15000,
        ..Profile::default()
    }
}

// Checking availability must not send a discovery request or resolve a hostname.
pub(crate) fn public_tool_allowed(dir: &std::path::Path, url: &str) -> Result<bool> {
    let state = super::load(dir)?;
    Ok(!state.config.local_only
        && state.config.active()?.allow_public
        && super::check_policy(&profile(url), false).is_ok())
}

fn feishu_target(id: Id) -> Vec<u16> {
    format!("AtdWin/Feishu/{id}")
        .encode_utf16()
        .chain([0])
        .collect()
}

// Keep app secrets separate from model credentials. A different chat or app
// must go through a new confirmation, even if a stored rule was edited on disk.
fn binding(app: &str, chat: &str, mentions_only: bool) -> Profile {
    profile(&format!("{FEISHU}/{app}/{chat}/{mentions_only}"))
}
pub(crate) fn authorize(
    id: Id,
    app: &str,
    chat: &str,
    mentions_only: bool,
    key: &str,
) -> Result<()> {
    if !vault::valid(key) || key.len() > 256 {
        return Err("请检查飞书应用密钥".into());
    }
    // Check the app secret before replacing a working rule. Message access
    // starts at activation, never during preview or authentication.
    let token = tenant_token(app, key)?;
    if mentions_only {
        bot_id(&token)?;
    }
    vault::write_credential(&binding(app, chat, mentions_only), feishu_target(id), key)
}
pub(crate) fn revoke(id: Id) -> Result<()> {
    vault::remove_credential(feishu_target(id))
}

fn feishu(route: &str, token: Option<&str>, body: &[u8]) -> Result<Value> {
    let mut bytes = Vec::new();
    network::request(&profile(FEISHU), false, token, route, body, |data| {
        bytes.extend_from_slice(data);
        Ok(())
    })?;
    let response: Value = serde_json::from_slice(&bytes).map_err(|_| "飞书响应格式无效")?;
    if response["code"] != 0 {
        return Err(format!(
            "飞书请求失败（{}），请检查凭证、读取权限及群成员身份",
            response["code"].as_i64().unwrap_or(-1)
        ));
    }
    Ok(response)
}

pub(crate) fn token(id: Id, app: &str, chat: &str, mentions_only: bool) -> Result<String> {
    let secret = vault::read_credential(&binding(app, chat, mentions_only), feishu_target(id))
        .map_err(|_| "请编辑并重新授权飞书自动化")?;
    tenant_token(app, &secret)
}

pub(crate) fn bot_id(token: &str) -> Result<String> {
    feishu("bot/v3/info", Some(token), &[])?["bot"]["open_id"]
        .as_str()
        .filter(|v| v.starts_with("ou_") && v.len() <= 128)
        .map(str::to_owned)
        .ok_or_else(|| "无法获取飞书机器人身份，请检查应用机器人能力".into())
}

fn tenant_token(app: &str, secret: &str) -> Result<String> {
    let body = json!({"app_id":app,"app_secret":secret}).to_string();
    let data = feishu(
        "auth/v3/tenant_access_token/internal",
        None,
        body.as_bytes(),
    )?;
    data["tenant_access_token"]
        .as_str()
        .filter(|v| vault::valid(v))
        .map(str::to_owned)
        .ok_or_else(|| "飞书未返回访问令牌".into())
}

pub(crate) fn send_text(token: &str, chat: &str, text: &str, uuid: &str) -> Result<String> {
    let payload=json!({"receive_id":chat,"msg_type":"text","content":json!({"text":text}).to_string(),"uuid":uuid}).to_string();
    let response = feishu(
        "im/v1/messages?receive_id_type=chat_id",
        Some(token),
        payload.as_bytes(),
    )?;
    response["data"]["message_id"]
        .as_str()
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "飞书未返回消息 ID，请确认发送结果".into())
}

pub(crate) fn history(chat: &str, token: &str, start: u64, end: u64, page: &str) -> Result<Value> {
    let mut route = format!(
        "im/v1/messages?container_id_type=chat&container_id={chat}&start_time={start}&end_time={end}&sort_type=ByCreateTimeAsc&page_size=50"
    );
    if !page.is_empty() {
        use std::fmt::Write;
        route.push_str("&page_token=");
        for byte in page.bytes() {
            let _ = write!(route, "%{byte:02X}");
        }
    }
    Ok(feishu(&route, Some(token), &[])?["data"].take())
}

pub(crate) struct Mcp {
    profile: Profile,
    session: Option<String>,
    version: Option<String>,
}

// A stateful MCP server may leave its SSE transport open after returning an
// answer. Complete on the matching RPC event, independently of HTTP chunking.
#[derive(Default)]
struct Events {
    offset: usize,
    data: Vec<u8>,
}

impl Events {
    fn response(&mut self, bytes: &[u8], id: &Value) -> Option<Value> {
        while let Some(n) = bytes[self.offset..].iter().position(|b| *b == b'\n') {
            let line = &bytes[self.offset..self.offset + n];
            self.offset += n + 1;
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            if line.is_empty() {
                let msg = serde_json::from_slice::<Value>(&self.data);
                self.data.clear();
                if let Ok(msg) = msg
                    && msg.get("id") == Some(id)
                {
                    return Some(msg);
                }
            } else if let Some(data) = line.strip_prefix(b"data:") {
                self.data.extend_from_slice(data);
                self.data.push(b'\n');
            }
        }
        None
    }
}

impl Mcp {
    pub(super) fn headers(&self, headers: &mut String) {
        headers.push_str("Accept: application/json, text/event-stream\r\n");
        if let Some(version) = &self.version {
            headers.push_str(&format!("MCP-Protocol-Version: {version}\r\n"));
        }
        if let Some(session) = &self.session {
            headers.push_str(&format!("Mcp-Session-Id: {session}\r\n"));
        }
    }

    pub(super) fn capture(&mut self, request: *mut c_void) -> Result<()> {
        if self.version.is_some() {
            return Ok(());
        }
        let mut buf = [0u16; 2048];
        let mut size = size_of_val(&buf) as u32;
        // SAFETY: the synchronous request handle is live and buf has size bytes.
        if unsafe {
            WinHttpQueryHeaders(
                request,
                WINHTTP_QUERY_CUSTOM,
                w!("Mcp-Session-Id"),
                buf.as_mut_ptr().cast(),
                &mut size,
                std::ptr::null_mut(),
            )
        } == 0
        {
            if std::io::Error::last_os_error().raw_os_error()
                == Some(ERROR_WINHTTP_HEADER_NOT_FOUND as i32)
            {
                return Ok(());
            }
            return Err("无法读取 MCP 会话标识".into());
        }
        let id =
            String::from_utf16(&buf[..size as usize / 2]).map_err(|_| "无效的 MCP 会话标识")?;
        if !vault::valid(&id) {
            return Err("无效的 MCP 会话标识".into());
        }
        self.session = Some(id);
        Ok(())
    }

    pub(crate) fn connect(url: &str) -> Result<Self> {
        if !url.starts_with("https://") && !url.starts_with("http://") {
            return Err("MCP 远程连接仅支持 HTTP 或 HTTPS".into());
        }
        let mut client = Self {
            profile: profile(url),
            session: None,
            version: None,
        };
        let init=client.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"Piu","version":env!("CARGO_PKG_VERSION")}}}))?;
        let version = init["protocolVersion"]
            .as_str()
            .filter(|s| matches!(*s, "2025-06-18" | "2025-11-25"))
            .ok_or("MCP 协议版本不兼容")?;
        if !init["capabilities"]["tools"].is_object() {
            return Err("此 MCP 服务未声明工具".into());
        }
        client.version = Some(version.to_owned());
        client.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))?;
        Ok(client)
    }

    pub(crate) fn send(&mut self, request: Value) -> Result<Value> {
        let data = request.to_string();
        let mut bytes = Vec::new();
        let mut events = Events::default();
        let mut result = None;
        network::round_trip(
            &self.profile.clone(),
            false,
            None,
            "",
            data.as_bytes(),
            Some(self),
            |chunk| {
                if bytes.len() + chunk.len() > 512 * 1024 {
                    return Err("MCP 响应超过 512 KiB".into());
                }
                bytes.extend_from_slice(chunk);
                if let Some(id) = request.get("id")
                    && chunk.contains(&b'\n')
                {
                    result = events.response(&bytes, id);
                }
                Ok(result.is_none())
            },
        )?;
        let Some(id) = request.get("id") else {
            return Ok(Value::Null);
        };
        let reply: Value = match result {
            Some(value) => value,
            None => {
                serde_json::from_slice(&bytes).map_err(|_| "MCP 未返回对应的 JSON 或 SSE 消息")?
            }
        };
        if reply["jsonrpc"] != "2.0" || reply.get("id") != Some(id) || reply.get("error").is_some()
        {
            return Err("MCP 请求失败，请检查服务与工具参数".into());
        }
        reply
            .get("result")
            .cloned()
            .ok_or_else(|| "MCP 未返回结果".into())
    }
}
