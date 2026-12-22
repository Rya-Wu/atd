use super::*;
pub(super) struct Watch(pub(super) HANDLE);
impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: this owns the successful FindFirstChangeNotification handle.
        unsafe {
            FindCloseChangeNotification(self.0);
        }
    }
}

impl Scheduler {
    fn read(&mut self) -> Option<bool> {
        use atd_win_contracts::config;
        let mut data = config::data_dir().ok()?;
        // Tray-only startup can precede the first service request after an upgrade.
        if !config::exists(&data).ok()? {
            let local = config::local_dir().ok()?;
            if !local.join(config::MIGRATED).try_exists().ok()? {
                data = local;
            }
        }
        let file = data.join("wake.json");
        if !config::exists(&file).ok()? {
            *self = Self::default();
            return Some(true);
        }
        let mut content = Vec::new();
        use std::io::Read;
        std::fs::File::open(file)
            .ok()?
            .take(65537)
            .read_to_end(&mut content)
            .ok()?;
        let rows: Vec<Value> = serde_json::from_slice(&content).ok()?;
        if rows == self.snapshot {
            return Some(true);
        }
        let mut next = Self::default();
        let at = now();
        let mut complete = true;
        for r in rows {
            if next.add(&r, at, self).is_some() {
                next.snapshot.push(r);
            } else {
                // Retry rejected rows at the next explicit reload without
                // dropping a different trigger's working subscription.
                complete = false;
            }
        }
        *self = next;
        Some(complete)
    }

    fn add(&mut self, r: &Value, at: u64, previous: &Self) -> Option<()> {
        let version = r["version"].as_u64()?;
        let seconds = r["seconds"].as_u64()?;
        let start = r["started"].as_u64()?;
        match r["kind"].as_str()? {
            "every" | "feishu" if (60..=604800).contains(&seconds) => {
                let due = previous
                    .periods
                    .iter()
                    .copied()
                    .find(|(id, interval, _)| *id == version && *interval == seconds)
                    .map_or(
                        at + seconds - at.saturating_sub(start) % seconds,
                        |(_, _, due)| due,
                    );
                self.periods.push((version, seconds, due));
            }
            "idle" if (60..=604800).contains(&seconds) => {
                self.idle = Some((
                    version,
                    seconds * 1000,
                    previous.idle.filter(|i| i.0 == version).and_then(|i| i.2),
                ))
            }
            "daily" | "weekday" | "git" if seconds < 86400 => self.alarms.push(Alarm {
                id: version,
                minute: seconds / 60,
                weekdays: r["kind"] == "weekday" || (r["kind"] == "git" && r["weekdays"] == true),
                last_day: previous
                    .alarms
                    .iter()
                    .find(|a| a.id == version)
                    .map_or(0, |a| a.last_day),
            }),
            "after" => {
                self.after = Some(version);
                if previous.after == self.after {
                    self.finished = previous.finished;
                }
            }
            "watch" => {
                let path = r["path"].as_str()?;
                if !matches!(
                    path.as_bytes(),
                    [b'A'..=b'Z' | b'a'..=b'z', b':', b'\\', ..]
                ) || path.contains('\0')
                {
                    return None;
                }
                // SAFETY: local path is NUL-terminated, no child directory scanning.
                let handle = unsafe {
                    FindFirstChangeNotificationW(
                        wide(path).as_ptr(),
                        0,
                        FILE_NOTIFY_CHANGE_FILE_NAME
                            | FILE_NOTIFY_CHANGE_DIR_NAME
                            | FILE_NOTIFY_CHANGE_LAST_WRITE,
                    )
                };
                if handle == INVALID_HANDLE_VALUE {
                    return None;
                }
                if previous
                    .watch
                    .as_ref()
                    .is_some_and(|(id, _)| *id == version)
                {
                    self.changed = previous.changed;
                }
                self.watch = Some((version, Watch(handle)));
            }
            _ => return None,
        }

        Some(())
    }

    pub fn reload(&mut self, app: &App) {
        let text = match self.read() {
            Some(true) => return,
            Some(false) => tr(
                "Some automations could not start. Check the folder and rules.",
                "部分自动化无法启动，请检查目录和规则。",
            ),
            None => {
                *self = Self::default();
                tr(
                    "Automation paused. Check the folder and rules.",
                    "自动化已暂停，请检查目录与规则。",
                )
            }
        };
        app.tray(NIM_MODIFY, Some(text));
        app.notice(text);
    }
}
