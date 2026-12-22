use super::*;
pub(super) enum Pending {
    Other,
    Sent,
    Approved,
    Continuing,
    Library,
    Background { workspace: bool },
}
impl App {
    pub(super) fn notice(&self, text: &str) {
        self.post(serde_json::json!({"type":"notice","text":text}));
    }
    pub fn stop(&self) {
        if let Some(cancel) = &self.cancel {
            cancel.store(true, Ordering::Release);
        }
    }
    pub(super) fn request(&mut self, mut action: Action) {
        self.pending = match &action {
            Action::Decide {
                decision: Decision::Once,
                ..
            } => Pending::Approved,
            Action::Continue { .. } => Pending::Continuing,
            Action::Library { .. } => Pending::Library,
            _ => Pending::Other,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        let sender = self.replies.clone();
        let handle = self.h as usize;
        std::thread::spawn(move || {
            let send = |reply| {
                let routed = Reply::Routed(cancel.clone(), Box::new(reply));
                if sender.send(routed).is_ok() {
                    // SAFETY: the HWND is used only for a data-free asynchronous wakeup.
                    unsafe {
                        PostMessageW(handle as HWND, RESPONSE, 0, 0);
                    }
                }
            };
            if let Action::Quick {
                image: Some(data), ..
            }
            | Action::Chat {
                image: Some(data), ..
            } = &action
                && let Err(reason) = paste::validate(data)
            {
                send(Reply::End(Err(reason.to_string())));
                return;
            }
            if let Action::Quick {
                operation,
                expected_config,
                material,
                image,
                ..
            } = &mut action
                && operation != "ocr"
                && operation != "recommend"
                && let Some(encoded) = image.as_deref()
                && let Ok(config) = serde_json::from_str::<serde_json::Value>(expected_config)
                && let Some(selected) = config["selected"].as_str()
                && config["connections"][selected]["vision"] == false
            {
                match screen::quick_text(encoded) {
                    Ok(text) => {
                        if !material.is_empty() {
                            material.push_str("\n\n");
                        }
                        material.push_str(&text);
                        *image = None;
                    }
                    Err(reason) => {
                        send(Reply::End(Err(reason)));
                        return;
                    }
                }
            }
            if cancel.load(Ordering::Acquire) {
                send(Reply::End(Ok(())));
                return;
            }
            let result = crate::client::run(action, |event| send(Reply::Message(event)), &cancel);
            send(Reply::End(result));
        });
    }
}
