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
    if let Some(call) = target.and_then(|key| key.strip_prefix("call:")) {
        // The run remains in verify throughout. A signal must not reopen a
        // completed tool call or be picked up by the parent conversation.
        let queued = !pause
            && !call.is_empty()
            && text.len() <= 8192
            && s.db
                .execute(
                    "UPDATE runs SET data=json_insert(data,'$.specialist.notes[#]',?4)
             WHERE task=?1 AND operation=?2 AND state='verify'
             AND json_extract(data,'$.specialist.id')=?3
             AND json_array_length(data,'$.specialist.notes')<16",
                    params![task.get(), op.get(), call, text],
                )
                .map_err(error)?
                == 1;
        return if queued {
            acknowledge(emit, "workerQueued", "已排队，当前步骤结束后应用。")
        } else {
            acknowledge(emit, reject, "成员已结束或引导队列已满，内容未发送。")
        };
    }
    // Targeting belongs to the transport. User text, including strings that
    // look like control packets, is never parsed as a routing instruction.
    let tx = s.write_tx()?;
    if !pause
        && target.is_none()
        && tx
            .query_row(
                "SELECT data FROM runs WHERE task=? AND operation=?",
                params![task.get(), op.get()],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(error)?
            .is_some_and(|data| {
                serde_json::from_str::<Value>(&data).is_ok_and(|v| !v["team"]["flow"].is_null())
            })
    {
        drop(tx);
        return acknowledge(
            emit,
            reject,
            "请在成员会话中引导正在执行的 Bot，或暂停编排。",
        );
    }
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
            .filter(|w| !pause && w["id"] == index && w["canSteer"] == true);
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

// A signal can arrive while projection and tool schemas are being prepared.
pub(super) fn waiting(s: &Store, task: Id, op: Id) -> Result<bool> {
    s.db.query_row(
        "SELECT EXISTS(SELECT 1 FROM controls WHERE task=? AND operation=?)",
        params![task.get(), op.get()],
        |r| r.get(0),
    )
    .map_err(error)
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
    poll_reply(s, task, op, run, close, None, emit)
}

pub(super) fn poll_reply(
    s: &Store,
    task: Id,
    op: Id,
    run: &mut Run,
    close: bool,
    mut reply: Option<&Value>,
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
    let mut refused = vec![];
    let mut updated = false;
    for (note, stop) in &rows {
        if *stop {
            pause = true;
            continue;
        }
        match note {
            Cell::Text(note) => {
                let mut message = json!({"role":"user","content":note,"atd_steer":true});
                if let Some(previous) = reply.take() {
                    run.recap.note(previous);
                    message["atd_body"] = previous["content"].clone();
                    message["atd_summary"] = previous["atd_summary"].clone();
                }
                s.write_record(task, &message, op)?;
                if let Some(team) = run.team.as_mut() {
                    team.steer(None, note)?;
                }
                run.steer(note);
                applied.push(note);
            }
            Cell::Blob(packet) => {
                let (index, note): (usize, String) =
                    serde_json::from_slice(packet).map_err(error)?;
                if !run
                    .team
                    .as_mut()
                    .ok_or("协作任务已结束")?
                    .steer(Some(index), &note)?
                {
                    refused.push(index);
                    continue;
                }
            }
            _ => return Err("无效的补充要求".into()),
        }
        run.calls.clear();
        updated = true;
    }
    tx.execute(
        "DELETE FROM controls WHERE task=? AND operation=?",
        params![task.get(), op.get()],
    )
    .map_err(error)?;
    if updated || pause {
        run.save(s, task, op, if pause { "processing" } else { "running" })?;
    }
    tx.commit().map_err(error)?;
    if !applied.is_empty() {
        message_time(s, op, emit)?;
    }
    for index in refused {
        emit(Event::Progress {
            run: format!("{op}:worker:{index}"),
            state: "workerRejected".into(),
            text: "该节点已结束，未应用引导。".into(),
        })?;
    }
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

// Persist the mailbox beside the operation checkpoint. Review::record replaces
// that checkpoint after consuming the tool result. Never retry the tool itself.
pub(super) fn open_member(s: &Store, task: Id, op: Id, id: &str) -> Result<()> {
    if s.db.execute(
        "UPDATE runs SET data=json_set(data,'$.specialist',json_object('id',?3,'notes',json_array()))
         WHERE task=?1 AND operation=?2 AND state='verify' AND json_type(data,'$.specialist') IS NULL",
        params![task.get(),op.get(),id],
    ).map_err(error)?!=1{return Err("子代理任务已变化".into());}
    Ok(())
}

pub(super) fn drain_member(
    s: &Store,
    task: Id,
    op: Id,
    id: &str,
    close: bool,
) -> Result<Vec<String>> {
    let tx = s.write_tx()?;
    let raw:String=tx.query_row(
        "SELECT json_extract(data,'$.specialist.notes') FROM runs
         WHERE task=?1 AND operation=?2 AND state='verify' AND json_extract(data,'$.specialist.id')=?3",
        params![task.get(),op.get(),id],|r|r.get(0),
    ).map_err(error)?;
    let notes: Vec<String> = serde_json::from_str(&raw).map_err(error)?;
    // Draining the last revision and closing its mailbox must be atomic.
    let sql = if close || notes.is_empty() {
        "UPDATE runs SET data=json_remove(data,'$.specialist') WHERE task=? AND operation=?"
    } else {
        "UPDATE runs SET data=json_set(data,'$.specialist.notes',json_array()) WHERE task=? AND operation=?"
    };
    tx.execute(sql, params![task.get(), op.get()])
        .map_err(error)?;
    tx.commit().map_err(error)?;
    Ok(notes)
}
