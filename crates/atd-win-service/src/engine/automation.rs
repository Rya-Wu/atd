pub(super) mod panel;
mod runner;
mod sources;
use super::*;
use rusqlite::OptionalExtension;
pub(crate) use sources::{local_source, send_text, sender, source, source_label, sources};
use std::{
    io::Write,
    time::{SystemTime, UNIX_EPOCH},
};

const HELP: &str = "自动化 / Automation · 高级命令 / Advanced commands\r\n每隔分钟 / Interval: automation every 30 Hello\r\n空闲分钟 / Idle: automation idle 10 Hello\r\n目录变化 / Changes: automation watch C:\\Work | Hello\r\n对话完成后 / After chat: automation after Hello\r\n关闭全部 / Remove all: automation off\r\n每种限一项，仅在 Atd 运行时生效。仅发送指定文本，不读取文件。\r\nOne per type while Atd runs. Sends only the specified text, no file contents.";

#[derive(Serialize, Deserialize, PartialEq)]
struct Rule {
    kind: String,
    version: Id,
    seconds: u64,
    path: String,
    prompt: String,
    profile: String,
    config: String,
    bot: Option<Bot>,
    #[serde(default)]
    source: String,
    #[serde(default)]
    mentions_only: bool,
    #[serde(default)]
    weekdays: bool,
    #[serde(default)]
    instructions_digest: Option<String>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn rule(s: &Store, id: Id, command: &str) -> Result<Rule> {
    let (kind, args) = command.split_once(' ').ok_or(HELP)?;
    let (seconds, path, prompt) = match kind {
        "daily" | "weekday" => {
            let (time, body) = args.split_once(' ').ok_or(HELP)?;
            let minute = atd_win_contracts::clock_minutes(time).ok_or("Use HH:MM")?;
            (minute * 60, String::new(), body)
        }
        "every" | "idle" => {
            let (n, p) = args.split_once(' ').ok_or(HELP)?;
            let minutes = n
                .parse::<u64>()
                .ok()
                .filter(|n| (1..=10080).contains(n))
                .ok_or("Use 1–10080 minutes")?;
            (minutes * 60, String::new(), p)
        }
        "after" => (0, String::new(), args),
        "watch" => {
            let (p, prompt) = args.split_once('|').ok_or(HELP)?;
            let p = p.trim();
            if !local(p) {
                return Err("请选择本机固定磁盘上的目录".into());
            }
            let canonical = std::fs::canonicalize(p).map_err(error)?;
            let path = canonical
                .to_str()
                .and_then(|p| p.strip_prefix(r"\\?\"))
                .ok_or("无法读取目录")?;
            if !canonical.is_dir()
                || !local(path)
                || canonical.starts_with(std::fs::canonicalize(&s.dir).map_err(error)?)
            {
                return Err("请选择 AtdWin 数据目录以外的本地文件夹".into());
            }
            (0, path.to_owned(), prompt.trim())
        }
        _ => return Err(HELP.into()),
    };
    if prompt.trim().is_empty() || prompt.len() > 4096 {
        return Err(HELP.into());
    }
    let (bot, body) = bot::route(s, prompt.trim())?;
    if body.is_empty() || bot.as_ref().is_some_and(|b| !b.background) {
        return Err("请填写任务内容，并为所选 Bot 开启后台权限".into());
    }
    Ok(Rule {
        source: String::new(),
        mentions_only: false,
        weekdays: false,
        instructions_digest: bot.as_ref().map(|b| digest(s, b)).transpose()?,
        bot,
        kind: kind.into(),
        version: id,
        seconds,
        path,
        prompt: prompt.trim().into(),
        profile: gateway::fingerprint(&s.dir)?,
        config: gateway::authorization_settings(&s.dir)?,
    })
}

fn local(p: &str) -> bool {
    let Some([letter, b':', b'\\']) = p.as_bytes().get(..3) else {
        return false;
    };
    if !letter.is_ascii_alphabetic() || p.contains('\0') {
        return false;
    }
    let root = [*letter as u16, 58, 92, 0];
    // SAFETY: root is a NUL-terminated drive root.
    unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(root.as_ptr()) == 3 }
}

// The legacy command parser must never be able to confirm an app preview by ID alone.
const LEGACY_PREVIEW: u8 = 0;
const ACTIVE: u8 = 1;
// State 2 is a paused task retained for editing.
const PANEL_PREVIEW: u8 = 3;

fn stage(s: &Store, r: &Rule, state: u8) -> Result<()> {
    s.db.execute(
        "INSERT INTO wake_rules VALUES(?,?,?,?,0,0)
         ON CONFLICT(kind,enabled) DO UPDATE SET id=excluded.id,data=excluded.data",
        params![
            r.version.get(),
            r.kind,
            state,
            serde_json::to_string(r).map_err(error)?
        ],
    )
    .map_err(error)?;
    Ok(())
}

fn activate(s: &Store, r: &Rule) -> Result<()> {
    s.db.execute(
        "DELETE FROM wake_rules WHERE kind=? AND enabled IN (1,2)",
        [&r.kind],
    )
    .map_err(error)?;
    if s.db
        .execute(
            "UPDATE wake_rules SET enabled=1,started=? WHERE id=? AND enabled IN (0,3)",
            params![now(), r.version.get()],
        )
        .map_err(error)?
        != 1
    {
        return Err("预览已失效，请重新预览".into());
    }
    Ok(())
}

fn get(s: &Store, id: Id, enabled: u8) -> Result<Rule> {
    let data: String =
        s.db.query_row(
            "SELECT data FROM wake_rules WHERE id=? AND enabled=?",
            params![id.get(), enabled],
            |r| r.get(0),
        )
        .optional()
        .map_err(error)?
        .ok_or("任务或预览已失效，请重新预览")?;
    let rule: Rule = serde_json::from_str(&data).map_err(error)?;
    verify(s, &rule)?;
    Ok(rule)
}

fn digest(s: &Store, b: &Bot) -> Result<String> {
    use sha2::{Digest, Sha256};
    Ok(format!(
        "{:x}",
        Sha256::digest(b.instructions(s)?.as_bytes())
    ))
}

fn verify(s: &Store, rule: &Rule) -> Result<()> {
    if gateway::fingerprint(&s.dir)? != rule.profile
        || gateway::authorization_settings(&s.dir)? != rule.config
    {
        return Err("连接已更改，请重新预览并授权".into());
    }
    if let Some(b) = &rule.bot {
        b.current(s).map_err(|_| "Bot 已变更，请重新选择并预览")?;
        if !b.background
            || (rule.instructions_digest.is_some() || !b.skills.is_empty())
                && rule.instructions_digest != Some(digest(s, b)?)
        {
            return Err("Bot 或技能已更改，请重新预览并授权".into());
        }
    }
    Ok(())
}

fn timing(r: &Rule) -> String {
    if matches!(r.kind.as_str(), "daily" | "weekday" | "git") {
        format!("{:02}:{:02}", r.seconds / 3600, r.seconds % 3600 / 60)
    } else {
        format!("{}s", r.seconds)
    }
}
fn publish(s: &Store) -> Result<String> {
    let mut q =
        s.db.prepare("SELECT data,started FROM wake_rules WHERE enabled=1")
            .map_err(error)?;
    let mut rows = q.query([]).map_err(error)?;
    let mut snapshot = vec![];
    let mut text = String::from(HELP);
    while let Some(row) = rows.next().map_err(error)? {
        let r: Rule =
            serde_json::from_str(&row.get::<_, String>(0).map_err(error)?).map_err(error)?;
        let started: u64 = row.get(1).map_err(error)?;
        snapshot.push(
            json!({"kind":r.kind,"version":r.version,"seconds":r.seconds,
            "path": if r.kind == "watch" { &r.path } else { "" },
            "started":started,"weekdays":r.weekdays}),
        );
        text.push_str(&format!(
            "\r\n{} · {} {} · {}",
            r.kind,
            timing(&r),
            r.path,
            r.prompt
        ));
    }
    let mut tmp = tempfile::NamedTempFile::new_in(&s.dir).map_err(error)?;
    tmp.write_all(&serde_json::to_vec(&snapshot).map_err(error)?)
        .map_err(error)?;
    tmp.as_file().sync_all().map_err(error)?;
    tmp.persist(s.dir.join("wake.json")).map_err(error)?;
    Ok(text)
}

pub(super) fn dispatch(
    s: &Store,
    task: Id,
    op: Id,
    command: &str,
    emit: &mut Sink<'_>,
) -> Result<()> {
    s.db.execute_batch("CREATE TABLE IF NOT EXISTS wake_rules(id INTEGER PRIMARY KEY,kind TEXT,enabled INTEGER,data TEXT,started INTEGER,last INTEGER,UNIQUE(kind,enabled));
        CREATE TABLE IF NOT EXISTS wake_runs(rule INTEGER PRIMARY KEY,op INTEGER NOT NULL,at INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS wake_seen(rule INTEGER NOT NULL,item TEXT NOT NULL,at INTEGER NOT NULL,PRIMARY KEY(rule,item));
        CREATE TABLE IF NOT EXISTS wake_cursor(rule INTEGER PRIMARY KEY,at INTEGER NOT NULL);
        CREATE TRIGGER IF NOT EXISTS clean_sources AFTER DELETE ON wake_rules
            BEGIN DELETE FROM wake_seen WHERE rule=OLD.id; DELETE FROM wake_cursor WHERE rule=OLD.id; END;
        CREATE TRIGGER IF NOT EXISTS clean_wake_runs AFTER DELETE ON wake_rules
            BEGIN DELETE FROM wake_runs WHERE rule = OLD.id; END;").map_err(error)?;
    let args = command.trim_start_matches("automation ").trim();
    if let Some(args) = args.strip_prefix("fire ") {
        let (id, key) = args.split_once(' ').ok_or(HELP)?;
        let result = runner::run(
            s,
            task,
            op,
            id.parse().map_err(error)?,
            key.parse().map_err(error)?,
        );
        if result.as_ref().is_ok_and(|b| !*b) {
            return emit(Event::Info {
                text: "automation_idle".into(),
            });
        }
        emit(Event::History {
            entries: s.history()?,
        })?;
        return result.map(drop);
    }
    // A failed scheduler hand-off must not silently activate a rule.
    let previous = feishu_credentials(s)?;
    let mut credential = panel::PendingCredential::default();
    let tx = s.db.unchecked_transaction().map_err(error)?;
    let text = if let Some(payload) = args.strip_prefix("panel ") {
        panel::dispatch(s, op, payload, &mut credential)?
    } else if args == "off" {
        s.db.execute("DELETE FROM wake_rules", []).map_err(error)?;
        publish(s)?
    } else if args == "list" {
        publish(s)?
    } else if let Some(id) = args.strip_prefix("enable ") {
        let r = get(s, id.parse().map_err(error)?, LEGACY_PREVIEW)?;
        activate(s, &r)?;
        publish(s)?
    } else {
        let r = rule(s, op, args)?;
        let config: Value = serde_json::from_str(&r.config).map_err(error)?;
        let profile = &config["profiles"][config["selected"].as_str().unwrap_or_default()];
        stage(s, &r, LEGACY_PREVIEW)?;
        format!(
            "允许自动发送以下内容？ / Allow automatic sends?\r\n{} · {} {}\r\n{} · {}\r\n{}\r\n确认启用 / Confirm: automation enable {}",
            r.kind,
            timing(&r),
            r.path,
            profile["base_url"],
            profile["model"],
            format_args!(
                "{}\r\n{}",
                r.bot
                    .as_ref()
                    .map(|b| b.instructions(s))
                    .transpose()?
                    .unwrap_or_default(),
                r.prompt
            ),
            op
        )
    };
    let active = feishu_credentials(s)?;
    tx.commit().map_err(error)?;
    credential.commit();
    for id in previous {
        if !active.contains(&id) {
            gateway::connectors::revoke(id)?;
        }
    }
    emit(Event::Info { text })
}

fn feishu_credentials(s: &Store) -> Result<Vec<Id>> {
    if !s.db.table_exists(None, "wake_rules").map_err(error)? {
        return Ok(vec![]);
    }
    let mut stmt =
        s.db.prepare("SELECT id FROM wake_rules WHERE kind='feishu' AND enabled IN (1,2)")
            .map_err(error)?;
    stmt.query_map([], |r| r.get::<_, u64>(0))
        .map_err(error)?
        .map(|v| Id::new(v.map_err(error)?).ok_or_else(|| "无效的凭证引用".into()))
        .collect()
}

pub(crate) fn clear_credentials(s: &Store) -> Result<()> {
    for id in feishu_credentials(s)? {
        gateway::connectors::revoke(id)?;
        s.db.execute(
            "UPDATE wake_rules SET enabled=2 WHERE id=? AND enabled=1",
            [id.get()],
        )
        .map_err(error)?;
        publish(s)?;
    }
    Ok(())
}
