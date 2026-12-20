use super::*;
use serde_json::{Value, json};

pub(crate) fn image_generator(dir: &Path) -> Result<bool> {
    Ok(!load(dir)?.config.active()?.image_model.is_empty())
}

pub(crate) fn generate(dir: &Path, prompt: &str) -> Result<Value> {
    let state = load(dir)?;
    let p = state.config.active()?;
    let mut request = json!({"model":p.image_model,"prompt":prompt,"n":1});
    if matches!(p.image_model.as_str(), "dall-e-2" | "dall-e-3") {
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
