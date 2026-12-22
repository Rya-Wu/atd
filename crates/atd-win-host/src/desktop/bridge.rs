mod replies;
use super::*;
use serde_json::{Value, json};

impl App {
    pub(super) fn has_entry(&self, task: Id) -> bool {
        self.entries
            .iter()
            .chain(&self.archived)
            .any(|(id, _)| *id == task)
    }

    pub(super) fn web_error(&self, msg: &str) {
        self.post(json!({"type":"end","error":msg}));
    }
    pub fn command(&mut self, v: Value) {
        let op = v["op"].as_str().unwrap_or_default();
        let text = v["text"].as_str().unwrap_or_default();
        if op == "park" {
            self.park(text);
            return;
        }
        if op == "window" {
            if matches!(text, "compact" | "expand") && self.drafts.automatic_image {
                self.remove_image();
            }
            popup::configure(self, &v);
            frame::command(self, text, &v);
            return;
        }
        if op == "assistReady" {
            prompts::show();
            return;
        }
        if op == "clipboardSetting" {
            if let Some(enabled) = v["enabled"].as_bool() {
                if !import::save_enabled(enabled) {
                    self.notice("未能保存剪贴板偏好。");
                }
                self.post(json!({"type":"clipboardSetting","enabled":import::enabled()}));
            }
            return;
        }
        if op == "clipboardUsed" {
            import::mark_current();
            return;
        }
        if op == "shortcuts" {
            self.update_shortcuts(&v["keys"]);
            return;
        }
        if op == "cancelOcr" {
            screen::cancel(self);
            return;
        }
        if self.extra_request(op, &v) || self.handle_draft(op, text, &v) {
            return;
        }
        if op == "opacity" {
            if let Some(level) = v["value"].as_u64().filter(|v| *v <= 204) {
                opacity::apply(self, level as u32, v["commit"] == true);
            }
            return;
        }
        if op == "stop" {
            self.stop_request(text);
            return;
        }
        let local = matches!(
            op,
            "capture"
                | "ocr"
                | "attach"
                | "clear"
                | "folder"
                | "document"
                | "save"
                | "removeImage"
                | "screenshot"
        );
        if self.cancel.is_some() && (!local || self.materials_locked()) {
            if local {
                self.notice("请等待当前任务完成");
                self.web_files();
                return;
            }
            if let Pending::Background { workspace } = &mut self.pending {
                if op == "workspace" && self.drafts.queued_open.is_none() {
                    *workspace = true;
                } else if matches!(op, "new" | "resetTask") && self.drafts.queued_open.is_none() {
                    self.switch_draft(&v);
                } else if op == "open" && !*workspace && self.drafts.queued_open.is_none() {
                    self.drafts.queued_open = Some(v);
                } else {
                    self.web_error("后台自动化正在运行，请稍后重试。");
                }
            } else {
                self.notice("请等待当前任务完成");
            }
            return;
        }
        if self.approval.is_some() && !matches!(op, "decide" | "new" | "open" | "send") {
            self.web_error("请先处理审批");
            return;
        }
        let action = match op {
            "quickResult" => {
                if !self.can_send(&v) {
                    return;
                }
                Action::Quick {
                    operation: text.to_owned(),
                    expected_config: v["config"].as_str().unwrap_or_default().into(),
                    material: v["material"].as_str().unwrap_or_default().into(),
                    image: self.image.clone(),
                }
            }
            "workspace" => Action::Workspace,
            "compact" => {
                let Some(task) = self.task else {
                    self.web_error("当前没有可压缩的对话");
                    return;
                };
                Action::Compact { task }
            }
            "region" => {
                if matches!(
                    text,
                    "translate" | "explain" | "summary" | "extract" | "markdown" | "inspect"
                ) {
                    screen::selection(self, text);
                }
                return;
            }
            "new" | "resetTask" => {
                self.switch_draft(&v);
                return;
            }
            "earlier" => {
                let (Some(task), Ok(before)) = (self.task, text.parse::<u64>()) else {
                    self.web_error("历史记录已变化，请重新打开对话");
                    return;
                };
                Action::Earlier { task, before }
            }
            "open" => {
                let Ok(task) = text.parse::<Id>() else { return };
                if !self.has_entry(task) {
                    self.web_error("请刷新会话列表");
                    return;
                }
                if self.reattach(task, &v) {
                    return;
                }
                self.drafts.opening = Some(v);
                Action::Open { task }
            }
            "send"
                if !text.trim().is_empty()
                    || v["material"].as_str().is_some_and(|s| !s.trim().is_empty()) =>
            {
                if !self.can_send(&v) {
                    return;
                }
                let include = !self.drafts.text_only;
                let bot = v["bot"].as_str().unwrap_or_default();
                if bot.contains(char::is_whitespace) || bot.len() > 100 {
                    self.web_error("无效 Bot");
                    return;
                }
                let prompt = if bot.is_empty() {
                    text.to_string()
                } else {
                    format!("@{bot} {text}")
                };
                let config = v["config"].as_str().unwrap_or_default();
                if config.is_empty() {
                    self.web_error("请先设置模型");
                    return;
                }
                self.request(Action::Chat {
                    supersedes: self.approval.as_ref().map(|(id, _)| *id),
                    expected_config: config.into(),
                    prompt,
                    source: v["source"]
                        .as_str()
                        .filter(|s| s.len() <= 255 && !s.chars().any(char::is_control))
                        .unwrap_or_default()
                        .into(),
                    material: v["material"].as_str().unwrap_or_default().into(),
                    task: self.task.filter(|_| v["newChat"] != true),
                    files: if include {
                        self.files.clone()
                    } else {
                        Vec::new()
                    },
                    workspace: if include || self.task.is_some() {
                        v["workspace"].as_str().unwrap_or_default().into()
                    } else {
                        String::new()
                    },
                    root: if include { self.root.clone() } else { None },
                    image: if include { self.image.clone() } else { None },
                });
                self.pending = Pending::Sent;
                return;
            }
            "decide" => {
                let Some((id, _)) = self.approval.as_ref() else {
                    return;
                };
                let decision = if v["allow"] == true {
                    Decision::Once
                } else {
                    Decision::Deny
                };
                let approval_id = *id;

                Action::Decide {
                    approval_id,
                    decision,
                }
            }
            "manage" if text == "skill preview" => {
                self.skill_source = workflow::pick_skill(self.h, v["archive"] == true);
                let Some(path) = &self.skill_source else {
                    self.post(json!({"type":"end","cancelled":true}));
                    return;
                };
                Action::Library {
                    command: format!("skill preview {path}"),
                }
            }
            "manage" if text.starts_with("skill save ") => {
                let Some(source) = &self.skill_source else {
                    self.web_error("请重新选择要导入的技能。");
                    return;
                };
                let upload = json!({"source":source,"metadata":&text["skill save ".len()..]});
                Action::Library {
                    command: format!("skill save {upload}"),
                }
            }
            "manage" if allowed_command(text) => Action::Library {
                command: text.into(),
            },
            "models" => Action::Models {
                config: text.into(),
                key: v["key"].as_str().map(String::from),
            },
            "probe" => {
                self.detection = None;
                Action::Probe {
                    config: Some(text.into()),
                    key: v["key"].as_str().map(String::from),
                }
            }
            "configure" => Action::Configure {
                config: text.into(),
                key: v["key"].as_str().map(String::from),
                detection: self.detection,
            },
            "document" => {
                if v["dirty"] == true && v["confirmed"] != true {
                    return;
                }
                match document::files::load(self.h) {
                    Ok(Some(d)) => {
                        self.post(json!({"type":"document","name":d.title,"body":d.body}))
                    }
                    Err(e) => self.notice(&e.to_string()),
                    _ => {}
                }
                return;
            }
            "save" => {
                match document::files::save(self.h, text) {
                    Ok(Some(name)) => self.post(json!({"type":"saved","name":name})),
                    Err(e) => self.notice(&e.to_string()),
                    _ => {}
                }
                return;
            }
            "removeImage" => {
                self.remove_image();
                return;
            }
            "ocr" => {
                screen::attachment(self, &v);
                return;
            }
            "screenshot" => {
                screen::shortcut(self);
                return;
            }
            "attach" | "capture" | "folder" | "clear" => {
                match op {
                    "attach" => return self.attach_paths(workflow::pick(self.h)),
                    "capture" => screen::choose(
                        self,
                        v["mode"]
                            .as_i64()
                            .and_then(|v| i32::try_from(v).ok())
                            .unwrap_or(0),
                    ),
                    "folder" => self.root = workflow::folder(self.h).or(self.root.take()),
                    _ => {
                        self.files.clear();
                        self.root = None;
                    }
                }
                self.web_files();
                return;
            }
            _ => {
                self.web_error("不支持的操作");
                return;
            }
        };
        self.request(action)
    }
}

fn allowed_command(text: &str) -> bool {
    matches!(
        text,
        "mcp list" | "bot list" | "list" | "automation list" | "automation off"
    ) || [
        "mcp probe ",
        "mcp toggle ",
        "mcp save ",
        "mcp remove ",
        "flow save ",
        "flow remove ",
        "bot save ",
        "bot remove ",
        "skill show ",
        "skill remove ",
        "automation panel ",
        "automation every ",
        "automation daily ",
        "automation weekday ",
        "automation after ",
        "automation idle ",
        "automation watch ",
        "automation enable ",
    ]
    .iter()
    .any(|prefix| text.starts_with(prefix))
}
