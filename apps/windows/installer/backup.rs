use crate::{
    payload::{check_entry, check_path},
    progress::Progress,
};
use std::{
    fs, io,
    path::Path,
    time::{Duration, Instant},
};

#[cfg(windows)]
mod windows;

const INTERVAL: Duration = Duration::from_millis(500);

#[derive(Default, PartialEq)]
struct Count {
    files: u64,
    bytes: u64,
}

fn size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / 1048576.0)
    }
}

// Use directory enumeration metadata on Windows. Both passes reject links
// before descending and only exclude the host-owned cache at the data root.
fn visit(
    dir: &Path,
    skip_webview: bool,
    handle: &mut dyn FnMut(&Path, &fs::Metadata) -> io::Result<()>,
) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let info = entry.metadata()?;
        if skip_webview && info.is_dir() && entry.file_name().eq_ignore_ascii_case("WebView2") {
            continue;
        }
        let path = entry.path();
        check_entry(&path, &info)?;
        handle(&path, &info)?;
        if info.is_dir() {
            visit(&path, false, handle)?;
        }
    }
    Ok(())
}

struct Transfer<'a> {
    total: Count,
    done: Count,
    last: Instant,
    notify: &'a mut dyn FnMut(Progress),
}

impl Transfer<'_> {
    fn report(&mut self, stage: &'static str, partial: u64, force: bool) {
        if !force && self.last.elapsed() < INTERVAL {
            return;
        }
        self.last = Instant::now();
        let bytes = self.done.bytes + partial;
        let percent = if self.done == self.total {
            100
        } else {
            bytes
                .saturating_mul(100)
                .checked_div(self.total.bytes)
                .unwrap_or_else(|| 100 * self.done.files / self.total.files.max(1))
                .min(99) as u8
        };
        (self.notify)(Progress {
            stage,
            detail: format!(
                "已复制 {} / {} 个文件 · {} / {}",
                self.done.files,
                self.total.files,
                size(bytes),
                size(self.total.bytes)
            ),
            percent: Some(percent),
        });
    }

    fn copy(
        &mut self,
        from: &Path,
        to: &Path,
        skip_webview: bool,
        label: &'static str,
    ) -> io::Result<()> {
        self.report(label, 0, true);
        visit(from, skip_webview, &mut |src, info| {
            let dest = to.join(src.strip_prefix(from).map_err(io::Error::other)?);
            if info.is_dir() {
                fs::create_dir(&dest)?;
            } else {
                let bytes = self.copy_file(src, &dest, info.len(), label).map_err(|e| {
                    match e.raw_os_error() {
                        Some(32 | 33) => io::Error::new(
                            io::ErrorKind::WouldBlock,
                            format!(
                                "文件仍被占用：{}。请关闭占用该文件的程序后重试。",
                                src.display()
                            ),
                        ),
                        Some(112 | 39) => e,
                        _ => io::Error::new(e.kind(), format!("{} {e}", src.display())),
                    }
                })?;
                self.done.files += 1;
                self.done.bytes += bytes;
            }
            self.report(label, 0, false);
            Ok(())
        })
    }

    fn copy_file(
        &mut self,
        src: &Path,
        dest: &Path,
        len: u64,
        label: &'static str,
    ) -> io::Result<u64> {
        #[cfg(windows)]
        if len >= 1024 * 1024 {
            windows::copy(src, dest, |partial| {
                self.report(label, partial.min(len), false)
            })?;
            return Ok(fs::metadata(dest)?.len());
        }
        #[cfg(not(windows))]
        let _ = (len, label);
        fs::copy(src, dest)
    }
}

pub fn save(
    data: &Path,
    profile: &Path,
    id: &str,
    notify: &mut dyn FnMut(Progress),
) -> io::Result<()> {
    let backups = data.with_file_name("AtdWin-Backups");
    check_path(&backups)?;
    let sources = [
        (data, id.to_owned(), true, "正在备份本地数据"),
        (profile, format!("{id}-piu"), false, "正在备份对话和设置"),
    ];
    // Measure once without collecting a potentially large list of paths.
    let mut total = Count::default();
    let mut last = Instant::now();
    notify(Progress::step("正在统计需要备份的文件"));
    for (source, _, skip, _) in &sources {
        if check_path(source)? {
            visit(source, *skip, &mut |_, info| {
                if info.is_file() {
                    total.files += 1;
                    total.bytes += info.len();
                }
                if last.elapsed() >= INTERVAL {
                    last = Instant::now();
                    notify(Progress {
                        stage: "正在统计需要备份的文件",
                        detail: format!("已找到 {} 个文件 · {}", total.files, size(total.bytes)),
                        percent: None,
                    });
                }
                Ok(())
            })?;
        }
    }
    fs::create_dir_all(&backups)?;
    #[cfg(windows)]
    windows::require_space(&backups, total.bytes)?;
    let mut transfer = Transfer {
        total,
        done: Count::default(),
        last,
        notify,
    };
    // Keep both copies temporary until both have succeeded. A failed second
    // copy must not leave an orphaned first backup on every retry.
    let mut pending = Vec::new();
    for (source, name, skip, label) in sources {
        if check_path(source)? {
            let temp = tempfile::Builder::new()
                .prefix("backup-")
                .tempdir_in(&backups)?;
            transfer.copy(source, temp.path(), skip, label)?;
            pending.push((temp, backups.join(name)));
        }
    }
    if transfer.done != transfer.total {
        return Err(io::Error::other(
            "备份期间数据发生变化。请退出 Piu 并停用浏览器助手后重试。",
        ));
    }
    for (temp, dest) in pending {
        fs::rename(temp.path(), dest)?;
    }
    transfer.report("用户数据备份完成", 0, true);
    Ok(())
}
