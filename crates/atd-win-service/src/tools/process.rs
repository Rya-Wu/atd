mod local;
mod shell;

use super::files::{Local, revision};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    ptr::null_mut,
    sync::mpsc,
    time::Duration,
};
use windows_sys::Win32::System::{
    JobObjects::IsProcessInJob, Registry::*, Threading::CREATE_NO_WINDOW,
    Threading::GetCurrentProcess, Threading::OpenProcessToken,
};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
};

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(super) struct Policy {
    isolated: bool,
    #[serde(default)]
    bash: Option<PathBuf>,
    #[serde(default)]
    pub powershell: bool,
    #[serde(default)]
    pub mcp: Vec<Server>,
}

impl Policy {
    pub(super) fn bash(&self) -> Option<&Path> {
        self.bash.as_deref().filter(|path| {
            path.file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("bash.exe"))
                && Local::new(path).and_then(|local| local.open()).is_ok()
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Server {
    pub server: String,
    program: PathBuf,
    args: Vec<String>,
    pub tool: String,
}

/// Administrators attest to OS-enforced network and filesystem isolation. The job
/// only controls lifetime. Never accept this policy from task or user data.
pub(super) fn policy() -> Result<Policy, String> {
    let mut buffer = [0u16; 16384];
    let mut bytes = std::mem::size_of_val(&buffer) as u32;
    let mut member = 0;
    // SAFETY: stack buffers and registry literals are valid for each synchronous call.
    unsafe {
        let result = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            windows_sys::w!("SOFTWARE\\Atd\\Windows"),
            windows_sys::w!("ManagedTools"),
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        );
        if result == 2 {
            return Ok(local::defaults());
        }
        if result != 0 {
            return Err(format!("Cannot verify tool policy: {result}"));
        }
        if IsProcessInJob(GetCurrentProcess(), null_mut(), &mut member) == 0 || member == 0 {
            return Ok(Policy::default());
        }
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Ok(Policy::default());
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut used = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            (&raw mut elevation).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut used,
        );
        CloseHandle(token);
        if ok == 0 || elevation.TokenIsElevated != 0 {
            return Ok(Policy::default());
        }
    }
    let raw = String::from_utf16(&buffer[..(bytes as usize / 2).saturating_sub(1)])
        .map_err(|e| e.to_string())?;
    let policy: Policy = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    if !policy.isolated {
        return Ok(Policy::default());
    }
    Ok(policy)
}

pub(super) struct Plan {
    executable: Local,
    _lock: std::fs::File,
    cwd: Local,
    _cwd_lock: std::fs::File,
    arguments: Vec<String>,
    call: Option<Value>,
    local_shell: bool,
    pub preview: String,
}

pub(super) fn plan(root: &Path, name: &str, args: &Value) -> Result<Plan, String> {
    let policy = policy()?;
    let (path, arguments, call) = match name {
        "bash" => {
            let shell = policy.bash().ok_or("Bash is disabled or unavailable")?;
            let code = super::arg(args, "command")?;
            if code.trim().is_empty() || code.len() > 8192 || code.contains('\0') {
                return Err("Expected a Bash command up to 8 KiB".into());
            }
            (
                shell.to_owned(),
                vec![
                    "--noprofile".into(),
                    "--norc".into(),
                    "-e".into(),
                    "-o".into(),
                    "pipefail".into(),
                    "-c".into(),
                    "--".into(),
                    code.into(),
                ],
                None,
            )
        }
        "powershell" if policy.powershell => {
            let code = args["script"].as_str().ok_or("script required")?;
            (local::powershell()?, local::batch(code)?, None)
        }
        "mcp_call" => {
            let server = policy
                .mcp
                .into_iter()
                .find(|s| args["server"] == s.server && args["tool"] == s.tool)
                .ok_or("MCP tool is not authorized")?;
            if !args["arguments"].is_object() {
                return Err("MCP arguments must be an object".into());
            }
            (
                server.program,
                server.args,
                Some(json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
                "params":{"name":server.tool,"arguments":args["arguments"]}})),
            )
        }
        _ => return Err("Managed execution is disabled".into()),
    };
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    {
        return Err("Expected a native executable".into());
    }
    let executable = Local::new(&path)?;
    let lock = executable.open()?;
    let cwd = Local::new(root)?;
    let cwd_lock = cwd.open()?;
    let preview = format!(
        "Run {} ({}) in {}\nArguments: {}\nCall: {}\nMay change files and access allowed services.",
        path.display(),
        revision(&lock)?,
        root.display(),
        if name == "powershell" {
            args["script"].clone()
        } else {
            json!(&arguments)
        },
        json!(&call)
    );
    Ok(Plan {
        executable,
        _lock: lock,
        cwd,
        _cwd_lock: cwd_lock,
        arguments,
        local_shell: !policy.isolated && call.is_none(),
        call,
        preview,
    })
}

const LIMIT: usize = 128 * 1024;
fn send(writer: &mut impl Write, message: &Value) -> Result<(), String> {
    writeln!(writer, "{message}")
        .and_then(|_| writer.flush())
        .map_err(|e| e.to_string())
}

fn reply(input: &mut impl BufRead, id: u32) -> Result<Value, String> {
    for _ in 0..64 {
        let mut line = String::new();
        if input
            .take((LIMIT + 1) as u64)
            .read_line(&mut line)
            .map_err(|e| e.to_string())?
            == 0
            || line.len() > LIMIT
        {
            return Err("MCP reply missing or exceeds 128 KiB".into());
        }
        let value: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        if value["jsonrpc"] != "2.0" || value["id"] != id {
            continue;
        }
        if value.get("error").is_some() {
            return Err(format!("MCP error: {}", value["error"]));
        }
        return value
            .get("result")
            .cloned()
            .ok_or_else(|| "Missing MCP result".into());
    }
    Err("Too many MCP notifications".into())
}

fn run_mcp(
    mut input: std::process::ChildStdin,
    output: std::process::ChildStdout,
    call: Value,
) -> Result<String, String> {
    let mut reader = BufReader::new(output);
    send(
        &mut input,
        &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"Atd","version":env!("CARGO_PKG_VERSION")}}}),
    )?;
    let init = reply(&mut reader, 1)?;
    if init["protocolVersion"] != "2025-06-18" || !init["capabilities"]["tools"].is_object() {
        return Err("Server did not negotiate MCP tools".into());
    }
    send(
        &mut input,
        &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    )?;
    send(&mut input, &call)?;
    reply(&mut reader, 2).map(|v| v.to_string())
}

fn finish(child: &mut Child) {
    if child.kill().is_ok() {
        let _ = child.wait();
    }
}

pub(super) fn run(plan: Plan) -> Result<String, String> {
    let mut command = Command::new(&plan.executable.path);
    command
        .current_dir(&plan.cwd.path)
        .args(&plan.arguments)
        .env_clear();
    for key in ["SystemRoot", "WINDIR", "TEMP", "TMP"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    let timeout = Duration::from_secs(30);
    let Some(call) = plan.call else {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
        // Avoid incidental shell history and Python bytecode in the workspace.
        command
            .env("HISTFILE", "")
            .env("PYTHONDONTWRITEBYTECODE", "1");
        if plan.local_shell {
            local::environment(&mut command);
        }
        return shell::run(command, timeout);
    };
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let input = child.stdin.take().ok_or("Missing child input")?;
    let output = child.stdout.take().ok_or("Missing child output")?;
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let _ = tx.send(run_mcp(input, output, call));
    });
    let result = rx
        .recv_timeout(timeout)
        .map_err(|_| "Tool timed out or disconnected; check for side effects".to_string())
        .and_then(|r| r);
    finish(&mut child);
    result
}
