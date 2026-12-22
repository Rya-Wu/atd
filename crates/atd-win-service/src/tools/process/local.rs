use super::{Local, Policy};
use std::{path::PathBuf, process::Command};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;

pub(super) fn powershell(modern: bool) -> Result<PathBuf, String> {
    if modern && let Some(base) = std::env::var_os("ProgramFiles") {
        let path = PathBuf::from(base).join(r"PowerShell\7\pwsh.exe");
        if path.is_absolute() && Local::new(&path).and_then(|file| file.open()).is_ok() {
            return Ok(path);
        }
    }
    Ok(system_dir()?.join(r"WindowsPowerShell\v1.0\powershell.exe"))
}

pub(in crate::tools) fn system_dir() -> Result<PathBuf, String> {
    let mut system = [0u16; 1024];
    // SAFETY: the buffer holds the advertised number of UTF-16 code units.
    let used = unsafe { GetSystemDirectoryW(system.as_mut_ptr(), system.len() as u32) } as usize;
    if used == 0 || used >= system.len() {
        return Err("System directory unavailable".into());
    }
    Ok(PathBuf::from(
        String::from_utf16(&system[..used]).map_err(|e| e.to_string())?,
    ))
}

// Do not resolve the shell against the task directory or a project-supplied PATH.
pub(super) fn defaults() -> Policy {
    let bash = [
        ("ProgramFiles", r"Git\bin\bash.exe"),
        ("LOCALAPPDATA", r"Programs\Git\bin\bash.exe"),
    ]
    .into_iter()
    .filter_map(|(base, relative)| {
        std::env::var_os(base).map(|dir| PathBuf::from(dir).join(relative))
    })
    .find(|path| path.is_absolute() && path.is_file());
    Policy {
        personal_mcp: true,
        powershell: powershell(true)
            .and_then(|path| Local::new(&path)?.open())
            .is_ok(),
        bash,
        ..Policy::default()
    }
}

pub(super) fn environment(command: &mut Command) {
    for key in [
        "PATH",
        "PATHEXT",
        "ComSpec",
        "PSModulePath",
        "USERPROFILE",
        "USERNAME",
        "HOMEDRIVE",
        "HOMEPATH",
        "APPDATA",
        "LOCALAPPDATA",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
        "SystemDrive",
        "OneDrive",
    ] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
}

// Compile every step before the first side effect. Dot sourcing keeps variables
// across steps. Windows PowerShell 5.1 does not throw for native exit codes.
pub(super) fn batch(code: &str) -> Result<Vec<String>, String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    if code.len() > 8192 || code.contains('\0') {
        return Err("PowerShell script exceeds 8 KiB or contains NUL".into());
    }
    let normalized = code.replace("\r\n", "\n");
    let steps = normalized.split("\n#step\n").collect::<Vec<_>>();
    if steps.iter().any(|s| s.trim().is_empty()) {
        return Err("Provide nonempty steps separated by a #step line".into());
    }
    let mut script = String::from(
        r#"
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = $OutputEncoding = [System.Text.UTF8Encoding]::new($false)
try {
$atdBlocks = @(
"#,
    );
    for (index, step) in steps.iter().enumerate() {
        // PowerShell also recognizes typographic single quotes as delimiters.
        let mut quoted = String::new();
        for c in step.chars() {
            if matches!(c, '\'' | '‘' | '’' | '‚' | '‛') {
                quoted.push('\'');
            }
            quoted.push(c);
        }
        script.push_str(&format!(
            "$atdStep = {}\n[scriptblock]::Create('{}')\n",
            index + 1,
            quoted
        ));
    }
    script.push_str(r#")
for ($atdStep = 1; $atdStep -le $atdBlocks.Count; $atdStep++) {
    $global:LASTEXITCODE = 0
    . $atdBlocks[$atdStep-1]
    if ($LASTEXITCODE -ne 0) {
        [Console]::Error.WriteLine("Step $atdStep failed with exit $LASTEXITCODE")
        exit $LASTEXITCODE
    }
    if ($atdBlocks.Count -gt 1) { Write-Output "[Step $atdStep completed]" }
}
} catch {
    [Console]::Error.WriteLine("Step $atdStep failed: $($_.Exception.Message) $($_.InvocationInfo.PositionMessage)")
    exit 1
}
"#);
    let encoded = STANDARD.encode(
        script
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    );
    if encoded.len() > 32000 {
        return Err("Encoded script too long. Split into smaller batches.".into());
    }
    Ok(vec![
        "-NoProfile".into(),
        "-NonInteractive".into(),
        "-EncodedCommand".into(),
        encoded,
    ])
}

// Explicit argv form shares the shell approval, executable lock and effect journal.
// Only resolve native programs on absolute entries of the service's PATH.
pub(super) fn native(code: &str) -> Result<(PathBuf, Vec<String>), String> {
    if code.len() > 8192 {
        return Err("命令超过 8 KiB".into());
    }
    let mut argv: Vec<String> = serde_json::from_str(code).map_err(|_| "命令必须为字符串数组")?;
    if argv.is_empty() || argv.iter().any(|arg| arg.contains('\0')) {
        return Err("无效的命令参数".into());
    }
    let name = argv.remove(0);
    if !matches!(
        name.as_str(),
        "git" | "cargo" | "python" | "node" | "npm" | "pnpm"
    ) {
        return Err("此程序不支持直接启动".into());
    }
    resolve(&name, argv)
}

// Resolve against the service PATH only. Windows npm shims are batch files:
// invoke their JavaScript entry points directly, without a cmd.exe round trip.
pub(in crate::tools) fn resolve(
    command: &str,
    mut args: Vec<String>,
) -> Result<(PathBuf, Vec<String>), String> {
    use std::path::Path;
    let path = Path::new(command);
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("请指定本机程序")?;
    let search = std::env::var_os("PATH").unwrap_or_default();
    let dirs = if path.is_absolute() {
        // Validate local drive and parent chain before any existence check.
        Local::new(path)?;
        vec![path.parent().ok_or("无效的程序路径")?.to_owned()]
    } else if name == command && !name.contains([':', '/', '\\']) {
        std::env::split_paths(&search)
            .filter(|dir| matches!(dir.components().next(),
                Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_))) && dir.is_absolute())
            .collect()
    } else {
        return Err("请填写程序名称或本机绝对路径，启动参数请单独填写".into());
    };
    let lower = name.to_ascii_lowercase();
    let stem = lower.strip_suffix(".cmd").unwrap_or(&lower);
    for dir in dirs {
        if !lower.ends_with(".cmd") {
            let exe = if lower.ends_with(".exe") {
                dir.join(name)
            } else {
                dir.join(format!("{name}.exe"))
            };
            if exe.is_file() {
                return Ok((exe, args));
            }
        }
        let cli = match stem {
            "npx" => r"node_modules\npm\bin\npx-cli.js",
            "npm" => r"node_modules\npm\bin\npm-cli.js",
            "pnpm" => r"node_modules\pnpm\bin\pnpm.cjs",
            _ => continue,
        };
        let cli = dir.join(cli);
        let node = dir.join("node.exe");
        if cli.is_file() && node.is_file() {
            Local::new(&cli)?.open()?;
            args.insert(
                0,
                cli.into_os_string()
                    .into_string()
                    .map_err(|_| "无效的工具路径")?,
            );
            return Ok((node, args));
        }
    }
    Err(format!("未找到 {name} 的可执行程序，请先核对安装路径"))
}
