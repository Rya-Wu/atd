use super::*;
use std::{
    fs::File,
    io::{Read, Write},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
};
use windows_sys::Win32::UI::Controls::Dialogs::*;

fn pick(h: HWND, save: bool) -> io::Result<Option<PathBuf>> {
    let mut path = vec![0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        hwndOwner: h,
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        lpstrFilter: w!("UTF-8 (*.txt, *.md)\0*.txt;*.md\0"),
        lpstrDefExt: w!("txt"),
        Flags: OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT
            | if save {
                OFN_NOTESTFILECREATE | OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            },
        ..Default::default()
    };
    // SAFETY: owner and UTF-16 buffer remain live throughout the modal call.
    let chosen = unsafe {
        if save {
            GetSaveFileNameW(&mut dialog)
        } else {
            GetOpenFileNameW(&mut dialog)
        }
    };
    if chosen == 0 {
        // SAFETY: query the last dialog on this thread before any other dialog runs.
        let code = unsafe { CommDlgExtendedError() };
        if code != 0 {
            return Err(io::Error::other(format!(
                "{} (0x{code:X})",
                tr("File dialog failed", "文件对话框失败"),
            )));
        }
        return Ok(None);
    }
    let len = path
        .iter()
        .position(|v| *v == 0)
        .ok_or(io::ErrorKind::InvalidInput)?;
    let path = PathBuf::from(String::from_utf16(&path[..len]).map_err(io::Error::other)?);
    if !path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("txt") || ext.eq_ignore_ascii_case("md"))
    {
        return Err(io::Error::other(tr(
            "Choose a .txt or .md file",
            "请选择 .txt 或 .md 文件",
        )));
    }
    Ok(Some(path))
}

pub(in crate::desktop) fn load(h: HWND) -> io::Result<Option<Workspace>> {
    let Some(path) = pick(h, false)? else {
        return Ok(None);
    };
    let file = File::open(&path)?;
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut data = String::new();
    // UTF-8 needs at most three bytes per UTF-16 code unit plus an optional BOM.
    file.take((3 * MAX_UNITS + 4) as u64)
        .read_to_string(&mut data)?;
    let body = normalize(data.strip_prefix('\u{feff}').unwrap_or(&data));
    if body.encode_utf16().count() > MAX_UNITS || body.contains('\0') {
        return Err(io::Error::other(tr(
            "Choose UTF-8 text up to 524288 UTF-16 units",
            "请选择不超过 524288 个 UTF-16 单元的 UTF-8 文本",
        )));
    }
    Ok(Some(Workspace {
        title: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        body,
    }))
}

// Hold the confirmed destination against writes and renames while staging its replacement.
fn guard_destination(path: &Path) -> io::Result<Option<File>> {
    let file = match File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::Error::other(tr(
            "Choose a regular file to replace",
            "请选择普通文件进行替换",
        )));
    }
    if metadata.permissions().readonly() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(Some(file))
}

pub(in crate::desktop) fn save(h: HWND, body: &str) -> io::Result<Option<String>> {
    let Some(path) = pick(h, true)? else {
        return Ok(None);
    };
    let destination = guard_destination(&path)?;
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut file = NamedTempFile::new_in(parent)?;
    file.write_all(body.as_bytes())?;
    file.as_file().sync_all()?;
    if let Some(guard) = destination {
        // Windows needs delete access for the atomic rename.
        drop(guard);
        file.persist(&path)
    } else {
        file.persist_noclobber(&path)
    }
    .map_err(|e| e.error)?;
    Ok(Some(
        path.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
    ))
}
