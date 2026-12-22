use super::*;

pub(in crate::engine) fn jobs() -> Value {
    json!({"type":"array","minItems":1,"maxItems":12,"items":{
        "type":"object","required":["id","role","task"],"additionalProperties":false,
        "properties":{"id":{"type":"string","maxLength":64},"role":{"type":"string","maxLength":64},
            "task":{"type":"string","maxLength":8192},
            "depends_on":{"type":"array","items":{"type":"string"},"maxItems":12}}
    }})
}

pub(in crate::engine) fn schemas(members: &Members) -> Vec<Value> {
    let mut tools = vec![json!({"type":"function","function":{
        "name":"workflow",
        "description":"Run specialist tasks with independent sessions, up to four concurrently. Choose unique short ids. Each depends_on refers to earlier ids; only their outputs are shared. No shared chat or workspace. Default waits. With background=true use monitor and subagent_output before finishing the turn. For existing Bots use botflow.",
        "parameters":{"type":"object","required":["jobs"],"additionalProperties":false,
        "properties":{"jobs":jobs(),"background":{"type":"boolean"}}}
    }})];
    if members.entries.is_empty() {
        return tools;
    }
    let id = json!({"type":"string"});
    let wait = json!({"type":"boolean"});
    for (name, desc, required, fields) in [
        (
            "monitor",
            "Check state and latest progress of this turn's specialists and Bot jobs. Omit id for all. wait=true waits for completion.",
            json!([]),
            json!({"id":id,"wait":wait}),
        ),
        (
            "subagent_output",
            "Return a specialist or Bot job's latest result by id. Waits by default.",
            json!(["id"]),
            json!({"id":id,"wait":wait}),
        ),
        (
            "send_message",
            "Send a follow-up to a specialist or Bot job by id. Includes that member's prior answer. Does not rerun dependent jobs.",
            json!(["id", "message"]),
            json!({"id":id,"message":{"type":"string","maxLength":8192}}),
        ),
        (
            "delete_subagent",
            "Remove a specialist or Bot job session by id from this turn. Keeps the audit history and saved Bot. Does not undo completed work.",
            json!(["id"]),
            json!({"id":id}),
        ),
    ] {
        tools.push(json!({"type":"function","function":{"name":name,"description":desc,
            "parameters":{"type":"object","required":required,"additionalProperties":false,"properties":fields}}}));
    }
    tools
}

pub(in crate::engine) fn handles(name: &str, args: &Value) -> bool {
    matches!(
        name,
        "workflow" | "monitor" | "subagent_output" | "send_message" | "delete_subagent"
    ) || name == "botflow" && args["action"] == "run"
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Assignment {
    pub id: String,
    pub role: String,
    #[serde(skip)]
    pub bot: Option<Bot>,
    pub task: String,
    #[serde(default)]
    pub depends_on: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Graph {
    pub jobs: Vec<Assignment>,
    #[serde(default)]
    pub background: bool,
}

pub(super) fn graph(s: &Store, members: &Members, name: &str, args: &Value) -> Result<Graph> {
    let mut raw = args.clone();
    let bots = if name == "botflow" {
        raw.as_object_mut().ok_or("缺少编排")?.remove("action");
        bot::list(s)?
    } else {
        vec![]
    };
    let mut graph: Graph = serde_json::from_value(raw).map_err(error)?;
    if graph.jobs.is_empty() || graph.jobs.len() + members.entries.len() > 12 {
        return Err("每轮最多保留 12 个成员，请检查 jobs".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    for job in &mut graph.jobs {
        gateway::agents::input(&json!({"role":job.role,"task":job.task}))?;
        if job.id.trim().is_empty()
            || job.id.len() > 64
            || job.id.chars().any(char::is_control)
            || members.entries.contains_key(&job.id)
            || job.depends_on.len() > 12
            || job
                .depends_on
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != job.depends_on.len()
            || job.depends_on.iter().any(|id| !seen.contains(id))
            || !seen.insert(job.id.clone())
        {
            return Err("成员编号需唯一，依赖只能引用本次编排中已列出的成员".into());
        }
        if name == "botflow" {
            job.bot = Some(
                bots.iter()
                    .find(|b| b.name == job.role)
                    .cloned()
                    .ok_or_else(|| format!("找不到 Bot「{}」", job.role))?,
            );
        }
    }
    Ok(graph)
}

impl Graph {
    pub(super) fn preview(&self) -> Result<String> {
        let mut lines = vec![];
        for job in &self.jobs {
            let mut label = job.role.clone();
            if let Some(bot) = &job.bot {
                let binding = Sha256::digest(serde_json::to_vec(bot).map_err(error)?);
                label = format!("Bot {} · {} · {binding:x}", job.role, bot.model);
            }
            lines.push(format!(
                "{} · {label}\n依赖 {:?}\n{}",
                job.id, job.depends_on, job.task
            ));
        }
        Ok(lines.join("\n\n"))
    }
}
