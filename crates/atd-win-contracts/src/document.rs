//! Bounded request to the document worker. The caller opens and verifies the input handle.
use std::{
    fs::File,
    io::Read,
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};
pub fn read_document(service: &Path, ext: &str, file: File) -> Result<String, String> {
    if !matches!(ext, "pdf" | "docx" | "pptx" | "xlsx" | "zip") {
        return Err("Unsupported document".into());
    }
    let bytes = run(Command::new(service).args(["--document", ext]), file)?;
    serde_json::from_slice(&bytes).map_err(|_| "Invalid document worker response")?
}

/// List only. The checked file handle is the sole input, including for archives
/// whose names contain command-line metacharacters.
pub fn list_archive(tar: &Path, file: File) -> Result<String, String> {
    let bytes = run(Command::new(tar).args(["-tf", "-"]), file)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn run(command: &mut Command, file: File) -> Result<Vec<u8>, String> {
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    const MAX_OUTPUT: u64 = 384 * 1024;
    let mut child = command
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(file)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let output = child.stdout.take().ok_or("Document worker did not start")?;
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = output
            .take(MAX_OUTPUT)
            .read_to_end(&mut bytes)
            .map(|_| bytes);
        let _ = tx.send(result);
    });
    let bytes = rx.recv_timeout(Duration::from_secs(30));
    if !matches!(&bytes, Ok(Ok(data)) if data.len() < MAX_OUTPUT as usize) {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let bytes = bytes
        .map_err(|_| "Document processing timed out")?
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(
            "Document worker failed or exceeded its memory budget. Select a smaller file.".into(),
        );
    }
    Ok(bytes)
}

/// Decode a complete file or a bounded prefix, allowing a split final character only for prefixes.
pub fn decode_text(bytes: &[u8], partial: bool) -> Option<std::borrow::Cow<'_, str>> {
    use std::borrow::Cow;
    let text = if let [0xff, 0xfe, ..] | [0xfe, 0xff, ..] = bytes {
        let (pairs, tail) = bytes[2..].as_chunks::<2>();
        if !partial && !tail.is_empty() {
            return None;
        }
        let mut words = pairs
            .iter()
            .map(|pair| {
                if bytes[0] == 0xff {
                    u16::from_le_bytes(*pair)
                } else {
                    u16::from_be_bytes(*pair)
                }
            })
            .collect::<Vec<_>>();
        if partial && words.last().is_some_and(|w| (0xd800..=0xdbff).contains(w)) {
            words.pop();
        }
        Cow::Owned(String::from_utf16(&words).ok()?)
    } else {
        let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
        Cow::Borrowed(match std::str::from_utf8(bytes) {
            Ok(text) => text,
            Err(e) if partial && e.error_len().is_none() => {
                std::str::from_utf8(&bytes[..e.valid_up_to()]).ok()?
            }
            Err(_) => return None,
        })
    };
    (!text.contains('\0')).then_some(text)
}
