//! Optional offline fallback for desktop installations without package identity.
//! Only a machine-installed engine and its own language files are eligible.
use super::{Gray, stopped};
use std::{
    io::{self, Read, Write},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    System::{Com::CoTaskMemFree, Threading::CREATE_NO_WINDOW},
    UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath},
};

fn directory() -> Option<PathBuf> {
    let mut path = std::ptr::null_mut();
    // SAFETY: Shell returns a task-allocated NUL-terminated string on success.
    unsafe {
        if SHGetKnownFolderPath(&FOLDERID_ProgramFiles, 0, std::ptr::null_mut(), &mut path) < 0
            || path.is_null()
        {
            return None;
        }
        let folder = windows::core::PCWSTR(path).to_string().ok();
        CoTaskMemFree(path.cast());
        Some(PathBuf::from(folder?).join("Tesseract-OCR"))
    }
}

pub(super) fn read(g: &Gray, language: &str, deadline: Instant) -> Option<io::Result<String>> {
    let folder = directory()?;
    let exe = folder.join("tesseract.exe");
    let data = folder.join("tessdata");
    if !exe.is_file() {
        return None;
    }
    let wanted: &[&str] = match language {
        "zh-CN" => &["chi_sim"],
        "zh-TW" => &["chi_tra"],
        "en-US" => &["eng"],
        _ => &["chi_sim", "eng", "chi_tra"],
    };
    let available = wanted
        .iter()
        .filter(|code| data.join(format!("{code}.traineddata")).is_file())
        .copied()
        .collect::<Vec<_>>();
    if available.is_empty() {
        return None;
    }
    let mut engine = Command::new(exe);
    engine
        .current_dir(&folder)
        .creation_flags(CREATE_NO_WINDOW)
        .env_remove("TESSDATA_PREFIX")
        .env("OMP_THREAD_LIMIT", "1")
        .args(["stdin", "stdout", "--tessdata-dir"])
        .arg(data)
        .args(["-l", &available.join("+"), "--psm", "6"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    Some(run(engine, &g.prepare(4096), deadline))
}

fn run(mut engine: Command, g: &Gray, deadline: Instant) -> io::Result<String> {
    let (mut child, _job) = crate::transport::spawn_in_job(&mut engine)?;
    // Drain both pipes concurrently. Avoid temporary files containing screenshots
    // and bound the process even while a pipe would otherwise be blocking.
    let mut input = child.stdin.take().expect("piped stdin");
    let output = child.stdout.take().expect("piped stdout");
    std::thread::scope(|scope| {
        let io = std::thread::Builder::new().spawn_scoped(scope, move || {
            write!(input, "P5\n{} {}\n255\n", g.width, g.height)?;
            input.write_all(&g.data)?;
            drop(input);
            let mut text = String::new();
            output.take(131073).read_to_string(&mut text)?;
            if text.len() > 131072 {
                return Err(io::Error::other("识别结果过长"));
            }
            Ok(text.trim().to_owned())
        });
        let mut watch = || -> io::Result<()> {
            while !stopped(deadline) {
                if let Some(status) = child.try_wait()? {
                    return if status.success() {
                        Ok(())
                    } else {
                        Err(io::Error::other("识别程序返回错误"))
                    };
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            Err(io::Error::other("识别已取消或超时"))
        };
        let status = if io.is_err() {
            Err(io::Error::other("无法分配识别线程"))
        } else {
            (watch)()
        };
        if status.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        status?;
        io?.join()
            .map_err(|_| io::Error::other("读取识别结果失败"))?
    })
}
