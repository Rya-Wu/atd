mod probe;
use super::{Config, Result, load, network, response, state::save};
use atd_win_contracts::{Detection, GatewayFeatures as Features};
use serde_json::{Value, json};
use std::{borrow::Cow, path::Path};

pub fn probe(dir: &Path, config: Option<&str>, key: Option<&str>) -> Result<Detection> {
    let mut state = load(dir)?;
    let draft = config
        .map(|s| Config::draft(&state.config, s))
        .transpose()?;
    let target = draft.as_ref().unwrap_or(&state.config);
    let p = target.active()?;
    let local = target.local_only;
    let hello = [json!({"role":"user","content":"Reply OK."})];
    response::complete(p, local, key, &hello, &[], false, &mut |_| {})?;
    let stream = response::complete(p, local, key, &hello, &[], true, &mut |_| {}).is_ok();
    let tool_profile = p.route(&p.tool_model);
    let vision_profile = p.route(&p.vision_model);
    let transport = probe::tools(tool_profile, local, key, stream || !p.tool_model.is_empty());
    // A solid blue 64×64 PNG checks whether the endpoint actually uses the input.
    let image = json!({"role":"user","content":[{"type":"text","text":"Name the dominant color of this image in one English word."},{"type":"image_url","image_url":{"url":"data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAb0lEQVR4nO3PAQkAAAyEwO9feoshgnABdNvJ8QUNyPEFDcjxBQ3I8QUNyPEFDcjxBQ3I8QUNyPEFDcjxBQ3I8QUNyPEFDcjxBQ3I8QUNyPEFDcjxBQ3I8QUNyPEFDcjxBQ3I8QUNyPEFDcjxBQ2oPcf88OIhvJ6vAAAAAElFTkSuQmCC"}}]});
    let vision = response::complete(
        &vision_profile,
        local,
        key,
        &[image],
        &[],
        stream,
        &mut |_| {},
    )
    .is_ok_and(|r| {
        r["content"]
            .as_str()
            .is_some_and(|v| v.to_ascii_lowercase().contains("blue"))
    });
    let features = Features {
        stream,
        vision,
        tools: transport.is_some(),
        tool_stream: transport.map(|v| v.0),
        disable_thinking: transport.map(|v| v.1),
    };
    let context_limit = catalog(target, key).ok().and_then(|doc| {
        let row = doc["data"]
            .as_array()?
            .iter()
            .find(|v| v["id"] == p.model)?;
        [
            "/context_length",
            "/context_window",
            "/max_model_len",
            "/max_context_length",
            "/top_provider/context_length",
            "/metadata/context_length",
        ]
        .into_iter()
        .filter_map(|path| row.pointer(path)?.as_u64())
        .find(|v| (1024..=2_000_000).contains(v))
        .map(|n| n as usize)
    });
    let binding = target.probe_binding(state.revision, key)?;
    if key.is_none() && *target == state.config && state.features() != features {
        state.detect(features)?;
        save(dir, &state)?;
    }
    Ok(Detection {
        binding,
        features,
        context_limit,
    })
}

pub(crate) const IMAGE_COST: usize = 3072;

pub struct Usage {
    pub used: usize,
    pub limit: usize,
    pub trimmed: bool,
}

pub enum ChatEvent {
    Context(Usage),
    Delta(String),
    Summary(String),
}

pub fn chat(
    dir: &Path,
    mut messages: Vec<Value>,
    tools: &[Value],
    emit: &mut dyn FnMut(ChatEvent) -> Result<()>,
) -> Result<Value> {
    let state = load(dir)?;
    let p = state.config.active()?;
    let image = messages.iter().any(|m| m["content"].is_array());
    let tool_turn = !tools.is_empty() || messages.last().is_some_and(|m| m["role"] == "tool");
    let features = state.features();
    let tool_profile = p.tool_route(features);
    let use_tools = tool_turn && (!image || p.route(&p.vision_model).model == tool_profile.model);
    let mut routed = if use_tools {
        tool_profile
    } else if image {
        p.route(&p.vision_model)
    } else {
        p.clone()
    };
    let tools = if image && routed.model != p.route(&p.tool_model).model {
        &[][..]
    } else {
        tools
    };
    let tools = if state.features().tools { tools } else { &[] };
    let budget = (routed.context_limit - routed.max_tokens) * 3;
    let (usage, enabled) = fit_history(&mut messages, tools, budget, state.features().vision)?;
    if usage.trimmed {
        return Err("compact_required".into());
    }

    // A small default should not truncate a tool proposal when there is
    // unused context. Keep history selection and the input reservation stable.
    if !enabled.is_empty() {
        let spare = routed.context_limit.saturating_sub(usage.used + 128);
        routed.max_tokens = routed.max_tokens.max(spare.min(2048));
    }
    emit(ChatEvent::Context(usage))?;
    let p = &routed;
    let mut failure = None;
    let reply = response::complete(
        p,
        state.config.local_only,
        None,
        &messages,
        &enabled,
        if use_tools {
            features.tool_stream.unwrap_or(features.stream)
        } else {
            features.stream
        },
        &mut |event| {
            if failure.is_none() {
                failure = emit(event).err();
            }
        },
    )?;
    if let Some(e) = failure {
        return Err(e);
    }
    Ok(reply)
}

// Protect the current user turn, including all completed tool pairs. When
// a catalogue by itself would crowd it out, send only whole schemas that fit.
// The response parser accepts calls only for that exact advertised set.
fn fit_tools(tools: &[Value], room: usize) -> Result<(usize, Cow<'_, [Value]>)> {
    let size = serde_json::to_vec(tools)
        .map_err(|_| "Invalid tools")?
        .len();
    if size <= room {
        return Ok((size, Cow::Borrowed(tools)));
    }
    let mut selected = Vec::new();
    let mut bytes = 2;
    for tool in tools {
        let next = bytes
            + usize::from(!selected.is_empty())
            + serde_json::to_vec(tool).map_err(|_| "Invalid tool")?.len();
        if next <= room {
            selected.push(tool.clone());
            bytes = next;
        }
    }
    Ok((bytes, Cow::Owned(selected)))
}

// The general estimate is three UTF-8 bytes per token. Long space-delimited
// Latin prose averages closer to four. Discount only letters, never protocol
// overhead, numbers, compact identifiers, CJK characters or tool payloads.
// The provider's own limit is authoritative and still triggers compaction.
pub(crate) fn history_cost(message: &Value, wire_bytes: usize) -> usize {
    if message["role"] != "user" {
        return wire_bytes;
    }
    let Some(text) = message["content"].as_str().filter(|s| s.len() >= 2048) else {
        return wire_bytes;
    };
    let letters = text.bytes().filter(u8::is_ascii_alphabetic).count();
    let words = text.split_ascii_whitespace().count();
    if letters * 3 >= text.len() * 2 && words * 12 >= text.len() {
        wire_bytes.saturating_sub(letters / 5)
    } else {
        wire_bytes
    }
}

// Keep the system prompt and the longest suffix of whole turns. The store
// window can start mid-exchange. A tool result must never be sent on its own.
pub(super) fn fit_history<'a>(
    messages: &mut Vec<Value>,
    tools: &'a [Value],
    budget: usize,
    vision: bool,
) -> Result<(Usage, Cow<'a, [Value]>)> {
    let mut buffer = Vec::new();
    let mut used = 0;
    let mut enabled = Cow::Borrowed(tools);
    let prefix = messages
        .iter()
        .take_while(|m| m["role"] == "system")
        .count();
    let mut size = |message: &Value| -> Result<usize> {
        if let Some(parts) = message["content"].as_array() {
            let mut bytes = 0;
            for part in parts {
                match part["type"].as_str() {
                    Some("image_url")
                        if vision
                            && part["image_url"]["url"]
                                .as_str()
                                .is_some_and(|v| v.starts_with("data:image/")) =>
                    {
                        bytes += IMAGE_COST;
                    }
                    Some("text") => bytes += part["text"].as_str().unwrap_or_default().len(),
                    _ => return Err("This model has not passed the image input probe".into()),
                }
            }
            return Ok(bytes);
        }
        buffer.clear();
        serde_json::to_writer(&mut buffer, message).map_err(|_| "Invalid message")?;
        Ok(history_cost(message, buffer.len()))
    };
    for instruction in &messages[..prefix] {
        used += size(instruction)?;
    }
    let mut start = None;
    for (index, message) in messages.iter().enumerate().skip(prefix).rev() {
        used += size(message)?;
        if start.is_none() && message["role"] == "user" {
            let room = budget.saturating_sub(used);
            // Leave room for recent exchanges even if the available tool list
            // could fill the entire window on its own.
            let mut prior = 0;
            if !tools.is_empty() {
                let reserve = (budget / 3).min(room / 2);
                for previous in messages[prefix..index].iter().rev() {
                    prior += size(previous)?;
                    if prior >= reserve {
                        prior = reserve;
                        break;
                    }
                }
            }
            let (bytes, selected) = fit_tools(tools, room - prior)?;
            used += bytes;
            enabled = selected;
        }
        if used > budget {
            break;
        }
        if message["role"] == "user" {
            start = Some((index, used));
        }
    }
    let (start, used) = start.ok_or("compact_required")?;
    if start > prefix {
        messages.drain(prefix..start);
    }
    Ok((
        Usage {
            used: used.div_ceil(3),
            limit: budget / 3,
            trimmed: start > prefix,
        },
        enabled,
    ))
}

pub fn models(dir: &Path, config: &str, key: Option<&str>) -> Result<String> {
    let draft = Config::draft(&load(dir)?.config, config)?;
    let doc = catalog(&draft, key)?;
    ids(&doc)
}
fn catalog(draft: &Config, key: Option<&str>) -> Result<Value> {
    let mut profile = draft.connection()?.clone();
    profile.timeout_ms = profile.timeout_ms.min(15000);
    let mut catalog = Vec::new();
    network::request(&profile, draft.local_only, key, "models", &[], |data| {
        if catalog.len() + data.len() > 2 * 1024 * 1024 {
            return Err("模型列表过大，请手动输入模型 ID".into());
        }
        catalog.extend_from_slice(data);
        Ok(())
    })?;
    let doc: Value =
        serde_json::from_slice(&catalog).map_err(|_| "无法读取模型列表，请手动填写模型 ID")?;
    Ok(doc)
}
fn ids(doc: &Value) -> Result<String> {
    let ids = doc["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["id"].as_str())
        .filter(|id| {
            !id.is_empty()
                && id.len() <= 256
                && id.trim() == *id
                && !id.chars().any(char::is_control)
        })
        .collect::<std::collections::BTreeSet<_>>();
    if ids.is_empty() {
        return Err("没有可用模型，请检查地址或手动填写模型 ID".into());
    }
    serde_json::to_string(&ids).map_err(|_| "无法读取模型列表".into())
}
