use super::files;
use std::{io::Read, path::Path};

fn line(private: &Path, path: &Path) -> Option<String> {
    let local = files::public_file(path, private).ok()?;
    let file = local.open().ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut value = String::new();
    file.take(4097).read_to_string(&mut value).ok()?;
    let text = value.trim_end_matches(['\r', '\n']);
    (value.len() <= 4096 && !text.chars().any(char::is_control)).then(|| text.to_owned())
}

// Like branch_log, never execute repository code. Only follow a linked
// worktree's administrative directory if it points back to this checkout.
pub(crate) fn current(private: &Path, root: &Path) -> Option<String> {
    let git = root.join(".git");
    let head = line(private, &git.join("HEAD")).or_else(|| {
        let marker = line(private, &git)?;
        let admin = Path::new(marker.strip_prefix("gitdir: ")?);
        let worktrees = admin.parent()?;
        if worktrees.file_name()? != "worktrees" || worktrees.parent()?.file_name()? != ".git" {
            return None;
        }
        let backlink = line(private, &admin.join("gitdir"))?;
        if Path::new(&backlink) != git {
            return None;
        }
        line(private, &admin.join("HEAD"))
    })?;
    let name = head.strip_prefix("ref: refs/heads/")?;
    (!name.is_empty() && !name.chars().any(char::is_whitespace)).then(|| name.to_owned())
}
