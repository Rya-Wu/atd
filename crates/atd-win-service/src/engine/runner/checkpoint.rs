use super::*;
use rusqlite::OptionalExtension;

pub(in crate::engine) fn restore(s: &Store, task: Id, emit: &mut Sink<'_>) -> Result<()> {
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
pub(in crate::engine) fn resume(s: &Store, task: Id, op: Id, emit: &mut Sink<'_>) -> Result<()> {
    if s.pending(task)?.is_some() {
        return Err("请先处理待审批操作。".into());
    }
    let (previous,raw):(u64,String)=s.db.query_row("SELECT operation,data FROM runs WHERE task=? AND state IN ('running','processing','paused')",[task.get()],|r|Ok((r.get(0)?,r.get(1)?))).map_err(|_|"没有可继续的进度，请先核对上次操作。")?;
    let mut run: Run = serde_json::from_str(&raw).map_err(error)?;
    if let Some(binding) = &run.model_binding {
        gateway::pin_approval(&s.dir, &s.profile(task)?, binding)?;
    }
    if let Some(b) = &run.bot {
        b.current(s)?
    }
    run.scope.policy(s)?;
    run.steps = 0;
    // Rebuild only unrecorded requests. An ambiguous write has a verify
    // checkpoint and cannot enter this resume path.
    run.calls = run.code.queue();
    let tx = s.write_tx()?;
    s.claim(op, task)?;
    s.set_profile(task, &gateway::conversation_id(&s.dir)?)?;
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
pub(in crate::engine) fn pause(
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

// An interrupted input stays omitted from model context. The separate marker
// belongs only to history and must not clear the original prompt's omission.
pub(in crate::engine) fn stop(s: &Store, task: Id, operation: Id, marker: Id) -> Result<()> {
    let tx = s.write_tx()?;
    let can_close: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM ops WHERE task=?1 AND id=?2
         AND status IN ('interrupted','failed','verify effect before retry')
         AND id=(SELECT max(id) FROM ops WHERE task=?1)
         AND id>=(SELECT updated FROM tasks WHERE id=?1))",
            params![task.get(), operation.get()],
            |row| row.get(0),
        )
        .map_err(error)?;
    if !can_close || s.pending(task)?.is_some() {
        return Ok(());
    }
    let draft = tx
        .query_row(
            "DELETE FROM runs WHERE task=?1 AND operation=?2 AND state!='verify'
         RETURNING json_extract(data,'$.checkingReply')",
            params![task.get(), operation.get()],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()
        .map_err(error)?
        .flatten();
    tx.execute(
        "UPDATE graphs SET data=json_set(data,'$.phase','stopped') WHERE task=? AND json_extract(data,'$.phase')!='done'",
        [task.get()],
    ).map_err(error)?;
    s.write_record(
        task,
        &json!({"role":"assistant","content":"用户手动停止","atd_omitted":true,"atd_body":draft}),
        marker,
    )?;
    tx.commit().map_err(error)
}
