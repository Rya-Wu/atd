mod calls;
mod images;

use super::{ChatEvent, Profile, Result, network};
use serde_json::{Value, json};

#[derive(Default)]
struct Reply {
    text: String,
    summary: String,
    calls: Vec<Value>,
    images: images::Images,
    done: bool,
    truncated: bool,
    size: usize,
}

impl Reply {
    fn take(&mut self, value: &Value, emit: &mut dyn FnMut(ChatEvent)) -> Result<()> {
        if value.get("error").is_some() {
            return Err("Model returned an error".into());
        }
        let Some(choice) = value.pointer("/choices/0") else {
            // Some compatible gateways send an image result envelope for a
            // generation turn, with no chat choices or finish_reason.
            if let Some(items) = value["data"].as_array()
                && items
                    .iter()
                    .any(|item| item["b64_json"].is_string() || item["url"].is_string())
            {
                self.images.read_list(items);
                self.done = true;
                return Ok(());
            }
            return if value.get("usage").is_some() {
                Ok(())
            } else {
                Err("Invalid gateway response".into())
            };
        };
        if let Some(reason) = choice["finish_reason"].as_str() {
            match reason {
                "stop" | "tool_calls" => (),
                "length" => self.truncated = true,
                _ => return Err("Model stopped before completion (filtered)".into()),
            }
            self.done = true;
        }
        let delta = choice.get("message").unwrap_or(&choice["delta"]);
        // Only the provider's explicit public summary is a display field.
        if let Some(t) = delta["reasoning_summary"]
            .as_str()
            .or_else(|| delta["summary_text"].as_str())
            .or_else(|| delta["reasoning_summary"]["text"].as_str())
        {
            self.public_summary(t, emit);
        }
        for item in delta["reasoning_summary"].as_array().into_iter().flatten() {
            if let Some(text) = item["text"].as_str().or_else(|| item.as_str()) {
                self.public_summary(text, emit);
            }
        }
        self.images.read(delta);
        if let Some(items) = delta["images"].as_array() {
            self.images.read_list(items);
        }
        if let Some(text) = delta["content"].as_str() {
            self.fragment(text, emit)?;
        }
        for item in delta["content"].as_array().into_iter().flatten() {
            match item["type"].as_str() {
                Some("reasoning_summary" | "summary_text") => {
                    if let Some(text) = item["text"].as_str() {
                        self.public_summary(text, emit);
                    }
                    continue;
                }
                Some("text" | "output_text") | None => {}
                _ => {
                    self.images.read(item);
                    continue;
                }
            }
            if let Some(text) = item["text"].as_str().or_else(|| item.as_str()) {
                self.fragment(text, emit)?;
            } else {
                self.images.read(item);
            }
        }
        self.calls(delta)
    }

    fn public_summary(&mut self, text: &str, emit: &mut dyn FnMut(ChatEvent)) {
        let room = 16384usize.saturating_sub(self.summary.len());
        let piece = &text[..text.floor_char_boundary(room)];
        if !piece.is_empty() {
            self.summary.push_str(piece);
            emit(ChatEvent::Summary(piece.to_owned()));
        }
    }

    fn fragment(&mut self, text: &str, emit: &mut dyn FnMut(ChatEvent)) -> Result<()> {
        let text = self.images.filter(text);
        self.push_text(&text, emit)
    }

    fn push_text(&mut self, text: &str, emit: &mut dyn FnMut(ChatEvent)) -> Result<()> {
        self.size += text.len();
        if self.size > 1024 * 1024 {
            return Err("Reply too long".into());
        }
        self.text.push_str(text);
        let mut remaining = text;
        while !remaining.is_empty() {
            let (piece, rest) = remaining.split_at(remaining.floor_char_boundary(8192));
            emit(ChatEvent::Delta(piece.to_owned()));
            remaining = rest;
        }
        Ok(())
    }

    fn event(&mut self, line: &[u8], emit: &mut dyn FnMut(ChatEvent)) -> Result<bool> {
        let Some(data) = line.strip_prefix(b"data:") else {
            return Ok(false);
        };
        let data = std::str::from_utf8(data)
            .map_err(|_| "Invalid response encoding")?
            .trim();
        if data == "[DONE]" || data.is_empty() {
            return Ok(false);
        }
        self.take(
            &serde_json::from_str(data).map_err(|_| "Malformed stream")?,
            emit,
        )?;
        Ok(true)
    }

    fn assistant(self, tools: &[Value]) -> Result<Value> {
        if !self.done {
            return Err("Incomplete gateway response".into());
        }
        // A gateway may truncate the caption after returning an entire image.
        // Never accept a truncated tool proposal, even alongside an image.
        let image_only = tools.is_empty()
            && self.calls.is_empty()
            && self
                .images
                .urls
                .iter()
                .any(|url| url.starts_with("data:image/"));
        if self.truncated && !image_only {
            if self.calls.is_empty() && self.images.urls.is_empty() && !self.text.trim().is_empty()
            {
                return Err(super::PARTIAL_TEXT.into());
            }
            return Err(super::OUTPUT_LIMIT.into());
        }
        let mut message = json!({"role":"assistant","content":self.text});
        if !self.calls.is_empty() {
            let mut ids = std::collections::HashSet::new();
            for call in &self.calls {
                if call["id"] == ""
                    || !ids.insert(&call["id"])
                    || !tools
                        .iter()
                        .any(|t| t["function"]["name"] == call["function"]["name"])
                    || !call["function"]["arguments"]
                        .as_str()
                        .and_then(|arg| serde_json::from_str::<Value>(arg).ok())
                        .is_some_and(|v| {
                            v.is_object()
                                && valid_arguments(
                                    call["function"]["name"].as_str().unwrap_or_default(),
                                    &v,
                                )
                        })
                {
                    return Err("Unexpected tool request".into());
                }
            }
            message["tool_calls"] = Value::Array(self.calls);
        } else if !self.images.urls.is_empty() {
            if self.text.trim().is_empty() {
                message["content"] = json!("图片已生成");
            }
            message["atd_images"] =
                Value::Array(self.images.urls.into_iter().map(Value::String).collect());
        } else if self.text.trim().is_empty() {
            if self.images.rejected {
                return Err(
                    "无法显示模型返回的图片，仅支持不超过 4 MB 的内嵌 PNG、JPEG 或 WebP 图片。"
                        .into(),
                );
            }
            return Err("No model output".into());
        }
        if !self.summary.trim().is_empty() {
            message["atd_summary"] = Value::String(self.summary);
        }
        Ok(message)
    }
}

// Command identity must include exactly the values that the process tool
// consumes, even when a gateway ignores additionalProperties: false.
pub(crate) fn valid_arguments(name: &str, args: &Value) -> bool {
    let key = match name {
        "bash" => "command",
        "powershell" => "script",
        _ => return true,
    };
    args.as_object()
        .is_some_and(|a| a.len() == 1 && args[key].is_string())
}

pub(super) fn complete(
    p: &Profile,
    local: bool,
    key: Option<&str>,
    messages: &[Value],
    tools: &[Value],
    stream: bool,
    emit: &mut dyn FnMut(ChatEvent),
) -> Result<Value> {
    // Borrow image data directly; copying a full attachment into a JSON tree
    // first would temporarily double the memory needed for the request.
    #[derive(serde::Serialize)]
    struct Request<'a> {
        model: &'a str,
        messages: &'a [Value],
        stream: bool,
        max_tokens: usize,
        #[serde(skip_serializing_if = "Option::is_none")]
        thinking: Option<Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        tools: Option<&'a [Value]>,
    }
    let body = serde_json::to_vec(&Request {
        model: &p.model,
        messages,
        stream,
        max_tokens: p.max_tokens,
        thinking: p.disable_thinking.then(|| json!({"type":"disabled"})),
        tools: (!tools.is_empty()).then_some(tools),
    })
    .map_err(|_| "Invalid request")?;
    if body.len() > 12 * 1024 * 1024 {
        return Err("Model input too large".into());
    }
    let mut reply = Reply::default();
    let mut buffer = Vec::new();
    let mut streamed = false;
    network::request(p, local, key, "chat/completions", &body, |bytes| {
        if !stream {
            buffer.extend_from_slice(bytes);
            return Ok(());
        }
        // A single SSE event may contain a full image. The network layer
        // caps the whole response at 8 MiB. Scan each incoming byte once.
        for piece in bytes.split_inclusive(|&c| c == b'\n') {
            buffer.extend_from_slice(piece);
            if piece.ends_with(b"\n") {
                streamed |= reply.event(&buffer, emit)?;
                buffer.clear();
            }
        }
        Ok(())
    })?;
    if stream {
        streamed |= reply.event(&buffer, emit)?;
        if !streamed {
            return Err("Streaming unavailable".into());
        }
    } else {
        reply.take(
            &serde_json::from_slice(&buffer).map_err(|_| "Malformed response")?,
            emit,
        )?;
    }
    let tail = reply.images.finish();
    reply.push_text(&tail, emit)?;
    reply.assistant(tools)
}

pub(super) fn image_reply(bytes: &[u8]) -> Result<Value> {
    let mut reply = Reply::default();
    let value = serde_json::from_slice(bytes).map_err(|_| "生图接口返回格式无效")?;
    reply.take(&value, &mut |_| {})?;
    reply.assistant(&[])
}
