use super::{Id, OptionalExtension, Result, Store, Value, error, params, pictures};
use std::collections::BTreeMap;

fn updates_message_time(message: &Value) -> bool {
    if message["role"] == "user" {
        // Stopped and failed prompts still appear in the transcript, even
        // when omitted from future model context to prevent a replay.
        return message["atd_internal"] != true;
    }
    message["role"] == "assistant"
        && message["atd_partial"] != true
        && message["atd_internal"] != true
        && message["atd_omitted"] != true
        && message["atd_code_inner"] != true
        && message["tool_calls"].as_array().is_none_or(Vec::is_empty)
        && (message["content"]
            .as_str()
            .is_some_and(|text| !text.trim().is_empty())
            || pictures(message).next().is_some())
}

impl Store {
    pub fn create(&self, task: Id, title: &str, profile: &str) -> Result<()> {
        self.db
            .execute(
                "INSERT INTO tasks(id,title,profile,updated) VALUES(?1,?2,?3,?1)",
                params![
                    task.get(),
                    title.chars().take(80).collect::<String>(),
                    profile
                ],
            )
            .map_err(error)?;
        Ok(())
    }

    pub fn profile(&self, task: Id) -> Result<String> {
        self.db
            .query_row("SELECT profile FROM tasks WHERE id=?1", [task.get()], |r| {
                r.get(0)
            })
            .map_err(error)
    }

    // Bind approvals and suggestions to the last explicit turn, not the first one.
    pub fn set_profile(&self, task: Id, profile: &str) -> Result<()> {
        self.db
            .execute(
                "UPDATE tasks SET profile=?2 WHERE id=?1",
                params![task.get(), profile],
            )
            .map(|_| ())
            .map_err(error)
    }

    pub fn history(&self) -> Result<Vec<(Id, String)>> {
        self.conversations(false)
    }

    // Commit exactly the JSONL timestamp with the message index, including image replies.
    pub(super) fn record_message_time(&self, task: Id, message: &Value, at: u64) -> Result<()> {
        if updates_message_time(message) {
            self.db
                .execute(
                    "INSERT OR REPLACE INTO message_times(task,at) VALUES(?,?)",
                    params![task.get(), at],
                )
                .map_err(error)?;
        }
        Ok(())
    }

    pub fn operation_message_time(&self, op: Id) -> Result<Option<(u64, u64)>> {
        self.db
            .query_row(
                "SELECT m.task,m.at FROM ops o JOIN message_times m ON m.task=o.task WHERE o.id=?",
                [op.get()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(error)
    }

    // A run can have many more tool records than a single history page.
    // Stop at the newest message and cache the result for subsequent list loads.
    fn legacy_message_time(&self, task: Id) -> Result<u64> {
        let mut before = i64::MAX as u64;
        while before > 0 {
            let (messages, next) = self.page(task, 0, before)?;
            if let Some(message) = messages.iter().rev().find(|m| updates_message_time(m)) {
                return Ok(message["atd_time"].as_u64().unwrap_or_default());
            }
            before = next;
        }
        Ok(0)
    }

    pub fn message_times(&self, tasks: impl Iterator<Item = Id>) -> Result<BTreeMap<String, u64>> {
        let mut query = self
            .db
            .prepare("SELECT at FROM message_times WHERE task=?")
            .map_err(error)?;
        let mut times = BTreeMap::new();
        let mut missing = Vec::new();
        for task in tasks {
            let at = query
                .query_row([task.get()], |row| row.get(0))
                .optional()
                .map_err(error)?;
            let at = match at {
                Some(at) => at,
                None => {
                    // A damaged log must not hide unrelated conversations.
                    let Ok(at) = self.legacy_message_time(task) else {
                        continue;
                    };
                    missing.push((task.get(), at));
                    at
                }
            };
            if at != 0 {
                times.insert(task.to_string(), at);
            }
        }
        if !missing.is_empty() {
            let tx = self.write_tx()?;
            for (task, at) in missing {
                // A parallel turn may have already committed a newer message.
                tx.execute(
                    "INSERT OR IGNORE INTO message_times(task,at) VALUES(?,?)",
                    params![task, at],
                )
                .map_err(error)?;
            }
            tx.commit().map_err(error)?;
        }
        Ok(times)
    }

    pub fn conversations(&self, archived: bool) -> Result<Vec<(Id, String)>> {
        let mut stmt = self.db.prepare("SELECT id,title FROM tasks WHERE (id IN (SELECT task FROM archived))=? ORDER BY updated DESC LIMIT 100")
            .map_err(error)?;
        let rows = stmt
            .query_map([archived], |row| {
                Ok((row.get::<_, u64>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(error)?;
        rows.map(|r| {
            let (id, title) = r.map_err(error)?;
            Ok((Id::new(id).ok_or("Invalid task ID")?, title))
        })
        .collect()
    }
}
