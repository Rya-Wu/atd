use super::*;
use tools::reads::Read;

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
            Some("find_files" | "grep" | "read_file")
        )
    });
    code::advertise(&mut tools, &code::State::default(), true);
    Ok(tools)
}

// The owner of the task validates each read again. The parallel model
// requests have no store handle, command execution or permission to write.
fn authorize(s: &Store, run: &Run, worker: &Worker, name: &str, args: &Value) -> Result<()> {
    if !matches!(name, "find_files" | "grep" | "read_file")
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
        bot.authorize(name, args)?;
    }
    Ok(())
}

pub(super) fn start(worker: &mut Worker, requests: &[Read]) {
    for request in requests {
        worker.log(&request.name, "working", &request.args.to_string(), "");
    }
}

pub(super) fn execute(
    s: &Store,
    task: Id,
    run: &Run,
    worker: &Worker,
    requests: &[Read],
) -> Vec<Result<String>> {
    let mut reads = Vec::new();
    let mut indices = Vec::new();
    let mut results = Vec::new();
    for (i, req) in requests.iter().enumerate() {
        if req.name == "todo_plan" {
            // Apply in request order when the branch collects its results.
            results.push(Ok(String::new()));
        } else if let Err(reason) = authorize(s, run, worker, &req.name, &req.args) {
            results.push(Err(reason));
        } else {
            indices.push(i);
            reads.push(Read {
                name: req.name.clone(),
                args: req.args.clone(),
            });
            results.push(Err("未收到查询结果".into()));
        }
    }
    let outputs =
        tools::reads::parallel(&s.dir, run.scope.root.as_deref(), task.get(), &reads, false);
    for (i, result) in indices.into_iter().zip(outputs) {
        results[i] = result;
    }
    results
}

pub(super) fn finish(
    worker: &mut Worker,
    requests: &[Read],
    mut outputs: Vec<Result<String>>,
) -> Vec<Result<String>> {
    worker
        .activity
        .truncate(worker.activity.len().saturating_sub(requests.len()));
    for (req, result) in requests.iter().zip(&mut outputs) {
        let name = req.name.as_str();
        let input = req.args.to_string();
        if name == "todo_plan" && result.is_ok() {
            *result = crate::checklist::apply(&mut worker.tasks, &req.args);
        }
        match result {
            Ok(output) => {
                worker.log(name, "done", &input, output);
            }
            Err(e) => worker.log(name, "error", &input, e),
        }
    }
    outputs
}

pub(super) fn request(
    batch: &[Read],
    send: &mut impl FnMut(Update) -> Result<()>,
) -> Result<Vec<Result<String>>> {
    let mut replies = Vec::with_capacity(batch.len());
    // Return to the task owner between groups for cancellation and fresh grants.
    for group in batch.chunks(tools::reads::CONCURRENCY) {
        let (tx, rx) = channel();
        send(Update::Read(group.to_vec(), tx))?;
        replies.extend(rx.recv().map_err(|_| "协作已停止")?);
    }
    Ok(replies)
}

pub(super) fn program(
    call: &Value,
    schemas: &[Value],
    send: &mut impl FnMut(Update) -> Result<()>,
) -> Result<String> {
    let mut state = code::State::default();
    let mut vm = None;
    state.start(call, schemas, "branch")?;
    loop {
        match state.advance(&mut vm, schemas)? {
            code::Step::Finished(_) if state.outer().is_none() => {
                return Err("只读分支不能挂起脚本".into());
            }
            code::Step::Finished(text) => return Ok(text),
            code::Step::Requests(reads, _) => {
                let calls = state.queue();
                for (call, reply) in calls.iter().zip(request(&reads, send)?) {
                    match reply {
                        Ok(output) => state.capture(call, "done", &output)?,
                        Err(reason) => state.capture(call, "error", &reason)?,
                    };
                }
            }
        }
    }
}
