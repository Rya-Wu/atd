//! Parse one document per child. The broker passes the already checked file
//! handle, never a path to reopen. The worker inherits the service lifetime job.
use std::{
    fs::File,
    io::{self, Write},
    os::windows::io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
};
use windows_sys::Win32::System::{JobObjects::*, Threading::GetCurrentProcess};

fn bound_memory() -> io::Result<OwnedHandle> {
    // SAFETY: anonymous job with no inherited handles.
    let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: this function owns the newly created handle.
    let job = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY;
    limits.ProcessMemoryLimit = 50_000_000;
    // SAFETY: the size matches the supplied structure, the job lives through both calls.
    unsafe {
        if SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        ) == 0
            || AssignProcessToJobObject(job.as_raw_handle(), GetCurrentProcess()) == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(job)
}

pub(crate) fn worker() -> io::Result<()> {
    let _limit = bound_memory()?;
    let file = File::from(io::stdin().as_handle().try_clone_to_owned()?);
    let ext = std::env::args().nth(2).ok_or(io::ErrorKind::InvalidInput)?;
    let result = super::extract::load(&Path::new("input").with_extension(ext), file);
    serde_json::to_writer(io::stdout().lock(), &result)?;
    io::stdout().flush()
}

pub(super) fn read(path: &Path, file: File) -> Result<String, String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(ext.as_str(), "pdf" | "docx" | "pptx" | "xlsx") {
        return super::extract::load(path, file);
    }
    atd_win_contracts::document::read_document(
        &std::env::current_exe().map_err(|e| e.to_string())?,
        &ext,
        file,
    )
}
