use super::*;
use crate::gateway::connectors;
use std::{
    collections::HashSet,
    io::{Read, Seek, SeekFrom},
};

pub(super) struct Record {
    pub id: String,
    pub time: u64,
    pub text: String,
}

fn entry(line: &str) -> Option<Record> {
    let (meta, action) = line.split_once('\t')?;
    let (kind, subject) = action.split_once(": ")?;
    if !matches!(
        kind,
        "commit"
            | "commit (initial)"
            | "commit (amend)"
            | "commit (merge)"
            | "cherry-pick"
            | "revert"
    ) {
        return None;
    }
    let id = meta.split_ascii_whitespace().nth(1)?;
    if !matches!(id.len(), 40 | 64) || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let time = meta.split_ascii_whitespace().rev().nth(1)?.parse().ok()?;
    Some(Record {
        id: id.to_owned(),
        time,
        text: subject.to_owned(),
    })
}

fn git(s: &Store, r: &Rule, start: u64, end: u64) -> Result<Vec<Record>> {
    let mut file = tools::branch_log(&s.dir, Path::new(&r.path), &r.source)?;
    let limit = 2 * 1024 * 1024;
    let offset = file.metadata().map_err(error)?.len().saturating_sub(limit);
    file.seek(SeekFrom::Start(offset)).map_err(error)?;
    let mut buf = Vec::new();
    file.take(limit).read_to_end(&mut buf).map_err(error)?;
    let records = String::from_utf8_lossy(&buf)
        .lines()
        .skip(usize::from(offset > 0))
        .filter_map(entry)
        .filter(|item| (start..end).contains(&item.time))
        .collect();
    Ok(records)
}

pub(super) struct Batch {
    pub records: Vec<Record>,
    pub through: u64,
}

fn feishu(r: &Rule, start: u64, end: u64) -> Result<Batch> {
    let token = connectors::token(r.version, &r.source, &r.path, r.mentions_only)?;
    let required = r
        .mentions_only
        .then(|| connectors::bot_id(&token))
        .transpose()?;
    let mut page = String::new();
    let mut records = Vec::new();
    let mut through = start;
    for _ in 0..8 {
        let data = connectors::history(&r.path, &token, start, end, &page)?;
        for value in data["items"].as_array().ok_or("无法读取飞书会话")? {
            let time = value["create_time"]
                .as_str()
                .and_then(|v| v.parse::<u64>().ok())
                .map(|t| t / 1000)
                .ok_or("飞书消息时间无效")?;
            if !(start..end).contains(&time) {
                continue;
            }
            through = time;
            if value["chat_id"] != r.path
                || value["msg_type"] != "text"
                || value["deleted"] == true
                || value["sender"]["sender_type"] != "user"
                || required.as_ref().is_some_and(|bot| {
                    !value["mentions"].as_array().is_some_and(|mentions| {
                        mentions.iter().any(|m| m["id"].as_str() == Some(bot))
                    })
                })
            {
                continue;
            }
            let Some(id) = value["message_id"]
                .as_str()
                .filter(|s| s.starts_with("om_") && s.len() <= 128)
            else {
                continue;
            };
            let Some(content) = value["body"]["content"]
                .as_str()
                .and_then(|v| serde_json::from_str::<Value>(v).ok())
            else {
                continue;
            };
            if let Some(text) = content["text"].as_str().filter(|s| !s.trim().is_empty()) {
                records.push(Record {
                    id: id.to_owned(),
                    time,
                    text: text.to_owned(),
                });
            }
        }
        if !data["has_more"].as_bool().ok_or("无法读取飞书分页状态")? {
            return Ok(Batch {
                records,
                through: end,
            });
        }
        page = data["page_token"]
            .as_str()
            .filter(|v| !v.is_empty() && v.len() <= 4096)
            .ok_or("飞书分页标识无效")?
            .into();
    }
    // Continue from the same second next cycle. IDs already included in the
    // draft are filtered by the scheduler; page tokens never go to disk.
    if through <= start {
        return Err("飞书单秒超过 400 条消息，无法安全推进读取位置".into());
    }
    Ok(Batch { records, through })
}

pub(super) fn read(s: &Store, r: &Rule, start: u64, end: u64) -> Result<Batch> {
    let mut unique = HashSet::new();
    let mut batch = match r.kind.as_str() {
        "git" => Batch {
            records: git(s, r, start, end)?,
            through: end,
        },
        "feishu" => feishu(r, start, end)?,
        _ => return Err("无效的数据源".into()),
    };
    batch.records.retain(|r| unique.insert(r.id.clone()));
    batch.records.sort_by_key(|r| r.time);
    Ok(batch)
}

pub(super) fn format_records(batch: &mut Batch, end: u64, budget: usize) -> Result<String> {
    let mut text = String::new();
    let mut bytes = 0;
    let mut included = 0;
    for r in &batch.records {
        let body = if r.text.len() > 1600 {
            format!(
                "{}…（原文过长）",
                &r.text[..r.text.floor_char_boundary(1600)]
            )
        } else {
            r.text.clone()
        };
        let line = json!({"id":r.id,"unix":r.time,"text":body}).to_string();
        // The model receives JSON lines embedded in a JSON string.
        bytes += serde_json::to_vec(&line).map_err(error)?.len();
        if bytes > budget.min(48000) {
            if included == 0 {
                return Err("上下文空间不足，请精简 Bot 指令或增大模型的上下文最大长度".into());
            }
            batch.through = r.time;
            break;
        }
        included += 1;
        text.push_str(&line);
        text.push('\n');
    }
    batch.records.truncate(included);
    if batch.through < end {
        text.push_str("[本次仅包含部分记录，请在结果中注明]\n");
    }
    Ok(text)
}

fn configured(s: &Store, kind: &str) -> Result<Rule> {
    let raw: String =
        s.db.query_row(
            "SELECT data FROM wake_rules WHERE kind=? AND enabled=1",
            [kind],
            |row| row.get(0),
        )
        .map_err(|_| "未配置或未启用相应的自动化来源")?;
    let r: Rule = serde_json::from_str(&raw).map_err(error)?;
    verify(s, &r)?;
    if r.kind != kind || !matches!(kind, "git" | "feishu") {
        return Err("无效来源".into());
    }
    Ok(r)
}

pub(crate) fn sources(s: &Store) -> Result<Vec<(String, String)>> {
    if !s.db.table_exists(None, "wake_rules").map_err(error)? {
        return Ok(Vec::new());
    }
    let mut result = Vec::new();
    for kind in ["git", "feishu"] {
        if let Ok(r) = configured(s, kind)
            && let Some(bot) = r.bot
        {
            result.push((kind.into(), bot.name));
        }
    }
    Ok(result)
}

pub(crate) fn source_label(s: &Store, kind: &str) -> Result<String> {
    let r = configured(s, kind)?;
    Ok(if kind == "git" {
        format!("{} · {}", r.path, r.source)
    } else {
        r.path
    })
}

pub(crate) fn local_source(s: &Store, root: &Path) -> bool {
    // Keep the component comparison conservative. The read itself opens each
    // component without following reparse points, including the repository.
    root.is_absolute() && configured(s, "git").is_ok_and(|r| Path::new(&r.path).starts_with(root))
}

pub(crate) fn source(s: &Store, kind: &str, bot: &Bot) -> Result<String> {
    let r = configured(s, kind)?;
    if !bot.background || r.bot.as_ref() != Some(bot) {
        return Err("当前 Bot 未获授权读取该来源".into());
    }
    let started: u64 =
        s.db.query_row(
            "SELECT started FROM wake_rules WHERE id=? AND enabled=1",
            [r.version.get()],
            |row| row.get(0),
        )
        .map_err(error)?;
    let end = now();
    let mut batch = read(s, &r, started.max(end.saturating_sub(86400)), end)?;
    if batch.records.is_empty() && batch.through == end {
        return Ok("授权范围内最近 24 小时没有匹配记录。".into());
    }
    format_records(
        &mut batch,
        end,
        gateway::input_limit(&s.dir)?.saturating_mul(2),
    )
}

pub(crate) fn sender(s: &Store, target: &str) -> Result<String> {
    let rule = configured(s, "feishu")?;
    if rule.path != target {
        return Err("请核对自动化中已授权的飞书目标群".into());
    }
    Ok(format!("飞书应用 {} · 授权 {}", rule.source, rule.version))
}

pub(crate) fn send_text(
    s: &Store,
    target: &str,
    binding: &str,
    body: &str,
    uuid: &str,
) -> Result<String> {
    let rule = configured(s, "feishu")?;
    if sender(s, target)? != binding || body.trim().is_empty() {
        return Err("飞书目标群与已授权配置不符，或正文为空".into());
    }
    let token = connectors::token(rule.version, &rule.source, &rule.path, rule.mentions_only)?;
    connectors::send_text(&token, target, body, uuid)
}
