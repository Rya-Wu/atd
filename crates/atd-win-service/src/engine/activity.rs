use super::*;

// Older transcripts and pending approvals keep their original wire data on disk.
pub(super) fn tool_name(name: &str) -> &str {
    match name {
        "bot_workflow" => "botflow",
        "update_plan" => "todo_plan",
        "search_text" => "grep",
        "atd_settings" => "piu_settings",
        "atd_swarm_source" => "piu_swarm_source",
        _ => name,
    }
}

pub(super) fn document_schema() -> Value {
    json!({"type":"function","function":{
        "name":"create_document",
        "description":"Deliver an editable Markdown or plain text document in the chat. Opens in the user's editor. Does not write a disk file.",
        "parameters":{"type":"object","properties":{"title":{"type":"string"},"text":{"type":"string"}},"required":["title","text"],"additionalProperties":false}
    }})
}

pub(super) fn document(args: &Value) -> Result<String> {
    let title = args["title"].as_str().unwrap_or("").trim();
    let text = args["text"].as_str().unwrap_or("");
    if title.is_empty()
        || title.len() > 240
        || title.contains(char::is_control)
        || text.trim().is_empty()
        || text.len() > 96 * 1024
        || text.contains('\0')
    {
        return Err("文档需要简短的标题和非空正文，正文不能超过 96 KiB。".into());
    }
    Ok(format!("已将《{title}》作为可编辑文档附在回复中。"))
}

pub(super) fn details(call: &Value, state: &str) -> Value {
    json!({"id":call["id"],"name":call["function"]["name"],"state":state,"input":call["function"]["arguments"]})
}

pub(super) fn recorded(message: &Value) -> Result<Event> {
    let output = crate::store::pictures(message)
        .next()
        .or_else(|| message["content"].as_str())
        .unwrap_or_default();
    event(&message["atd_activity"], output)
}

pub(super) fn event(details: &Value, result: &str) -> Result<Event> {
    let get = |key: &str| details[key].as_str().unwrap_or_default().to_owned();
    Ok(Event::Activity {
        id: get("id"),
        name: tool_name(details["name"].as_str().unwrap_or_default()).to_owned(),
        state: get("state"),
        input: get("input"),
        output: details["image"].as_str().unwrap_or(result).to_owned(),
        steps: details
            .get("steps")
            .map(|v| serde_json::from_value(v.clone()))
            .transpose()
            .map_err(error)?
            .unwrap_or_default(),
    })
}

pub(super) fn stage(call: &Value, state: &str, output: &str, emit: &mut Sink<'_>) -> Result<()> {
    emit(event(&details(call, state), output)?)
}

pub(super) fn summary(message: &Value, emit: &mut Sink<'_>) -> Result<()> {
    if let Some(summary) = message["atd_summary"].as_str() {
        emit(Event::Activity {
            id: String::new(),
            name: "summary".into(),
            state: "done".into(),
            input: String::new(),
            output: summary.into(),
            steps: vec![],
        })?;
    }
    Ok(())
}
