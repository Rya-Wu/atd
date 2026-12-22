use super::finish;
use std::{
    collections::VecDeque,
    io::{self, Read},
    os::windows::io::AsRawHandle,
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, sync_channel},
    thread,
    time::{Duration, Instant},
};

use windows_sys::Win32::{
    Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::Threading::WaitForSingleObject,
};

// Keep both streams in memory, including the diagnostic tail. No spill files.
const LIMIT: usize = 8 * 1024;

const TRUNCATED: &str = "\n[... output truncated ...]\n";

// Continue draining after reaching the capture limit. A full pipe would block
// the child, and build tools often put the actual failure at the very end.
fn drain(mut pipe: impl Read) -> io::Result<String> {
    let mut head = Vec::new();
    let half = LIMIT / 2;
    pipe.by_ref().take(half as u64).read_to_end(&mut head)?;
    let mut tail = VecDeque::<u8>::new();
    let mut truncated = false;
    let mut buffer = [0; LIMIT / 2];
    loop {
        let n = match pipe.read(&mut buffer) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if n == 0 {
            break;
        }
        if tail.len() + n > half {
            tail.drain(..tail.len() + n - half);
            truncated = true;
        }
        tail.extend(&buffer[..n]);
    }
    if truncated {
        head.extend_from_slice(TRUNCATED.as_bytes());
    }
    head.extend(tail);
    let mut text = String::from_utf8_lossy(&head).into_owned();
    // Invalid byte sequences may expand when converted to UTF-8.
    if text.len() > LIMIT + TRUNCATED.len() {
        let omitted = text.floor_char_boundary(half)..text.ceil_char_boundary(text.len() - half);
        text.replace_range(omitted, TRUNCATED);
    }
    Ok(text)
}

fn capture(pipe: impl Read + Send + 'static) -> io::Result<Receiver<io::Result<String>>> {
    let (tx, rx) = sync_channel(1);
    thread::Builder::new().spawn(move || {
        let _ = tx.send(drain(pipe));
    })?;
    Ok(rx)
}

fn collect(
    child: &mut Child,
    progress: &mut dyn FnMut(&str) -> Result<(), String>,
) -> Result<String, String> {
    let failure =
        |e: io::Error| format!("命令通信异常（{e}），已停止自动执行，请核对已发生的更改。");
    let stdout = capture(child.stdout.take().ok_or("Missing shell stdout")?).map_err(failure)?;
    let stderr = capture(child.stderr.take().ok_or("Missing shell stderr")?).map_err(failure)?;

    let start = Instant::now();
    let mut next = 10;
    let status = loop {
        // Wake on process exit, even for very short commands. A timeout
        // only schedules the existing long-running progress notification.
        let remaining = Duration::from_secs(next).saturating_sub(start.elapsed());
        // SAFETY: the borrowed process handle stays live throughout the wait.
        match unsafe {
            WaitForSingleObject(child.as_raw_handle(), remaining.as_millis().max(1) as u32)
        } {
            WAIT_OBJECT_0 => break child.wait().map_err(failure)?,
            WAIT_TIMEOUT => {}
            _ => return Err(failure(io::Error::last_os_error())),
        }
        let elapsed = start.elapsed().as_secs();
        if elapsed >= next {
            let state = if elapsed >= 30 {
                "已检查进程，仍在运行，继续等待"
            } else {
                "正在执行"
            };
            progress(&format!("{state} · {elapsed} 秒 · PID {}", child.id()))?;
            next = elapsed + if elapsed >= 30 { 30 } else { 10 };
        }
    };
    // A descendant may hold inherited handles after the command has exited.
    // The exit code is authoritative even if a pipe never closes.
    let receive = |rx: Receiver<io::Result<String>>| match rx.recv_timeout(Duration::from_secs(3)) {
        Ok(Ok(text)) => text,
        _ => "输出管道未完整关闭，请核实实际结果，禁止重复执行。".to_owned(),
    };
    let stdout = receive(stdout);
    let stderr = receive(stderr);
    let code = status
        .code()
        .ok_or("Unknown shell exit; check for side effects")?;
    // Keep the diagnostic on the first page when stdout is very large.
    Ok(format!(
        "Exit code: {code}\nstderr:\n{stderr}\nstdout:\n{stdout}"
    ))
}

pub(super) fn run(
    mut command: Command,
    progress: &mut dyn FnMut(&str) -> Result<(), String>,
) -> Result<String, String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let result = collect(&mut child, progress);
    if result.is_err() {
        finish(&mut child);
    }
    result
}
