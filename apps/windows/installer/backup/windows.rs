use std::{ffi::c_void, io, path::Path, ptr::null_mut};
use windows::core::HSTRING;
use windows_sys::Win32::{Foundation::HANDLE, Storage::FileSystem::*};

pub(super) fn require_space(dir: &Path, needed: u64) -> io::Result<()> {
    let path = HSTRING::from(dir.as_os_str());
    let mut free = 0;
    // SAFETY: the directory string and free-space output live through the call.
    if unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut free, null_mut(), null_mut()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if free < needed {
        return Err(io::Error::other(format!(
            "备份需要 {}，可用空间为 {}。请清理磁盘后重试。",
            super::size(needed),
            super::size(free)
        )));
    }
    Ok(())
}

// Use the native copier for large databases so progress advances within a
// single file and Windows retains file attributes and alternate streams.
pub(super) fn copy(src: &Path, dest: &Path, mut update: impl FnMut(u64)) -> io::Result<()> {
    unsafe extern "system" fn progress(
        _: i64,
        transferred: i64,
        _: i64,
        _: i64,
        _: u32,
        _: u32,
        _: HANDLE,
        _: HANDLE,
        data: *const c_void,
    ) -> u32 {
        // SAFETY: CopyFileExW calls synchronously with the pointer supplied below.
        let callback = unsafe { &mut *data.cast_mut().cast::<&mut dyn FnMut(u64)>() };
        callback(transferred as u64);
        PROGRESS_CONTINUE
    }
    let from = HSTRING::from(src.as_os_str());
    let to = HSTRING::from(dest.as_os_str());
    let mut callback: &mut dyn FnMut(u64) = &mut update;
    // SAFETY: the NUL-terminated paths and scoped callback stay live through
    // this synchronous copy. No cancellation flag is supplied.
    let ok = unsafe {
        CopyFileExW(
            from.as_ptr(),
            to.as_ptr(),
            Some(progress),
            std::ptr::from_mut(&mut callback).cast(),
            null_mut(),
            COPY_FILE_FAIL_IF_EXISTS,
        )
    };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
