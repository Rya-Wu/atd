use super::*;

// A standalone specialist gets a separate model session. Only an explicit
// read request can opt it into the same brokered operations as a swarm branch.
pub(in crate::engine) fn execute(
    s: &Store,
    task: Id,
    run: &Run,
    call: &mut Value,
    preview: &str,
    emit: &mut Sink<'_>,
) -> Result<String> {
    let (_, args) = arguments(call)?;
    if gateway::agents::preview(&s.dir, &args)? != preview {
        return Err("子代理任务已变更，请重新授权".into());
    }
    let (role, goal) = gateway::agents::input(&args)?;
    let mut worker = Worker {
        name: role.into(),
        task: role.into(),
        source: String::new(),
        bot: bot::list(s)?.into_iter().find(|b| b.name == role),
        label: String::new(),
        state: "working".into(),
        result: String::new(),
        activity: vec![],
        tasks: vec![],
        guidance: String::new(),
        revision: 0,
    };
    let mut report = |worker: &Worker| {
        let mut details = activity::details(call, "working");
        details["steps"] = json!(worker.activity);
        emit(activity::event(&details, "")?)
    };
    let reads = args["workspace_read"] == true;
    let tools = if reads {
        schemas(s, task, run)?
    } else {
        vec![]
    };
    let mut job = worker.prepare(s, &tools, "", "")?;
    let agent = Agent::new(&s.dir)?;
    job.goal = agent.condense(goal, role, &mut |stage| {
        worker.log(stage, "done", "", "");
        report(&worker)
    })?;
    if reads && job.tools.is_empty() {
        return Err("子代理无权读取文件，请选择允许读取的工作区并检查 Bot 授权。".into());
    }
    worker.log("接收分工", "done", "", goal);
    report(&worker)?;
    let reply = job.run(&s.dir, |update| {
        match update {
            Update::Stage(label) => worker.log(&label, "done", "", ""),
            Update::Summary(text, state) => worker.summary(&text, state),
            Update::Read(request, respond) => {
                let (name, params) = arguments(&request)?;
                let input = params.to_string();
                worker.log(name, "working", &input, "");
                report(&worker)?;
                let result = read(s, task, run, &worker, &request);
                worker.activity.pop();
                let output = match result {
                    Ok(body) => {
                        worker.log(name, "done", &input, &body);
                        body
                    }
                    Err(error) => {
                        worker.log(name, "error", &input, &error);
                        format!("查询未完成：{error}")
                    }
                };
                respond.send(output).map_err(|_| "子代理已停止")?;
            }
            Update::Finished(_) => return Err("未预期的子代理结束事件".into()),
        }
        report(&worker)
    });
    call["atd_steps"] = json!(worker.activity);
    reply.map(|body| excerpt(&body, 24 * 1024))
}
