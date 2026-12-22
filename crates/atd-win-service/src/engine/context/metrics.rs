use super::*;
use gateway::Metrics;
use rusqlite::{Connection, OpenFlags};
use std::{
    sync::mpsc::{Receiver, SyncSender, channel, sync_channel},
    thread::{self, JoinHandle},
    time::Duration,
};

fn save(db: &Connection, task: Id, data: &str) -> rusqlite::Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO request_metrics(task,data) VALUES(?,?)",
        params![task.get(), data],
    )?;
    Ok(())
}

// A single producer owns the conversation lock for this request. Never hold
// it past the turn or let a delayed write replace the next request's sample.
pub(in crate::engine) struct Writer<'a> {
    store: &'a Store,
    task: Id,
    queue: SyncSender<Metrics>,
    ready: Receiver<(bool, String)>,
    worker: Option<JoinHandle<()>>,
    latest: Option<Metrics>,
}

impl<'a> Writer<'a> {
    pub(in crate::engine) fn new(store: &'a Store, task: Id) -> Self {
        let (queue, jobs) = sync_channel::<Metrics>(1);
        let (saved, ready) = channel();
        let path = store.dir.join("tasks.sqlite");
        let worker = thread::Builder::new()
            .spawn(move || {
                let Ok(db) = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
                else {
                    return;
                };
                if db.busy_timeout(Duration::from_millis(100)).is_err() {
                    return;
                }
                for sample in jobs {
                    let live = sample.live;
                    let data = sample.encode();
                    if save(&db, task, &data).is_ok() && saved.send((live, data)).is_err() {
                        break;
                    }
                }
            })
            .ok();
        Self {
            store,
            task,
            queue,
            ready,
            worker,
            latest: None,
        }
    }

    pub(in crate::engine) fn submit(&mut self, sample: Metrics) {
        // Skip intermediate samples during contention, never block a token.
        if sample.live {
            let _ = self.queue.try_send(sample.clone());
        }
        self.latest = Some(sample);
    }

    pub(in crate::engine) fn publish(&self, emit: &mut Sink<'_>) -> Result<()> {
        if let Some((_, data)) = self.ready.try_iter().last() {
            emit(Event::Metrics { data })?;
        }
        Ok(())
    }

    pub(in crate::engine) fn finish(self, emit: &mut Sink<'_>) -> Result<()> {
        if let Some(mut sample) = self.latest.clone() {
            sample.live = false;
            let _ = self.queue.send(sample);
        }
        drop(self.queue);
        if let Some(worker) = self.worker {
            let _ = worker.join();
        }
        if let Some((false, data)) = self.ready.try_iter().last() {
            return emit(Event::Metrics { data });
        }
        // Only retry the last snapshot if the worker or its connection failed.
        if let Some(mut sample) = self.latest {
            sample.live = false;
            let data = sample.encode();
            if save(&self.store.db, self.task, &data).is_err() {
                emit(Event::Info {
                    text: "本次用量统计未能保存。".into(),
                })?;
            }
            emit(Event::Metrics { data })?;
        }
        Ok(())
    }
}
