use super::*;
use serde_json::{Value, json};

pub(super) struct Turn {
    task: Id,
    cancel: Arc<AtomicBool>,
    pending: Pending,
    events: Vec<Event>,
}

impl App {
    pub(super) fn running(&self) -> bool {
        self.cancel.is_some() || !self.parked.is_empty()
    }

    pub(super) fn stop_all(&self) {
        self.stop();
        for turn in &self.parked {
            turn.cancel.store(true, Ordering::Release);
        }
    }

    pub(super) fn stop_request(&self, id: &str) {
        // A switch can reach the host before its acknowledgement reaches the page.
        if let Some(turn) = self.parked.iter().find(|turn| turn.task.to_string() == id) {
            turn.cancel.store(true, Ordering::Release);
        } else if !matches!(self.pending, Pending::Background { .. })
            && (id.is_empty() || self.task.is_some_and(|task| task.to_string() == id))
        {
            self.stop();
        }
    }

    // The acknowledgement is ordered with foreground events on the WebView
    // channel. If the turn already ended, the renderer can navigate normally.
    pub(super) fn park(&mut self, id: &str) {
        let parked = if let Some(task) = self.task
            && task.to_string() == id
            && self.approval.is_none()
            && !self.drafts.detached
            && matches!(
                self.pending,
                Pending::Sent | Pending::Approved | Pending::Continuing
            )
            && let Some(cancel) = self.cancel.take()
        {
            self.parked.push(Turn {
                task,
                cancel,
                pending: std::mem::replace(&mut self.pending, Pending::Other),
                events: Vec::new(),
            });
            true
        } else {
            false
        };
        self.post(json!({"type":"parked","id":id,"parked":parked}));
    }

    pub(super) fn reattach(&mut self, task: Id, options: &Value) -> bool {
        let Some(index) = self.parked.iter().position(|turn| turn.task == task) else {
            return false;
        };
        let turn = self.parked.swap_remove(index);
        self.switch_draft(options);
        self.task = Some(task);
        self.cancel = Some(turn.cancel);
        self.pending = turn.pending;
        self.post(json!({"type":"attached","id":task.to_string()}));
        for event in turn.events {
            self.web_reply(Reply::Message(event));
        }
        true
    }

    pub(super) fn route_reply(&mut self, reply: Reply, completed: impl FnOnce()) -> Option<Reply> {
        let Reply::Routed(token, reply) = reply else {
            return Some(reply);
        };
        // Keep task and approval acknowledgements, but never publish a cancelled
        // answer or let its buffered completion trigger another automation.
        if token.load(Ordering::Acquire)
            && matches!(
                *reply,
                Reply::Message(Event::Delta { .. } | Event::Image { .. } | Event::Finished { .. })
            )
        {
            return None;
        }
        if self
            .cancel
            .as_ref()
            .is_some_and(|active| Arc::ptr_eq(active, &token))
        {
            return Some(*reply);
        }
        let index = self
            .parked
            .iter()
            .position(|turn| Arc::ptr_eq(&turn.cancel, &token))?;
        // Catalog changes belong to the workbench, even when their turn is parked.
        if matches!(
            *reply,
            Reply::Message(
                Event::Skills { .. }
                    | Event::Servers { .. }
                    | Event::Workspace { .. }
                    | Event::MessageTime { .. }
            )
        ) {
            self.web_reply(*reply);
            return None;
        }
        match *reply {
            Reply::Message(event) => {
                let id = self.parked[index].task.to_string();
                match &event {
                    Event::Swarm { graph } => {
                        self.post(json!({"type":"backgroundGraph","id":id,"graph":graph}))
                    }
                    Event::Bot { name } => {
                        self.post(json!({"type":"backgroundBot","id":id,"name":name}))
                    }
                    _ => {}
                }
                let events = &mut self.parked[index].events;
                if let (Some(Event::Delta { text }), Event::Delta { text: next }) =
                    (events.last_mut(), &event)
                {
                    text.push_str(next);
                } else {
                    events.push(event);
                }
            }
            Reply::End(result) => {
                // Completed turns reopen from durable history, including approvals.
                let turn = self.parked.swap_remove(index);
                let approval = turn
                    .events
                    .iter()
                    .any(|e| matches!(e, Event::Approval { .. }));
                let failed = result.is_err()
                    || token.load(Ordering::Acquire)
                    || turn.events.iter().any(|event| {
                        matches!(event, Event::Progress { state, .. } if matches!(state.as_str(), "paused" | "stopped"))
                    })
                    || !turn.events.iter().any(|e| {
                        matches!(
                            e,
                            Event::Finished {
                                outcome: atd_win_contracts::Outcome::Completed
                            }
                        )
                    });
                if !approval && !failed && matches!(turn.pending, Pending::Sent | Pending::Approved)
                {
                    completed();
                }
                self.post(json!({"type":"backgroundEnd","id":turn.task.to_string(),
                    "approval":approval,"failed":failed}));
            }
            _ => {}
        }
        None
    }
}
