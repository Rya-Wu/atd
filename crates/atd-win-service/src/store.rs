mod conversations;
mod images;
use atd_win_contracts::Id;
pub(crate) use images::pictures;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::{
    fs::{self, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

pub type Result<T> = std::result::Result<T, String>;
pub fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub struct Store {
    pub db: Connection,
    pub dir: PathBuf,
    pub active_gate: Option<fs::File>,
}

impl Store {
    // Reserve the WAL writer before reading end_pos. A deferred transaction
    // cannot upgrade a stale snapshot after a different conversation commits.
    pub fn write_tx(&self) -> Result<rusqlite::Transaction<'_>> {
        rusqlite::Transaction::new_unchecked(&self.db, rusqlite::TransactionBehavior::Immediate)
            .map_err(error)
    }

    pub fn reader(dir: &Path) -> Result<Self> {
        let db = Connection::open_with_flags(
            dir.join("tasks.sqlite"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .map_err(error)?;
        Ok(Self {
            db,
            dir: dir.to_owned(),
            active_gate: None,
        })
    }

    pub fn open(dir: &Path) -> Result<Self> {
        fs::create_dir_all(dir).map_err(error)?;
        let db = Connection::open(dir.join("tasks.sqlite")).map_err(error)?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
        PRAGMA cache_size=-1024;
        CREATE TABLE IF NOT EXISTS tasks(id INTEGER PRIMARY KEY,title TEXT NOT NULL,profile TEXT NOT NULL,end_pos INTEGER DEFAULT 0,updated INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS effects(task INTEGER,call TEXT,PRIMARY KEY(task,call));
        CREATE TABLE IF NOT EXISTS archived(task INTEGER PRIMARY KEY);
        CREATE TABLE IF NOT EXISTS automation_tasks(task INTEGER PRIMARY KEY);
        CREATE TRIGGER IF NOT EXISTS clean_automation_tasks AFTER DELETE ON tasks
            BEGIN DELETE FROM automation_tasks WHERE task=OLD.id; END;
        CREATE TABLE IF NOT EXISTS task_spaces(task INTEGER PRIMARY KEY,space TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS spaces(id TEXT PRIMARY KEY,name TEXT,folder TEXT UNIQUE COLLATE NOCASE,mode TEXT);
        CREATE TABLE IF NOT EXISTS preferences(name TEXT PRIMARY KEY,value TEXT);
        CREATE TABLE IF NOT EXISTS runs(task INTEGER PRIMARY KEY,operation INTEGER,data TEXT,state TEXT);
        CREATE TABLE IF NOT EXISTS controls(task INTEGER,operation INTEGER,note TEXT,pause INTEGER);
        CREATE TABLE IF NOT EXISTS member_chat(task INTEGER,member TEXT,seq INTEGER,question TEXT,answer TEXT,PRIMARY KEY(task,member,seq));
        CREATE TABLE IF NOT EXISTS task_plans(task INTEGER PRIMARY KEY,steps TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS graphs(task INTEGER PRIMARY KEY,data TEXT);
        CREATE TABLE IF NOT EXISTS compact_counts(task INTEGER PRIMARY KEY,total INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS checkpoints(task INTEGER PRIMARY KEY,through INTEGER NOT NULL,summary TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS request_metrics(task INTEGER PRIMARY KEY REFERENCES tasks(id) ON DELETE CASCADE,data TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS context_usage(task INTEGER PRIMARY KEY,used INTEGER NOT NULL,budget INTEGER NOT NULL,trimmed INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS messages(task INTEGER,start INTEGER,len INTEGER,PRIMARY KEY(task,start));
        CREATE TABLE IF NOT EXISTS message_times(task INTEGER PRIMARY KEY,at INTEGER NOT NULL);
        CREATE TRIGGER IF NOT EXISTS clean_message_times AFTER DELETE ON tasks
            BEGIN DELETE FROM message_times WHERE task=OLD.id; END;
        CREATE TABLE IF NOT EXISTS message_images(task INTEGER,start INTEGER,ordinal INTEGER,data TEXT NOT NULL,PRIMARY KEY(task,start,ordinal),FOREIGN KEY(task,start) REFERENCES messages(task,start) ON DELETE CASCADE);
        CREATE TABLE IF NOT EXISTS prompt_inputs(task INTEGER,start INTEGER,op INTEGER UNIQUE,PRIMARY KEY(task,start));
        CREATE TABLE IF NOT EXISTS ops(id INTEGER PRIMARY KEY,task INTEGER,status TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS approvals(id INTEGER PRIMARY KEY,task INTEGER UNIQUE,data TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS denials(reason TEXT,at_time INTEGER DEFAULT (unixepoch()));
        CREATE TABLE IF NOT EXISTS library(kind TEXT,name TEXT,body TEXT,PRIMARY KEY(kind,name));").map_err(error)?;
        Ok(Self {
            db,
            dir: dir.to_owned(),
            active_gate: None,
        })
    }

    pub fn record_denial(&self, reason: &str) {
        let category = match reason {
            "Gateway blocked by organization policy"
            | "Cannot read organization policy"
            | "Invalid gateway policy" => "organization policy",
            "当前仅允许本机网关，请检查连接设置"
            | "该地址属于公网，请在模型设置中允许公网访问"
            | "该域名解析到公网，请在模型设置中允许公网访问" => {
                "network boundary"
            }
            "Gateway TLS verification failed. Check the hostname and Windows CA store." => {
                "certificate"
            }
            _ => return,
        };
        let _ = self
            .db
            .execute("INSERT INTO denials(reason) VALUES(?1)", [category]);
        let _ = self.db.execute(
            "DELETE FROM denials WHERE rowid <= (SELECT max(rowid)-500 FROM denials)",
            [],
        );
    }

    pub fn claim(&self, id: Id, task: Id) -> Result<()> {
        if self
            .db
            .execute(
                "INSERT OR IGNORE INTO ops VALUES(?1,?2,'active')",
                params![id.get(), task.get()],
            )
            .map_err(error)?
            == 0
        {
            return Err("Duplicate operation. Open the task to review its result.".into());
        }
        Ok(())
    }

    pub fn status(&self, id: Id, state: &str) -> Result<()> {
        self.db
            .execute(
                "UPDATE ops SET status=?2 WHERE id=?1",
                params![id.get(), state],
            )
            .map_err(error)?;
        Ok(())
    }

    pub(crate) fn log(&self, id: Id) -> PathBuf {
        self.dir.join(format!("{id}.jsonl"))
    }

    pub fn append(&self, id: Id, message: &Value, op: Id) -> Result<()> {
        self.append_group(id, &[message], op)
    }
    pub fn append_group(&self, id: Id, messages: &[&Value], op: Id) -> Result<()> {
        let tx = self.write_tx()?;
        self.write_records(id, messages.iter().copied(), op)?;
        tx.commit().map_err(error)
    }
    pub(crate) fn write_record(&self, id: Id, message: &Value, op: Id) -> Result<()> {
        self.write_records(id, [message], op)
    }

    // The caller holds the WAL writer. Flush one contiguous group before its
    // SQLite index and run checkpoint can commit. A failed group remains an
    // unindexed tail handled by the same recovery path as a single record.
    pub(crate) fn write_records<'a>(
        &self,
        id: Id,
        messages: impl IntoIterator<Item = &'a Value>,
        op: Id,
    ) -> Result<()> {
        let tx = &self.db;
        let mut pos: u64 = tx
            .query_row("SELECT end_pos FROM tasks WHERE id=?1", [id.get()], |r| {
                r.get(0)
            })
            .map_err(error)?;
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.log(id))
            .map_err(error)?;
        let end = file.metadata().map_err(error)?.len();
        if end < pos {
            return Err("Incomplete task log. Repair required.".into());
        }
        if end > pos {
            file.seek(SeekFrom::Start(pos)).map_err(error)?;
            let mut tail =
                fs::File::create_new(self.dir.join(format!("{id}-{op}.partial"))).map_err(error)?;
            std::io::copy(&mut file, &mut tail).map_err(error)?;
            tail.sync_all().map_err(error)?;
            file.set_len(pos).map_err(error)?;
        }
        file.seek(SeekFrom::Start(pos)).map_err(error)?;
        for message in messages {
            let (bytes, at) = images::log_bytes(message)?;
            if bytes.len() > 2_000_000 {
                return Err("Message is too large".into());
            }
            file.write_all(&bytes)
                .and_then(|_| file.write_all(b"\n"))
                .map_err(error)?;
            tx.execute(
                "INSERT INTO messages VALUES(?1,?2,?3)",
                params![id.get(), pos, bytes.len()],
            )
            .map_err(error)?;
            self.save_images(id, pos, message)?;
            self.record_message_time(id, message, at)?;
            // Until the first answer/tool effect is committed, a cancelled or failed
            // input is display-only. The marker shares the message's transaction.
            if message["role"] == "user" && message["atd_steer"] != true {
                tx.execute(
                    "INSERT INTO prompt_inputs VALUES(?1,?2,?3)",
                    params![id.get(), pos, op.get()],
                )
                .map_err(error)?;
            } else {
                tx.execute("DELETE FROM prompt_inputs WHERE op=?1", [op.get()])
                    .map_err(error)?;
            }
            pos += bytes.len() as u64 + 1;
        }
        file.sync_data().map_err(error)?;
        tx.execute(
            "UPDATE tasks SET end_pos=?2,updated=?3 WHERE id=?1",
            params![id.get(), pos, op.get()],
        )
        .map_err(error)?;
        Ok(())
    }

    pub fn omitted_inputs(
        &self,
        id: Id,
        from: u64,
        to: u64,
    ) -> Result<std::collections::BTreeSet<u64>> {
        let mut stmt=self.db.prepare(
            "SELECT p.start FROM prompt_inputs p JOIN ops o ON p.op=o.id
             WHERE p.task=?1 AND p.start>=?2 AND p.start<?3 AND o.status IN ('failed','interrupted')"
        ).map_err(error)?;
        stmt.query_map([id.get(), from, to], |row| row.get(0))
            .map_err(error)?
            .collect::<rusqlite::Result<_>>()
            .map_err(error)
    }

    pub fn page(&self, id: Id, through: u64, before: u64) -> Result<(Vec<Value>, u64)> {
        self.read_page(id, through, before, |_, _| Ok(true))
    }

    fn read_page(
        &self,
        id: Id,
        through: u64,
        before: u64,
        mut include: impl FnMut(u64, &mut Value) -> Result<bool>,
    ) -> Result<(Vec<Value>, u64)> {
        let mut stmt = self
            .db
            .prepare("SELECT start,len FROM messages WHERE task=?1 AND start>=?2 AND start<?3 ORDER BY start DESC LIMIT 40")
            .map_err(error)?;
        let rows = stmt
            .query_map([id.get(), through, before], |r| {
                Ok((r.get::<_, u64>(0)?, r.get::<_, usize>(1)?))
            })
            .map_err(error)?;
        let mut result = Vec::new();
        let mut rows = rows.peekable();
        if rows.peek().is_none() {
            return Ok((result, through));
        }
        let omitted = self.omitted_inputs(id, through, before)?;
        let mut file = fs::File::open(self.log(id)).map_err(error)?;
        let mut buf = Vec::new();
        let mut remaining = 2_000_000;
        let mut earliest = through;
        for row in rows {
            let (start, len) = row.map_err(error)?;
            if len > remaining {
                if result.is_empty() {
                    return Err("单条历史消息过大，请缩小附件后新建对话。".into());
                }
                break;
            }
            remaining -= len;
            file.seek(SeekFrom::Start(start)).map_err(error)?;
            buf.resize(len, 0);
            file.read_exact(&mut buf).map_err(error)?;
            let mut entry: Value = serde_json::from_slice(&buf).map_err(error)?;
            if omitted.contains(&start) {
                entry["atd_omitted"] = Value::Bool(true);
            }
            if !include(start, &mut entry)? {
                if result.is_empty() {
                    return Err("单条历史图片过大".into());
                }
                break;
            }
            earliest = start;
            result.push(entry);
        }
        result.reverse();
        Ok((result, earliest))
    }

    // A fresh user message supersedes the pending operation without approving it.
    // Only consume the exact prompt shown by the host, with the new message's commit.
    pub fn replace_run(&self, task: Id, supersedes: Option<Id>) -> Result<()> {
        if let Some(id) = supersedes {
            let removed = self
                .db
                .execute(
                    "DELETE FROM approvals WHERE task=? AND id=?",
                    params![task.get(), id.get()],
                )
                .map_err(error)?;
            if removed != 1 {
                return Err("审批状态已变化，请重新打开对话。".into());
            }
            self.status(id, "denied")?;
        }
        self.db
            .execute("DELETE FROM graphs WHERE task=?", [task.get()])
            .map_err(error)?;
        self.db
            .execute("DELETE FROM controls WHERE task=?", [task.get()])
            .map_err(error)?;
        self.db
            .execute("DELETE FROM runs WHERE task=?", [task.get()])
            .map_err(error)?;
        Ok(())
    }

    pub fn pending(&self, task: Id) -> Result<Option<(u64, String)>> {
        self.db
            .query_row(
                "SELECT id,data FROM approvals WHERE task=?1",
                [task.get()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(error)
    }
}
