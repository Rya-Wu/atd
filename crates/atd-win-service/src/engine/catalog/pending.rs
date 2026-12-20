use super::*;
use std::collections::BTreeMap;

// Only send routing metadata. Approval payloads can include credentials,
// attachments and prompts that belong exclusively to the open conversation.
pub(super) fn summaries(s: &Store) -> Result<BTreeMap<String, Value>> {
    let mut q =
        s.db.prepare("SELECT task, data FROM approvals")
            .map_err(error)?;
    let mut out = BTreeMap::new();
    let mut rows = q.query([]).map_err(error)?;
    while let Some(row) = rows.next().map_err(error)? {
        let id: i64 = row.get(0).map_err(error)?;
        let raw: String = row.get(1).map_err(error)?;
        let p: Value = serde_json::from_str(&raw).map_err(error)?;
        let workers=p["run"]["team"]["workers"].as_array().into_iter().flatten().filter_map(|w|{
            let bot=w["bot"]["name"].as_str()?;
            Some(json!({"botId":bot,"state":w["state"],"task":w["task"].as_str().unwrap_or_default().chars().take(100).collect::<String>()}))
        }).collect::<Vec<_>>();
        out.insert(id.to_string(),json!({"bot":p["bot"]["name"].as_str().or(p["run"]["bot"]["name"].as_str()),"workers":workers,"pending":true}));
    }
    Ok(out)
}
