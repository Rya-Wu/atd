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
    if !matches!(ext, "pdf" | "docx" | "pptx" | "xlsx") {
        return Err("Unsupported document".into());
    }
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let mut child = Command::new(service)
        .args(["--document", ext])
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
            .take(384 * 1024)
            .read_to_end(&mut bytes)
            .map(|_| bytes);
        let _ = tx.send(result);
    });
    let bytes = rx.recv_timeout(Duration::from_secs(30));
    if bytes.is_err() {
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
    serde_json::from_slice(&bytes).map_err(|_| "Invalid document worker response")?
}
