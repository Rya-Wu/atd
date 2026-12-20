use std::{
    fs::{File, OpenOptions},
    io,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    process::{Child, Command, Stdio},
    ptr::null,
};
use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX},
    System::{JobObjects::*, Pipes::*, Threading::CREATE_NO_WINDOW},
};

pub struct Session {
    pub channel: File,
    pub child: Child,
    _job: OwnedHandle,
}

pub fn connect(generation: u64) -> io::Result<Session> {
    // Connect both ends before launching. No child receives a pipe name or token.
    let path = format!(r"\\.\pipe\Atd-{}-{generation}", std::process::id());
    let wide: Vec<_> = path.encode_utf16().chain([0]).collect();
    // SAFETY: terminated local path, system default descriptor, unique server instance.
    let raw = unsafe {
        CreateNamedPipeW(
            wide.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_REJECT_REMOTE_CLIENTS,
            1,
            65536,
            65536,
            0,
            null(),
        )
    };
    if raw == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: transfer the newly created handle to a single owner.
    let channel = unsafe { File::from_raw_handle(raw) };
    let endpoint = OpenOptions::new().read(true).write(true).open(path)?;
    let executable = std::env::current_exe()?.with_file_name("atd-win-service.exe");
    let (child, job) = spawn_in_job(
        Command::new(executable)
            .arg(generation.to_string())
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::from(endpoint.try_clone()?))
            .stdout(Stdio::from(endpoint))
            .stderr(Stdio::null()),
    )?;
    Ok(Session {
        channel,
        child,
        _job: job,
    })
}

pub(crate) fn spawn_in_job(command: &mut Command) -> io::Result<(Child, OwnedHandle)> {
    // SAFETY: no name or custom attributes, handle owned by this session only.
    let job = unsafe { CreateJobObjectW(null(), null()) };
    if job.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: job is a fresh non-null kernel handle.
    let job = unsafe { OwnedHandle::from_raw_handle(job) };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: struct type and size match the information class.
    if unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let mut child = command.spawn()?;
    // Both the service and OCR wait for input before processing any user data.
    // SAFETY: both handles are live through assignment.
    if unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) } == 0 {
        let error = io::Error::last_os_error();
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    Ok((child, job))
}
