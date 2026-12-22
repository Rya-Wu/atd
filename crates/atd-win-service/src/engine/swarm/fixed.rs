use super::*;
use crate::library::flow::Flow;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Plan {
    pub(super) graph: Flow,
    pub(super) ports: Vec<Option<Vec<usize>>>,
    failed: bool,
    #[serde(default)]
    pub(super) retry: Option<usize>,
}

impl Team {
    pub(in crate::engine) fn fixed(&mut self, s: &Store, graph: Flow) -> Result<()> {
        let bots = bot::list(s)?;
        let sources = automation::sources(s)?;
        for n in &graph.nodes {
            let bot = if n.kind == "bot" {
                let b = bots
                    .iter()
                    .find(|b| b.name == n.bot)
                    .ok_or_else(|| format!("缺少 Bot「{}」", n.bot))?;
                if self.files && !b.has("files") || self.picture && !b.has("image") {
                    return Err(format!("Bot「{}」未获附件读取权限", n.bot));
                }
                if !n.source.is_empty() && !sources.contains(&(n.source.clone(), n.bot.clone())) {
                    return Err(format!(
                        "请先在自动化中为「{}」授权 {} 来源",
                        n.bot, n.source
                    ));
                }
                Some(b.clone())
            } else {
                None
            };
            self.workers.push(Worker {
                name: n.name.clone(),
                task: n.job.clone(),
                bot,
                label: if n.source.is_empty() {
                    String::new()
                } else {
                    automation::source_label(s, &n.source)?
                },
                source: n.source.clone(),
                state: "blocked".into(),
                result: String::new(),
                activity: vec![],
                guidance: String::new(),
                revision: 0,
                history: vec![],
                tasks: vec![],
            });
        }
        self.events
            .push(format!("已载入 /{} · {}", graph.cmd, graph.name));
        self.flow = Some(Plan {
            ports: vec![None; graph.nodes.len()],
            graph,
            failed: false,
            retry: None,
        });
        Ok(())
    }
}

impl Plan {
    pub(super) fn delivery(&self, i: usize) -> Option<usize> {
        self.graph.nodes.iter().position(|n| {
            n.send
                && self
                    .graph
                    .edges
                    .contains(&(self.graph.nodes[i].id, n.id, 0))
        })
    }

    fn prepare(&mut self, goal: &str, workers: &mut [Worker]) -> Result<()> {
        let mut results: Vec<_> = workers.iter().map(|w| w.result.clone()).collect();
        loop {
            let mut changed = false;
            for (i, node) in self.graph.nodes.iter().enumerate() {
                if self.ports[i].is_some() {
                    continue;
                }
                let w = &mut workers[i];
                if w.state == "done" {
                    self.ports[i] = Some(vec![0]);
                    changed = true;
                    continue;
                }
                if w.state == "working" {
                    // A one-shot consent cannot authorize a new source read after a restart.
                    w.state = "blocked".into();
                }
                if !matches!(w.state.as_str(), "blocked" | "approved") {
                    continue;
                }
                let Some((active, up)) = paths::ready(&self.graph, &self.ports, &results, i) else {
                    continue;
                };
                if !active {
                    self.ports[i] = Some(vec![]);
                    w.state = "skipped".into();
                    changed = true;
                    continue;
                }
                if up.len() > 128 * 1024 {
                    return Err("上游结果过大，请增加汇总 Bot 缩减后再合并".into());
                }
                w.result = up;
                match node.kind.as_str() {
                    "bot" => {
                        if w.state != "approved" {
                            w.state = if node.source.is_empty() {
                                "approved"
                            } else {
                                "queued"
                            }
                            .into();
                        }
                        continue;
                    }
                    "approve" => {
                        w.state = "queued".into();
                        continue;
                    }
                    "start" => w.result = goal.into(),
                    "join" | "if" | "stop" => {}
                    "end" if !node.send => {}
                    _ => return Err("无法执行该节点或缺少发送审批".into()),
                }
                self.ports[i] = Some(if node.kind == "if" {
                    node.ports(goal, &w.result)
                } else {
                    vec![0]
                });
                w.state = "done".into();
                results[i].clone_from(&w.result);
                changed = true;
            }
            if !changed {
                return Ok(());
            }
        }
    }
}

// The approval has already been consumed and the run closed in review::decide.
// Never retry a network send on restart, including a lost acknowledgement.
pub(super) fn decide(s: &Store, op: Id, t: &mut Team, i: usize, allow: bool) -> Result<()> {
    let plan = t.flow.as_mut().ok_or("缺少编排")?;
    plan.retry = None;
    let w = &mut t.workers[i];
    t.events.push(format!(
        "{} · {}",
        w.name,
        if allow {
            "已允许一次"
        } else {
            "已拒绝"
        }
    ));
    if plan.graph.nodes[i].kind != "approve" {
        if allow {
            w.state = "approved".into();
        } else {
            w.state = "skipped".into();
            plan.ports[i] = Some(vec![]);
            plan.failed = true;
        }
        return Ok(());
    }
    w.state = "done".into();
    plan.ports[i] = Some(vec![usize::from(!allow)]);
    if allow && let Some(j) = plan.delivery(i) {
        let target = &plan.graph.nodes[j].job;
        let response = automation::send_text(s, target, &w.label, &w.result, &format!("atd-{op}"));
        let output = &mut t.workers[j];
        plan.ports[j] = Some(vec![]);
        match response {
            Ok(id) => {
                output.state = "done".into();
                output.result = format!("已发送至飞书 {target} · {id}");
            }
            Err(e) => {
                plan.failed = true;
                output.state = "error".into();
                output.result = format!("发送未确认，重试前请核对飞书记录。{e}");
            }
        }
    }
    Ok(())
}

pub(super) fn advance(
    s: &Store,
    task: Id,
    op: Id,
    run: &mut Run,
    emit: &mut Sink<'_>,
) -> Result<Option<&'static str>> {
    let t = run.team.as_mut().ok_or("缺少协作任务")?;
    let plan = t.flow.as_mut().ok_or("缺少编排")?;
    if !plan.failed {
        plan.prepare(&t.goal, &mut t.workers)?;
        if t.workers.iter().any(|w| w.state == "approved") {
            if matches!(
                execution::execute(s, task, op, run, emit)?,
                controls::Poll::Pause
            ) {
                return runner::pause(s, task, op, run, emit, "已暂停").map(Some);
            }
            return Ok(None);
        }
        if let Some((i, w)) = t
            .workers
            .iter()
            .enumerate()
            .filter(|(_, w)| matches!(w.state.as_str(), "queued" | "error"))
            .min_by_key(|(_, w)| w.state != "error")
        {
            plan.retry = (w.state == "error").then_some(i);
            let mut sender = String::new();
            let preview = if w.state == "error" {
                let source = if w.source.is_empty() {
                    String::new()
                } else {
                    format!(
                        "将再次读取 {} 最近 24 小时的记录并提交给当前模型。",
                        w.label
                    )
                };
                format!(
                    "{} · {}\n{}\n{source}仅重试这个节点，拒绝将停止编排。",
                    w.name, w.task, w.result
                )
            } else if plan.graph.nodes[i].kind == "approve" {
                let action = if let Some(j) = plan.delivery(i) {
                    let target = &plan.graph.nodes[j].job;
                    if let Ok(bound) = automation::sender(s, target) {
                        sender = bound;
                        format!("允许后立即通过 {sender} 发送以下正文到飞书群 {target}")
                    } else {
                        format!("未授权目标飞书群 {target}，请拒绝本次发送。")
                    }
                } else {
                    "允许或拒绝将分别进入相应分支。".into()
                };
                format!("{} · {}\n{action}\n\n{}", w.name, w.task, w.result)
            } else {
                format!(
                    "{} · {}\n仅读取 {} 最近 24 小时的授权记录，发送到当前模型并交给下游。拒绝将停止编排。",
                    w.name, w.task, w.label
                )
            };
            match controls::poll(s, task, op, run, true, emit)? {
                controls::Poll::Pause => {
                    return runner::pause(s, task, op, run, emit, "已暂停").map(Some);
                }
                controls::Poll::Updated => return Ok(None),
                controls::Poll::Idle => {}
            }
            let t = run.team.as_mut().ok_or("缺少协作任务")?;
            if !sender.is_empty() {
                t.workers[i].label = sender;
            }
            t.workers[i].state = "approval".into();
            t.graph(s, task, "waiting", emit)?;
            let call = json!({"id":op.to_string(),"function":{"name":"piu_swarm_source","arguments":json!({"index":i}).to_string()}});
            return review::wait(s, task, op, run.clone(), call, preview, emit).map(Some);
        }
        if plan.ports.iter().any(Option::is_none) {
            return Err("编排存在无法解析的依赖".into());
        }
    }
    if matches!(
        controls::poll(s, task, op, run, true, emit)?,
        controls::Poll::Pause
    ) {
        return runner::pause(s, task, op, run, emit, "已暂停").map(Some);
    }
    complete(s, task, op, run, emit).map(Some)
}

fn complete(
    s: &Store,
    task: Id,
    op: Id,
    run: &mut Run,
    emit: &mut Sink<'_>,
) -> Result<&'static str> {
    let t = run.team.as_mut().ok_or("缺少协作任务")?;
    let plan = t.flow.as_ref().ok_or("缺少编排")?;
    let mut outputs = Vec::new();
    for (w, n) in t.workers.iter_mut().zip(&plan.graph.nodes) {
        if plan.failed && !matches!(w.state.as_str(), "done" | "error") {
            w.state = "skipped".into();
        }
        if n.kind == "end" && matches!(w.state.as_str(), "done" | "error") {
            outputs.push(w.result.clone());
        }
    }
    let failed = plan.failed;
    if failed {
        outputs.push("编排未完成，后续节点已停止。".into());
    }
    if outputs.is_empty() {
        outputs.push("已按编排规则终止，未交付内容。".into());
    }
    let text = outputs.join("\n\n");
    t.graph(s, task, if failed { "error" } else { "done" }, emit)?;
    let tx = s.write_tx()?;
    let graph: String = tx
        .query_row("SELECT data FROM graphs WHERE task=?", [task.get()], |r| {
            r.get(0)
        })
        .map_err(error)?;
    s.write_record(
        task,
        &json!({"role":"user","content":"固定编排执行记录","atd_internal":true,"atd_graph":graph}),
        op,
    )?;
    s.write_record(task, &json!({"role":"assistant","content":text}), op)?;
    tx.execute("DELETE FROM graphs WHERE task=?", [task.get()])
        .map_err(error)?;
    tx.execute("DELETE FROM runs WHERE task=?", [task.get()])
        .map_err(error)?;
    tx.commit().map_err(error)?;
    emit(Event::Delta { text })?;
    controls::status(emit, op, if failed { "stopped" } else { "done" }, "")?;
    Ok(if failed { "incomplete" } else { "completed" })
}
