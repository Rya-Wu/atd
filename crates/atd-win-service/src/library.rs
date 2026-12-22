pub(crate) mod bot;
mod cards;
pub(crate) mod flow;
pub(crate) mod skills;
use crate::store::{Result, Store, error};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use std::path::Path;

pub(crate) const EXPANSION_LIMIT: &str = "Expanded command exceeds input limit";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    kind: String,
    name: String,
    body: String,
    #[serde(default)]
    requires: Vec<String>,
}

fn split(s: &str) -> (&str, &str) {
    let (name, rest) = s
        .trim()
        .split_once(char::is_whitespace)
        .unwrap_or((s.trim(), ""));
    (name, rest.trim())
}

pub(crate) fn get(store: &Store, kind: &str, name: &str) -> Result<Option<String>> {
    match kind {
        "skill" => return skills::document(store, name),
        "bot" => {
            return bot::find(store, name)?
                .map(|b| serde_json::to_string(&b).map_err(error))
                .transpose();
        }
        _ => {}
    }
    store
        .db
        .query_row(
            "SELECT body FROM library WHERE kind=?1 AND name=?2",
            params![kind, name],
            |r| r.get(0),
        )
        .optional()
        .map_err(error)
}

pub(crate) fn put(store: &Store, kind: &str, name: &str, body: &str) -> Result<String> {
    if matches!(kind, "app" | "plugin" | "command") && get(store, "flow", name)?.is_some() {
        return Err("该名称已用于协作指令".into());
    }
    if name.is_empty()
        || name.len() > 100
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
        || body.is_empty()
        || body.len() > 65536
    {
        return Err("Invalid name or content".into());
    }
    store
        .db
        .execute(
            "INSERT OR REPLACE INTO library VALUES(?1,?2,?3)",
            params![kind, name, body],
        )
        .map_err(error)?;
    Ok(format!("{kind}: {name}"))
}

pub fn manage(store: &Store, s: &str) -> Result<String> {
    let (verb, rest) = split(s);
    match verb {
        "flow" => flow::manage(store, rest),
        "bot" => bot::manage(store, rest),
        "skill" => skills::manage(store, rest),
        "mcp" => crate::tools::mcp::manage(store, rest),
        "list" => {
            let mut q = store
                .db
                .prepare(
                    "SELECT kind,name,substr(body,1,512) FROM library WHERE kind NOT IN ('card_previous','bot','flow','skill','tool') ORDER BY kind,name LIMIT 200",
                )
                .map_err(error)?;
            let rows = q
                .query_map([], |r| {
                    Ok(format!(
                        "{} {}: {}",
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?
                    ))
                })
                .map_err(error)?;
            let mut output = rows.collect::<rusqlite::Result<Vec<_>>>().map_err(error)?;
            for (name, skill) in skills::catalog(store)?
                .items
                .into_iter()
                .take(200 - output.len())
            {
                output.push(format!(
                    "skill {name}: {}",
                    skill.document.chars().take(512).collect::<String>()
                ));
            }
            Ok(output.join("\n"))
        }
        "import" => {
            let text = crate::tools::extract(&store.dir, Path::new(rest))?;
            let raw: serde_json::Value = serde_json::from_str(&text).map_err(error)?;
            if matches!(raw["kind"].as_str(), Some("app" | "plugin")) {
                if let Some(name) = raw["name"].as_str()
                    && (get(store, "command", name)?.is_some()
                        || get(store, "skill", name)?.is_some())
                {
                    return Err("Name already used by a command or skill".into());
                }
                return cards::install(store, &text);
            }
            let entry: Entry = serde_json::from_str(&text).map_err(error)?;
            if entry.kind != "command" || get(store, "skill", &entry.name)?.is_some() {
                return Err("请在设置中导入技能，命令名称不可与技能重复".into());
            }
            if get(store, "app", &entry.name)?.is_some()
                || get(store, "plugin", &entry.name)?.is_some()
            {
                return Err("Name already used by an app or plugin".into());
            }
            let body = if entry.requires.is_empty() {
                entry.body
            } else {
                format!(
                    "Required tools: {}\n{}",
                    entry.requires.join(", "),
                    entry.body
                )
            };
            put(store, &entry.kind, &entry.name, &body)
        }
        "run" => cards::run(store, rest),
        "rollback" => cards::rollback(store, rest),
        "pause" | "learn" => put(store, "setting", "learning", verb),
        "remember" => {
            if get(store, "setting", "learning")?.as_deref() == Some("pause") {
                return Err("Memory learning paused".into());
            }
            let (name, body) = split(rest);
            put(store, &memory_kind(store)?, name, body).map(|_| format!("已保存偏好 {name}"))
        }
        "forget" => {
            let count = store
                .db
                .execute(
                    "DELETE FROM library WHERE name=?1 AND kind=?2",
                    params![rest, memory_kind(store)?],
                )
                .map_err(error)?;
            Ok(format!("Removed: {count}"))
        }
        "remove" => {
            let condition = "kind IN ('command','plugin','app','card_previous')";
            let count = store
                .db
                .execute(
                    &format!("DELETE FROM library WHERE name=?1 AND {condition}"),
                    [rest],
                )
                .map_err(error)?;
            Ok(format!("Removed: {count}"))
        }
        _ => Err(concat!(
            "list | import PATH | run NAME [ARGUMENTS] | rollback NAME | view | ",
            "remember NAME TEXT | forget NAME | pause | learn | remove NAME"
        )
        .into()),
    }
}

pub fn names(store: &Store, kind: &str) -> Result<Vec<String>> {
    match kind {
        "skill" => return skills::names(store),
        "bot" => return Ok(bot::list(store)?.into_iter().map(|b| b.name).collect()),
        _ => {}
    }
    let mut q = store
        .db
        .prepare("SELECT name FROM library WHERE kind=?1 ORDER BY name")
        .map_err(error)?;
    q.query_map([kind], |r| r.get(0))
        .map_err(error)?
        .collect::<rusqlite::Result<Vec<String>>>()
        .map_err(error)
}

pub fn prompt(store: &Store, text: &str) -> Result<String> {
    let Some(invocation) = text.strip_prefix('/') else {
        return Ok(text.into());
    };
    let (name, args) = split(invocation);
    let body = get(store, "command", name)?
        .or(skills::content(store, name)?)
        .ok_or("Unknown command or skill")?;
    expand(body, args)
}

fn expand(body: String, args: &str) -> Result<String> {
    if body.contains("{{input}}") {
        let repeats = body.matches("{{input}}").count();
        if body
            .len()
            .saturating_add(args.len().saturating_mul(repeats))
            > 1_500_000
        {
            return Err(EXPANSION_LIMIT.into());
        }
        Ok(body.replace("{{input}}", args))
    } else {
        Ok(format!("{body}\n{args}"))
    }
}

fn memory_kind(store: &Store) -> Result<String> {
    Ok(format!(
        "memory:{}",
        crate::gateway::conversation_id(&store.dir)?
    ))
}

pub fn memories(store: &Store) -> Result<String> {
    let mut q = store
        .db
        .prepare(
            "SELECT name,substr(body,1,1024) FROM library WHERE kind=?1 ORDER BY name LIMIT 16",
        )
        .map_err(error)?;
    let rows = q
        .query_map([memory_kind(store)?], |r| {
            Ok(format!(
                "{}: {}",
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?
            ))
        })
        .map_err(error)?;
    Ok(rows
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(error)?
        .join("\n"))
}

pub fn memory_schema(store: &Store) -> Result<Option<serde_json::Value>> {
    if get(store, "setting", "learning")?.as_deref() == Some("pause") {
        return Ok(None);
    }
    Ok(Some(serde_json::json!({"type":"function","function":{
        "name":"remember","description":"Propose saving an explicitly requested lasting preference. Never store secrets. Requires user review.",
        "parameters":{"type":"object","properties":{"name":{"type":"string"},"text":{"type":"string"}},"required":["name","text"],"additionalProperties":false}
    }})))
}

fn proposal(args: &serde_json::Value) -> Result<(&str, &str)> {
    let name = args["name"].as_str().ok_or("Missing memory name")?;
    let text = args["text"].as_str().ok_or("Missing preference")?;
    if name.is_empty()
        || name.len() > 100
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
        || text.trim().is_empty()
        || text.len() > 1024
        || text.contains(char::is_control)
    {
        return Err("Invalid preference".into());
    }
    Ok((name, text))
}

pub fn review(store: &Store, args: &serde_json::Value) -> Result<String> {
    if memory_schema(store)?.is_none() {
        return Err("Memory learning paused".into());
    }
    let (name, text) = proposal(args)?;
    let previous = get(store, &memory_kind(store)?, name)?.unwrap_or_default();
    Ok(format!(
        "为当前连接的后续对话保存偏好？\n{name}\n---\n{previous}\n+++\n{text}"
    ))
}

pub fn remember(store: &Store, args: &serde_json::Value) -> Result<String> {
    let (name, text) = proposal(args)?;
    put(store, &memory_kind(store)?, name, text).map(|_| format!("已保存偏好 {name}"))
}
