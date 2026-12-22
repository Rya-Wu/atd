use super::*;
use serde_json::{Value, json};

impl App {
    pub(super) fn catalog(
        &mut self,
        archived: Vec<(Id, String)>,
        spaces: String,
        active: Vec<(Id, String)>,
    ) {
        let rows = |items: &[(Id, String)]| {
            items
                .iter()
                .map(|(id, name)| json!([id.to_string(), name]))
                .collect::<Vec<_>>()
        };
        self.post(json!({"type":"catalog","active":rows(&active),"archived":rows(&archived),"spaces":spaces}));
        self.archived = archived;
        self.entries = active;
    }
    // Independent replies never enter the foreground turn's event stream.
    fn query(&self, action: Action, request: u64) {
        self.query_with_cancel(action, request, Arc::new(AtomicBool::new(false)));
    }
    pub(super) fn query_with_cancel(&self, action: Action, request: u64, cancel: Arc<AtomicBool>) {
        let sender = self.replies.clone();
        let window = self.h as usize;
        std::thread::spawn(move || {
            let mut failed = false;
            let mut info = String::new();
            let result = crate::client::run(
                action,
                |event| match event {
                    Event::Finished { outcome } => {
                        failed = !matches!(outcome, atd_win_contracts::Outcome::Completed);
                    }
                    Event::Info { text } => info = text,
                    catalog @ Event::Catalog { .. } => {
                        let _ = sender.send(Reply::Message(catalog));
                    }
                    _ => {}
                },
                &cancel,
            );
            let error = result.err().or_else(|| failed.then(|| info.clone()));
            let reply = json!({"type":"query","request":request,
                "info":info,"error":error});
            let payload = windows::core::HSTRING::from(reply.to_string());
            if sender.send(Reply::Query(payload)).is_ok() {
                // SAFETY: post a payload-free wakeup to the UI thread.
                unsafe { PostMessageW(window as HWND, RESPONSE, 0, 0) };
            }
        });
    }
    fn side_request(&self, action: Action) {
        let turn = self.cancel.clone();
        let sender = self.replies.clone();
        let window = self.h as usize;
        std::thread::spawn(move || {
            let send = |event| {
                let mut reply = Reply::Message(event);
                if let Some(token) = &turn {
                    reply = Reply::Routed(token.clone(), Box::new(reply));
                }
                if sender.send(reply).is_ok() {
                    // SAFETY: the owner thread only receives a payload-free wakeup.
                    unsafe {
                        PostMessageW(window as HWND, RESPONSE, 0, 0);
                    }
                }
            };
            let signal = match &action {
                Action::Signal { run, .. } => Some(run.clone()),
                _ => None,
            };
            let mut delivered = false;
            let _ = crate::client::run(
                action,
                |e| {
                    if matches!(e, Event::Suggestion { .. } | Event::Progress { .. }) {
                        delivered = true;
                        send(e)
                    }
                },
                &AtomicBool::new(false),
            );
            if let Some(target) = signal
                && !delivered
            {
                let worker = target.contains(":worker:");
                send(Event::Progress {
                    run: target,
                    state: if worker { "workerRejected" } else { "rejected" }.into(),
                    text: "本轮已结束，补充内容未发送。".into(),
                })
            }
        });
    }
    pub(super) fn extra_request(&mut self, op: &str, v: &Value) -> bool {
        if op == "clearImportedClipboard" {
            let id = self.drafts.last_quick;
            if id != 0
                && v["quick"] == id
                && !self.materials_locked()
                && !import::clear_import(self.h, id)
            {
                self.notice("系统剪贴板被占用，未能清空");
            }
            return true;
        }
        if matches!(op, "previewWebsite" | "openWebsite") {
            preview::request(self, op, v);
            return true;
        }
        let field = |key: &str| v[key].as_str().unwrap_or_default().to_owned();
        if op == "selectModel" {
            if let Some(request) = v["request"].as_u64() {
                self.query(
                    Action::SelectModel {
                        name: field("text"),
                        connection: field("connection"),
                        local_only: v["local"].as_bool().unwrap_or(true),
                    },
                    request,
                );
            }
            return true;
        }
        if matches!(op, "steer" | "pause" | "suggest") {
            if let Some(task) = self.task {
                if op == "suggest" && self.cancel.is_none() && self.approval.is_none() {
                    self.side_request(Action::Suggest {
                        task,
                        profile: field("profile"),
                        run: field("run"),
                    });
                } else if op != "suggest" && self.cancel.is_some() {
                    self.side_request(Action::Signal {
                        task,
                        run: field("run"),
                        text: field("text"),
                        pause: op == "pause",
                    });
                }
            }
            return true;
        }
        if op == "historyEdit" {
            if let Some(request) = v["request"].as_u64() {
                if let Some(task) = field("task")
                    .parse::<Id>()
                    .ok()
                    .filter(|id| self.has_entry(*id))
                {
                    self.query(
                        Action::ConversationEdit {
                            task,
                            operation: field("text"),
                            value: field("value"),
                        },
                        request,
                    );
                } else {
                    self.post(json!({"type":"query","request":request,"error":"请重新打开会话"}));
                }
            }
            return true;
        }
        if op == "workspaceBranch" {
            if let Some(request) = v["request"].as_u64() {
                self.query(Action::WorkspaceBranch { id: field("text") }, request);
            }
            return true;
        }
        if op == "memberChat" {
            if let Some(request) = v["request"].as_u64() {
                if let Some(task) = self.task
                    && task.to_string() == field("task")
                {
                    self.query(
                        Action::Member {
                            task,
                            data: field("text"),
                        },
                        request,
                    );
                } else {
                    self.post(json!({"type":"query","request":request,"error":"会话已切换，请重新打开成员。"}));
                }
            }
            return true;
        }
        if op == "previewInput" {
            if let Some(request) = v["request"].as_u64() {
                let path = field("text");
                if self.files.contains(&path) {
                    self.query(Action::PreviewInput { path }, request);
                } else {
                    self.post(json!({"type":"query","request":request,"error":"附件已移除。"}));
                }
            }
            return true;
        }
        if matches!(op, "browserStatus" | "mcpList" | "skillList") {
            if let Some(request) = v["request"].as_u64() {
                if op == "browserStatus" {
                    self.query(Action::BrowserSettings { disconnect: false }, request);
                } else {
                    self.query(
                        Action::Library {
                            command: if op == "skillList" {
                                "skill list"
                            } else {
                                "mcp list"
                            }
                            .into(),
                        },
                        request,
                    );
                }
            }
            return true;
        }
        if op == "selectionFile" {
            if let Some(path) = workflow::pick(self.h) {
                shell_image::selected_file(self, path);
            }
            return true;
        }
        if op == "folders" {
            if let Some(request) = v["request"].as_u64() {
                self.browse(request, field("text"));
            }
            return true;
        }
        if op == "extensionFolder" {
            let result = std::env::current_exe().and_then(|path| {
                let folder = path.with_file_name("browser-extension");
                if !folder.join("manifest.json").is_file() {
                    return Err(std::io::ErrorKind::NotFound.into());
                }
                let root = std::env::var_os("SystemRoot").ok_or(std::io::ErrorKind::NotFound)?;
                std::process::Command::new(std::path::PathBuf::from(root).join("explorer.exe"))
                    .arg(folder)
                    .spawn()
            });
            if result.is_err() {
                self.notice("找不到扩展目录，请使用安装包修复 Piu。");
            }
            return true;
        }
        if !matches!(op, "space" | "resumeRun" | "browserSettings") {
            return false;
        }
        if self.cancel.is_some() || self.approval.is_some() {
            self.web_error("请先结束当前操作或处理审批");
            return true;
        }
        let operation = field("text");
        let id = field("id");
        let action = match op {
            "browserSettings" => Action::BrowserSettings {
                disconnect: operation == "disconnect",
            },
            "space" => {
                let value = field("value");
                if operation == "add" && !folders::local(&value) {
                    self.web_error("请选择本机目录");
                    return true;
                }
                Action::Space {
                    operation,
                    id,
                    value,
                }
            }
            _ => {
                let Some(task) = self.task.filter(|id| id.to_string() == operation) else {
                    self.web_error("当前对话已变更");
                    return true;
                };
                Action::Continue { task }
            }
        };
        self.request(action);
        true
    }
}
