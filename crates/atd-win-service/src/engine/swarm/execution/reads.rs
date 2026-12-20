use super::*;

pub(super) fn schemas(s: &Store, task: Id, run: &Run) -> Result<Vec<Value>> {
    if run.scope.root.is_none()
        || run.bot.as_ref().is_some_and(|b| !b.has("tools"))
        || !run.scope.automatic(s, "read_file")?
        || !gateway::tools_enabled(&s.dir)?
    {
        return Ok(vec![]);
    }
    let mut tools = tools::schemas(&s.dir, run.scope.root.as_deref(), task.get(), Some(&[]))?;
    tools.retain(|v| {
        matches!(
            v["function"]["name"].as_str(),
            Some("find_files" | "search_text" | "read_file")
        )
    });
    Ok(tools)
}

// The owner of the task validates each read again. The parallel model
// requests have no store handle, command execution or permission to write.
pub(super) fn read(
    s: &Store,
    task: Id,
    run: &Run,
    worker: &Worker,
    call: &Value,
) -> Result<String> {
    let (name, args) = arguments(call)?;
    if !matches!(name, "find_files" | "search_text" | "read_file")
        || !run.scope.automatic(s, name)?
        || !worker.source.is_empty()
        || !gateway::tools_enabled(&s.dir)?
    {
        return Err("分支无权执行该工具".into());
    }
    for bot in [run.bot.as_ref(), worker.bot.as_ref()]
        .into_iter()
        .flatten()
    {
        worker.verify(s, bot, run.team.as_ref().is_some_and(|t| t.flow.is_some()))?;
        bot.authorize(name, &args)?;
    }
    let root = run.scope.root.as_deref();
    let preview = tools::preview(&s.dir, root, name, &args, task.get())?;
    tools::execute(&s.dir, root, name, &args, &preview, task.get())
}
