//! The desktop and the per-request service share one user configuration.
use serde_json::{Map, Value};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

pub type Settings = Map<String, Value>;
pub const MIGRATED: &str = "piu-migrated-v1";
const MAX_BYTES: u64 = 256 * 1024;

pub fn data_dir() -> io::Result<PathBuf> {
    Ok(home()?.join("data"))
}

pub fn local_dir() -> io::Result<PathBuf> {
    let path = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| io::Error::other("无法定位 LOCALAPPDATA"))?
        .join("AtdWin");
    Ok(path)
}

pub fn home() -> io::Result<PathBuf> {
    std::env::home_dir()
        .filter(|p| p.is_absolute())
        .map(|p| p.join(".piu"))
        .ok_or_else(|| io::Error::other("无法定位 Piu 用户配置目录"))
}

/// Never follow a redirected configuration directory or file.
pub fn exists(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_attributes() & 0x400 != 0 => Err(io::Error::other(format!(
            "配置路径不能是链接 {}",
            path.display()
        ))),
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

pub fn ensure_home() -> io::Result<PathBuf> {
    let dir = home()?;
    fs::create_dir_all(&dir)?;
    exists(&dir)?;
    Ok(dir)
}

pub fn read() -> io::Result<Settings> {
    let dir = home()?;
    let path = dir.join("piu.json");
    if !exists(&dir)? || !exists(&path)? {
        return Ok(Settings::new());
    }
    let mut bytes = Vec::new();
    File::open(&path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::Error::other("piu.json 超过 256 KiB"));
    }
    serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes))
        .map_err(|e| io::Error::other(format!("piu.json 格式有误，{e}")))
}

/// Serialize read-modify-replace across the host and concurrent service processes.
pub fn update(edit: impl FnOnce(&mut Settings)) -> io::Result<()> {
    let dir = ensure_home()?;
    let local = local_dir()?;
    fs::create_dir_all(&local)?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(local.join("piu-config.lock"))?;
    lock.lock()?;
    let mut settings = read()?;
    let previous = settings.clone();
    edit(&mut settings);
    if settings == previous && dir.join("piu.json").try_exists()? {
        return Ok(());
    }
    let mut bytes = serde_json::to_vec_pretty(&settings)?;
    bytes.push(b'\n');
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::Error::other("piu.json 超过 256 KiB"));
    }
    let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
    tmp.write_all(&bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(dir.join("piu.json"))?;
    Ok(())
}
