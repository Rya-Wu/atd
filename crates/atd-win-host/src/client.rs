use atd_win_contracts::{Action, Envelope, Event, Id, Message, Outbox, Receiver, Role, VERSION};
use std::{
    io,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub fn run(action: Action, mut emit: impl FnMut(Event), cancel: &AtomicBool) -> Result<(), String> {
    exchange(action, &mut emit, cancel).map_err(|e| e.to_string())
}

fn exchange(action: Action, emit: &mut dyn FnMut(Event), cancel: &AtomicBool) -> io::Result<()> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos() as u64;
    let generation = Id::new(stamp & i64::MAX as u64).unwrap_or(Id::MIN);
    let mut session = crate::transport::connect(generation.get())?;
    let pid = session.child.id().try_into().map_err(io::Error::other)?;
    let mut rx = Receiver::new(Role::Service, pid, generation);
    let mut queue = Outbox::default();
    let frame = |message| Envelope {
        version: VERSION,
        generation,
        request_id: generation,
        message,
    };
    queue.push(&frame(Message::Hello {
        role: Role::Host,
        pid: std::process::id().try_into().map_err(io::Error::other)?,
    }))?;
    let turn = matches!(
        action,
        Action::Chat { .. } | Action::Decide { .. } | Action::Continue { .. }
    );
    let mut accepted = None;
    let task_id = match &action {
        Action::Chat { task: Some(id), .. }
        | Action::StopTurn { task: id, .. }
        | Action::Member { task: id, .. }
        | Action::Earlier { task: id, .. }
        | Action::Continue { task: id }
        | Action::Compact { task: id }
        | Action::Open { task: id } => *id,
        _ => generation,
    };
    queue.push(&frame(Message::Request {
        task_id,
        operation_id: generation,
        action,
    }))?;
    let (done, wait) = std::sync::mpsc::channel::<()>();
    std::thread::scope(|scope| {
        let job = session.job;
        let channel = &mut session.channel;
        let monitor = scope.spawn(move || {
            while !cancel.load(Ordering::Acquire)
                && wait.recv_timeout(Duration::from_millis(25))
                    == Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            {}
            // The pipe reader may be blocked. Closing this request's kill-on-close
            // job also stops any tools that still hold the service's pipe open.
            drop(job);
        });
        let result = (|| {
            queue.drain_to(&mut *channel)?;
            rx.receive(&mut *channel)?;
            let mut sequence = 0;
            loop {
                let reply = rx.receive(&mut *channel)?;
                if reply.request_id != generation {
                    return Err(io::Error::other("Unexpected response ID"));
                }
                match reply.message {
                    Message::Event {
                        event,
                        sequence: next,
                        task_id: id,
                    } if id == task_id && next.get() == sequence + 1 => {
                        sequence = next.get();
                        let last = matches!(event, Event::Finished { .. });
                        if turn && let Event::Task { id } = &event {
                            accepted = Some(*id);
                        }
                        emit(event);
                        if last {
                            return Ok(());
                        }
                    }
                    _ => return Err(io::Error::other("Unexpected service event")),
                }
            }
        })();
        drop(done);
        monitor
            .join()
            .map_err(|_| io::Error::other("Service monitor failed"))?;
        if cancel.load(Ordering::Acquire) {
            // The cancelled service can no longer write its own final message.
            // Wait for its conversation lock before recording the exact stopped turn.
            if let Some(task) = accepted {
                session.child.wait()?;
                exchange(
                    Action::StopTurn {
                        task,
                        operation: generation,
                    },
                    &mut |_| {},
                    &AtomicBool::new(false),
                )?;
            }
            return Err(io::Error::new(io::ErrorKind::Interrupted, "Stopped"));
        }
        result
    })
}
