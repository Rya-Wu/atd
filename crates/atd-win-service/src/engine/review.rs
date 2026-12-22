use super::*;
pub(super) fn arguments(call: &Value) -> Result<(&str, Value)> {
    let f = &call["function"];
    let name = activity::tool_name(f["name"].as_str().ok_or("Missing tool name")?);
    let mut args: Value =
        serde_json::from_str(f["arguments"].as_str().ok_or("Missing arguments")?).map_err(error)?;
    if f["name"] == "search_text" && args.get("regex").is_none() && args.is_object() {
        args["regex"] = json!(false);
    }
    management::normalize(name, &mut args)?;
    if !gateway::valid_arguments(name, &args) {
        return Err("Unexpected shell arguments".into());
    }
    // Scheduling hints never alter the approved command or its replay identity.
    if matches!(name, "run_terminal" | "powershell" | "bash")
        && let Some(obj) = args.as_object_mut()
    {
        obj.remove("parallel_key");
    }
    Ok((name, args))
}

impl Pending {
    pub(super) fn description(&self) -> Result<String> {
        let (name, args) = arguments(&self.call)?;
        if self
            .run
            .as_ref()
            .is_some_and(|run| run.recheck(name, &args))
        {
            return Ok(format!(
                "上次检查后文件又有修改，重新执行前请核对命令和可能的副作用。\n{}",
                self.preview
            ));
        }
        if self.run.as_ref().is_some_and(|run| run.retry(name, &args)) {
            return Ok(format!(
                "同一命令上次返回非零退出码，可能已产生部分更改。请核对后决定是否再次执行。\n{}",
                self.preview
            ));
        }
        Ok(self.preview.clone())
    }
}

// A change to the default model affects model configuration and automation
// consent. Ordinary tools remain bound to the route that requested them.
fn needs_current_selection(name: &str, args: &Value) -> bool {
    management::handles(name) && matches!(args["area"].as_str(), Some("model" | "automation"))
}

pub(super) fn wait(
    s: &Store,
    task: Id,
    op: Id,
    run: Run,
    call: Value,
    preview: String,
    emit: &mut Sink<'_>,
) -> Result<&'static str> {
    let tx = s.write_tx()?;
    run.save(s, task, op, "waiting")?;
    let team = run.team.is_some();
    let (name, args) = arguments(&call)?;
    let binding = if needs_current_selection(name, &args) {
        gateway::fingerprint(&s.dir)?
    } else {
        gateway::approval_binding(&s.dir)?
    };
    let pending = Pending {
        revision: Some(binding),
        root: run.scope.root.clone(),
        call: call.clone(),
        preview,
        bot: run.bot.clone(),
        run: Some(run),
    };
    let data = serde_json::to_string(&pending).map_err(error)?;
    tx.execute(
        "INSERT INTO approvals VALUES(?,?,?)",
        params![op.get(), task.get(), data],
    )
    .map_err(error)?;
    tx.commit().map_err(error)?;
    if !team {
        activity::stage(&call, "waiting", "等待审批", emit)?;
    }
    approve(op, pending.description()?, emit)?;
    Ok("waiting")
}
pub(super) fn decide(
    s: &Store,
    op: Id,
    id: Id,
    decision: Decision,
    emit: &mut Sink<'_>,
) -> Result<()> {
    let (task, data): (u64, String) =
        s.db.query_row(
            "SELECT task,data FROM approvals WHERE id=?",
            [id.get()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(error)?;
    let task = Id::new(task).ok_or("Invalid task")?;
    let p: Pending = serde_json::from_str(&data).map_err(error)?;
    let (name, args) = arguments(&p.call)?;
    let mut run = p
        .run
        .unwrap_or_else(|| Run::new(catalog::Scope::legacy(p.root.clone()), p.bot.clone(), None));
    let allow = matches!(decision, Decision::Once);
    let team = name == "piu_swarm_source" && run.team.is_some();
    let profile = s.profile(task)?;
    let valid = p.revision.as_deref().is_some_and(|expected| {
        if needs_current_selection(name, &args) {
            gateway::conversation_id(&s.dir).as_ref() == Ok(&profile)
                && gateway::fingerprint(&s.dir).as_deref() == Ok(expected)
        } else {
            gateway::pin_approval(&s.dir, &profile, expected).is_ok()
        }
    });
    if allow {
        if !valid {
            return Err("连接已改变，请拒绝并重新发起。".into());
        }
        run.scope.policy(s)?;
        if team {
            swarm::validate(s, &run, &args)?;
        } else {
            if !gateway::tools_enabled(&s.dir)? || review(s, task, &run, name, &args)? != p.preview
            {
                return Err("授权已失效，请拒绝并重新发起。".into());
            }
            if let Some(b) = &p.bot {
                b.current(s)?;
                b.authorize(name, &args)?;
            }
        }
    }
    let tx = s.write_tx()?;
    s.claim(op, task)?;
    tx.execute("DELETE FROM approvals WHERE id=?", [id.get()])
        .map_err(error)?;
    s.status(id, "resolved")?;
    run.save(s, task, op, "closed")?;
    tx.commit().map_err(error)?;
    emit(Event::Task { id: task })?;
    if !allow && (!team || !valid) {
        if !team {
            activity::stage(&p.call, "skipped", "已拒绝", emit)?;
        }
        s.status(op, "denied")?;
        return controls::status(emit, op, "stopped", "已拒绝操作");
    }
    if team {
        swarm::decision(s, op, &mut run, &args, allow)?;
    } else {
        let before = management::handles(name)
            .then(|| gateway::fingerprint(&s.dir))
            .transpose()?;
        execute(s, task, op, &mut run, &p.call, &p.preview, emit)?;
        if management::handles(name) && management::changed(s, &run, before) {
            return finish(s, op, management::finish_change(s, task, op, emit));
        }
    }
    finish(s, op, runner::drive(s, task, op, run, None, emit))
}

// Read-only observations can be retried. Do not let a lost reply after a
// submission turn into a second click or an unconfirmed repeat write.
pub(super) fn effect(name: &str, args: &Value) -> bool {
    match name {
        "botflow" => matches!(args["action"].as_str(), Some("save" | "remove")),
        "browser" => !matches!(
            args["action"].as_str(),
            Some("tabs" | "snapshot" | "read" | "screenshot" | "scroll" | "hover" | "switch")
        ),
        "write_file" | "edit_file" | "office_file" | "mcp_call" | "run_terminal" | "bash"
        | "powershell" | "remember" | "generate_image" | "edit_image" => true,
        _ => false,
    }
}

// Read only the status supplied by process::shell, never text in stdout or
// stderr. Large results have one tools::pages header before that status.
fn shell_exit(text: &str) -> Option<i32> {
    let (first, rest) = text.split_once('\n')?;
    let status = if let Some(header) = first.strip_prefix("Output ") {
        let (id, count) = header.split_once(", page 0 (0-based, ")?;
        if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        count.strip_suffix(" pages)")?.parse::<usize>().ok()?;
        rest.split_once('\n')?.0
    } else {
        first
    };
    status.strip_prefix("Exit code: ")?.parse().ok()
}

pub(super) fn changed_text(name: &str, args: &Value, preview: &str) -> bool {
    // Change::plan rejects no-op edits. A write can still replace a file with
    // identical bytes. Compare against the exact preview verified by apply(),
    // stripping the known replacement from the end so delimiters in files work.
    if name != "write_file" {
        return name == "edit_file";
    }
    let Some(text) = args["text"].as_str() else {
        return false;
    };
    let Some((_, before)) = preview
        .strip_suffix(text)
        .and_then(|s| s.strip_suffix("\n+++ replacement\n"))
        .and_then(|s| s.split_once('\n'))
    else {
        return false;
    };
    before == "--- new file\n"
        || before.split_once('\n').is_some_and(|(header, old)| {
            header == format!("--- original ({} bytes)", old.len()) && old != text
        })
}

pub(super) fn execute(
    s: &Store,
    task: Id,
    op: Id,
    run: &mut Run,
    call: &Value,
    preview: &str,
    emit: &mut Sink<'_>,
) -> Result<()> {
    let (name, args) = arguments(call)?;
    let read = matches!(
        name,
        "read_file"
            | "grep"
            | "read_tool_page"
            | "find_files"
            | "list_directory"
            | "monitor"
            | "subagent_output"
    );
    let id = call["id"].as_str().ok_or("Missing tool ID")?;
    let tx = s.write_tx()?;
    if !read
        && tx
            .execute(
                "INSERT OR IGNORE INTO effects VALUES(?,?)",
                params![task.get(), id],
            )
            .map_err(error)?
            == 0
    {
        return Err("重复的工具请求，已阻止再次执行。".into());
    }
    // Charge only authorized executions. Legacy pending approvals may already
    // contain this key, so restoring it here is deliberately idempotent.
    run.protect_effect(name, &args);
    if read {
        // A failed lookup has no external effect to reconcile on recovery.
        run.save(s, task, op, "running")?;
    } else {
        run.save(s, task, op, "verify")?;
        s.status(op, "verify effect before retry")?;
    }
    tx.commit().map_err(error)?;
    activity::stage(call, "working", "执行中", emit)?;
    let mut logged_call = call.clone();
    let result = match name {
        "spawn_agent" | "delegate" => {
            swarm::specialist::execute(s, task, op, run, &mut logged_call, preview, emit)
        }
        "generate_image" | "edit_image" => images::execute(s, task, name, &args, preview),
        "add_tool" => code::custom::install(s, task, run, &args, preview),
        "remember" => library::remember(s, &args),
        _ if swarm::members::handles(name, &args) => run.members.execute(s, name, &args, preview),
        "botflow" => workflow::execute(s, &args, preview, emit),
        "mcp_tools" => approval::lookup_mcp(s, task, run, &args, Some(preview)),
        _ if management::handles(name) => management::execute(s, task, op, &args, preview, emit),
        _ if approval::resource(name, &args) => tools::skill_file(
            s,
            run.bot.as_ref(),
            &run.work.request_text,
            &args,
            task.get(),
            Some(preview),
        ),
        _ => tools::execute(
            &s.dir,
            run.scope.root.as_deref(),
            name,
            &args,
            preview,
            task.get(),
            &mut |text| activity::stage(call, "working", text, emit),
        ),
    };
    // Never replay an ambiguous external effect. A failed read, on the other
    // hand, is a tool observation the model can use to correct its next step.
    if let Err(error) = &result
        && effect(name, &args)
    {
        controls::failed_effect(s, task, op, emit)?;
        activity::stage(call, "error", error, emit)?;
        return Err(error.clone());
    }
    if result.is_ok() && changed_text(name, &args, preview) {
        run.workspace_changed();
        run.invalidate_checks();
    }
    record(s, task, op, run, &logged_call, result, emit)
}

mod record;
pub(super) use record::Records;
pub(super) fn record(
    s: &Store,
    task: Id,
    op: Id,
    run: &mut Run,
    call: &Value,
    outcome: Result<String>,
    emit: &mut Sink<'_>,
) -> Result<()> {
    let tx = s.write_tx()?;
    let mut records = Records::default();
    records.append(run, call, outcome)?;
    let events = records.save(s, task, op)?;
    s.status(op, "active")?;
    run.save(s, task, op, "running")?;
    tx.commit().map_err(error)?;
    for event in events {
        emit(event)?;
    }
    Ok(())
}
