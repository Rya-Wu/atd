use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{FILETIME, HANDLE},
    System::{JobObjects::*, ProcessStatus::*, Threading::*},
};

fn check(ok: i32) -> io::Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

// SAFETY contract: only pass newly acquired, nullable kernel object handles.
unsafe fn own(raw: HANDLE) -> io::Result<OwnedHandle> {
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the caller transferred sole ownership of this successful handle.
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}

pub struct Job(OwnedHandle);

pub struct Sample {
    pub identity: (u32, u64),
    pub resident: usize,
    pub committed: usize,
}

impl Job {
    pub fn launch(path: &Path, tray: bool) -> io::Result<Self> {
        let executable: Vec<u16> = path
            .canonicalize()?
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect();
        let mut arguments = vec![u16::from(b'"')];
        arguments.extend_from_slice(&executable[..executable.len() - 1]);
        arguments.extend(if tray { "\" --tray" } else { "\"" }.encode_utf16());
        arguments.push(0);
        // SAFETY: anonymous job, default security, returned handle transferred once.
        let job = Self(unsafe { own(CreateJobObjectW(null(), null()))? });
        let startup = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            ..Default::default()
        };
        let mut info = PROCESS_INFORMATION::default();
        // SAFETY: executable is terminated, output and startup records are live.
        // Suspend before assignment so no child escapes the first snapshot.
        unsafe {
            check(CreateProcessW(
                executable.as_ptr(),
                arguments.as_mut_ptr(),
                null(),
                null(),
                0,
                CREATE_SUSPENDED,
                null(),
                null(),
                &startup,
                &mut info,
            ))?;
            let process = own(info.hProcess)?;
            let thread = own(info.hThread)?;
            if AssignProcessToJobObject(job.0.as_raw_handle(), process.as_raw_handle()) == 0
                || ResumeThread(thread.as_raw_handle()) == u32::MAX
            {
                let error = io::Error::last_os_error();
                // Only the still-suspended process created by this call is ours to abort.
                TerminateProcess(process.as_raw_handle(), 1);
                return Err(error);
            }
        }
        Ok(job)
    }

    pub fn accounting(&self) -> io::Result<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION> {
        let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        // SAFETY: the output size and information class match the local record.
        unsafe {
            check(QueryInformationJobObject(
                self.0.as_raw_handle(),
                JobObjectBasicAccountingInformation,
                (&raw mut info).cast(),
                size_of_val(&info) as u32,
                null_mut(),
            ))?;
        }
        Ok(info)
    }

    pub fn process_ids(&self) -> io::Result<Vec<u32>> {
        // Two DWORD counts followed by a variable-length ULONG_PTR array on x64.
        // ERROR_MORE_DATA fails the run instead of silently sampling a subset.
        let mut ids = [0u64; 1025];
        // SAFETY: the x64 buffer is aligned to ULONG_PTR and includes both counts.
        unsafe {
            check(QueryInformationJobObject(
                self.0.as_raw_handle(),
                JobObjectBasicProcessIdList,
                ids.as_mut_ptr().cast(),
                size_of_val(&ids) as u32,
                null_mut(),
            ))?;
        }
        let count = (ids[0] >> 32) as usize;
        if count != ids[0] as u32 as usize || count >= ids.len() {
            return Err(io::Error::other("incomplete job process list"));
        }
        Ok(ids[1..][..count].iter().map(|&id| id as u32).collect())
    }

    pub fn sample(&self, pid: u32) -> io::Result<Sample> {
        let [mut start, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
        let mut member = 0;
        let mut memory = PROCESS_MEMORY_COUNTERS_EX2 {
            cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32,
            PrivateWorkingSetSize: usize::MAX,
            ..Default::default()
        };
        // SAFETY: query-only process handle stays live across all calls. Check membership
        // after opening to avoid attributing a reused PID outside the measured job.
        unsafe {
            let handle = own(OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ,
                0,
                pid,
            ))?;
            let raw = handle.as_raw_handle();
            check(IsProcessInJob(raw, self.0.as_raw_handle(), &mut member))?;
            if member == 0 {
                return Err(io::Error::other("process left job"));
            }
            check(GetProcessTimes(
                raw,
                &mut start,
                &mut exit,
                &mut kernel,
                &mut user,
            ))?;
            check(K32GetProcessMemoryInfo(
                raw,
                (&raw mut memory).cast(),
                memory.cb,
            ))?;
        }
        if memory.PrivateWorkingSetSize == usize::MAX || memory.cb as usize != size_of_val(&memory)
        {
            return Err(io::Error::other(
                "private working set unavailable; check Windows updates",
            ));
        }
        Ok(Sample {
            identity: (
                pid,
                (u64::from(start.dwHighDateTime) << 32) | u64::from(start.dwLowDateTime),
            ),
            resident: memory.PrivateWorkingSetSize,
            committed: memory.PrivateUsage,
        })
    }
}
