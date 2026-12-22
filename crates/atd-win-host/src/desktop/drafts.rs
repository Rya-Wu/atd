use super::*;
use serde_json::{Value, json};
use std::collections::VecDeque;

pub(super) struct Materials {
    paths: Vec<String>,
    image: Option<String>,
    folder: Option<String>,
}

#[derive(Default)]
pub(super) struct Shelf {
    // Files remain native. A renderer can only refer back to a slot created by this window.
    slots: VecDeque<(u64, Materials)>,
    pub(super) text_only: bool,
    pub(super) detached: bool,
    revision: u32,
    ranking: Option<Arc<AtomicBool>>,
    pub(super) generation: u64,
    pub(super) opening: Option<Value>,
    pub(super) queued_open: Option<Value>,
    dirty_document: bool,
    pub(super) last_quick: u32,
    pub(super) automatic_image: bool,
    pub(super) quick_image: Option<String>,
    quick_stash: Option<u64>,
}

impl App {
    pub(super) fn remove_image(&mut self) {
        screen::cancel(self);
        self.drafts.automatic_image = false;
        self.image = None;
        self.web_files();
    }

    pub(super) fn materials_locked(&self) -> bool {
        self.approval.is_some()
            || (self.cancel.is_some()
                && !self.drafts.detached
                && !matches!(self.pending, Pending::Background { .. }))
    }

    pub(super) fn can_exit(&mut self) -> bool {
        let message = match (self.drafts.dirty_document, self.running()) {
            (false, false) => return true,
            (false, true) => tr(
                "Stop the active task before exiting?",
                "停止所有运行中的任务并退出？",
            ),
            (true, false) => tr(
                "Exit without saving the document and notes?",
                "文档还有未保存的修改或批注。放弃并退出？取消后可在文档栏另存。",
            ),
            (true, true) => tr(
                "Stop the task and discard unsaved document changes?",
                "停止所有运行中的任务、放弃未保存的文档与批注并退出？",
            ),
        };
        self.open();
        confirm(self.h, message)
    }

    pub(super) fn web_files(&mut self) {
        self.drafts.revision = self.drafts.revision.wrapping_add(1);
        self.post(json!({"type":"files","quick":self.drafts.last_quick,"paths":self.files,"image":self.image,
            "automatic":self.drafts.automatic_image,"folder":self.root,"revision":self.drafts.revision}));
    }

    fn take_materials(&mut self) -> Materials {
        self.drafts.automatic_image = false;
        Materials {
            paths: std::mem::take(&mut self.files),
            image: self.image.take(),
            folder: self.root.take(),
        }
    }
    fn restore(&mut self, m: Materials) {
        self.files = m.paths;
        self.image = m.image;
        self.root = m.folder;
    }
    fn generation_changed(&mut self) {
        self.drafts.generation = self.drafts.generation.wrapping_add(1);
    }
    pub(super) fn switch_draft(&mut self, v: &Value) {
        import::mark_current();
        screen::cancel(self);
        self.generation_changed();
        // The approval itself stays in the service and is restored by Open.
        self.approval = None;
        self.task = None;
        let outgoing = self.take_materials();
        let mut stash = v["stash"].as_u64();
        if v["quick"].is_number() {
            stash = stash.or(self.drafts.quick_stash.take());
            self.image = self.drafts.quick_image.take();
        } else if let Some(slot) = v["resume"].as_u64() {
            if let Some(i) = self.drafts.slots.iter().position(|(k, _)| *k == slot)
                && let Some((_, saved)) = self.drafts.slots.remove(i)
            {
                self.restore(saved);
            } else {
                self.notice("先前附件已释放，请重新添加后发送。");
            }
        }
        if let Some(slot) = stash {
            let slots = &mut self.drafts.slots;
            slots.retain(|(k, _)| *k != slot);
            slots.push_back((slot, outgoing));
            while slots.len() > 12 || slots.iter().filter(|(_, m)| m.image.is_some()).count() > 2 {
                slots.pop_front();
            }
        }
        self.web_files();
    }

    pub(super) fn accept_draft(&mut self) {
        self.generation_changed();
        if !self.drafts.text_only {
            self.take_materials();
            self.web_files();
        }
    }
    pub(super) fn can_send(&mut self, v: &Value) -> bool {
        self.drafts.text_only = v["textOnly"] == true;
        if !self.drafts.text_only && shell_image::attaching(self.drafts.generation) {
            self.web_error("正在读取图片，请等待图片预览完成后发送。");
            return false;
        }
        if v["task"].as_str() != Some(&self.task.map(|id| id.to_string()).unwrap_or_default())
            || (!self.drafts.text_only
                && (v["revision"].as_u64() != Some(self.drafts.revision.into())
                    || (v["hasImage"] == true) != self.image.is_some()))
        {
            self.web_files();
            self.web_error("会话或附件已变化，请检查后重新发送。");
            return false;
        }
        true
    }

    pub(super) fn handle_draft(&mut self, op: &str, text: &str, v: &Value) -> bool {
        if op == "removeImage" && v["quick"].is_number() {
            if v["quick"] == self.drafts.last_quick && !self.materials_locked() {
                import::mark_current();
                self.remove_image();
            } else {
                self.web_files();
            }
            return true;
        }
        if matches!(op, "recommendSetting" | "recommend" | "stopRecommend") {
            if let Some(job) = self.drafts.ranking.take() {
                job.store(true, Ordering::Release);
            }
            if op == "recommendSetting" {
                if let Some(enabled) = v["enabled"].as_bool()
                    && !import::save_recommendations(enabled)
                {
                    self.notice("未能保存推荐偏好");
                }
                self.post(json!({"type":"recommendSetting","enabled":import::recommendations()}));
            } else if op == "recommend"
                && import::recommendations()
                && !self.materials_locked()
                && frame::launcher()
                && self.visible_or_opening()
                && v["revision"].as_u64() == Some(self.drafts.revision.into())
                && (v["picture"] == true) == self.image.is_some()
                && let Some(request) = v["request"].as_u64()
                && let Some(config) = v["config"].as_str()
            {
                let cancel = Arc::new(AtomicBool::new(false));
                self.drafts.ranking = Some(cancel.clone());
                self.query_with_cancel(
                    Action::Quick {
                        operation: "recommend".into(),
                        expected_config: config.to_owned(),
                        material: text.chars().take(1600).collect(),
                        image: self.image.clone(),
                    },
                    request,
                    cancel,
                );
            }
            return true;
        }
        if op == "new" && v.get("quick").is_some() {
            let Some(web) = &self.web else {
                return true;
            };
            let Some(id) = v["quick"].as_u64().and_then(|id| u32::try_from(id).ok()) else {
                return true;
            };
            // With rapid consecutive activations, React may have saved the old
            // conversation's slot in an earlier acknowledgement. Only the last
            // activation can take the materials and import a clipboard snapshot.
            if self.drafts.last_quick < id && id < web.quick {
                self.drafts.quick_stash = v["stash"].as_u64().or(self.drafts.quick_stash);
            } else if id != 0 && id == web.quick && id != self.drafts.last_quick {
                let request = id;
                self.drafts.last_quick = request;
                self.drafts.opening = None;
                self.drafts.queued_open = None;
                self.drafts.detached =
                    self.cancel.is_some() && !matches!(self.pending, Pending::Background { .. });
                // Approvals remain in the service and are replayed only on Open for that task.
                self.approval = None;
                self.switch_draft(v);
                if self.image.is_none() && import::enabled() {
                    import::start(self.h, request);
                }
            }
            return true;
        }
        if op == "documentDirty" {
            self.drafts.dirty_document = v["dirty"] == true;
            return true;
        }
        if !matches!(op, "removeFile" | "paste") {
            return false;
        }
        let blocked = self.materials_locked();
        if op == "paste" {
            let accepted = if v.get("generation").is_some_and(|generation| {
                generation.as_str().and_then(|id| id.parse().ok()) != Some(self.drafts.generation)
            }) {
                self.notice("对话已切换，请重新添加图片。");
                false
            } else if blocked {
                self.notice("请等待当前任务完成再粘贴图片");
                false
            } else if self.image.is_some() {
                self.notice("每次可附一张图片，请先移除已有图片");
                false
            } else if text.is_empty() || text.len() > 5_333_336 {
                self.notice("图片无效或超过 4 MB");
                false
            } else {
                self.drafts.automatic_image = v["automatic"] == true;
                self.image = Some(text.to_owned());
                self.drafts.revision = self.drafts.revision.wrapping_add(1);
                true
            };
            self.post(json!({"type":"pasteDone","quick":self.drafts.last_quick,"ok":accepted,"revision":self.drafts.revision}));
            if !accepted {
                self.web_files();
            }
        } else if !blocked {
            if v["revision"].as_u64() == Some(self.drafts.revision.into())
                && let Some(i) = v["index"].as_u64().map(|i| i as usize)
            {
                if i < self.files.len() {
                    self.files.remove(i);
                } else if i == self.files.len() {
                    self.root = None;
                }
            }
            self.web_files();
        } else {
            self.web_files();
            self.notice("请先完成当前任务，再操作附件。");
        }
        true
    }
}
