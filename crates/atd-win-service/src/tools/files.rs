mod change;
mod lookup;
mod ranking;
pub(super) use change::Change;
pub(super) use lookup::{excerpts, ranges, read_lines, search, search_preview};
use std::{
    fs::{File, OpenOptions},
    io,
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Component, Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_SHARE_READ, FILE_SHARE_WRITE, GetDriveTypeW, GetFinalPathNameByHandleW,
};

pub(crate) fn check_component(path: &Path) -> Result<(), String> {
    for component in path.components() {
        match component {
            Component::Normal(part) => {
                let name = part.to_str().ok_or("Invalid filename")?;
                let stem = name
                    .split('.')
                    .next()
                    .unwrap_or_default()
                    .trim_end()
                    .to_ascii_uppercase();
                if name.ends_with([' ', '.'])
                    || name.contains([':', '\0'])
                    || matches!(
                        stem.as_str(),
                        "CON" | "CONIN$" | "CONOUT$" | "NUL" | "AUX" | "PRN"
                    )
                    || ((stem.starts_with("COM") || stem.starts_with("LPT"))
                        && stem.chars().count() == 4
                        && stem.ends_with([
                            '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³',
                        ]))
                {
                    return Err("Reserved Windows filename".into());
                }
            }
            Component::CurDir => {}
            _ => return Err("Expected a relative path within the workspace".into()),
        }
    }
    Ok(())
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn verify(file: &File, path: &Path) -> Result<(), String> {
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err("Reparse points are not supported".into());
    }
    let mut buffer = vec![0u16; 32768];
    // SAFETY: the handle stays open while the API fills the supplied UTF-16 buffer.
    let count = unsafe {
        GetFinalPathNameByHandleW(
            file.as_raw_handle(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            0,
        )
    } as usize;
    if count == 0 || count >= buffer.len() {
        return Err(io::Error::last_os_error().to_string());
    }
    let resolved = String::from_utf16(&buffer[..count]).map_err(|e| e.to_string())?;
    let expected = path.to_str().ok_or("Expected a Unicode path")?;
    if !resolved
        .strip_prefix(r"\\?\")
        .is_some_and(|p| p.eq_ignore_ascii_case(expected))
    {
        return Err("Target changed or redirected".into());
    }
    Ok(())
}

/// Keep the directory chain open without delete sharing until the operation finishes.
pub(crate) struct Local {
    pub path: PathBuf,
    _parents: Vec<File>,
}
impl Local {
    pub fn new(path: &Path) -> Result<Self, String> {
        let mut parts = path.components();
        let Some(Component::Prefix(prefix)) = parts.next() else {
            return Err("Expected an absolute local path".into());
        };
        let std::path::Prefix::Disk(letter) = prefix.kind() else {
            return Err("Network and device paths are disabled".into());
        };
        if parts.next() != Some(Component::RootDir) {
            return Err("Drive-relative path blocked".into());
        }
        let mut current = PathBuf::from(format!("{}:\\", letter as char));
        // SAFETY: the root name is a NUL-terminated drive designator.
        if !matches!(unsafe { GetDriveTypeW(wide(&current).as_ptr()) }, 2 | 3) {
            return Err("Only fixed and removable local drives are allowed".into());
        }
        check_component(parts.as_path())?;
        let mut parents = Vec::new();
        for part in parts {
            if parents.len() >= 64 {
                return Err("Path depth exceeds 64".into());
            }
            let dir = OpenOptions::new()
                .access_mode(0)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                .open(&current)
                .map_err(|e| e.to_string())?;
            verify(&dir, &current)?;
            parents.push(dir);
            current.push(part);
        }
        Ok(Self {
            path: current,
            _parents: parents,
        })
    }
    pub fn open(&self) -> Result<File, String> {
        let file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&self.path)
            .map_err(|e| e.to_string())?;
        verify(&file, &self.path)?;
        Ok(file)
    }
}

pub(super) fn target(root: &Path, relative: &str, private: &Path) -> Result<Local, String> {
    let sub = Path::new(relative);
    check_component(sub)?;
    public_file(&root.join(sub), private)
}

pub(crate) fn public_file(path: &Path, private: &Path) -> Result<Local, String> {
    let target = Local::new(path)?;
    let lowercase = target.path.to_string_lossy().to_lowercase();
    let local = atd_win_contracts::config::local_dir().map_err(|e| e.to_string())?;
    if [
        crate::config::home(private)?.to_path_buf(),
        local.with_file_name("AtdWin-Backups"),
        local,
    ]
    .iter()
    .any(|path| Path::new(&lowercase).starts_with(path.to_string_lossy().to_lowercase()))
    {
        return Err("Application data is private".into());
    }
    Ok(target)
}

pub(super) fn revision(file: &File) -> Result<String, String> {
    let m = file.metadata().map_err(|e| e.to_string())?;
    Ok(format!(
        "{}:{}:{}",
        m.creation_time(),
        m.last_write_time(),
        m.len()
    ))
}
