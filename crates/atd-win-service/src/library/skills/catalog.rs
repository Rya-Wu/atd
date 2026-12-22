use super::{ENTRY, Result, Skill, Store, disk, disk_name, occupied, root};
use crate::tools::files::Local;
use atd_win_contracts::config::exists;
use rusqlite::Connection;
use std::{
    collections::{BTreeMap, btree_map::Entry},
    fs,
    path::{Path, PathBuf},
};

pub(in crate::library) struct Installed {
    pub(super) location: Location,
    pub(in crate::library) document: String,
}

pub(super) enum Location {
    Folder(PathBuf),
    Markdown(PathBuf),
}

impl Location {
    pub(super) fn path(&self) -> &Path {
        match self {
            Self::Folder(dir) | Self::Markdown(dir) => dir,
        }
    }

    pub(super) fn entry(&self) -> PathBuf {
        match self {
            Self::Folder(dir) => dir.join(ENTRY),
            Self::Markdown(file) => file.clone(),
        }
    }
}

#[derive(Default)]
pub(in crate::library) struct Catalog {
    pub(in crate::library) items: BTreeMap<String, Installed>,
    pub(super) issues: Vec<String>,
}

fn load(location: Location) -> Result<(String, Installed)> {
    let file = Local::new(&location.entry()).map_err(|_| "技能目录不可用或包含链接")?;
    if !exists(&file.path).map_err(|_| "SKILL.md 不可读取或是链接")? {
        return Err("缺少 SKILL.md，请将它直接放在技能文件夹内".into());
    }
    let bytes = disk::read(&file, ENTRY, 65536)
        .map_err(|_| "请检查 SKILL.md 是否可读，大小不得超过 64 KiB")?;
    let raw = std::str::from_utf8(&bytes).map_err(|_| "SKILL.md 需要 UTF-8 编码")?;
    let raw = raw.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    if raw.trim().is_empty() || raw.contains('\0') {
        return Err("SKILL.md 需要有效的技能正文".into());
    }
    let (name, document) = if raw
        .lines()
        .next()
        .is_some_and(|line| line.trim_end() == "---")
    {
        let skill = Skill::parse(&raw)?;
        let document = skill.document()?;
        (skill.name, document)
    } else {
        // Legacy skills have no header. Only these derive their identity from the folder.
        let Location::Folder(dir) = &location else {
            return Err("独立技能文件需包含 YAML 文件头、name 和 description".into());
        };
        let name = dir
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| disk_name(s))
            .ok_or("无文件头的旧技能需使用有效的文件夹名")?;
        (name.to_owned(), raw)
    };
    Ok((name, Installed { location, document }))
}

pub(in crate::library) fn catalog(s: &Store) -> Result<Catalog> {
    discover(&s.db, &root(s)?)
}

pub(super) fn discover(db: &Connection, primary: &Path) -> Result<Catalog> {
    let mut catalog = Catalog::default();
    for root in [primary.to_owned(), primary.with_file_name("skills")] {
        let label = root.file_name().unwrap_or_default().to_string_lossy();
        match exists(&root) {
            Ok(false) => continue,
            Err(_) => {
                catalog.issues.push(format!("{label} 目录不可用或是链接"));
                continue;
            }
            _ => {}
        }
        let Ok(_guard) = Local::new(&root).and_then(|dir| dir.open()) else {
            catalog
                .issues
                .push(format!("无法读取 {label} 目录，请检查权限"));
            continue;
        };
        let Ok(entries) = fs::read_dir(&root) else {
            catalog
                .issues
                .push(format!("请检查 {label} 是否为可读取的文件夹"));
            continue;
        };
        let mut found = Vec::new();
        for entry in entries {
            let Ok(entry) = entry else {
                catalog
                    .issues
                    .push(format!("无法读取 {label} 中的项目，请检查权限"));
                continue;
            };
            let folder = entry.file_name().to_string_lossy().into_owned();
            if folder.starts_with('.') {
                continue;
            }
            let source = format!("{label}/{folder}");
            let Ok(kind) = entry.file_type() else {
                catalog
                    .issues
                    .push(format!("{source} 无法读取，请检查权限"));
                continue;
            };
            let location = if kind.is_dir() {
                Location::Folder(entry.path())
            } else if kind.is_file() && folder.to_ascii_lowercase().ends_with(".md") {
                Location::Markdown(entry.path())
            } else {
                if kind.is_symlink() {
                    catalog.issues.push(format!("{source} 不支持链接"));
                }
                continue;
            };
            match load(location) {
                Ok((name, _)) if occupied(db, &name)? => {
                    catalog
                        .issues
                        .push(format!("{source} 的名称 {name} 与现有指令冲突"));
                }
                Ok((name, skill)) => {
                    let priority = match skill.location {
                        Location::Folder(_) if folder.eq_ignore_ascii_case(&name) => 0,
                        Location::Folder(_) => 1,
                        Location::Markdown(_) => 2,
                    };
                    found.push((priority, name, skill, source))
                }
                Err(reason) => catalog.issues.push(format!("{source} · {reason}")),
            }
        }
        // Prefer the canonical folder within each root. A legacy entry never
        // shadows a skill under the primary root, even when that skill was renamed.
        found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.3.cmp(&b.3)));
        for (_, name, skill, source) in found {
            match catalog.items.entry(name) {
                Entry::Vacant(slot) => {
                    slot.insert(skill);
                }
                Entry::Occupied(slot) => {
                    let chosen = slot.get().location.path();
                    let relative = chosen
                        .strip_prefix(primary.parent().unwrap_or(primary))
                        .unwrap_or(chosen);
                    catalog.issues.push(format!(
                        "{source} 与 {} 的技能名 {} 重复，已优先使用后者",
                        relative.display(),
                        slot.key()
                    ));
                }
            }
        }
    }
    catalog.issues.sort();
    Ok(catalog)
}

pub(super) fn find(s: &Store, name: &str) -> Result<Option<Installed>> {
    if !disk_name(name) || occupied(&s.db, name)? {
        return Ok(None);
    }
    // Most lookups are for an exact primary path. Scan only to resolve aliases
    // or legacy folders, using the same conflict order as the settings list.
    if let Ok((id, installed)) = load(Location::Folder(root(s)?.join(name)))
        && id == name
    {
        return Ok(Some(installed));
    }
    Ok(catalog(s)?.items.remove(name))
}
