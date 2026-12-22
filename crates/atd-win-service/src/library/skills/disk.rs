use super::catalog::Location;
use super::{
    ENTRY, Result, Store, catalog, disk_name, error,
    package::{EXPANDED, valid},
};
use crate::tools::files::Local;
use atd_win_contracts::config::exists;
use rusqlite::Connection;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub(super) fn root(s: &Store) -> Result<PathBuf> {
    Ok(crate::config::skill_dir(crate::config::home(&s.dir)?))
}

fn relative(path: &str) -> Result<&Path> {
    if path.len() > 1024 || !path.split('/').all(valid) {
        return Err("无效的技能文件路径".into());
    }
    Ok(Path::new(path))
}

pub(crate) fn file(s: &Store, name: &str, path: &str) -> Result<Vec<u8>> {
    let skill = catalog::find(s, name)?.ok_or("未找到该 SKILL")?;
    if path
        .split('/')
        .any(|part| part.eq_ignore_ascii_case(".git"))
    {
        return Err("技能资源不包括 Git 仓库数据".into());
    }
    let target = match skill.location {
        Location::Folder(dir) => Local::new(&dir.join(relative(path)?))?,
        Location::Markdown(file) if path == ENTRY => Local::new(&file)?,
        Location::Markdown(_) => return Err("独立技能文件没有附带资源".into()),
    };
    read(&target, path, EXPANDED)
}

pub(super) fn read(target: &Local, path: &str, remaining: usize) -> Result<Vec<u8>> {
    let source = target.open()?;
    if !source.metadata().map_err(error)?.is_file() {
        return Err("请指定技能文件".into());
    }
    let limit = if path.eq_ignore_ascii_case(ENTRY) {
        remaining.min(65536)
    } else {
        remaining
    };
    let mut bytes = Vec::new();
    source
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(error)?;
    if bytes.len() > limit {
        return Err("技能文件过大".into());
    }
    Ok(bytes)
}

pub(super) fn paths(location: &Location) -> Result<Vec<String>> {
    match location {
        Location::Folder(dir) => Ok(scan(dir, Local::new)?.files),
        Location::Markdown(_) => Ok(vec![ENTRY.into()]),
    }
}

pub(super) struct Listing {
    pub files: Vec<String>,
    pub directories: usize,
}

// Installed skills live inside private storage. External imports must use the
// public path guard at every level, even when the selected root is public.
pub(super) fn scan(dir: &Path, access: impl Fn(&Path) -> Result<Local>) -> Result<Listing> {
    let mut stack = vec![String::new()];
    let mut files = Vec::new();
    let mut remaining = EXPANDED as u64;
    let mut directories = 0;
    while let Some(prefix) = stack.pop() {
        let local = access(&dir.join(&prefix))?;
        let _guard = local.open()?;
        let mut seen = BTreeSet::new();
        for entry in fs::read_dir(&local.path).map_err(error)? {
            let entry = entry.map_err(error)?;
            let part = entry
                .file_name()
                .into_string()
                .map_err(|_| "技能文件名无效")?;
            let path = format!("{prefix}{part}");
            relative(&path)?;
            if !seen.insert(part.to_lowercase()) {
                return Err("技能中有仅大小写不同的重复路径".into());
            }
            let metadata = entry.metadata().map_err(error)?;
            if !exists(&entry.path()).map_err(error)? {
                return Err("技能文件已变更".into());
            }
            if part.eq_ignore_ascii_case(".git") {
                continue;
            }
            if metadata.is_dir() {
                directories += 1;
                stack.push(format!("{path}/"));
            } else if metadata.is_file() {
                remaining = remaining
                    .checked_sub(metadata.len())
                    .ok_or("技能超过 64 MiB")?;
                files.push(path);
            } else {
                return Err("技能中只能包含普通文件".into());
            }
            // ZIPs can omit directory entries. Count their files independently.
            if files.len() > 1024 || directories > 1024 {
                return Err("技能文件过多".into());
            }
        }
    }
    files.sort();
    Ok(Listing { files, directories })
}

// Staging directories start with a dot and are excluded from skill discovery.
// The reviewed document is authoritative even if the source carried other metadata.
pub(super) fn install(
    root: &Path,
    name: &str,
    doc: &str,
    mut files: BTreeMap<String, Vec<u8>>,
) -> Result<()> {
    if !disk_name(name) {
        return Err("无效的技能名称".into());
    }
    let dir = root.join(name);
    let target = Local::new(&dir)?;
    if exists(&dir).map_err(error)? {
        return Err("已有同名技能目录，请先移除或改名".into());
    }
    let stage = tempfile::tempdir_in(root).map_err(error)?;
    files.insert(ENTRY.into(), doc.as_bytes().to_vec());
    let mut remaining = EXPANDED;
    for (path, bytes) in files {
        remaining = remaining
            .checked_sub(bytes.len())
            .ok_or("技能超过 64 MiB")?;
        let dest = stage.path().join(relative(&path)?);
        fs::create_dir_all(dest.parent().ok_or("技能文件路径无效")?).map_err(error)?;
        let local = Local::new(&dest)?;
        let mut file = File::create_new(&local.path).map_err(error)?;
        file.write_all(&bytes).map_err(error)?;
        file.sync_all().map_err(error)?;
    }
    fs::rename(stage.path(), &target.path).map_err(error)
}

pub(super) fn save(s: &Store, name: &str, doc: &str) -> Result<()> {
    let root = root(s)?;
    let Some(skill) = catalog::find(s, name)? else {
        return install(&root, name, doc, BTreeMap::new());
    };
    let target = Local::new(&skill.location.entry())?;
    let dir = target.path.parent().ok_or("技能目录无效")?;
    if !exists(&target.path).map_err(error)? {
        return Err("同名目录缺少 SKILL.md".into());
    }
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(error)?;
    temp.write_all(doc.as_bytes()).map_err(error)?;
    temp.as_file().sync_all().map_err(error)?;
    temp.persist(target.path).map_err(error)?;
    Ok(())
}

pub(super) fn remove(s: &Store, name: &str) -> Result<()> {
    let skill = catalog::find(s, name)?.ok_or("未找到该 SKILL")?;
    // Move exactly the registered file or skill folder. Its siblings may be other skills.
    let home = crate::config::home(&s.dir)?;
    let retired = home.join("removed-skills");
    fs::create_dir_all(&retired).map_err(error)?;
    exists(&retired).map_err(error)?;
    let target = tempfile::tempdir_in(&retired).map_err(error)?;
    let source = skill.location.path();
    let filename = source.file_name().ok_or("技能路径无效")?;
    let dest = Local::new(&target.path().join(filename))?;
    fs::rename(source, &dest.path).map_err(error)?;
    let _ = target.keep();
    Ok(())
}

pub(crate) fn migrate(db: &Connection, root: &Path) -> Result<()> {
    let installed = catalog::discover(db, root)?;
    let legacy = root.with_file_name("skills");
    let has_legacy = exists(&legacy).map_err(error)?;
    let has_files = db.table_exists(None, "skill_files").map_err(error)?;
    let mut query = db
        .prepare("SELECT name,body FROM library WHERE kind='skill'")
        .map_err(error)?;
    let mut rows = query.query([]).map_err(error)?;
    while let Some(row) = rows.next().map_err(error)? {
        let name: String = row.get(0).map_err(error)?;
        let doc: String = row.get(1).map_err(error)?;
        if !disk_name(&name) {
            return Err(format!(
                "旧技能名称无法用作目录名，原数据仍保留在 tasks.sqlite 中：{name}"
            ));
        }
        if installed.items.contains_key(&name)
            || exists(&root.join(&name)).map_err(error)?
            || has_legacy && exists(&legacy.join(&name)).map_err(error)?
        {
            continue;
        }
        let mut files = BTreeMap::new();
        if has_files {
            let mut q = db
                .prepare("SELECT path,content FROM skill_files WHERE skill=? AND path!='SKILL.md'")
                .map_err(error)?;
            let mut entries = q.query([&name]).map_err(error)?;
            while let Some(entry) = entries.next().map_err(error)? {
                files.insert(entry.get(0).map_err(error)?, entry.get(1).map_err(error)?);
            }
        }
        install(root, &name, &doc, files).map_err(|e| format!("迁移技能 {name} 失败，{e}"))?;
    }
    Ok(())
}
