use super::*;

// Gateways may flatten the payload or echo the probe result as data.
// Resolve each field once, before both approval and execution.
pub(super) fn normalize_mcp(input: &mut Value) -> Result<()> {
    let fields = input.as_object_mut().ok_or("MCP 参数必须是对象")?;
    let mut data = match fields.remove("data") {
        None | Some(Value::Null) => serde_json::Map::new(),
        Some(Value::Object(data)) => data,
        Some(Value::String(raw)) => {
            serde_json::from_str(&raw).map_err(|_| "data 必须是 JSON 对象")?
        }
        _ => return Err("data 必须是 JSON 对象".into()),
    };
    if let Some(name) = data.remove("name") {
        if fields.get("name").is_some_and(|v| v != &name && v != "") && name != "" {
            return Err("MCP 名称冲突，请只在顶层提供 name".into());
        }
        if name != "" {
            fields.insert("name".into(), name);
        }
    }
    for key in [
        "transport",
        "type",
        "url",
        "command",
        "args",
        "cwd",
        "tools",
        "enabled",
    ] {
        if let Some(value) = fields.remove(key) {
            if data.get(key).is_some_and(|other| other != &value) {
                return Err(format!("MCP 参数冲突，请只提供 data.{key}"));
            }
            data.insert(key.into(), value);
        }
    }
    if let Some(kind) = data.remove("type") {
        if data.get("transport").is_some_and(|v| v != &kind) {
            return Err("MCP 连接类型冲突".into());
        }
        data.insert("transport".into(), kind);
    }
    fields.insert("data".into(), Value::Object(data));
    Ok(())
}

// Both settings entry points accept flattened or stringified data. Apply
// the process approval rule to the same normalized request used for execution.
pub(in crate::engine) fn starts_stdio(args: &Value) -> Result<bool> {
    if args["area"] != "mcp" || !matches!(args["action"].as_str(), Some("probe" | "save")) {
        return Ok(false);
    }
    let request = Request::parse(args)?;
    Ok(request.data.contains_key("command")
        || request.data.get("transport").is_some_and(|t| t == "stdio"))
}
