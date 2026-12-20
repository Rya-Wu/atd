use super::{Reply, Result, Value, json};

impl Reply {
    pub(super) fn calls(&mut self, delta: &Value) -> Result<()> {
        let Some(calls) = delta["tool_calls"].as_array() else {
            return Ok(());
        };
        for (position, fragment) in calls.iter().enumerate() {
            let id = fragment["id"].as_str().filter(|id| !id.is_empty());
            let index = if !fragment["index"].is_null() {
                fragment["index"].as_u64().ok_or("Invalid tool index")? as usize
            } else if let Some(id) = id {
                self.calls
                    .iter()
                    .position(|call| call["id"] == id)
                    .unwrap_or(self.calls.len())
            } else if calls.len() == 1 && self.calls.len() > 1 {
                return Err("Ambiguous tool fragment".into());
            } else {
                position
            };
            if index >= 16 || index > self.calls.len() {
                return Err("Invalid tool index".into());
            }
            if index == self.calls.len() {
                self.calls
                    .push(json!({"type":"function","id":"","function":{"name":"","arguments":""}}));
            }
            for key in ["/id", "/function/name", "/function/arguments"] {
                let Some(value) = fragment.pointer(key).filter(|v| !v.is_null()) else {
                    continue;
                };
                let encoded;
                let part = if let Some(text) = value.as_str() {
                    text
                } else if key == "/function/arguments" && value.is_object() {
                    encoded = value.to_string();
                    &encoded
                } else {
                    return Err("Invalid tool fragment".into());
                };
                self.size += part.len();
                if self.size > 128 * 1024 {
                    return Err("Tool request too long".into());
                }
                if let Some(Value::String(target)) = self.calls[index].pointer_mut(key) {
                    // Some gateways repeat the full name and ID on every chunk.
                    if key != "/function/arguments" && target == part {
                        continue;
                    }
                    target.push_str(part);
                }
            }
        }
        Ok(())
    }
}
