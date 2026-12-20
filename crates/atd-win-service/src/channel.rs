use atd_win_contracts::{Envelope, Event, Id, Message, Outbox, Outcome, Receiver, Role, VERSION};
use std::{
    fs::File,
    io,
    num::NonZeroU32,
    os::windows::{
        ffi::OsStringExt,
        io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::PathBuf,
};
use windows_sys::Win32::System::{Pipes::GetNamedPipeServerProcessId, Threading::*};

fn host(pipe: &File) -> io::Result<NonZeroU32> {
    let mut pid = 0;
    // SAFETY: live inherited pipe and writable PID output.
    if unsafe { GetNamedPipeServerProcessId(pipe.as_raw_handle(), &mut pid) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: requesting query access to the kernel-reported server only.
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: this function owns the newly returned handle.
    let process = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut buf = vec![0u16; 32768];
    let mut length = buf.len() as u32;
    // SAFETY: length describes the writable buffer in UTF-16 units.
    if unsafe {
        QueryFullProcessImageNameW(process.as_raw_handle(), 0, buf.as_mut_ptr(), &mut length)
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let actual = PathBuf::from(std::ffi::OsString::from_wide(&buf[..length as usize]));
    let expected = std::env::current_exe()?.with_file_name("atd-win-host.exe");
    if actual.canonicalize()? != expected.canonicalize()? {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    NonZeroU32::new(pid).ok_or(io::ErrorKind::InvalidInput.into())
}

pub fn serve() -> io::Result<()> {
    let generation: Id = std::env::args()
        .nth(1)
        .ok_or(io::ErrorKind::InvalidInput)?
        .parse()
        .map_err(io::Error::other)?;
    let mut pipe = File::from(io::stdin().as_handle().try_clone_to_owned()?);
    let mut rx = Receiver::new(Role::Host, host(&pipe)?, generation);
    rx.receive(&mut pipe)?;
    let request = rx.receive(&mut pipe)?;
    let Message::Request {
        task_id,
        operation_id,
        action,
    } = request.message
    else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    let mut sequence = 0;
    let mut send = |message| -> io::Result<()> {
        let mut queue = Outbox::default();
        queue.push(&Envelope {
            version: VERSION,
            generation,
            request_id: request.request_id,
            message,
        })?;
        queue.drain_to(&mut pipe)
    };
    send(Message::Hello {
        role: Role::Service,
        pid: NonZeroU32::new(std::process::id()).unwrap(),
    })?;
    let mut emit = |event| -> Result<(), String> {
        sequence += 1;
        send(Message::Event {
            task_id,
            sequence: Id::new(sequence).unwrap(),
            event,
        })
        .map_err(|e| e.to_string())
    };
    let outcome = match crate::engine::dispatch(task_id, operation_id, action, &mut emit) {
        Ok(()) => Outcome::Completed,
        Err(text) => {
            emit(Event::Info { text }).map_err(io::Error::other)?;
            Outcome::Failed
        }
    };
    emit(Event::Finished { outcome }).map_err(io::Error::other)
}
