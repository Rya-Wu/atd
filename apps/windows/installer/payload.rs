use crate::progress::Progress;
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
    check_entry(path, &m)?;
    Ok(true)
}

pub fn check_entry(path: &Path, m: &fs::Metadata) -> io::Result<()> {
    #[cfg(windows)]
    let linked = std::os::windows::fs::MetadataExt::file_attributes(m) & 0x400 != 0;
    #[cfg(not(windows))]
    let linked = m.is_symlink();
    if linked {
        return Err(io::Error::other(format!(
            "拒绝链接目录或文件 {}",
            path.display()
        )));
    }
    Ok(())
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
        "browser-extension/style.css",
        "browser-extension/icon-16.png",
        "browser-extension/icon-32.png",
        "browser-extension/icon-64.png",
        "browser-extension/icon-128.png"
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

pub fn deploy(
    root: &Path,
    data: &Path,
    profile: &Path,
    mut stage: impl FnMut(Progress),
) -> io::Result<()> {
    let active = root.join("current");
    let snapshots = root.join("snapshots");
    stage(Progress::step("检查已有安装"));
    let existing = check_path(&active)?;
    let target = version(MANIFEST)?;
    check_path(&snapshots)?;
    check_path(data)?;
    check_path(profile)?;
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
        if old > target {
            return Err(io::Error::other("已安装较新版本，已阻止降级"));
        }
        Some(old)
    } else {
        None
    };
    stage(Progress::step("解包与完整性校验"));
    let temp = tempfile::Builder::new().prefix("stage-").tempdir_in(root)?;
    unpack(temp.path())?;
    let policy = if existing { &active } else { root }.join("gateway-policy.json");
    if check_path(&policy)? {
        fs::copy(policy, temp.path().join("gateway-policy.json"))?;
    }
    // Validate and stage the complete payload before asking the running app to quit.
    #[cfg(windows)]
    let _host = crate::shutdown::close_host(&active, &mut stage)?;
    let Some([a, b, c]) = previous else {
        return fs::rename(temp.path(), active);
    };
    #[cfg(windows)]
    let browser = crate::shutdown::stop_helpers(&active, &mut stage)?;
    let repair = [a, b, c] == target;
    stage(Progress::step("准备保存原程序"));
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
    if repair {
        stage(Progress::step("同版本修复，保留原有用户数据"));
        fs::write(staging.path().join("app-only"), b"")?;
    } else {
        crate::backup::save(data, profile, &id, &mut stage)?;
    }
    // Only promote the staging directory before moving the existing app.
    // A failed restore must never let TempDir remove the previous version.
    fs::rename(staging.path(), &saved)?;
    let old = saved.join("app");
    stage(Progress::step("替换程序文件"));
    #[cfg(windows)]
    drop(browser);
    if let Err(error) = move_current(&active, &old) {
        if repair {
            let _ = fs::remove_file(saved.join("app-only"));
        }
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

// Windows may briefly retain an image handle after the process has exited.
fn move_current(active: &Path, old: &Path) -> io::Result<()> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        match fs::rename(active, old) {
            Err(e)
                if cfg!(windows)
                    && matches!(e.raw_os_error(), Some(5 | 32 | 33))
                    && std::time::Instant::now() < deadline =>
            {
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            result => return result,
        }
    }
}
