use serde::Deserialize;
use serde_json::{Value, json};

pub fn schema() -> Value {
    json!({"type":"function","function":{
        "name":"update_plan","description":"Show or revise a short checklist in the current task. Does not run tools.",
        "parameters":{"type":"object","properties":{"steps":{"type":"array","maxItems":20,
        "items":{"type":"object","properties":{"text":{"type":"string"},"done":{"type":"boolean"}},"required":["text","done"],"additionalProperties":false}}},
        "required":["steps"],"additionalProperties":false}
    }})
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    text: String,
    done: bool,
}

pub fn render(args: &Value) -> Result<String, String> {
    let steps: Vec<Step> =
        serde_json::from_value(args["steps"].clone()).map_err(|_| "Malformed checklist")?;
    if !(1..=20).contains(&steps.len()) {
        return Err("Expected 1 to 20 steps".into());
    }
    steps
        .into_iter()
        .map(|item| {
            if item.text.trim().is_empty()
                || item.text.len() > 512
                || item.text.contains(char::is_control)
            {
                return Err("Invalid checklist item".to_string());
            }
            Ok(format!(
                "[{}] {}",
                if item.done { "x" } else { " " },
                item.text
            ))
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|rows| rows.join("\n"))
}
