use super::*;

// A standalone specialist gets a separate model session. Only an explicit
// read request can opt it into the same brokered operations as a swarm branch.
pub(in crate::engine) fn execute(
    s: &Store,
    task: Id,
    op: Id,
    run: &Run,
    call: &mut Value,
    preview: &str,
    emit: &mut Sink<'_>,
) -> Result<String> {
    let (name, args) = arguments(call)?;
    if gateway::agents::preview(&s.dir, &args)? != preview {
        return Err("子代理任务已变更，请重新授权".into());
    }
    let (role, goal) = gateway::agents::input(&args)?;
    let reads = name == "spawn_agent" && args["workspace_read"] == true;
    let mut worker = Worker {
        name: role.into(),
        task: goal.into(),
        source: String::new(),
        bot: if name == "spawn_agent" {
            bot::list(s)?.into_iter().find(|b| b.name == role)
        } else {
            None
        },
        label: String::new(),
        state: "working".into(),
        result: String::new(),
        activity: vec![],
        tasks: vec![],
        guidance: String::new(),
        revision: 0,
        history: vec![],
    };
    let id = call["id"].as_str().ok_or("缺少成员标识")?;
    controls::status(emit, op, "running", "")?;
    let mut report = |worker: &Worker| {
        let mut details = activity::details(call, "working");
        details["steps"] = steps(worker, op);
        emit(activity::event(&details, "")?)
    };
    worker.assigned();
    worker.log("接收分工", "done", "", goal);
    controls::open_member(s, task, op, id)?;
    let mut result = report(&worker).and_then(|_| {
        if name == "delegate" {
            gateway::agents::run_with_events(&s.dir, &args, preview, &mut |stage| {
                worker.log(stage, "done", "", "");
                report(&worker)
            })
        } else {
            first(s, task, run, &mut worker, reads, &mut report)
        }
    });
    loop {
        worker.finish(result.clone());
        let notes = controls::drain_member(s, task, op, id, result.is_err())?;
        if notes.is_empty() {
            break;
        }
        if result.is_err() {
            emit(Event::Progress {
                run: format!("{op}:worker:call:{id}"),
                state: "workerRejected".into(),
                text: "子代理执行失败，未应用排队的引导。".into(),
            })?;
            break;
        }
        for note in notes {
            worker.guide(&note);
            worker.guidance = excerpt(&format!("{}\n用户补充：{note}", worker.guidance), 16384);
        }
        worker.state = "working".into();
        worker.log("补充要求", "done", "", "已收到，将根据已有结果修订");
        result = report(&worker).and_then(|_| revise(s, &mut worker, reads, &mut report));
    }
    call["atd_steps"] = steps(&worker, op);
    result
}

fn steps(worker: &Worker, op: Id) -> Value {
    let mut steps = worker.activity.clone();
    steps.push(Activity {
        name: "member_session".into(),
        state: worker.state.clone(),
        input: op.to_string(),
        output: json!({"history":worker.history,"revision":worker.revision}).to_string(),
    });
    json!(steps)
}

// Guidance is a new model pass on the existing evidence. It cannot replay
// prior reads, execute the parent's batch, or request another capability.
fn revise(
    s: &Store,
    worker: &mut Worker,
    reads: bool,
    report: &mut dyn FnMut(&Worker) -> Result<()>,
) -> Result<String> {
    let mut job = worker.prepare(s, &[], "", "", false)?;
    if job.model.is_empty() {
        job.model = gateway::agents::approved_model(&s.dir, reads)?;
    }
    job.goal = format!(
        "原始任务：{}\n用户最新要求：{}\n基于已有回复修订并交付完整结果；如证据不足请明确说明。",
        worker.task, worker.guidance
    );
    job.run(&s.dir, |update| {
        match update {
            Update::Stage(label) => worker.log(&label, "done", "", ""),
            Update::Summary(text, state) => worker.summary(&text, state),
            _ => return Err("引导修订不能执行新的工具请求".into()),
        }
        report(worker)
    })
}

fn first(
    s: &Store,
    task: Id,
    run: &Run,
    worker: &mut Worker,
    reads: bool,
    report: &mut dyn FnMut(&Worker) -> Result<()>,
) -> Result<String> {
    let tools = if reads {
        schemas(s, task, run)?
    } else {
        vec![]
    };
    let mut job = worker.prepare(s, &tools, "", "", false)?;
    let agent = Agent::new(&s.dir)?;
    job.goal = agent.condense(&worker.task.clone(), &worker.name.clone(), &mut |stage| {
        worker.log(stage, "done", "", "");
        report(worker)
    })?;
    if reads && job.tools.is_empty() {
        return Err("子代理无权读取文件，请选择允许读取的工作区并检查 Bot 授权。".into());
    }
    report(worker)?;
    let reply = job.run(&s.dir, |update| {
        match update {
            Update::Stage(label) => worker.log(&label, "done", "", ""),
            Update::Summary(text, state) => worker.summary(&text, state),
            Update::Read(request, respond) => {
                let (name, params) = arguments(&request)?;
                let input = params.to_string();
                worker.log(name, "working", &input, "");
                report(worker)?;
                let result = read(s, task, run, worker, &request);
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
        report(worker)
    });
    reply.map(|body| excerpt(&body, 24 * 1024))
}
