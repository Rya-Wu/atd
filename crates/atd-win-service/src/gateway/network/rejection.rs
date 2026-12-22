// Never surface provider text, which can include private inputs.
pub(super) fn rejection_reason(error: &serde_json::Value) -> Option<&'static str> {
    let message = error["message"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if error["code"] == "context_length_exceeded"
        || error["type"] == "context_length_exceeded"
        || message.contains("maximum context length")
        || message.contains("context length exceeded")
    {
        Some("context_length_exceeded")
    } else if message.contains("reasoning_content") || message.contains("thinking mode") {
        Some("网关要求回传思考内容，请选择支持关闭思考的工具模型。")
    } else if message.contains("tool_call") || message.contains("tool message") {
        Some("网关拒绝了工具调用记录，请检查当前模型的工具调用设置。")
    } else {
        None
    }
}
