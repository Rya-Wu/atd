mod batch;
mod checkpoint;
mod program;
pub(super) use checkpoint::{pause, restore, resume, stop};
mod catalogue;
pub(super) use catalogue::schemas;
mod delivery;
mod progress;
mod work;
mod writes;
use super::*;
use catalog::Scope;
use controls::{Poll, status};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

fn effect_key(name: &str, args: &Value) -> String {
    format!("{:x}", Sha256::digest(format!("{name}{args}")))
}

#[derive(Serialize, Deserialize, Clone)]
pub(super) struct Run {
    pub scope: Scope,
    #[serde(default)]
    model_binding: Option<String>,
    pub bot: Option<Bot>,
    pub team: Option<swarm::Team>,
    #[serde(default)]
    pub(super) members: swarm::members::Members,
    #[serde(default)]
    pub goal: Option<goal::Goal>,
    pub steps: usize,
    #[serde(default)]
    pub(super) work: work::Work,
    #[serde(default)]
    pub(super) recap: delivery::Recap,
    #[serde(default)]
    writes: BTreeSet<String>,
    // Older checkpoints have no proof of a failed command. Keep their guards.
    #[serde(default)]
    failed_commands: BTreeSet<String>,
    #[serde(default)]
    pub(super) failed_edits: BTreeSet<String>,
    pub calls: Vec<Value>,
    #[serde(default)]
    pub(super) code: code::State,
}
impl Run {
    pub(super) fn new(scope: Scope, bot: Option<Bot>, team: Option<swarm::Team>) -> Self {
        Self {
            scope,
            model_binding: None,
            bot,
            team,
            members: Default::default(),
            goal: None,
            steps: 0,
            work: work::Work::default(),
            recap: Default::default(),
            writes: Default::default(),
            failed_commands: Default::default(),
            failed_edits: Default::default(),
            calls: vec![],
            code: code::State::default(),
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

pub(super) fn drive(
    s: &Store,
    task: Id,
    op: Id,
    mut run: Run,
    mut image: Option<String>,
    emit: &mut Sink<'_>,
) -> Result<&'static str> {
    if run.model_binding.is_none() {
        run.model_binding = Some(gateway::approval_binding(&s.dir)?);
    }
    if gateway::tools_enabled(&s.dir)? {
        run.scope.prepare(task)?;
    }
    if let Some(b) = &run.bot {
        emit(Event::Bot {
            name: b.name.clone(),
        })?;
    }
    if let Some(team) = &mut run.team {
        team.bind(op);
    }
    let mut vm = None;
    loop {
        let state = if image.is_some() { "image" } else { "running" };
        run.save(s, task, op, state)?;
        status(emit, op, state, "")?;
        // Drain after committing the current result, before selecting another tool
        // or scheduling a model pass. A steer invalidates unstarted proposals.
        let executing = !run.calls.is_empty();
        let guided = match controls::poll(s, task, op, &mut run, executing, emit)? {
            Poll::Pause => return pause(s, task, op, &run, emit, "已暂停"),
            Poll::Updated => {
                vm = None;
                true
            }
            Poll::Idle => false,
        };
        if run.team.is_some() {
            if let Some(outcome) = swarm::advance(s, task, op, &mut run, emit)? {
                return Ok(outcome);
            }
            continue;
        }
        if let Some(bot) = &run.bot {
            bot.current(s)?;
        }
        run.members.advance(s, false)?;
        let mut schemas = schemas(s, task, &run)?;
        if run.calls.is_empty() && run.code.running() {
            program::advance(s, task, op, &mut run, &schemas, &mut vm, emit)?;
            continue;
        }
        if run.calls.is_empty() {
            let can_edit = schemas.iter().any(|s| s["function"]["name"] == "edit_file");
            run.work.select(&mut schemas);
            if !guided && image.is_none() && run.discover_tests(op, &schemas, false) {
                continue;
            }
            let attempt =
                generation::answer(s, task, op, &run, image.take().as_deref(), &schemas, emit);
            match controls::poll_reply(s, task, op, &mut run, true, attempt.as_ref().ok(), emit)? {
                Poll::Pause => return pause(s, task, op, &run, emit, "已暂停"),
                Poll::Updated => {
                    vm = None;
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
                generation::continue_text(s, task, op, &mut run, &reply)?;
                continue;
            }
            let Some(calls) = reply["tool_calls"].as_array().filter(|c| !c.is_empty()) else {
                // Feed unseen background results through the normal tool and
                // receipt path before accepting an early final answer.
                run.calls = run.members.unread_calls(op, run.steps);
                if !run.calls.is_empty() {
                    run.segment(s, task, op, &reply, emit)?;
                    continue;
                }
                if let Some(outcome) = run.finish_reply(s, task, op, reply, can_edit, emit)? {
                    return Ok(outcome);
                }
                continue;
            };
            run.calls = calls.clone();
            run.segment(s, task, op, &reply, emit)?;
        }
        if crate::tools::scripted(&run.calls[0]["function"]["name"]) {
            program::advance(s, task, op, &mut run, &schemas, &mut vm, emit)?;
            continue;
        }
        if batch::native(s, task, op, &mut run, &schemas, emit)?
            || writes::parallel(s, task, op, &mut run, &schemas, emit)?
        {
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
        if matches!(name, "todo_plan" | "create_document") {
            let result = if name == "todo_plan" {
                crate::checklist::preview(s, task, &args, &mut call)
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
            // A decision arrives in a fresh process. Drain approved jobs
            // before serializing the turn, so no live handles cross the boundary.
            run.members.advance(s, true)?;
            return review::wait(s, task, op, run, call, preview, emit);
        }
        let revision = if management::handles(name) {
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
