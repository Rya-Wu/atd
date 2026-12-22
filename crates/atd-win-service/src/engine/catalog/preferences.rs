use super::{Policy, Result, config, error, json};

pub(super) struct Preferences {
    pub permission: Policy,
    pub hints: bool,
}

impl Preferences {
    pub(super) fn read() -> Result<Self> {
        let settings = config::read().map_err(error)?;
        let permission = match settings.get("permission") {
            None => Policy::Ask,
            Some(value) => match value.as_str() {
                Some("ask") => Policy::Ask,
                Some("auto") => Policy::Auto,
                Some("full") => Policy::Full,
                _ => return Err("piu.json 的 permission 需为 ask、auto 或 full".into()),
            },
        };
        let hints = match settings.get("hints") {
            Some(value) => value.as_bool().ok_or("piu.json 的 hints 需为布尔值")?,
            None => true,
        };
        Ok(Self { permission, hints })
    }
}

pub(super) fn set(operation: &str, value: &str) -> Result<()> {
    let (key, value) = match (operation, value) {
        ("hints", "on" | "off") => ("hints", json!(value == "on")),
        ("mode", "ask" | "auto" | "full") => ("permission", json!(value)),
        _ => return Err("无效的应用设置".into()),
    };
    config::update(|settings| {
        settings.insert(key.into(), value);
    })
    .map_err(error)
}
