mod batch;
mod catalogue;
mod progress;
mod work;
use super::*;
use catalog::Scope;
use controls::{Poll, status};
use rusqlite::OptionalExtension;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

fn effect_key(name: &str, args: &Value) -> String {
    format!("{:x}", Sha256::digest(format!("{name}{args}")))
}

#[derive(Serialize, Deserialize, Clone)]
pub(super) struct Run {
    pub scope: Scope,
    pub bot: Option<Bot>,
    pub team: Option<swarm::Team>,
    #[serde(default)]
    pub goal: Option<goal::Goal>,
    pub steps: usize,
    #[serde(default)]
    pub(super) work: work::Work,
    #[serde(default)]
    writes: BTreeSet<String>,
    // Older checkpoints have no proof of a failed command. Keep their guards.
    #[serde(default)]
    failed_commands: BTreeSet<String>,
    #[serde(default)]
    recent_steps: Vec<String>,
    #[serde(default)]
    pub(super) failed_edits: BTreeSet<String>,
    last: String,
    repeats: usize,
    pub calls: Vec<Value>,
}
impl Run {
    pub(super) fn new(scope: Scope, bot: Option<Bot>, team: Option<swarm::Team>) -> Self {
        Self {
            scope,
            bot,
            team,
            goal: None,
            steps: 0,
            work: work::Work::default(),
            writes: Default::default(),
            failed_commands: Default::default(),
            recent_steps: vec![],
            failed_edits: Default::default(),
            last: String::new(),
            repeats: 0,
            calls: vec![],
        }
    }
    pub(super) fn save(&self, s: &Store, task: Id, op: Id, state: &str) -> Result<()> {
        s.db.execute(
            "INSERT OR REPLACE INTO runs VALUES(?,?,?,?)",
            params![
                task.get(),
                op.get(),
                serde_json::to_string(self).map_err(error)?,
                state
            ],
        )
        .map_err(error)?;
        Ok(())
    }
}

pub(super) fn restore(s: &Store, task: Id, emit: &mut Sink<'_>) -> Result<()> {
    let graph: Option<String> =
        s.db.query_row("SELECT data FROM graphs WHERE task=?", [task.get()], |r| {
            r.get(0)
        })
        .optional()
        .map_err(error)?;
    if let Some(graph) = graph {
        emit(Event::Swarm { graph })?;
    }
    if let Some((id, state)) =
        s.db.query_row(
            "SELECT operation,state FROM runs WHERE task=?",
            [task.get()],
            |r| Ok((r.get::<_, u64>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(error)?
        && matches!(state.as_str(), "running" | "paused" | "processing")
        && s.pending(task)?.is_none()
    {
        status(
            emit,
            Id::new(id).ok_or("Invalid run")?,
            "paused",
            "上次任务暂停，可从已保存的进度继续。",
        )?;
    }
    Ok(())
}
pub(super) fn resume(s: &Store, task: Id, op: Id, emit: &mut Sink<'_>) -> Result<()> {
    if s.profile(task)? != gateway::conversation_id(&s.dir)? || s.pending(task)?.is_some() {
        return Err("请检查模型连接和待审批操作。".into());
    }
    let (previous,raw):(u64,String)=s.db.query_row("SELECT operation,data FROM runs WHERE task=? AND state IN ('running','processing','paused')",[task.get()],|r|Ok((r.get(0)?,r.get(1)?))).map_err(|_|"没有可继续的进度，请先核对上次操作。")?;
    let mut run: Run = serde_json::from_str(&raw).map_err(error)?;
    if let Some(b) = &run.bot {
        b.current(s)?
    }
    run.scope.policy(s)?;
    if let Some(goal) = &mut run.goal {
        goal.round = 0;
    }
    run.steps = 0;
    run.reset_repetitions();
    run.calls.clear();
    let tx = s.write_tx()?;
    s.claim(op, task)?;
    tx.execute(
        "DELETE FROM prompt_inputs WHERE task=? AND op=?",
        params![task.get(), previous],
    )
    .map_err(error)?;
    tx.execute(
        "UPDATE controls SET operation=? WHERE task=? AND operation=?",
        params![op.get(), task.get(), previous],
    )
    .map_err(error)?;
    tx.commit().map_err(error)?;
    emit(Event::Task { id: task })?;
    finish(s, op, drive(s, task, op, run, None, emit))
}
pub(super) fn pause(
    s: &Store,
    task: Id,
    op: Id,
    run: &Run,
    emit: &mut Sink<'_>,
    reason: &str,
) -> Result<&'static str> {
    run.save(s, task, op, "paused")?;
    status(emit, op, "paused", reason)?;
    Ok("paused")
}

pub(super) fn drive(
    s: &Store,
    task: Id,
    op: Id,
    mut run: Run,
    mut image: Option<String>,
    emit: &mut Sink<'_>,
) -> Result<&'static str> {
    if gateway::tools_enabled(&s.dir)? {
        run.scope.prepare(s, task)?;
    }
    if let Some(b) = &run.bot {
        emit(Event::Bot {
            name: b.name.clone(),
        })?;
    }
    if let Some(team) = &mut run.team {
        team.bind(op);
    }
    loop {
        if let Some(reason) = run.limit() {
            return pause(s, task, op, &run, emit, reason);
        }
        run.save(
            s,
            task,
            op,
            if image.is_some() { "image" } else { "running" },
        )?;
        status(
            emit,
            op,
            if image.is_some() { "image" } else { "running" },
            "",
        )?;
        let executing = !run.calls.is_empty();
        match controls::poll(s, task, op, &mut run, executing, emit)? {
            Poll::Pause => return pause(s, task, op, &run, emit, "已暂停"),
            Poll::Updated => continue,
            Poll::Idle => {}
        }
        if run.team.is_some() {
            if let Some(outcome) = swarm::advance(s, task, op, &mut run, emit)? {
                return Ok(outcome);
            }
            continue;
        }
        let mut schemas = catalogue::schemas(s, task, &run)?;
        if run.calls.is_empty() {
            let can_edit = schemas.iter().any(|s| s["function"]["name"] == "edit_file");
            run.work.select(&mut schemas);
            if image.is_none() && run.discover_tests(op, &schemas, false) {
                continue;
            }
            let attempt =
                generation::answer(s, task, op, &run, image.take().as_deref(), &schemas, emit);
            match controls::poll(s, task, op, &mut run, true, emit)? {
                Poll::Pause => return pause(s, task, op, &run, emit, "已暂停"),
                Poll::Updated => {
                    status(emit, op, "replace", "已根据新要求调整任务")?;
                    continue;
                }
                Poll::Idle => {}
            }
            if matches!(&attempt, Err(e) if e == "Unexpected tool request") && run.work.restricted()
            {
                status(emit, op, "replace", "已丢弃不可用的工具请求")?;
                if run.discover_tests(op, &schemas, true) {
                    emit(Event::Info {
                        text: "正在工作区查找测试文件，核对可用路径…".into(),
                    })?;
                    continue;
                }
                return pause(
                    s,
                    task,
                    op,
                    &run,
                    emit,
                    "工具请求连续无效，进度已保留。可补充路径或调整要求后继续。",
                );
            }
            let mut reply = attempt?;
            if let Some(b) = &run.bot {
                reply["atd_bot"] = json!(b.name);
            }
            if reply["atd_partial"] == true {
                generation::continue_text(s, task, op, &mut run, &reply, emit)?;
                continue;
            }
            let Some(calls) = reply["tool_calls"].as_array().filter(|c| !c.is_empty()) else {
                let terminal = match run.review_delivery(op, &mut reply, can_edit, emit)? {
                    work::Delivery::Retry => continue,
                    work::Delivery::Complete => ("done", "", "completed"),
                    work::Delivery::Unconfirmed(gap) if run.goal.is_some() => {
                        return pause(s, task, op, &run, emit, gap);
                    }
                    work::Delivery::Unconfirmed(gap) => ("stopped", gap, "incomplete"),
                };
                if terminal.0 == "done" && run.goal.is_some() {
                    match goal::review(s, task, op, &mut run, &reply, emit)? {
                        goal::Decision::Continue => continue,
                        goal::Decision::Pause(reason) => {
                            return pause(s, task, op, &run, emit, &reason);
                        }
                        goal::Decision::Done => {}
                    }
                }
                let tx = s.write_tx()?;
                s.write_record(task, &reply, op)?;
                tx.execute("DELETE FROM runs WHERE task=?", [task.get()])
                    .map_err(error)?;
                tx.commit().map_err(error)?;
                for data in crate::store::pictures(&reply) {
                    emit(Event::Image {
                        data: data.to_string(),
                    })?;
                }
                status(emit, op, terminal.0, terminal.1)?;
                return Ok(terminal.2);
            };
            run.calls = calls.clone();
            if let Some(first) = run.calls.first_mut()
                && let Some(summary) = reply.get("atd_summary")
            {
                first["atd_summary"] = summary.clone();
            }
            status(emit, op, "replace", "正在处理工具请求")?;
        }
        if batch::native(s, task, op, &mut run, &schemas, emit)? {
            continue;
        }
        if run.calls[0]["function"]["name"] == "batch_read" {
            run.save(s, task, op, "running")?;
        }
        let mut call = run.calls.remove(0);
        let (name, args) = arguments(&call)?;
        if !schemas.iter().any(|v| v["function"]["name"] == name) {
            return Err("Tool not authorized".into());
        }
        if let Some(b) = &run.bot {
            b.current(s)?;
            b.authorize(name, &args)?;
        }
        if name == "batch_read" {
            let result = batch::program(s, task, &run, &schemas, &mut call, emit);
            review::record(s, task, op, &mut run, &call, result, emit)?;
            continue;
        }
        if matches!(name, "update_plan" | "create_document") {
            let result = if name == "update_plan" {
                crate::checklist::render(&args)
            } else {
                activity::document(&args)
            };
            review::record(s, task, op, &mut run, &call, result, emit)?;
            continue;
        }
        if review::effect(name, &args) && run.writes.contains(&effect_key(name, &args)) {
            if run.redirect(name, &schemas) {
                review::record(
                    s,
                    task,
                    op,
                    &mut run,
                    &call,
                    Err("重复命令已拦截，本次没有执行。请依据上次结果改用文件工具。".into()),
                    emit,
                )?;
                continue;
            }
            return pause(
                s,
                task,
                op,
                &run,
                emit,
                "已拦截重复操作，请核对上一次结果后继续。",
            );
        }
        let preview = match review(s, task, &run, name, &args) {
            Ok(value) => value,
            Err(error) => {
                review::record(s, task, op, &mut run, &call, Err(error), emit)?;
                continue;
            }
        };
        if !approval::allowed(s, &run, name, &args)? {
            return review::wait(s, task, op, run, call, preview, emit);
        }
        let revision = if name == "atd_settings" {
            Some(management::prepare_direct(s, &args)?)
        } else {
            None
        };
        review::execute(s, task, op, &mut run, &call, &preview, emit)?;
        if revision.is_some() && management::changed(s, &run, revision) {
            return management::finish_change(s, task, op, emit);
        }
    }
}
