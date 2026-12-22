use super::*;

// Only the outer call comes from the model. Each new wave goes back through
// the same dispatcher as ordinary calls, including approval and effect guards.
pub(super) fn advance(
    s: &Store,
    task: Id,
    op: Id,
    run: &mut Run,
    schemas: &[Value],
    vm: &mut Option<code::Vm>,
    emit: &mut Sink<'_>,
) -> Result<()> {
    let (call, start) = if let Some(outer) = run.code.outer() {
        (outer.clone(), Ok(false))
    } else {
        if run.calls.len() != 1 {
            return Err("脚本必须单独调用".into());
        }
        let call = run.calls.remove(0);
        let (name, args) = arguments(&call)?;
        if !schemas.iter().any(|v| v["function"]["name"] == name) {
            return Err("Tool not authorized".into());
        }
        if let Some(bot) = &run.bot {
            bot.current(s)?;
            bot.authorize(name, &args)?;
        }
        activity::stage(&call, "working", "正在运行脚本", emit)?;
        let namespace = op.get().to_string();
        let result = if name.starts_with("custom_") {
            run.code.start_custom(s, &call, schemas, &namespace)
        } else {
            run.code.start(&call, schemas, &namespace)
        };
        (call, result)
    };
    let result = start.and_then(|terminate| {
        if terminate {
            return Ok(code::Step::Finished("脚本已终止。".into()));
        }
        let step = run.code.advance(vm, schemas)?;
        if let code::Step::Requests(requests, _) = &step
            && let Some(bot) = &run.bot
        {
            bot.current(s)?;
            for req in requests {
                bot.authorize(&req.name, &req.args)?;
            }
        }
        Ok(step)
    });
    let result = match result {
        Ok(code::Step::Requests(_, progress)) => {
            if !progress.is_empty() {
                activity::stage(&call, "working", &progress, emit)?;
            }
            run.calls = run.code.queue();
            return Ok(());
        }
        Ok(code::Step::Finished(text)) if text.trim().is_empty() => {
            Ok("脚本已结束，未输出内容。用 return 或 text(...) 返回所需结果。".into())
        }
        Ok(code::Step::Finished(text)) => Ok(text),
        Err(reason) => Err(reason),
    };
    run.code.close(vm);
    review::record(s, task, op, run, &call, result, emit)
}
