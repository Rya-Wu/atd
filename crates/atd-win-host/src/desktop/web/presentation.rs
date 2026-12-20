use super::*;

pub enum Reveal {
    Idle,
    Startup,
    Quick,
    Suspended,
}

impl App {
    pub fn visible_or_opening(&self) -> bool {
        matches!(self.pending_reveal, Reveal::Startup | Reveal::Quick) || frame::visible(self.h)
    }

    pub fn toggle(&mut self) {
        // The launcher hotkey parks the current WebView, including its draft,
        // pending approvals and document. X and Escape call hide() directly.
        if frame::visible(self.h) {
            self.hide();
            self.pending_reveal = Reveal::Suspended;
        } else if self.visible_or_opening() {
            self.hide();
        } else if matches!(self.pending_reveal, Reveal::Suspended)
            // SAFETY: minimized windows are still visible to the taskbar.
            || unsafe { IsWindowVisible(self.h) != 0 }
        {
            self.open();
        } else {
            self.reveal();
        }
    }

    pub fn sync_window(&mut self) {
        // Windows may restore a minimized window directly from the taskbar.
        if self
            .web
            .as_ref()
            .is_some_and(|w| w.deferred_layout.is_some())
            && matches!(self.pending_reveal, Reveal::Idle)
            && frame::visible(self.h)
        {
            self.restore_layout();
        }
    }

    fn restore_layout(&mut self) {
        if let Some(layout) = self.web.as_mut().and_then(|w| w.deferred_layout.take()) {
            self.command(layout);
        }
    }

    pub fn request_quick(&mut self) {
        let Some(web) = &mut self.web else { return };
        // Keep the old transcript offscreen until React commits the new layout.
        frame::cloak(self.h, true);
        // SAFETY: the controller and the triggering hotkey are on the same STA.
        unsafe {
            let _ = web.controller.SetIsVisible(true);
        }
        let request = web.quick.wrapping_add(1).max(1);
        web.quick = request;
        self.pending_reveal = Reveal::Quick;
        web.send(serde_json::json!({"type":"quick","request":request}));
    }

    fn finish_reveal(&mut self) {
        if matches!(self.pending_reveal, Reveal::Quick) {
            frame::cloak(self.h, false);
        }
        self.pending_reveal = Reveal::Idle;
    }

    pub fn open(&mut self) {
        if !self.loaded {
            self.pending_reveal = Reveal::Startup;
        }
        if self.web.is_none() {
            frame::initial(self.h);
            match Surface::create(self.h) {
                Ok(view) => {
                    self.web = Some(view);
                    // SAFETY: timer is scoped to the host window.
                    unsafe {
                        SetTimer(self.h, BOOT, 20000, None);
                    }
                }
                Err(e) => self.fail(&format!(
                    "WebView2 初始化失败，请安装或修复 Microsoft Edge WebView2 Runtime (x64)。\n{e}"
                )),
            }
        } else if self.loaded {
            let resume = matches!(self.pending_reveal, Reveal::Suspended);
            // SAFETY: present the window only after React has mounted.
            unsafe {
                self.restore_layout();
                ShowWindow(
                    self.h,
                    if IsIconic(self.h) != 0 {
                        SW_RESTORE
                    } else {
                        SW_SHOW
                    },
                );
                self.finish_reveal();
                SetForegroundWindow(self.h);
                if !resume {
                    self.post(serde_json::json!({"type":"focus"}));
                }
                if let Some(v) = &self.web {
                    let _ = v.controller.SetIsVisible(true);
                    let _ = v
                        .controller
                        .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
                }
            }
        }
    }

    pub fn hide(&mut self) {
        // SAFETY: keep the controller alive for unsaved edits.
        unsafe {
            // Let React finish mounting while its parent is hidden. It will
            // suspend the controller on readiness if the reveal was withdrawn.
            if self.loaded
                && let Some(web) = &self.web
            {
                let _ = web.controller.SetIsVisible(false);
            }
            ShowWindow(self.h, SW_HIDE);
        }
        self.finish_reveal();
    }
}
