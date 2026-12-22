use crate::store::{Result, Store, error};
use atd_win_contracts::Id;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub fn schema() -> Value {
    json!({"type":"function","function":{
        "name":"todo_plan","description":"Maintain the conversation checklist. create starts or replaces a plan with steps. append adds steps. update changes text and/or done at a 1-based index. get reads the current plan. Max 20 items. Use short user-facing actions only.",
        "parameters":{"type":"object","additionalProperties":false,"properties":{
            "action":{"type":"string","enum":["create","append","update","get"]},
            "steps":{"type":"array","minItems":1,"maxItems":20,"items":{"type":"object","properties":{"text":{"type":"string"},"done":{"type":"boolean"}},"required":["text"],"additionalProperties":false}},
            "index":{"type":"integer","minimum":1,"maximum":20},
            "text":{"type":"string"},"done":{"type":"boolean"}
        }}
    }})
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    text: String,
    #[serde(default)]
    done: bool,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Change {
    Create {
        steps: Vec<Step>,
    },
    Append {
        steps: Vec<Step>,
    },
    Update {
        index: usize,
        text: Option<String>,
        done: Option<bool>,
    },
    Get {},
}

pub fn apply(current: &mut Vec<Value>, args: &Value) -> Result<String> {
    let mut input = args.clone();
    if let Some(fields) = input.as_object_mut() {
        // Keep complete steps snapshots from older models valid.
        fields.entry("action").or_insert(json!("create"));
    }
    let change = serde_json::from_value(input).map_err(|_| "请检查清单操作、步骤和编号")?;
    let mut items: Vec<Step> = serde_json::from_value(json!(current)).map_err(error)?;
    match change {
        Change::Create { steps } => items = steps,
        Change::Append { steps } if !steps.is_empty() => items.extend(steps),
        Change::Update { index, text, done } if text.is_some() || done.is_some() => {
            let item = index
                .checked_sub(1)
                .and_then(|i| items.get_mut(i))
                .ok_or("步骤编号不存在，请先查看清单")?;
            if let Some(text) = text {
                item.text = text;
            }
            if let Some(done) = done {
                item.done = done;
            }
        }
        Change::Get {} if items.is_empty() => return Ok("暂无清单".into()),
        Change::Get {} => (),
        _ => return Err("请提供新增步骤或修改内容".into()),
    }
    if !(1..=20).contains(&items.len()) {
        return Err("清单需要 1 到 20 个步骤".into());
    }
    let mut rows = Vec::new();
    for (i, item) in items.iter().enumerate() {
        if item.text.trim().is_empty()
            || item.text.len() > 512
            || item.text.contains(char::is_control)
        {
            return Err("步骤需为单行非空文本，不超过 512 字节".into());
        }
        rows.push(format!(
            "{}. [{}] {}",
            i + 1,
            if item.done { "x" } else { " " },
            item.text
        ));
    }
    *current = items.into_iter().map(|item| json!(item)).collect();
    Ok(rows.join("\n"))
}

pub fn preview(s: &Store, task: Id, args: &Value, call: &mut Value) -> Result<String> {
    let raw: Option<String> =
        s.db.query_row(
            "SELECT steps FROM task_plans WHERE task=?",
            [task.get()],
            |row| row.get(0),
        )
        .optional()
        .map_err(error)?;
    let mut steps = raw
        .map(|body| serde_json::from_str(&body))
        .transpose()
        .map_err(error)?
        .unwrap_or_default();
    let output = apply(&mut steps, args)?;
    call["atd_plan"] = json!(steps);
    Ok(output)
}

// The snapshot and the tool receipt share the same transaction.
pub fn save(s: &Store, task: Id, steps: &Value) -> Result<()> {
    s.db.execute(
        "INSERT OR REPLACE INTO task_plans VALUES(?,?)",
        params![task.get(), steps.to_string()],
    )
    .map_err(error)?;
    Ok(())
}
