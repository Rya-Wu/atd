use super::{Result, error, process};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::windows::io::AsRawHandle,
    process::{ChildStdin, ChildStdout, Stdio},
    sync::mpsc,
    time::Duration,
};
use windows_sys::Win32::System::JobObjects::*;

struct Session {
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Session {
    fn write(&mut self, message: &Value) -> Result<()> {
        writeln!(self.input, "{message}")
            .and_then(|_| self.input.flush())
            .map_err(|_| "MCP 进程已关闭输入，请检查启动命令和参数".into())
    }

    fn request(&mut self, message: Value) -> Result<Value> {
        const LIMIT: usize = 512 * 1024;
        self.write(&message)?;
        let Some(id) = message.get("id") else {
            return Ok(Value::Null);
        };
        for _ in 0..128 {
            let mut line = String::new();
            let n = self
                .output
                .by_ref()
                .take((LIMIT + 1) as u64)
                .read_line(&mut line)
                .map_err(error)?;
            if n == 0 {
                return Err("MCP 进程已退出，请检查命令、参数、工作目录和运行环境".into());
            }
            if n > LIMIT {
                return Err("MCP 响应超过 512 KiB".into());
            }
            if line.trim().is_empty() {
                continue;
            }
            let value: Value = serde_json::from_str(&line)
                .map_err(|_| "MCP 标准输出必须为逐行 JSON-RPC，请将日志写入标准错误")?;
            if value["jsonrpc"] != "2.0" {
                return Err("MCP 返回了无效的 JSON-RPC 消息".into());
            }
            // Requests from the server use a separate ID namespace. They can
            // legally reuse our pending id, even during tools/list.
            if let Some(method) = value.get("method") {
                if let Some(server_id) = value.get("id") {
                    let reply = if method == "ping" {
                        json!({"jsonrpc":"2.0","id":server_id,"result":{}})
                    } else {
                        json!({"jsonrpc":"2.0","id":server_id,"error":{"code":-32601,"message":"Method not found"}})
                    };
                    self.write(&reply)?;
                }
                continue;
            }
            if value.get("id") != Some(id) {
                continue;
            }
            if let Some(err) = value.get("error") {
                return Err(format!(
                    "MCP 请求失败（{}，错误码 {}）",
                    message["method"],
                    err["code"].as_i64().unwrap_or(-1)
                ));
            }
            return value
                .get("result")
                .cloned()
                .ok_or_else(|| "MCP 未返回结果".into());
        }
        Err("MCP 通知过多，未收到对应结果".into())
    }

    fn initialize(&mut self) -> Result<()> {
        let init = self.request(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"Piu","version":env!("CARGO_PKG_VERSION")}}}))?;
        if !matches!(
            init["protocolVersion"].as_str(),
            Some("2025-11-25" | "2025-06-18" | "2025-03-26" | "2024-11-05")
        ) {
            return Err("MCP 协议版本不兼容".into());
        }
        if !init["capabilities"]["tools"].is_object() {
            return Err("此 MCP 服务未声明工具".into());
        }
        self.request(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))?;
        Ok(())
    }
}

// Keep one initialized channel through all pages of discovery or one call.
// Closing the nested job also stops descendants spawned by launchers like npx.
pub(super) fn run<T: Send + 'static>(
    mut plan: process::Plan,
    operation: impl FnOnce(&mut dyn FnMut(Value) -> Result<Value>) -> Result<T> + Send + 'static,
) -> Result<T> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    let job = process::job(&limits).map_err(error)?;
    let mut child = plan
        .command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("无法启动 MCP 程序（{e}）"))?;
    // SAFETY: both handles remain live. Send no request until assignment succeeds.
    if unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) } == 0 {
        let cause = std::io::Error::last_os_error();
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("无法管理 MCP 进程（{cause}）"));
    }
    let input = child.stdin.take().ok_or("MCP 标准输入不可用")?;
    let output = BufReader::new(child.stdout.take().ok_or("MCP 标准输出不可用")?);
    let (tx, rx) = mpsc::sync_channel(1);
    let worker = std::thread::Builder::new()
        .spawn(move || {
            let mut session = Session { input, output };
            let result = session
                .initialize()
                .and_then(|_| operation(&mut |msg| session.request(msg)));
            let _ = tx.send(result);
        })
        .map_err(error)?;
    let result = rx.recv_timeout(Duration::from_secs(90));
    drop(job);
    let _ = child.wait();
    // A launcher may have passed a pipe to an early descendant. Never
    // extend a timeout by waiting for that inherited pipe to close.
    if result.is_ok() {
        let _ = worker.join();
    }
    result.map_err(|_| "MCP 超时或连接中断，请检查服务和已发生的操作".to_owned())?
}
