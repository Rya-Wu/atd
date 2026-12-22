use super::*;
use rusqlite::OptionalExtension;
use sha2::{Digest, Sha256};

pub(super) fn schemas() -> [Value; 2] {
    let schema = |name: &str, description: &str| {
        json!({"type":"function","function":{
            "name":name, "description":description,
            "parameters":{"type":"object","additionalProperties":false,"required":["prompt"],
                "properties":{"prompt":{"type":"string","minLength":1,"maxLength":8192}}}
        }})
    };
    let mut edit = schema(
        "edit_image",
        "Edit an existing image from this conversation. index=0 is the newest image, 1 is the preceding image. Sends the selected original and prompt to the configured image model. Attaches a new image without overwriting the source.",
    );
    edit["function"]["parameters"]["properties"]["index"] =
        json!({"type":"integer","minimum":0,"maximum":99});
    [
        schema(
            "generate_image",
            "Generate one new image with the configured image model and attach it to this chat. Use edit_image for an existing picture.",
        ),
        edit,
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    prompt: String,
    index: Option<u64>,
}

struct Plan {
    preview: String,
    source: Option<String>,
    prompt: String,
}

fn plan(s: &Store, task: Id, name: &str, args: &Value) -> Result<Plan> {
    let request: Request = serde_json::from_value(args.clone()).map_err(error)?;
    let prompt = request.prompt.trim();
    if prompt.is_empty() || prompt.contains('\0') || prompt.chars().count() > 8192 {
        return Err("请提供 1 到 8192 字的图片描述".into());
    }
    let destination = gateway::image_destination(&s.dir)?;
    let (action, source) = match name {
        "generate_image" if request.index.is_none() => ("生成图片".into(), None),
        "edit_image" => {
            let index = request.index.unwrap_or(0);
            if index > 99 {
                return Err("仅支持最近 100 张图片".into());
            }
            let data: String = s.db.query_row(
                "SELECT data FROM message_images WHERE task=?1 ORDER BY start DESC, ordinal DESC LIMIT 1 OFFSET ?2",
                params![task.get(),index], |row| row.get(0),
            ).optional().map_err(error)?.ok_or("未找到原图，请先在当前对话中附图")?;
            let hash = Sha256::digest(data.as_bytes());
            (
                format!(
                    "发送本对话倒数第 {} 张图片并编辑（SHA256 {hash:x}）",
                    index + 1
                ),
                Some(data),
            )
        }
        _ => return Err("生图参数无效".into()),
    };
    Ok(Plan {
        preview: format!("{action}\n{destination}\n{prompt}"),
        source,
        prompt: prompt.to_owned(),
    })
}

pub(super) fn preview(s: &Store, task: Id, name: &str, args: &Value) -> Result<String> {
    Ok(plan(s, task, name, args)?.preview)
}

pub(super) fn execute(
    s: &Store,
    task: Id,
    name: &str,
    args: &Value,
    approved: &str,
) -> Result<String> {
    let job = plan(s, task, name, args)?;
    if job.preview != approved {
        return Err("原图或连接已变更，请重新确认".into());
    }
    let reply = gateway::render(&s.dir, &job.prompt, job.source.as_deref())?;
    crate::store::pictures(&reply)
        .find(|data| data.starts_with("data:image/"))
        .map(str::to_owned)
        .ok_or_else(|| "网关没有返回可显示的内嵌图片，请检查生图模型和接口".into())
}
