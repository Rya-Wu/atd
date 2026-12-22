use super::*;

struct Write {
    name: String,
    args: Value,
    preview: String,
}

// Files have a verified destination. Commands must explicitly declare disjoint
// resources. Never overlap a script with a file edit or a later verification.
pub(super) fn parallel(
    s: &Store,
    task: Id,
    op: Id,
    run: &mut Run,
    schemas: &[Value],
    emit: &mut Sink<'_>,
) -> Result<bool> {
    if run.calls.len() < 2 || run.scope.policy(s)? != catalog::Policy::Full {
        return Ok(false);
    }
    let mut paths = BTreeSet::new();
    let mut jobs = Vec::new();
    let mut keys = BTreeSet::new();
    let mut shell = None;
    for call in run.calls.iter().take(tools::reads::CONCURRENCY) {
        let (name, args) = arguments(call)?;
        let command = matches!(name, "run_terminal" | "powershell" | "bash");
        if *shell.get_or_insert(command) != command
            || (!command && !matches!(name, "write_file" | "edit_file"))
            || !keys.insert(effect_key(name, &args))
            || !schemas.iter().any(|v| v["function"]["name"] == name)
            || run.writes.contains(&effect_key(name, &args))
            || !approval::allowed(s, run, name, &args)?
        {
            break;
        }
        if let Some(bot) = &run.bot {
            bot.current(s)?;
            bot.authorize(name, &args)?;
        }
        let Ok(preview) = review(s, task, run, name, &args) else {
            break;
        };
        let key = if command {
            let raw: Value =
                serde_json::from_str(call["function"]["arguments"].as_str().unwrap_or_default())
                    .map_err(error)?;
            let Some(key) = raw["parallel_key"].as_str() else {
                break;
            };
            if !schemas.iter().any(|v| {
                v["function"]["name"] == name
                    && v["function"]["parameters"]["properties"]["parallel_key"].is_object()
            }) {
                break;
            }
            key.trim().replace('/', "\\").to_uppercase()
        } else {
            preview
                .lines()
                .next()
                .unwrap_or_default()
                .replace('/', "\\")
                .to_uppercase()
        };
        if key.is_empty()
            || key.contains('~')
            || key.split('\\').any(|v| v == "." || v == "..")
            || paths.iter().any(|prev: &String| {
                key.starts_with(&format!("{prev}\\")) || prev.starts_with(&format!("{key}\\"))
            })
            || !paths.insert(key)
        {
            break;
        }
        jobs.push(Write {
            name: name.into(),
            args,
            preview,
        });
    }
    if jobs.len() < 2 {
        return Ok(false);
    }
    let calls: Vec<_> = run.calls.drain(..jobs.len()).collect();
    // One durable reservation before launching any worker. A crash leaves the
    // entire group in verify, never a runnable queue containing a completed write.
    let tx = s.write_tx()?;
    for (call, job) in calls.iter().zip(&jobs) {
        let id = call["id"].as_str().ok_or("Missing tool ID")?;
        if tx
            .execute(
                "INSERT OR IGNORE INTO effects VALUES(?,?)",
                params![task.get(), id],
            )
            .map_err(error)?
            == 0
        {
            return Err("已阻止重复操作".into());
        }
        run.protect_effect(&job.name, &job.args);
    }
    run.save(s, task, op, "verify")?;
    s.status(op, "verify effect before retry")?;
    tx.commit().map_err(error)?;
    for call in &calls {
        activity::stage(call, "working", "并行执行中", emit)?;
    }
    let dir = &s.dir;
    let root = run.scope.root.as_deref();
    let results = std::thread::scope(|scope| {
        let (tx, rx) = std::sync::mpsc::channel::<(usize, String)>();
        let handles: Vec<_> = jobs
            .iter()
            .enumerate()
            .map(|(index, job)| {
                let tx = tx.clone();
                scope.spawn(move || {
                    tools::execute(
                        dir,
                        root,
                        &job.name,
                        &job.args,
                        &job.preview,
                        task.get(),
                        &mut |text| tx.send((index, text.to_owned())).map_err(error),
                    )
                })
            })
            .collect();
        drop(tx);
        for (index, text) in rx {
            activity::stage(&calls[index], "working", &text, emit)?;
        }
        Ok::<_, String>(
            handles
                .into_iter()
                .map(|h| {
                    h.join()
                        .unwrap_or_else(|_| Err("操作中断，请核对实际结果".into()))
                })
                .collect::<Vec<_>>(),
        )
    })?;
    let tx = s.write_tx()?;
    let mut records = review::Records::default();
    let mut uncertain = false;
    for ((call, job), outcome) in calls.iter().zip(jobs).zip(results) {
        uncertain |= outcome.is_err();
        if outcome.is_ok() && review::changed_text(&job.name, &job.args, &job.preview) {
            run.workspace_changed();
            run.invalidate_checks();
        }
        records.append(run, call, outcome)?;
    }
    let events = records.save(s, task, op)?;
    if uncertain {
        run.save(s, task, op, "verify_failed")?;
    } else {
        s.status(op, "active")?;
        run.save(s, task, op, "running")?;
    }
    tx.commit().map_err(error)?;
    for event in events {
        emit(event)?
    }
    if uncertain {
        controls::failed_effect(s, task, op, emit)?;
        return Err("部分操作未完成，请核对各项结果。已完成的操作不会重跑。".into());
    }
    Ok(true)
}
