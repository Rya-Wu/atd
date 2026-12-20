use super::{Local, Policy};
use std::{path::PathBuf, process::Command};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;

pub(super) fn powershell() -> Result<PathBuf, String> {
    let mut system = [0u16; 1024];
    // SAFETY: the buffer holds the advertised number of UTF-16 code units.
    let used = unsafe { GetSystemDirectoryW(system.as_mut_ptr(), system.len() as u32) } as usize;
    if used == 0 || used >= system.len() {
        return Err("System directory unavailable".into());
    }
    Ok(
        PathBuf::from(String::from_utf16(&system[..used]).map_err(|e| e.to_string())?)
            .join(r"WindowsPowerShell\v1.0\powershell.exe"),
    )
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
        powershell: powershell()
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
    if steps.len() > 16 || steps.iter().any(|s| s.trim().is_empty()) {
        return Err("Provide 1–16 nonempty steps separated by a #step line".into());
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
