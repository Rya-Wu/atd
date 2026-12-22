use super::super::{OUTPUT_LIMIT, PARTIAL_TEXT, Profile, Result, TOOL_LIMIT, response};
use serde_json::json;

// Only exercise a synthetic function. No real operation is dispatched, even
// when repeating the capability probe with another transport or request shape.
fn roundtrip(profile: &Profile, local: bool, key: Option<&str>, stream: bool) -> Result<()> {
    let tools = [
        json!({"type":"function","function":{"name":"echo_check","description":"Return a sample value","parameters":{"type":"object","properties":{}}}}),
    ];
    let ask = json!({"role":"user","content":"Call echo_check exactly once. After receiving its result, do not call it again. Reply with the exact returned text."});
    let mut reply = response::complete(
        profile,
        local,
        key,
        std::slice::from_ref(&ask),
        &tools,
        response::Transport::Probe(stream),
        &mut |_| {},
    )?;
    if let Some(message) = reply.as_object_mut() {
        message.retain(|key, _| !key.starts_with("atd_"));
    }
    let calls = reply["tool_calls"]
        .as_array()
        .filter(|c| c.len() == 1)
        .ok_or("Tool not called")?;
    let result = json!({"role":"tool","tool_call_id":calls[0]["id"],"content":"ATD_ECHO_OK"});
    let answer = response::complete(
        profile,
        local,
        key,
        &[ask, reply, result],
        &tools,
        response::Transport::Probe(stream),
        &mut |_| {},
    )?;
    if answer["tool_calls"].is_array()
        || !answer["content"]
            .as_str()
            .is_some_and(|s| s.contains("ATD_ECHO_OK"))
    {
        return Err("Tool result not used".into());
    }
    Ok(())
}

pub(super) fn tools(
    mut model: Profile,
    local: bool,
    key: Option<&str>,
    try_stream: bool,
) -> Option<(bool, bool)> {
    let mut disable = false;
    for stream in [true, false] {
        if stream && !try_stream {
            continue;
        }
        for _ in 0..2 {
            model.disable_thinking = disable;
            match roundtrip(&model, local, key, stream) {
                Ok(()) => return Some((stream, disable)),
                Err(e)
                    if !disable
                        && (e.contains("回传思考")
                            || e.contains("HTTP 400")
                            || e.contains("HTTP 422")
                            || e == OUTPUT_LIMIT
                            || e == TOOL_LIMIT
                            || e == PARTIAL_TEXT) =>
                {
                    disable = true;
                }
                Err(e)
                    if e.contains("HTTP 401")
                        || e.contains("HTTP 403")
                        || e.contains("HTTP 429") =>
                {
                    return None;
                }
                Err(_) => break,
            }
        }
        disable = false;
    }
    None
}
