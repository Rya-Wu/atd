use super::*;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{Cursor, Read},
};
use zip::ZipArchive;

const ZIP_LIMIT: u64 = 32 * 1024 * 1024;
const EXPANDED: usize = 64 * 1024 * 1024;
const ENTRY: &str = "SKILL.md";
pub(super) struct Package {
    pub digest: String,
    pub files: BTreeMap<String, Vec<u8>>,
}
fn valid(part: &str) -> bool {
    !part.is_empty()
        && !part.ends_with([' ', '.'])
        && part.len() <= 255
        && !part.contains([':', '*', '?', '"', '<', '>', '|'])
        && !part.contains(char::is_control)
}
impl Package {
    pub fn open(source: &str) -> Result<Self> {
        let path = Path::new(source);
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
        {
            return Err("请选择一个 ZIP 格式的 SKILL 压缩包。".into());
        }
        let file = File::open(path).map_err(|_| "无法打开压缩包，请重新选择。")?;
        let mut bytes = Vec::new();
        file.take(ZIP_LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(error)?;
        if bytes.len() as u64 > ZIP_LIMIT {
            return Err("ZIP 压缩包不能超过 32 MiB。".into());
        }
        let digest = format!("{:x}", Sha256::digest(&bytes));
        let mut archive = ZipArchive::new(Cursor::new(bytes))
            .map_err(|_| "无法读取 ZIP，请检查压缩包是否完整。")?;
        if archive.len() > 1024
            || archive.has_duplicate_names()
            || archive.has_overlapping_entries().map_err(error)?
        {
            return Err("压缩包条目过多或文件重叠，请重新打包。".into());
        }
        let mut files = BTreeMap::new();
        let mut seen = BTreeSet::new();
        let mut remaining = EXPANDED;
        for i in 0..archive.len() {
            let mut item = archive
                .by_index(i)
                .map_err(|_| "无法解压文件，请使用未加密的普通 ZIP。")?;
            let raw = item.name().map_err(error)?.replace('\\', "/");
            let name = raw.strip_suffix('/').unwrap_or(&raw);
            if name.len() > 1024
                || item.is_symlink()
                || item.enclosed_name().is_none()
                || !name.split('/').all(valid)
                || !seen.insert(name.to_lowercase())
            {
                return Err("压缩包包含重复路径、链接或非法文件名。".into());
            }
            if item.is_dir()
                || name.starts_with("__MACOSX/")
                || name.rsplit('/').next() == Some(".DS_Store")
            {
                continue;
            }
            if !item.is_file() || item.size() > remaining as u64 {
                return Err("解压后总大小不能超过 64 MiB。".into());
            }
            let mut content = Vec::new();
            (&mut item)
                .take(remaining as u64 + 1)
                .read_to_end(&mut content)
                .map_err(|_| "ZIP 文件损坏，请重新打包。")?;
            remaining = remaining
                .checked_sub(content.len())
                .ok_or("解压后总大小不能超过 64 MiB。")?;
            if content.len() as u64 != item.size() {
                return Err("压缩包文件长度不匹配。".into());
            }
            files.insert(name.to_owned(), content);
        }
        let mut entries = files.keys().filter(|p| p.rsplit('/').next() == Some(ENTRY));
        let entry = entries
            .next()
            .ok_or("请在 ZIP 根目录或唯一的顶层文件夹中放置 SKILL.md。")?;
        if entries.next().is_some() || entry.matches('/').count() > 1 {
            return Err("每次只能导入一个 SKILL，请检查 SKILL.md 的位置。".into());
        }
        let prefix = entry.strip_suffix(ENTRY).unwrap_or_default().to_owned();
        if !prefix.is_empty() {
            files = files
                .into_iter()
                .map(|(path, data)| {
                    let relative = path
                        .strip_prefix(&prefix)
                        .ok_or("请只压缩包含 SKILL.md 的技能文件夹。")?;
                    Ok((relative.to_owned(), data))
                })
                .collect::<Result<_>>()?;
        }
        if files[ENTRY].len() > 65536 {
            return Err("SKILL.md 超过 64 KiB。".into());
        }
        Ok(Self { digest, files })
    }
    pub fn preview(&self) -> Result<String> {
        let doc =
            std::str::from_utf8(&self.files[ENTRY]).map_err(|_| "请将 SKILL.md 保存为 UTF-8。")?;
        Ok(serde_json::json!({"digest":self.digest,"document":doc,"files":self.files.keys().collect::<Vec<_>>()}).to_string())
    }
}
