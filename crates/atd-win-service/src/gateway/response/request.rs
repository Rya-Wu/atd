use super::*;

// Capability probes must distinguish a genuine SSE response from a gateway
// that accepts stream=true but always returns one JSON document.
pub(in crate::gateway) enum Transport {
    Probe(bool),
    Chat { stream: bool, require_script: bool },
    Bounded { stream: bool, max_tokens: usize },
}

pub(in crate::gateway) fn complete(
    p: &Profile,
    local: bool,
    key: Option<&str>,
    messages: &[Value],
    tools: &[Value],
    transport: Transport,
    emit: &mut dyn FnMut(ChatEvent),
) -> Result<Value> {
    let fallback = !matches!(transport, Transport::Probe(_));
    let (mut stream, mut require_script, max_tokens) = match transport {
        // Probe the same request shape used in chat, including on reasoning models.
        Transport::Probe(stream) => (stream, false, None),
        Transport::Chat {
            stream,
            require_script,
        } => (stream, require_script, None),
        Transport::Bounded { stream, max_tokens } => (stream, false, Some(max_tokens)),
    };
    let mut include = stream;
    let mut retries = 0;
    loop {
        let mut started = false;
        let attempt = |emit: &mut dyn FnMut(ChatEvent)| -> Result<Value> {
            // Borrow image data directly; copying a full attachment into a JSON tree
            // first would temporarily double the memory needed for the request.
            #[derive(serde::Serialize)]
            struct Request<'a> {
                model: &'a str,
                messages: &'a [Value],
                stream: bool,
                #[serde(skip_serializing_if = "Option::is_none")]
                stream_options: Option<Value>,
                #[serde(skip_serializing_if = "Option::is_none")]
                max_tokens: Option<usize>,
                #[serde(skip_serializing_if = "Option::is_none")]
                thinking: Option<Value>,
                #[serde(skip_serializing_if = "Option::is_none")]
                tools: Option<&'a [Value]>,
                #[serde(skip_serializing_if = "Option::is_none")]
                tool_choice: Option<&'static str>,
            }
            let body = serde_json::to_vec(&Request {
                model: &p.model,
                messages,
                stream,
                stream_options: include.then(|| json!({"include_usage":true})),
                max_tokens,
                thinking: p.disable_thinking.then(|| json!({"type":"disabled"})),
                tools: (!tools.is_empty()).then_some(tools),
                tool_choice: require_script.then_some("required"),
            })
            .map_err(|_| "Invalid request")?;
            if body.len() > 12 * 1024 * 1024 {
                return Err("Model input too large".into());
            }
            let mut reply = Reply::default();
            let mut buffer = Vec::new();
            let mut streamed = false;
            let mut json = !stream;
            let mut detecting = stream;
            reply.meter.start();
            let request = network::request(p, local, key, "chat/completions", &body, |bytes| {
                if detecting {
                    let Some(first) = bytes.iter().find(|b| !b.is_ascii_whitespace()) else {
                        return Ok(());
                    };
                    detecting = false;
                    json = *first == b'{';
                    if json && !fallback {
                        return Err("Expected an event stream".into());
                    }
                }
                if json {
                    buffer.extend_from_slice(bytes);
                    return Ok(());
                }
                // A single SSE event may contain a full image. The network layer
                // caps the whole response at 8 MiB. Scan each incoming byte once.
                for piece in bytes.split_inclusive(|&c| c == b'\n') {
                    buffer.extend_from_slice(piece);
                    if piece.ends_with(b"\n") {
                        streamed |= reply.event(&buffer, emit)?;
                        if let Some(sample) = reply.meter.report(p, true) {
                            emit(ChatEvent::Metrics(sample));
                        }
                        buffer.clear();
                    }
                }
                Ok(())
            });
            if let Err(reason) = request {
                if let Some(sample) = reply.meter.report(p, false) {
                    emit(ChatEvent::Metrics(sample));
                }
                return Err(reason);
            }
            if !json {
                streamed |= reply.event(&buffer, emit)?;
                if !streamed {
                    return Err("Streaming unavailable".into());
                }
            } else {
                reply.take(
                    &serde_json::from_slice(&buffer).map_err(|_| "Malformed response")?,
                    false,
                    emit,
                )?;
            }
            let tail = reply.images.finish();
            reply.push_text(&tail, emit)?;
            if let Some(sample) = reply.meter.report(p, false) {
                emit(ChatEvent::Metrics(sample));
            }
            reply.assistant(tools)
        };
        let result = attempt(&mut |event| {
            started |= matches!(event, ChatEvent::Delta(_) | ChatEvent::Summary(_));
            emit(event);
        });
        let Err(ref reason) = result else {
            return result;
        };
        if require_script
            && !started
            && (reason.contains("HTTP 400") || reason.contains("HTTP 422"))
        {
            require_script = false;
            continue;
        }
        if stream && !started && (reason.contains("HTTP 400") || reason.contains("HTTP 422")) {
            if include {
                include = false;
            } else if fallback {
                stream = false;
            } else {
                return result;
            }
            continue;
        }
        let transient = [
            "连接超时",
            "与网关的连接已中断",
            "无法直连网关",
            "无法解析网关域名",
            "Incomplete gateway response",
            "Malformed stream",
            "Streaming unavailable",
            "HTTP 408",
            "HTTP 429",
            "HTTP 5",
        ]
        .iter()
        .any(|prefix| reason.contains(prefix));
        if !transient || retries >= 2 {
            return result;
        }
        if started {
            return result;
        }
        retries += 1;
        emit(ChatEvent::Waiting(format!(
            "网关暂时不可用，正在恢复请求（{retries}/2）"
        )));
        std::thread::sleep(std::time::Duration::from_secs(if retries == 1 {
            1
        } else {
            3
        }));
    }
}
