use super::{Id, Result, Store, Value, error, params};
use std::collections::BTreeMap;

// Bound the extra memory for one display page. All the images of a message
// travel together, even if that means splitting the page before the message.
const PAGE_BYTES: usize = atd_win_contracts::MAX_EVENT;

pub(crate) fn pictures(message: &Value) -> impl Iterator<Item = &str> {
    // Older assistants stored a single data URI directly in the log.
    message["atd_image"].as_str().into_iter().chain(
        message["atd_images"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str),
    )
}

pub(super) fn log_bytes(message: &Value) -> Result<(Vec<u8>, u64)> {
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(error)?
        .as_secs();
    let seconds = Value::from(at);
    let timestamp = String::from("atd_time");
    let mut text = message
        .as_object()
        .ok_or("Invalid message")?
        .iter()
        .filter(|(key, _)| !matches!(key.as_str(), "atd_images" | "atd_image"))
        .collect::<BTreeMap<_, _>>();
    text.insert(&timestamp, &seconds);
    Ok((serde_json::to_vec(&text).map_err(error)?, at))
}

impl Store {
    // Called inside the same transaction that indexes the message in the JSONL log.
    pub(super) fn save_images(&self, id: Id, start: u64, message: &Value) -> Result<()> {
        let mut remaining = PAGE_BYTES;
        for (ordinal, data) in pictures(message).enumerate() {
            remaining = remaining
                .checked_sub(data.len())
                .ok_or("图片总大小超出限制")?;
            self.db
                .execute(
                    "INSERT INTO message_images(task,start,ordinal,data) VALUES(?1,?2,?3,?4)",
                    params![id.get(), start, ordinal, data],
                )
                .map_err(error)?;
        }
        Ok(())
    }

    pub(crate) fn replay_page(&self, id: Id, before: u64) -> Result<(Vec<Value>, u64)> {
        let mut remaining = PAGE_BYTES;
        let mut query = self
            .db
            .prepare("SELECT data FROM message_images WHERE task=?1 AND start=?2 ORDER BY ordinal")
            .map_err(error)?;
        self.read_page(id, 0, before, |start, message| {
            let mut rows = query.query(params![id.get(), start]).map_err(error)?;
            let mut images = Vec::new();
            while let Some(row) = rows.next().map_err(error)? {
                let data = row.get_ref(0).map_err(error)?.as_str().map_err(error)?;
                let Some(rest) = remaining.checked_sub(data.len()) else {
                    return Ok(false);
                };
                remaining = rest;
                images.push(Value::String(data.to_owned()));
            }
            if !images.is_empty() {
                message["atd_images"] = Value::Array(images);
            }
            Ok(true)
        })
    }
}
