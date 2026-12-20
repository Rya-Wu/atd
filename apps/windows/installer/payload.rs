use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

pub const HOST: &str = "atd-win-host.exe";
pub const LOADER: &str = "WebView2Loader.dll";
#[cfg(windows)]
pub const BROWSER_HOST: &str = "browser-host.json";
pub const MANIFEST: &[u8] = include_bytes!(concat!(env!("ATD_PAYLOAD"), "/manifest.json"));

pub fn check_path(path: &Path) -> io::Result<bool> {
    let m = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    #[cfg(windows)]
    let linked = std::os::windows::fs::MetadataExt::file_attributes(&m) & 0x400 != 0;
    #[cfg(not(windows))]
    let linked = m.is_symlink();
    if linked {
        return Err(io::Error::other(format!(
            "拒绝链接目录或文件 {}",
            path.display()
        )));
    }
    Ok(true)
}

fn manifest(bytes: &[u8]) -> io::Result<Value> {
    let v: Value = serde_json::from_slice(bytes)?;
    if v["schema"] != 1 || v["arch"] != "x64" || v["channel"] != "development" {
        return Err(io::Error::other("安装渠道或平台不一致，未更改原安装"));
    }
    Ok(v)
}

pub fn version(bytes: &[u8]) -> io::Result<[u32; 3]> {
    let v = manifest(bytes)?;
    let invalid = || io::Error::other("安装清单版本无效");
    v["version"]
        .as_str()
        .ok_or_else(invalid)?
        .split('.')
        .map(|n| n.parse().map_err(|_| invalid()))
        .collect::<io::Result<Vec<_>>>()?
        .try_into()
        .map_err(|_| invalid())
}

fn hash(data: &[u8]) -> String {
    format!("{:X}", Sha256::digest(data))
}

pub fn unpack(dir: &Path) -> io::Result<()> {
    let v = manifest(MANIFEST)?;
    for subdirectory in ["release", "perf", "browser-extension"] {
        fs::create_dir(dir.join(subdirectory))?;
    }
    macro_rules! files {
        ($($name:literal),+) => {
            [$(
                ($name, include_bytes!(concat!(env!("ATD_PAYLOAD"),"/",$name)).as_slice()),
            )+]
        };
    }
    let artifacts = files!(
        "atd-win-host.exe",
        "atd-win-service.exe",
        "WebView2Loader.dll",
        "browser-host.json",
        "browser-extension/manifest.json",
        "browser-extension/background.js",
        "browser-extension/page.js",
        "browser-extension/popup.html",
        "browser-extension/popup.js",
        "browser-extension/style.css"
    );
    let support = files!(
        "release/README.md",
        "perf/README.md",
        "manifest.json",
        "install.ps1",
        "LICENSE",
        "THIRD-PARTY.txt",
        "README.md"
    );
    for (name, bytes) in artifacts {
        if v["files"][name] != hash(bytes) {
            return Err(io::Error::other(format!("组件校验失败 {name}")));
        }
    }
    for (name, bytes) in artifacts.into_iter().chain(support) {
        let path = dir.join(name);
        fs::write(&path, bytes)?;
        if fs::read(&path)? != bytes {
            return Err(io::Error::other(format!("写入校验失败 {name}")));
        }
    }
    if !fs::read_to_string(dir.join("install.ps1"))?
        .contains(&format!("$manifestHash = '{}'", hash(MANIFEST)))
    {
        return Err(io::Error::other("安装清单校验失败"));
    }
    Ok(())
}

fn copy_tree(from: &Path, to: &Path, data_root: bool) -> io::Result<()> {
    for item in fs::read_dir(from)? {
        let item = item?;
        // The host owns this disposable WebView2 profile. Its GPU cache can
        // remain locked after the app exits. Never traverse it during backup.
        if data_root
            && item.file_name().eq_ignore_ascii_case("WebView2")
            && item.file_type()?.is_dir()
        {
            continue;
        }
        let src = item.path();
        let dest = to.join(item.file_name());
        check_path(&src)?;
        if item.file_type()?.is_dir() {
            fs::create_dir(&dest)?;
            copy_tree(&src, &dest, false)?;
        } else {
            fs::copy(&src, &dest).map_err(|e| {
                if matches!(e.raw_os_error(), Some(32 | 33)) {
                    io::Error::new(
                        io::ErrorKind::WouldBlock,
                        format!(
                            "文件仍被占用：{}。请关闭占用该文件的程序后重试。",
                            src.display()
                        ),
                    )
                } else {
                    io::Error::new(e.kind(), format!("{} {e}", src.display()))
                }
            })?;
        }
    }
    Ok(())
}

pub fn deploy(root: &Path, data: &Path, mut stage: impl FnMut(&str)) -> io::Result<()> {
    let active = root.join("current");
    let snapshots = root.join("snapshots");
    stage("检查已有安装");
    let existing = check_path(&active)?;
    check_path(&snapshots)?;
    check_path(data)?;
    let previous = if existing {
        let path = active.join("manifest.json");
        check_path(&path)?;
        let bytes = fs::read(path)?;
        let previous = manifest(&bytes)?;
        if ![HOST, "atd-win-service.exe"]
            .iter()
            .all(|name| previous["files"][name].is_string())
        {
            return Err(io::Error::other("无法确认原程序目录，已停止安装。"));
        }
        let old = version(&bytes)?;
        if old > version(MANIFEST)? {
            return Err(io::Error::other("已安装较新版本，已阻止降级"));
        }
        Some(old)
    } else {
        None
    };
    stage("解包与完整性校验");
    let temp = tempfile::Builder::new().prefix("stage-").tempdir_in(root)?;
    unpack(temp.path())?;
    let policy = if existing { &active } else { root }.join("gateway-policy.json");
    if check_path(&policy)? {
        fs::copy(policy, temp.path().join("gateway-policy.json"))?;
    }
    let Some([a, b, c]) = previous else {
        return fs::rename(temp.path(), active);
    };
    stage("备份已有版本和用户数据");
    fs::create_dir_all(&snapshots)?;
    let id = format!(
        "{:032x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos()
    );
    let saved = snapshots.join(&id);
    let staging = tempfile::Builder::new()
        .prefix("backup-")
        .tempdir_in(&snapshots)?;
    if data.try_exists()? {
        // Data must remain on the user's local volume even when the
        // application lives on a different drive.
        let backups = data.with_file_name("AtdWin-Backups");
        check_path(&backups)?;
        fs::create_dir_all(&backups)?;
        let pending = tempfile::Builder::new()
            .prefix("backup-")
            .tempdir_in(&backups)?;
        copy_tree(data, pending.path(), true)?;
        fs::rename(pending.path(), backups.join(&id))?;
    }
    // Only promote the staging directory before moving the existing app.
    // A failed restore must never let TempDir remove the previous version.
    fs::rename(staging.path(), &saved)?;
    let old = saved.join("app");
    stage("切换到新版本");
    if let Err(error) = fs::rename(&active, &old) {
        let _ = fs::remove_dir(&saved);
        return Err(error);
    }
    let marker = saved.join("complete");
    if let Err(e) =
        fs::write(&marker, format!("{a}.{b}.{c}")).and_then(|()| fs::rename(temp.path(), &active))
    {
        let _ = fs::remove_file(&marker);
        fs::rename(&old, &active).map_err(|revert| {
            io::Error::other(format!(
                "{e}，恢复失败 {revert}，旧版本位于 {}",
                old.display()
            ))
        })?;
        return Err(e);
    }
    Ok(())
}
