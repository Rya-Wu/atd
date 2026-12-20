use super::finish;
use std::{
    collections::VecDeque,
    io::{self, Read},
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, sync_channel},
    thread,
    time::{Duration, Instant},
};

// Keep both streams in memory, including the diagnostic tail. No spill files.
const LIMIT: usize = 8 * 1024;
const TIMEOUT: &str = "Shell timed out or disconnected; check for side effects";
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

fn collect(child: &mut Child, deadline: Instant) -> Result<String, String> {
    let failure = |e: io::Error| format!("Shell I/O failed: {e}; check for side effects");
    let stdout = capture(child.stdout.take().ok_or("Missing shell stdout")?).map_err(failure)?;
    let stderr = capture(child.stderr.take().ok_or("Missing shell stderr")?).map_err(failure)?;
    let receive = |rx: Receiver<io::Result<String>>| {
        rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|_| TIMEOUT)?
            .map_err(failure)
    };
    let stdout = receive(stdout)?;
    let stderr = receive(stderr)?;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(failure)? {
            break status;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(TIMEOUT.into());
        }
        thread::sleep(remaining.min(Duration::from_millis(10)));
    };
    let code = status
        .code()
        .ok_or("Unknown shell exit; check for side effects")?;
    // Keep the diagnostic on the first page when stdout is very large.
    Ok(format!(
        "Exit code: {code}\nstderr:\n{stderr}\nstdout:\n{stdout}"
    ))
}

pub(super) fn run(mut command: Command, timeout: Duration) -> Result<String, String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let result = collect(&mut child, Instant::now() + timeout);
    if result.is_err() {
        finish(&mut child);
    }
    result
}
