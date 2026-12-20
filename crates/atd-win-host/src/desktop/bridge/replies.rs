use super::*;
use serde_json::json;

impl App {
    pub fn web_reply(&mut self, reply: Reply) {
        match reply {
            Reply::Routed(..) => unreachable!("worker reply must be routed first"),
            Reply::Query(payload) => {
                if let Some(web) = &self.web {
                    web.send_json(&payload);
                }
            }
            Reply::Folders(value) => self.post(value),
            Reply::ImageHint(revision, text) => {
                self.post(json!({"type":"imageHint","revision":revision,"text":text}))
            }
            Reply::End(result) => {
                let stopped = self
                    .cancel
                    .take()
                    .is_some_and(|v| v.load(Ordering::Acquire));
                self.drafts.detached = false;
                self.pending = Pending::Other;
                self.drafts.opening = None;
                self.post(json!({"type":"end","error":result.err(),"stopped":stopped}));
                for v in std::mem::take(&mut self.deferred) {
                    self.post(v);
                }
            }
            Reply::Message(event) => match event {
                Event::Detected { result } => self.detection = Some(result),
                Event::Workspace {
                    entries,
                    json,
                    bots,
                    flows,
                } => {
                    self.entries = entries;
                    let rows = self
                        .entries
                        .iter()
                        .map(|(id, name)| (id.to_string(), name))
                        .collect::<Vec<_>>();
                    self.post(json!({"type":"workspace","entries":rows,"config":json,"bots":bots,"flows":flows,"opacity":opacity::saved(),"clipboard":import::enabled()}));
                    self.web_files();
                }
                Event::Catalog {
                    archived,
                    spaces,
                    active,
                } => self.catalog(archived, spaces, active),
                Event::Task { id } => {
                    if let Some(v) = self.drafts.opening.take() {
                        self.switch_draft(&v);
                    }
                    if !self.has_entry(id) {
                        self.entries.insert(0, (id, String::new()));
                        self.entries.truncate(100);
                    }
                    if self.drafts.detached {
                        self.post(json!({"type":"task","id":id.to_string()}));
                        return;
                    }
                    self.task = Some(id);
                    // A rejected or stale approval remains actionable until the service
                    // has committed its decision and acknowledged the task.
                    if self.approval.take().is_some() {
                        self.post(json!({"type":"approval","description":""}));
                    }
                    if matches!(self.pending, Pending::Sent) {
                        self.accept_draft(id);
                    }
                    self.post(json!({"type":"task","id":id.to_string()}));
                }
                Event::Approval {
                    approval_id,
                    description,
                    ..
                } => {
                    if !self.drafts.detached {
                        self.approval = Some((approval_id, description.clone()));
                    }
                    self.post(json!({"type":"approval","description":description}));
                }
                Event::Finished {
                    outcome: atd_win_contracts::Outcome::Completed,
                } if matches!(self.pending, Pending::Sent) => {
                    self.drafts.retry = None;
                    self.post(json!(event));
                }
                _ => self.post(json!(event)),
            },
        }
    }
}
