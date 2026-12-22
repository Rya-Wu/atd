mod local;
pub(super) use local::{resolve, system_dir};
mod shell;

use super::files::{Local, revision};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command},
    ptr::null_mut,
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
    pub(super) isolated: bool,
    // Only an absent machine policy enables personal servers. Failed policy
    // checks and registry-provided JSON must both leave this off.
    #[serde(skip)]
    pub(super) personal_mcp: bool,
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
    pub program: PathBuf,
    pub args: Vec<String>,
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
    _executable: Local,
    _lock: std::fs::File,
    _cwd: Local,
    _cwd_lock: std::fs::File,
    pub command: Command,
    pub preview: String,
}

pub(super) fn prepare(
    path: &Path,
    root: &Path,
    arguments: &[String],
    personal: bool,
) -> Result<Plan, String> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    {
        return Err("Expected a native executable".into());
    }
    let executable = Local::new(path)?;
    let lock = executable.open()?;
    let cwd = Local::new(root)?;
    let cwd_lock = cwd.open()?;
    if !lock.metadata().map_err(|e| e.to_string())?.is_file()
        || !cwd_lock.metadata().map_err(|e| e.to_string())?.is_dir()
    {
        return Err("请检查程序路径和工作目录".into());
    }
    let mut command = Command::new(&executable.path);
    command
        .current_dir(&cwd.path)
        .args(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .env_clear();
    for key in ["SystemRoot", "WINDIR", "TEMP", "TMP"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    if personal {
        local::environment(&mut command);
    }
    let version = revision(&lock)?;
    Ok(Plan {
        _executable: executable,
        _lock: lock,
        _cwd: cwd,
        _cwd_lock: cwd_lock,
        command,
        preview: format!("Run {} ({}) in {}", path.display(), version, root.display()),
    })
}

pub(super) fn plan(root: &Path, name: &str, args: &Value) -> Result<Plan, String> {
    let policy = policy()?;
    // Only the machine policy selects an interpreter. Old approvals still
    // resolve against their original executable, arguments and preview.
    let terminal = name == "run_terminal";
    let name = if terminal {
        if policy.powershell {
            "powershell"
        } else {
            "bash"
        }
    } else {
        name
    };
    let command = if terminal { "command" } else { "script" };
    let (path, arguments) = match name {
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
            )
        }
        "powershell" if policy.powershell => {
            let code = super::arg(args, command)?;
            if !policy.isolated
                && code.trim_start().starts_with('[')
                && code.trim_end().ends_with(']')
            {
                local::native(code)?
            } else {
                (local::powershell(!policy.isolated)?, local::batch(code)?)
            }
        }
        _ => return Err("Managed execution is disabled".into()),
    };
    let mut plan = prepare(&path, root, &arguments, !policy.isolated)?;
    let shown = if name == "powershell" {
        args[command].clone()
    } else {
        json!(&arguments)
    };
    plan.preview.push_str(&format!(
        "\nArguments: {shown}\nCall: null\nMay change files and access allowed services."
    ));
    // Avoid incidental shell history and Python bytecode in the workspace.
    plan.command
        .env("HISTFILE", "")
        .env("PYTHONDONTWRITEBYTECODE", "1");
    Ok(plan)
}

fn finish(child: &mut Child) {
    if child.kill().is_ok() {
        let _ = child.wait();
    }
}

pub(super) fn run(
    plan: Plan,
    progress: &mut dyn FnMut(&str) -> Result<(), String>,
) -> Result<String, String> {
    shell::run(plan.command, progress)
}

pub(super) fn job(
    limits: &windows_sys::Win32::System::JobObjects::JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
) -> std::io::Result<std::os::windows::io::OwnedHandle> {
    use std::{
        io,
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    };
    use windows_sys::Win32::System::JobObjects::*;
    // SAFETY: anonymous job with no inherited handles.
    let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: this function owns the newly created handle.
    let job = unsafe { OwnedHandle::from_raw_handle(raw) };
    // SAFETY: the size matches the supplied structure, the job remains live for this call.
    unsafe {
        if SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            std::ptr::from_ref(limits).cast(),
            size_of_val(limits) as u32,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(job)
}
