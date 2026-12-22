use super::*;
use sha2::{Digest, Sha256};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::PathBuf,
    ptr::{null, null_mut},
    sync::mpsc,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{ERROR_PIPE_CONNECTED, ERROR_SEM_TIMEOUT, GetLastError, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, FlushFileBuffers, PIPE_ACCESS_DUPLEX,
        SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
    },
    System::{Pipes::*, Threading::*},
};
const MAX: usize = 960 * 1024;

fn name() -> io::Result<PathBuf> {
    let path = std::env::current_exe()?.canonicalize()?;
    let instance = Sha256::digest(path.as_os_str().as_encoded_bytes());
    Ok(PathBuf::from(format!(r"\\.\pipe\AtdBrowser-{instance:x}")))
}
fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

// Do not disclose the operation to a same-name pipe or accept an arbitrary
// client. Both endpoints must be the installed service executable.
fn verify(pipe: &File, server: bool) -> io::Result<()> {
    let mut pid = 0;
    // SAFETY: the file is live for both queries; pid is a writable output.
    let ok = unsafe {
        if server {
            GetNamedPipeServerProcessId(pipe.as_raw_handle(), &mut pid)
        } else {
            GetNamedPipeClientProcessId(pipe.as_raw_handle(), &mut pid)
        }
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the OS provided the peer pid; only query access is requested.
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the newly returned process handle is owned by this call.
    let process = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut buffer = vec![0u16; 32768];
    let mut len = buffer.len() as u32;
    // SAFETY: len describes writable UTF-16 storage for the image name.
    if unsafe {
        QueryFullProcessImageNameW(process.as_raw_handle(), 0, buffer.as_mut_ptr(), &mut len)
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let path = PathBuf::from(std::ffi::OsString::from_wide(&buffer[..len as usize]));
    if path.canonicalize()? != std::env::current_exe()?.canonicalize()? {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(())
}

fn read(mut src: impl Read) -> io::Result<Value> {
    let mut head = [0; 4];
    src.read_exact(&mut head)?;
    let len = u32::from_le_bytes(head) as usize;
    if !(2..=MAX).contains(&len) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut frame = vec![0; len];
    src.read_exact(&mut frame)?;
    Ok(serde_json::from_slice(&frame)?)
}
fn write(mut dst: impl Write, value: &Value) -> io::Result<()> {
    let frame = serde_json::to_vec(value)?;
    if frame.len() > MAX {
        return Err(io::ErrorKind::InvalidData.into());
    }
    dst.write_all(&(frame.len() as u32).to_le_bytes())?;
    dst.write_all(&frame)?;
    dst.flush()
}
pub(super) fn online() -> bool {
    name().is_ok_and(|path| {
        // SAFETY: synchronous, local pipe with a terminated path.
        // A busy pipe belongs to a connected extension serving another request.
        unsafe {
            WaitNamedPipeW(wide(&path).as_ptr(), 1) != 0 || GetLastError() == ERROR_SEM_TIMEOUT
        }
    })
}
fn exchange(query: Value) -> io::Result<Value> {
    let path = name()?;
    // SAFETY: the path lives until the synchronous wait finishes.
    if unsafe { WaitNamedPipeW(wide(&path).as_ptr(), 500) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let pipe = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION)
        .open(path)?;
    verify(&pipe, true)?;
    write(&pipe, &query)?;
    read(&pipe)
}
pub(super) fn request(query: Value) -> Result<Value, String> {
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let _ = tx.send(exchange(query));
    });
    let reply = rx
        .recv_timeout(Duration::from_secs(25))
        .map_err(|_| "浏览器操作结果不明，请核对网页后重试")?
        .map_err(|_| "浏览器连接不可用，请检查 Piu 浏览器助手和 Windows 客户端安装状态。")?;
    if reply["ok"] != true {
        return Err(reply["error"]
            .as_str()
            .unwrap_or("浏览器操作失败")
            .to_owned());
    }
    Ok(reply["result"].clone())
}

pub(super) fn serve() -> io::Result<()> {
    let hello = read(io::stdin().lock())?;
    if hello["version"] != 1 || !hello["session"].is_string() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let path = wide(&name()?);
    // SAFETY: this is an exclusive, local-only pipe with one synchronous listener.
    let handle = unsafe {
        CreateNamedPipeW(
            path.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_REJECT_REMOTE_CLIENTS,
            1,
            65536,
            65536,
            0,
            null(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the successful CreateNamedPipeW transfers its handle to File.
    let pipe = unsafe { File::from_raw_handle(handle) };
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        if bridge(&pipe, rx).is_err() {
            std::process::exit(1)
        }
    });
    write(io::stdout().lock(), &json!({"ready":true}))?;
    let mut input = io::stdin().lock();
    while let Ok(frame) = read(&mut input) {
        if tx.try_send(frame).is_err() {
            break;
        }
    }
    Ok(())
}

fn bridge(pipe: &File, rx: mpsc::Receiver<Value>) -> io::Result<()> {
    let raw = pipe.as_raw_handle();
    for id in 1u64.. {
        // SAFETY: raw remains owned by pipe. No overlapped I/O is requested.
        if unsafe { ConnectNamedPipe(raw, null_mut()) } == 0
            && io::Error::last_os_error().raw_os_error() != Some(ERROR_PIPE_CONNECTED as i32)
        {
            return Err(io::Error::last_os_error());
        }
        if let Ok(mut query) = verify(pipe, false).and_then(|()| read(pipe))
            && query.is_object()
        {
            query["id"] = json!(id);
            write(io::stdout().lock(), &query)?;
            let reply = rx
                .recv_timeout(Duration::from_secs(20))
                .map_err(|_| io::ErrorKind::TimedOut)?;
            if reply["id"] != id {
                return Err(io::ErrorKind::InvalidData.into());
            }
            if write(pipe, &reply).is_ok() {
                // SAFETY: finish the reply before disconnecting this client.
                unsafe { FlushFileBuffers(raw) };
            }
        }
        // SAFETY: disconnect only this listener's current local client.
        unsafe { DisconnectNamedPipe(raw) };
    }
    Ok(())
}
