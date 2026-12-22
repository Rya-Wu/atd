mod session;
pub(crate) use session::{Agent, Progress, excerpt};

use super::{Result, load};
use serde_json::{Value, json};
use std::path::Path;

pub fn spawn_schema() -> Value {
    json!({"type":"function","function":{
        "name":"spawn_agent",
        "description":"Run an independent specialist on a self-contained task. Choose a specific role and supply only the material needed. No shared chat or memory. Use monitor for member ids, send_message for follow-ups and subagent_output for results. Set workspace_read only if the specialist needs to inspect the workspace.",
        "parameters":{"type":"object","properties":{
            "role":{"type":"string","maxLength":64},
            "task":{"type":"string","maxLength":8192},
            "workspace_read":{"type":"boolean"}},
            "required":["role","task"],"additionalProperties":false
        }
    }})
}

pub(crate) fn input(args: &Value) -> Result<(&str, &str)> {
    let role = args["role"]
        .as_str()
        .filter(|role| {
            !role.trim().is_empty()
                && role.chars().count() <= 64
                && !role.contains(char::is_control)
        })
        .ok_or("Invalid specialist")?;
    // An approval persisted before spawn_agent was introduced still describes
    // its exact original specialist and question.
    let question = match (args.get("task"), args.get("question")) {
        (Some(v), None) => v.as_str().filter(|v| v.chars().count() <= 8192),
        (None, Some(v)) if matches!(role, "reviewer" | "analyst" | "writer") => {
            v.as_str().filter(|v| v.len() <= 4096)
        }
        _ => None,
    }
    .filter(|q| !q.trim().is_empty() && !q.contains('\0'))
    .ok_or("Invalid question")?;
    Ok((role, question))
}

pub(crate) fn approved_model(dir: &Path, reads: bool) -> Result<String> {
    let state = load(dir)?;
    let p = state.config.active()?;
    Ok(p.route(if reads { &p.tool_model } else { &p.agent_model })
        .model)
}

pub fn preview(dir: &Path, args: &Value) -> Result<String> {
    let (role, q) = input(args)?;
    let state = load(dir)?;
    let p = state.config.active()?;
    let read = args["workspace_read"] == true;
    let model = if read { &p.tool_model } else { &p.agent_model };
    let mode = if read {
        " · 允许查找与读取当前工作区文件"
    } else {
        ""
    };
    Ok(format!(
        "{} · {} · {role}{mode}\n{q}",
        p.base_url,
        p.route(model).model
    ))
}

pub fn run_with_events(
    dir: &Path,
    args: &Value,
    approval: &str,
    notify: &mut dyn FnMut(&str) -> Result<()>,
) -> Result<String> {
    if preview(dir, args)? != approval {
        return Err("Specialist changed".into());
    }
    let (role, task) = input(args)?;
    let agent = Agent::new(dir)?;
    let system = format!(
        "你是独立子代理。职责为「{role}」。依据所给材料完成任务，报告结论、证据和限制。没有工具和共享对话，不能执行外部操作。按用户语言回复。"
    );
    notify("子代理已接收任务")?;
    let prompt = agent.condense(task, role, notify)?;
    let reply = agent.reply(&system, &prompt, &[], 2048, &mut |event| match event {
        Progress::Stage(text) => notify(text),
        Progress::Summary(..) => Ok(()),
    })?;
    if let Some(summary) = reply["atd_summary"].as_str() {
        notify(&format!("公开摘要：{}", excerpt(summary, 2048)))?;
    }
    let text = session::text(&reply)?;
    notify("子代理已返回结果")?;
    Ok(excerpt(text, super::input_limit(dir)?.clamp(256, 16384)))
}

pub(crate) fn answer(dir: &Path, system: &str, prompt: &str, max: usize) -> Result<String> {
    let agent = Agent::new(dir)?;
    let reply = agent.reply(system, prompt, &[], max, &mut |_| Ok(()))?;
    Ok(session::text(&reply)?.to_owned())
}
