mod subscriptions;
use super::*;
use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};
use subscriptions::Watch;
use windows_sys::Win32::{Storage::FileSystem::*, System::SystemInformation::GetTickCount};

pub const MENU: u16 = 910;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

struct Alarm {
    id: u64,
    minute: u64,
    weekdays: bool,
    last_day: u64,
}
#[derive(Default)]
pub struct Scheduler {
    alarms: Vec<Alarm>,
    snapshot: Vec<Value>,
    periods: Vec<(u64, u64, u64)>,
    idle: Option<(u64, u64, Option<u32>)>,
    watch: Option<(u64, Watch)>,
    changed: Option<u64>,
    running: bool,
    after: Option<u64>,
    finished: Option<u64>,
    completed: bool,
    empty: bool,
}

impl Scheduler {
    fn completed_turn(&mut self) {
        if self.after.is_some() {
            self.finished = Some(now());
        }
    }

    pub fn receive(&mut self, app: &mut App, reply: Reply) {
        let Some(reply) = app.route_reply(reply, || self.completed_turn()) else {
            return;
        };
        if matches!(reply, Reply::ImageHint(..) | Reply::Query(_)) {
            app.web_reply(reply);
            return;
        }
        if !self.running {
            if matches!(
                reply,
                Reply::Message(Event::Finished {
                    outcome: atd_win_contracts::Outcome::Completed
                })
            ) && matches!(app.pending, Pending::Sent | Pending::Approved)
                && app.approval.is_none()
            {
                self.completed_turn();
            }
            let update = matches!(&reply, Reply::Message(Event::Workspace { .. }))
                || matches!(reply, Reply::End(_)) && matches!(app.pending, Pending::Library)
                || matches!(&reply, Reply::Message(Event::Info { text }) if text == "Cleared: credentials");
            app.web_reply(reply);
            if update {
                self.reload(app)
            }
            return;
        }
        match reply {
            Reply::Message(Event::History { entries }) => {
                app.entries = entries;
                let rows = app
                    .entries
                    .iter()
                    .map(|(id, name)| (id.to_string(), name))
                    .collect::<Vec<_>>();
                app.post(serde_json::json!({"type":"automationHistory","entries":rows}));
            }
            Reply::Message(Event::Info { text }) if text == "automation_idle" => {
                self.empty = true;
            }
            Reply::Message(Event::Finished { outcome }) => {
                self.completed = matches!(outcome, atd_win_contracts::Outcome::Completed)
            }
            Reply::End(result) => {
                self.running = false;
                app.cancel = None;

                let text = if self.completed && result.is_ok() {
                    tr(
                        "Automation complete. See History.",
                        "自动化已完成，请查看历史。",
                    )
                } else {
                    tr(
                        "Automation stopped or failed. Check the rules and model.",
                        "自动化停止或失败，请检查规则和模型。",
                    )
                };
                if !self.empty || !self.completed || result.is_err() {
                    app.notice(text);
                    app.tray(NIM_MODIFY, Some(text));
                }
                if matches!(app.pending, Pending::Background { workspace: true }) {
                    app.request(Action::Workspace);
                } else if let Some(open) = app.drafts.queued_open.take() {
                    app.pending = Pending::Other;
                    app.command(open);
                } else {
                    app.pending = Pending::Other;
                }
            }
            _ => {}
        }
    }

    fn fire(&mut self, app: &mut App, id: u64, key: u64) {
        self.running = true;
        self.completed = false;
        self.empty = false;
        app.request(Action::Library {
            command: format!("automation fire {id} {key}"),
        });
        app.pending = Pending::Background { workspace: false };
    }

    // Wait alongside UI messages. No worker thread, polling loop or running service
    // is needed to retain a directory handle or a future deadline.
    pub fn wait(&mut self, app: &mut App) -> bool {
        if self.snapshot.is_empty() || app.running() || app.approval.is_some() {
            // SAFETY: wait until a message or worker notification is queued.
            unsafe {
                MsgWaitForMultipleObjectsEx(0, null(), u32::MAX, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            }
            return true;
        }
        let at = now();
        if let (Some(id), Some(key)) = (self.after, self.finished.take()) {
            self.fire(app, id, key);
            return false;
        }
        let mut delay = u32::MAX as u64;
        if !self.alarms.is_empty() {
            let mut t = windows_sys::Win32::Foundation::SYSTEMTIME::default();
            // SAFETY: GetLocalTime initializes this stack value synchronously.
            unsafe {
                windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
            }
            let (day, minute) =
                atd_win_contracts::local_slot(t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute);

            for alarm in &mut self.alarms {
                if alarm.weekdays && !(1..=5).contains(&t.wDayOfWeek) {
                    delay = delay.min((86400 - minute * 60 - u64::from(t.wSecond.min(59))) * 1000);
                    continue;
                }
                if minute == alarm.minute && day > alarm.last_day {
                    alarm.last_day = day;
                    let id = alarm.id;
                    self.fire(app, id, day);
                    return false;
                }
                let minutes = if minute < alarm.minute {
                    alarm.minute - minute
                } else {
                    1440 + alarm.minute - minute
                };
                delay = delay.min((minutes * 60 - u64::from(t.wSecond.min(59))) * 1000);
            }
        }
        for (id, interval, due) in &mut self.periods {
            if at >= *due {
                let key = at - (at - *due) % *interval;
                *due = key + *interval;
                let id = *id;
                self.fire(app, id, key);
                return false;
            }
            delay = delay.min((*due - at) * 1000);
        }
        if let Some((id, ms, last)) = self.idle {
            let mut input = LASTINPUTINFO {
                cbSize: size_of::<LASTINPUTINFO>() as u32,
                dwTime: 0,
            };
            // SAFETY: this query fills the supplied fixed-size structure.
            if unsafe { GetLastInputInfo(&mut input) } != 0 {
                // SAFETY: read-only tick query, wraps at the same boundary as dwTime.
                let elapsed = unsafe { GetTickCount() }.wrapping_sub(input.dwTime) as u64;
                if elapsed >= ms && last != Some(input.dwTime) {
                    self.idle = Some((id, ms, Some(input.dwTime)));
                    self.fire(app, id, at);
                    return false;
                }
                delay = delay.min(if elapsed >= ms { ms } else { ms - elapsed });
            } else {
                delay = delay.min(ms)
            }
        }
        let mut handle = null_mut();
        if let Some((id, watch)) = &self.watch {
            if let Some(deadline) = self.changed {
                if deadline <= at {
                    self.changed = None;
                    self.fire(app, *id, at);
                    return false;
                }
                delay = delay.min((deadline - at) * 1000);
            } else {
                handle = watch.0
            }
        }
        let count = u32::from(!handle.is_null());
        // SAFETY: the sole optional handle remains alive throughout this call.
        let result = unsafe {
            MsgWaitForMultipleObjectsEx(
                count,
                &handle,
                delay as u32,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            )
        };
        if result == WAIT_TIMEOUT {
            return false;
        }
        if result == count {
            return true;
        }
        if result == WAIT_OBJECT_0
            && count == 1
            // SAFETY: only re-arm a signaled, live change notification.
            && unsafe { FindNextChangeNotification(handle) } != 0
        {
            self.changed = Some(now() + 3);
        } else {
            let text = if count == 1 {
                self.watch = None;
                self.changed = None;
                self.snapshot.retain(|r| r["kind"] != "watch");
                tr(
                    "Folder watch failed. Check the configured folder.",
                    "目录监听已暂停，请检查目录后重新打开自动化。",
                )
            } else {
                *self = Self::default();
                tr(
                    "Automation wait failed. Recheck rules.",
                    "自动化监听失败，请检查规则。",
                )
            };
            app.tray(NIM_MODIFY, Some(text));
            app.notice(text);
        }
        false
    }
}
