use super::*;
use rusqlite::{OptionalExtension, types::Value as Cell};

pub(super) fn status(emit: &mut Sink<'_>, op: Id, state: &str, text: &str) -> Result<()> {
    emit(Event::Progress {
        run: op.to_string(),
        state: state.into(),
        text: text.into(),
    })
}

pub(super) fn submit(
    s: &Store,
    task: Id,
    run: &str,
    text: &str,
    pause: bool,
    emit: &mut Sink<'_>,
) -> Result<()> {
    let (id, target) = run
        .split_once(":worker:")
        .map_or((run, None), |(id, w)| (id, Some(w)));
    let op = id.parse::<Id>().map_err(error)?;
    let acknowledge = |emit: &mut Sink<'_>, state: &str, text: &str| {
        emit(Event::Progress {
            run: run.into(),
            state: state.into(),
            text: text.into(),
        })
    };
    let reject = if target.is_some() {
        "workerRejected"
    } else {
        "rejected"
    };
    if !pause && (text.trim().is_empty() || text.len() > 32768) {
        return acknowledge(emit, reject, "补充要求为空或过长");
    }
    // Targeting belongs to the transport. User text, including strings that
    // look like control packets, is never parsed as a routing instruction.
    let tx = s.write_tx()?;
    let (note, state, message) = if let Some(target) = target {
        let index = target.parse::<usize>().map_err(error)?;
        let graph = tx
            .query_row(
                "SELECT g.data FROM graphs g JOIN runs r ON g.task=r.task
             WHERE r.task=? AND r.operation=? AND r.state='running'",
                params![task.get(), op.get()],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(error)?;
        let graph = graph
            .as_deref()
            .map(serde_json::from_str::<Value>)
            .transpose()
            .map_err(error)?;
        let worker = graph
            .as_ref()
            .filter(|g| g["run"] == id && matches!(g["phase"].as_str(), Some("running" | "review")))
            .and_then(|g| g["workers"].get(index))
            .filter(|w| {
                !pause
                    && w["id"] == index
                    && matches!(
                        w["state"].as_str(),
                        Some("working" | "queued" | "done" | "approved")
                    )
            });
        let Some(name) = worker.and_then(|w| w["name"].as_str()) else {
            drop(tx);
            return acknowledge(emit, reject, "该分支已停止接收要求，请在主对话中继续。");
        };
        let payload = serde_json::to_vec(&(index, text)).map_err(error)?;
        (
            Cell::Blob(payload),
            "workerQueued",
            format!("已排队，{} 将在下一步应用补充要求。", name),
        )
    } else {
        (
            Cell::Text(text.into()),
            if pause { "pausing" } else { "queued" },
            text.to_owned(),
        )
    };
    let n = tx
        .execute(
            "INSERT INTO controls SELECT task,operation,?1,?2 FROM runs
         WHERE task=?3 AND operation=?4 AND state IN ('running','verify')
         AND (SELECT count(*) FROM controls WHERE task=?3 AND operation=?4)<16",
            params![note, pause, task.get(), op.get()],
        )
        .map_err(error)?;
    tx.commit().map_err(error)?;
    if n == 0 {
        return acknowledge(emit, reject, "本轮已结束或队列已满，补充内容未发送。");
    }
    acknowledge(emit, state, &message)
}

// An uncertain tool effect cannot resume automatically. Close the signal
// queue before returning the pending text to the draft.
pub(super) fn failed_effect(s: &Store, task: Id, op: Id, emit: &mut Sink<'_>) -> Result<()> {
    let tx = s.write_tx()?;
    tx.execute(
        "UPDATE runs SET state='verify_failed' WHERE task=? AND operation=?",
        params![task.get(), op.get()],
    )
    .map_err(error)?;
    let count = tx
        .execute(
            "DELETE FROM controls WHERE task=? AND operation=?",
            params![task.get(), op.get()],
        )
        .map_err(error)?;
    tx.commit().map_err(error)?;
    if count > 0 {
        status(
            emit,
            op,
            "rejected",
            "工具执行中断，补充要求未发送，请核对后再试。",
        )?;
    }
    Ok(())
}

pub(super) enum Poll {
    Pause,
    Updated,
    Idle,
}
// Close the queue and drain it in the same transaction. New instructions either
// belong to this model pass or are explicitly rejected by submit.
pub(super) fn poll(
    s: &Store,
    task: Id,
    op: Id,
    run: &mut Run,
    close: bool,
    emit: &mut Sink<'_>,
) -> Result<Poll> {
    let tx = s.write_tx()?;
    if close {
        tx.execute(
            "UPDATE runs SET state='processing' WHERE task=? AND operation=?",
            params![task.get(), op.get()],
        )
        .map_err(error)?;
    }
    let mut q = tx
        .prepare("SELECT note,pause FROM controls WHERE task=? AND operation=? ORDER BY rowid")
        .map_err(error)?;
    let rows = q
        .query_map(params![task.get(), op.get()], |r| {
            Ok((r.get::<_, Cell>(0)?, r.get::<_, bool>(1)?))
        })
        .map_err(error)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(error)?;
    drop(q);
    let mut pause = false;
    let mut applied = vec![];
    let mut updated = false;
    for (note, stop) in &rows {
        if *stop {
            pause = true;
            continue;
        }
        match note {
            Cell::Text(note) => {
                s.write_record(
                    task,
                    &json!({"role":"user","content":note,"atd_steer":true}),
                    op,
                )?;
                if let Some(team) = run.team.as_mut() {
                    team.steer(None, note)?;
                }
                run.steer(note);
                applied.push(note);
            }
            Cell::Blob(packet) => {
                let (index, note): (usize, String) =
                    serde_json::from_slice(packet).map_err(error)?;
                run.team
                    .as_mut()
                    .ok_or("协作任务已结束")?
                    .steer(Some(index), &note)?;
            }
            _ => return Err("无效的补充要求".into()),
        }
        run.calls.clear();
        run.reset_repetitions();
        updated = true;
    }
    tx.execute(
        "DELETE FROM controls WHERE task=? AND operation=?",
        params![task.get(), op.get()],
    )
    .map_err(error)?;
    if updated || pause {
        run.save(
            s,
            task,
            op,
            if close || pause {
                "processing"
            } else {
                "running"
            },
        )?;
    }
    tx.commit().map_err(error)?;
    for note in applied {
        status(emit, op, "applied", note)?;
    }
    if updated && let Some(team) = &run.team {
        team.publish(s, task, emit)?;
    }
    Ok(if pause {
        Poll::Pause
    } else if updated {
        Poll::Updated
    } else {
        Poll::Idle
    })
}
