//! Migrate the old local store under an exclusive lock. Only publish the
//! conversation database and its byte-indexed logs together, as one directory.
use crate::{
    library::{bot, skills},
    store::{Result, error},
};
use atd_win_contracts::config::{self, exists};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

pub(crate) fn home(data: &Path) -> Result<&Path> {
    data.parent().ok_or_else(|| "找不到 Piu 配置目录".into())
}

pub(crate) fn skill_dir(home: &Path) -> PathBuf {
    home.join("skill")
}

pub(crate) fn parse_json<T: serde::de::DeserializeOwned>(name: &str, bytes: &[u8]) -> Result<T> {
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    serde_json::from_slice(bytes).map_err(|e| {
        format!(
            "{name} 格式有误，请检查第 {} 行第 {} 列。",
            e.line(),
            e.column()
        )
    })
}

pub(crate) fn prepare() -> Result<PathBuf> {
    let home = config::ensure_home().map_err(error)?;
    let data = config::data_dir().map_err(error)?;
    let skills = skill_dir(&home);
    fs::create_dir_all(&skills).map_err(error)?;
    exists(&skills).map_err(error)?;

    let old = config::local_dir().map_err(error)?;
    let done = old.join(config::MIGRATED);
    if !exists(&old).map_err(error)? {
        fs::create_dir_all(&old).map_err(error)?;
    }
    if !exists(&done).map_err(error)? {
        let lock = lock_file(&old.join("piu-migration.lock"))?;
        lock.lock().map_err(error)?;
        if !exists(&done).map_err(error)? {
            migrate(&old, &home, &data)?;
            // Deleting a new configuration later must not resurrect legacy data.
            File::create_new(done).map_err(error)?;
        }
    }
    fs::create_dir_all(&data).map_err(error)?;
    exists(&data).map_err(error)?;
    exists(&data.join("tasks.sqlite")).map_err(error)?;
    Ok(data)
}

fn lock_file(path: &Path) -> Result<File> {
    exists(path).map_err(error)?;
    File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .map_err(error)
}

fn snapshot(from: &Path, to: &Path) -> Result<()> {
    let db = Connection::open_with_flags(from, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(error)?;
    db.backup(rusqlite::MAIN_DB, to, None).map_err(error)
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    if exists(from)? && !exists(to)? {
        let mut temp = tempfile::NamedTempFile::new_in(
            to.parent()
                .ok_or_else(|| io::Error::other("无效的迁移目录"))?,
        )?;
        io::copy(&mut File::open(from)?, &mut temp)?;
        temp.as_file().sync_all()?;
        temp.persist_noclobber(to)?;
    }
    Ok(())
}

fn migrate(old: &Path, home: &Path, data: &Path) -> Result<()> {
    // Older versions serialize turns and maintenance with this gate.
    let gate = lock_file(&old.join("active.lock"))?;
    gate.try_lock()
        .map_err(|_| "请先退出旧版 Piu，再迁移配置")?;
    for name in ["gateways.json", "mcp.json"] {
        copy(&old.join(name), &home.join(name)).map_err(error)?;
    }
    // A pre-created empty folder has no state to prefer over the legacy store.
    if exists(data).map_err(error)? {
        if fs::read_dir(data).map_err(error)?.next().is_none() {
            fs::remove_dir(data).map_err(error)?;
        } else if !exists(&data.join("tasks.sqlite")).map_err(error)?
            && exists(&old.join("tasks.sqlite")).map_err(error)?
        {
            return Err(
                "新数据目录中已有其他文件，请移出 .piu\\data 后重试。旧数据已保留。".into(),
            );
        } else {
            return Ok(());
        }
    }

    let stage = tempfile::Builder::new()
        .prefix(".data-")
        .tempdir_in(home)
        .map_err(error)?;
    let dir = stage.path();
    for item in fs::read_dir(old).map_err(error)? {
        let item = item.map_err(error)?;
        let path = item.path();
        if path
            .extension()
            .is_some_and(|ext| ext == "jsonl" || ext == "partial")
            || item.file_name() == "wake.json"
        {
            copy(&path, &dir.join(item.file_name())).map_err(error)?;
        }
    }
    let cache = old.join("tool-output");
    if exists(&cache).map_err(error)? {
        let target = dir.join("tool-output");
        fs::create_dir(&target).map_err(error)?;
        for item in fs::read_dir(&cache).map_err(error)? {
            let item = item.map_err(error)?;
            let path = item.path();
            let dest = target.join(item.file_name());
            if item.file_name() == "knowledge.sqlite" && exists(&path).map_err(error)? {
                snapshot(&path, &dest)?;
            } else if path.extension().is_some_and(|ext| ext == "txt") {
                copy(&path, &dest).map_err(error)?;
            }
        }
    }
    let path = old.join("tasks.sqlite");
    let db = dir.join("tasks.sqlite");
    if exists(&path).map_err(error)? {
        snapshot(&path, &db)?;
    }
    export(&Connection::open(&db).map_err(error)?, home)?;
    fs::rename(dir, data).map_err(error)
}

fn export(db: &Connection, home: &Path) -> Result<()> {
    let mut permission = String::from("ask");
    let mut hints = true;
    if db.table_exists(None, "preferences").map_err(error)? {
        let preference = |key: &str| {
            db.query_row("SELECT value FROM preferences WHERE name=?", [key], |row| {
                row.get::<_, String>(0)
            })
            .optional()
            .map_err(error)
        };
        if let Some(value) = preference("permission")?
            && matches!(value.as_str(), "ask" | "auto" | "full")
        {
            permission = value;
        }
        hints = preference("hints")?.as_deref() != Some("off");
        db.execute(
            "DELETE FROM preferences WHERE name IN ('permission','hints')",
            [],
        )
        .map_err(error)?;
    }
    config::update(|settings| {
        settings.entry("permission").or_insert(permission.into());
        settings.entry("hints").or_insert(hints.into());
    })
    .map_err(error)?;

    let library = db.table_exists(None, "library").map_err(error)?;
    bot::migrate(db, home, library)?;
    if library {
        skills::migrate(db, &skill_dir(home))?;
        // Only the new staged copy is modified. The old database stays intact.
        db.execute_batch(
            "DELETE FROM library WHERE kind IN ('skill','bot'); DROP TABLE IF EXISTS skill_files;",
        )
        .map_err(error)?;
    }
    Ok(())
}
