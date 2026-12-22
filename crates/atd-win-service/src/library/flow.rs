use super::*;
use serde::Serialize;
use std::collections::HashSet;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Flow {
    pub name: String,
    pub cmd: String,
    version: u32,
    pub nodes: Vec<Node>,
    pub edges: Vec<(usize, usize, usize)>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Node {
    pub id: usize,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub job: String,
    x: f64,
    y: f64,
    #[serde(default)]
    pub bot: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub send: bool,
    #[serde(default, rename = "match")]
    mode: String,
    #[serde(default)]
    fallback: String,
    #[serde(default)]
    rules: Vec<Rule>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    id: usize,
    title: String,
    logic: String,
    tests: Vec<Condition>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Condition {
    source: String,
    op: String,
    value: String,
}

impl Condition {
    fn matches(&self, input: &str, up: &str) -> bool {
        let a = if self.source == "up" { up } else { input }
            .trim()
            .to_lowercase();
        let b = self.value.trim().to_lowercase();
        match self.op.as_str() {
            "为空" => a.is_empty(),
            "非空" => !a.is_empty(),
            "等于" => a == b,
            "不含" => !a.contains(&b),
            "开头是" => a.starts_with(&b),
            "包含" => a.contains(&b),
            _ => false,
        }
    }
    fn valid(&self) -> bool {
        matches!(self.source.as_str(), "input" | "up")
            && (matches!(self.op.as_str(), "为空" | "非空")
                || (matches!(self.op.as_str(), "包含" | "不含" | "等于" | "开头是")
                    && !self.value.trim().is_empty()))
    }
}

impl Node {
    pub fn ports(&self, input: &str, up: &str) -> Vec<usize> {
        let mut found = vec![];
        for (i, r) in self.rules.iter().enumerate() {
            let mut hits = r.tests.iter().map(|t| t.matches(input, up));
            if if r.logic == "all" {
                hits.all(|v| v)
            } else {
                hits.any(|v| v)
            } {
                found.push(i);
                if self.mode == "first" {
                    break;
                }
            }
        }
        if found.is_empty() {
            found.push(self.rules.len())
        }
        found
    }

    fn outputs(&self) -> Result<usize> {
        match self.kind.as_str() {
            "if" => {
                let mut ids = HashSet::new();
                if !matches!(self.mode.as_str(), "first" | "all")
                    || self.fallback.trim().is_empty()
                    || !(1..=8).contains(&self.rules.len())
                    || self.rules.iter().any(|r| {
                        !ids.insert(r.id)
                            || r.title.trim().is_empty()
                            || !matches!(r.logic.as_str(), "any" | "all")
                            || !(1..=8).contains(&r.tests.len())
                            || !r.tests.iter().all(Condition::valid)
                    })
                {
                    return Err("请补全分支条件和默认出口".into());
                }
                Ok(self.rules.len() + 1)
            }
            "approve" => Ok(2),
            "end" | "stop" => Ok(0),
            "start" | "bot" | "join" => Ok(1),
            _ => Err("节点类型无效".into()),
        }
    }
}

impl Flow {
    pub(crate) fn validate(&self, s: &Store) -> Result<()> {
        let count = self.nodes.iter().filter(|n| n.kind == "start").count();
        if self.version != 1
            || count != 1
            || !self.nodes.iter().any(|n| n.kind == "bot")
            || self.nodes.len() > 32
            || self.edges.len() > 256
            || self.name.trim().is_empty()
            || self.name.len() > 256
            || self.cmd.chars().count() > 24
            || !self
                .cmd
                .starts_with(|c: char| c.is_ascii_lowercase() || ('一'..='龥').contains(&c))
            || !self.cmd.chars().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-' | '一'..='龥')
            })
            || matches!(
                self.cmd.as_str(),
                "swarm"
                    | "goal"
                    | "new"
                    | "skills"
                    | "compact"
                    | "ocr"
                    | "translate"
                    | "summary"
                    | "markdown"
                    | "explain"
                    | "skill"
            )
        {
            return Err("请检查协作名称、指令和节点数量，内置指令不可覆盖".into());
        }
        for kind in ["command", "skill", "app", "plugin"] {
            if get(s, kind, &self.cmd)?.is_some() {
                return Err("该指令已被占用".into());
            }
        }
        let ids: HashSet<_> = self.nodes.iter().map(|n| n.id).collect();
        if ids.len() != self.nodes.len()
            || ids.contains(&0)
            || self.edges.iter().collect::<HashSet<_>>().len() != self.edges.len()
            || self
                .edges
                .iter()
                .any(|(a, b, _)| !ids.contains(a) || !ids.contains(b))
        {
            return Err("节点或连线重复、缺失".into());
        }
        let mut senders = HashSet::new();
        for n in &self.nodes {
            let ins: Vec<_> = self.edges.iter().filter(|e| e.1 == n.id).collect();
            let outs: HashSet<_> = self
                .edges
                .iter()
                .filter(|e| e.0 == n.id)
                .map(|e| e.2)
                .collect();
            if n.name.trim().is_empty()
                || n.job.trim().is_empty()
                || n.job.len() > 8192
                || (n.kind == "start") != ins.is_empty()
                || (n.kind == "join" && ins.iter().map(|e| e.0).collect::<HashSet<_>>().len() < 2)
                || outs != (0..n.outputs()?).collect()
            {
                return Err(format!("请检查「{}」输入、职责和所有出口", n.name));
            }
            if n.kind == "bot" && get(s, "bot", &n.bot)?.is_none() {
                return Err(format!("找不到 Bot「{}」", n.bot));
            }
            if !n.source.is_empty()
                && (n.kind != "bot" || !matches!(n.source.as_str(), "git" | "feishu"))
            {
                return Err("环境来源无效".into());
            }
            if n.send
                && (n.kind != "end"
                    || !n.job.starts_with("oc_")
                    || ins.len() != 1
                    || ins[0].2 != 0
                    || !senders.insert(ins[0].0)
                    || !self
                        .nodes
                        .iter()
                        .any(|v| v.id == ins[0].0 && v.kind == "approve"))
            {
                return Err("每个飞书外发必须由独立审批的允许出口直接连接".into());
            }
        }
        let mut seen = HashSet::new();
        while seen.len() < ids.len() {
            let next = ids
                .iter()
                .find(|&id| {
                    !seen.contains(id)
                        && self
                            .edges
                            .iter()
                            .filter(|e| e.1 == *id)
                            .all(|e| seen.contains(&e.0))
                })
                .ok_or("协作中存在循环依赖")?;
            seen.insert(*next);
        }
        Ok(())
    }
}

pub(crate) fn route(s: &Store, text: &str) -> Result<Option<(Flow, String)>> {
    let Some(raw) = text.trim_start().strip_prefix('/') else {
        return Ok(None);
    };
    let (cmd, args) = split(raw);
    let Some(body) = get(s, "flow", cmd)? else {
        return Ok(None);
    };
    if args.is_empty() {
        return Err(format!("请在 /{cmd} 后输入需求"));
    }
    let plan: Flow = serde_json::from_str(&body).map_err(error)?;
    plan.validate(s)?;
    Ok(Some((plan, args.to_owned())))
}

pub(crate) fn list(s: &Store) -> Result<String> {
    let mut q =
        s.db.prepare("SELECT body FROM library WHERE kind='flow' ORDER BY name")
            .map_err(error)?;
    let rows = q
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(error)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(error)?;
    let data = format!("[{}]", rows.join(","));
    if data.len() > 256 * 1024 {
        return Err("协作库不能超过 256 KiB".into());
    }
    Ok(data)
}

pub(super) fn manage(s: &Store, command: &str) -> Result<String> {
    let (verb, rest) = split(command);
    let tx = s.write_tx()?;
    match verb {
        "save" => {
            #[derive(Deserialize)]
            struct Edit {
                previous: String,
                flow: Flow,
            }
            let Edit { previous, flow } = serde_json::from_str(rest).map_err(error)?;
            flow.validate(s)?;
            if previous != flow.cmd && get(s, "flow", &flow.cmd)?.is_some() {
                return Err("协作指令已存在".into());
            }
            if !previous.is_empty()
                && tx
                    .execute(
                        "DELETE FROM library WHERE kind='flow' AND name=?",
                        [previous],
                    )
                    .map_err(error)?
                    != 1
            {
                return Err("协作已删除，请刷新".into());
            }
            put(
                s,
                "flow",
                &flow.cmd,
                &serde_json::to_string(&flow).map_err(error)?,
            )?;
        }
        "remove" => {
            tx.execute("DELETE FROM library WHERE kind='flow' AND name=?", [rest])
                .map_err(error)?;
        }
        _ => return Err("未知协作操作".into()),
    }
    let data = list(s)?;
    tx.commit().map_err(error)?;
    Ok(data)
}

pub(super) fn check_remove(s: &Store, bot: &str) -> Result<()> {
    let flows: Vec<Flow> = serde_json::from_str(&list(s)?).map_err(error)?;
    if let Some(f) = flows
        .iter()
        .find(|f| f.nodes.iter().any(|n| n.kind == "bot" && n.bot == bot))
    {
        return Err(format!("请先解除协作 /{} 对该 Bot 的引用", f.cmd));
    }
    Ok(())
}
