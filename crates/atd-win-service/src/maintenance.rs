use crate::{
    gateway,
    store::{Result, Store, error},
};
use atd_win_contracts::Id;
pub fn diagnostics(s: &Store) -> Result<String> {
    let mut q =
        s.db.prepare("SELECT status,count(*) FROM ops GROUP BY status UNION ALL SELECT reason,count(*) FROM denials GROUP BY reason")
            .map_err(error)?;
    let rows = q
        .query_map([], |r| {
            Ok(format!(
                "{}: {}",
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?
            ))
        })
        .map_err(error)?;
    let summary = rows
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(error)?
        .join("\r\n");
    Ok(format!(
        "Piu Win {}\r\nLocal only: {}\r\nService: on demand\r\n{summary}",
        env!("CARGO_PKG_VERSION"),
        gateway::local_only(&s.dir)
            .map(|v| v.to_string())
            .unwrap_or_else(|_| "policy restricted".into())
    ))
}

pub fn clear(s: &Store, scope: &str) -> Result<String> {
    if matches!(scope, "cache" | "history") {
        let cache = s.dir.join("tool-output");
        if cache.try_exists().map_err(error)? {
            std::fs::remove_dir_all(cache).map_err(error)?;
        }
    }
    match scope {
        "credentials" => {
            gateway::clear(&s.dir)?;
            crate::engine::automation::clear_credentials(s)?;
        }
        "memory" => {
            s.db.execute(
                "DELETE FROM library WHERE kind='memory' OR kind LIKE 'memory:%'",
                [],
            )
            .map_err(error)?;
        }
        "history" => {
            s.db.execute_batch("BEGIN; DELETE FROM approvals; DELETE FROM ops; DELETE FROM prompt_inputs; DELETE FROM message_images; DELETE FROM member_chat; DELETE FROM messages; DELETE FROM compact_counts; DELETE FROM checkpoints; DELETE FROM request_metrics; DELETE FROM context_usage; DELETE FROM effects; DELETE FROM runs; DELETE FROM controls; DELETE FROM graphs; DELETE FROM task_plans; DELETE FROM archived; DELETE FROM task_spaces; DELETE FROM tasks; COMMIT;").map_err(error)?;
            for entry in std::fs::read_dir(&s.dir).map_err(error)? {
                let path = entry.map_err(error)?.path();
                if path
                    .extension()
                    .is_some_and(|x| x == "jsonl" || x == "partial")
                    && path
                        .file_stem()
                        .and_then(|v| v.to_str())
                        .is_some_and(|v| v.split('-').all(|n| n.parse::<Id>().is_ok()))
                {
                    std::fs::remove_file(path).map_err(error)?;
                }
            }
        }
        "cache" => {
            s.db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM;")
                .map_err(error)?
        }
        _ => return Err("Unknown cleanup scope".into()),
    }
    Ok(format!("Cleared: {scope}"))
}
