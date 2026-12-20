use super::*;
use serde_json::{Value, json};

pub(crate) fn image_generator(dir: &Path) -> Result<bool> {
    Ok(image_model(load(dir)?.config.active()?).is_some())
}

fn image_model(p: &Profile) -> Option<&str> {
    if !p.image_model.is_empty() {
        return Some(&p.image_model);
    }
    let id = p.model.rsplit('/').next()?;
    (id.starts_with("gpt-image-") || matches!(id, "dall-e-2" | "dall-e-3"))
        .then_some(p.model.as_str())
}

pub(crate) fn generate(dir: &Path, prompt: &str) -> Result<Value> {
    let state = load(dir)?;
    let p = state.config.active()?;
    let model = image_model(p).ok_or("请先设置生图模型 ID")?;
    let mut request = json!({"model":model,"prompt":prompt,"n":1});
    if matches!(model.rsplit('/').next(), Some("dall-e-2" | "dall-e-3")) {
        request["response_format"] = json!("b64_json");
    }
    let body = serde_json::to_vec(&request).map_err(|_| "无法编码生图请求")?;
    let mut bytes = Vec::new();
    network::request(
        p,
        state.config.local_only,
        None,
        "images/generations",
        &body,
        |chunk| {
            if bytes.len() + chunk.len() > 12 * 1024 * 1024 {
                return Err("生图响应过大，请降低图片尺寸。".into());
            }
            bytes.extend_from_slice(chunk);
            Ok(())
        },
    )?;
    response::image_reply(&bytes)
}
