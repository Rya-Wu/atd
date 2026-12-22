mod files;
mod presentation;
use super::*;
pub use presentation::Reveal;
use serde_json::Value;
use std::{cell::RefCell, collections::VecDeque, rc::Rc};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{HSTRING, PCWSTR, PWSTR};

pub const BOOT: usize = 8492;
pub const MESSAGE: u32 = WM_APP + 40;
pub const FAILED: u32 = WM_APP + 41;
enum Input {
    Command(Value),
    Files(Value, Vec<String>),
}
type Queue = Rc<RefCell<VecDeque<Input>>>;

thread_local! {
    static SIZE:std::cell::Cell<(i32,i32,i32)>=const{std::cell::Cell::new((0,0,0))};
    static RESIZING: RefCell<Option<ICoreWebView2Controller>> = const{RefCell::new(None)};
}

pub fn moved() {
    if let Some(controller) = RESIZING.with_borrow(Clone::clone) {
        // SAFETY: the window and WebView2 share their owner thread.
        unsafe {
            let _ = controller.NotifyParentWindowPositionChanged();
        }
    }
}

// Windows runs its own modal loop during a border drag. Keep the WebView in
// step with the client rect even while the outer application loop is suspended.
pub fn reset_shape() {
    SIZE.set((0, 0, 0));
}

pub fn size_changed(h: HWND) {
    let Some(controller) = RESIZING.with_borrow(Clone::clone) else {
        return;
    };
    // SAFETY: WM_SIZE and the WebView2 controller both run on the owner STA.
    unsafe {
        if IsIconic(h) != 0 {
            return;
        }
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        let diameter = if IsZoomed(h) != 0 {
            0
        } else {
            frame::pixels(h, 24)
        };
        let size = (r.right, r.bottom, diameter);
        let previous = SIZE.replace(size);
        if previous == size {
            return;
        }
        if ((previous.2 == 0) != (diameter == 0) || previous.0 == 0)
            && let Ok(view) = controller.CoreWebView2()
        {
            let state = serde_json::json!({"type":"maximized", "value":diameter == 0});
            let _ = view.PostWebMessageAsJson(&HSTRING::from(state.to_string()));
        }
        let region = if diameter == 0 {
            null_mut()
        } else {
            popup::region(h, r.right, r.bottom, diameter)
        };
        if SetWindowRgn(h, region, 1) == 0 && !region.is_null() {
            DeleteObject(region);
        }
        let _ = controller.SetBounds(windows::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: r.right,
            bottom: r.bottom,
        });
    }
}

pub struct Surface {
    pub(super) controller: ICoreWebView2Controller,
    view: ICoreWebView2,
    queue: Queue,
    pub(super) quick: u32,
    deferred_layout: Option<Value>,
}

impl Drop for Surface {
    fn drop(&mut self) {
        RESIZING.set(None);
        prompts::connect(None);
        // SAFETY: created and released on the same STA.
        unsafe {
            let _ = self.controller.Close();
        }
    }
}
impl Surface {
    fn create(h: HWND) -> webview2_com::Result<Self> {
        let dir = std::env::var_os("LOCALAPPDATA").ok_or(webview2_com::Error::TaskCanceled)?;
        let folder = HSTRING::from(
            std::path::PathBuf::from(dir)
                .join("AtdWin/WebView2")
                .as_os_str(),
        );
        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            // SAFETY: completion is pumped on this STA, folder is owned by the closure.
            Box::new(move |cb| unsafe {
                CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &folder, None, &cb)
                    .map_err(Into::into)
            }),
            Box::new(move |hr, env| {
                hr?;
                let _ = tx.send(env);
                Ok(())
            }),
        )?;
        let env = rx
            .recv()
            .ok()
            .flatten()
            .ok_or(webview2_com::Error::TaskCanceled)?;
        let (tx, rx) = mpsc::channel();
        let resources = env.clone();
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            // SAFETY: this thread owns the live parent window.
            Box::new(move |cb| unsafe {
                env.CreateCoreWebView2Controller(windows::Win32::Foundation::HWND(h), &cb)
                    .map_err(Into::into)
            }),
            Box::new(move |hr, c| {
                hr?;
                let _ = tx.send(c);
                Ok(())
            }),
        )?;
        let controller = rx
            .recv()
            .ok()
            .flatten()
            .ok_or(webview2_com::Error::TaskCanceled)?;
        // SAFETY: all COM calls and callbacks run on the owner STA. Strings are copied synchronously.
        unsafe {
            let view = controller.CoreWebView2()?;
            let opts = view.Settings()?;
            opts.SetAreDefaultContextMenusEnabled(false)?;
            opts.SetAreDevToolsEnabled(false)?;
            opts.SetAreHostObjectsAllowed(false)?;
            opts.SetAreDefaultScriptDialogsEnabled(false)?;
            let queue = Queue::default();
            let inbox = queue.clone();
            let mut token = 0;
            resource::register(&view, resources, h)?;
            view.add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(a) = args {
                        let mut uri = PWSTR::null();
                        a.Uri(&mut uri)?;
                        if CoTaskMemPWSTR::from(uri).to_string() != resource::URL {
                            a.SetCancel(true)?;
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            view.add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(|_, args| {
                    if let Some(a) = args {
                        a.SetHandled(true)?;
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            view.add_WebMessageReceived(
                &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                    let Some(a) = args else { return Ok(()) };
                    let mut source = PWSTR::null();
                    a.Source(&mut source)?;
                    if CoTaskMemPWSTR::from(source).to_string() != resource::URL {
                        return Ok(());
                    }
                    let mut raw = PWSTR::null();
                    a.WebMessageAsJson(&mut raw)?;
                    let data = CoTaskMemPWSTR::from(raw).to_string();
                    if data.len() <= atd_win_contracts::MAX_PAYLOAD
                        && inbox.borrow().len() < 64
                        && let Ok(v) = serde_json::from_str::<Value>(&data)
                    {
                        if v["op"] == "answer" {
                            prompts::answer(&v);
                            return Ok(());
                        }
                        if prompts::queue_resize(h, &v) {
                            return Ok(());
                        }
                        let input = if v["op"] == "attachFiles" {
                            Input::Files(v, files::paths(&a).unwrap_or_default())
                        } else {
                            Input::Command(v)
                        };
                        inbox.borrow_mut().push_back(input);
                        PostMessageW(h, MESSAGE, 0, 0);
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let surface = Self {
                controller,
                view,
                queue,
                quick: 0,
                deferred_layout: None,
            };
            RESIZING.set(Some(surface.controller.clone()));
            SIZE.set((0, 0, 0));
            size_changed(h);
            surface.controller.SetIsVisible(true)?;
            surface.view.Navigate(&HSTRING::from(resource::URL))?;
            Ok(surface)
        }
    }
    pub fn send(&self, value: Value) {
        self.send_json(&HSTRING::from(value.to_string()));
    }
    pub(super) fn send_json(&self, payload: &HSTRING) {
        // SAFETY: serialized JSON is data, never evaluated as script.
        unsafe {
            let _ = self.view.PostWebMessageAsJson(payload);
        }
    }
}

impl App {
    pub fn fail(&mut self, reason: &str) {
        // SAFETY: cancel the watchdog before presenting a system error.
        unsafe {
            KillTimer(self.h, BOOT);
        }
        self.hide();
        opacity::apply(self, 0, false);
        self.drafts.last_quick = 0;
        self.web = None;
        self.deferred.clear();
        self.loaded = false;
        if let Some(dir) = std::env::var_os("LOCALAPPDATA") {
            let _ = std::fs::write(
                std::path::PathBuf::from(dir).join("AtdWin-startup.log"),
                reason,
            );
        }
        alert(self.h, &format!("{reason}\n请从托盘重新打开 Piu 重试。"));
    }
    pub fn web_message(&mut self) {
        let value = self
            .web
            .as_ref()
            .and_then(|v| v.queue.borrow_mut().pop_front());
        let v = match value {
            Some(Input::Files(v, paths)) => return self.receive_files(&v, paths),
            Some(Input::Command(v)) => v,
            None => return,
        };
        if v["op"] == "bootError" {
            self.fail(&format!(
                "React 启动失败 · {}",
                v["text"].as_str().unwrap_or("script")
            ));
            return;
        }
        if v["op"] == "workspace" && !self.loaded {
            self.loaded = true;
            if let Some(web) = &self.web {
                prompts::connect(Some((self.h, web.view.clone(), web.controller.clone())));
            }
            // SAFETY: React's initial effect is active.
            unsafe {
                KillTimer(self.h, BOOT);
            }
            // The first WM_SIZE may precede the renderer subscription.
            // SAFETY: the surface belongs to this window on the UI thread.
            let maximized = unsafe { IsZoomed(self.h) != 0 };
            self.post(serde_json::json!({"type":"maximized","value":maximized}));
            self.send_shortcuts(None);
            if matches!(self.pending_reveal, Reveal::Quick) {
                self.request_quick();
            } else if matches!(self.pending_reveal, Reveal::Startup) {
                self.open();
            } else {
                self.hide();
            }
        }
        let layout = v["op"] == "window"
            && matches!(v["text"].as_str(), Some("launcher" | "compact" | "expand"));
        // Ignore an earlier invocation, including its late menu and image resizes.
        if layout {
            let Some(web) = &mut self.web else { return };
            if v["request"].as_u64() != Some(u64::from(web.quick)) {
                return;
            }
            // A late task/resize must never restore a minimized or hidden window.
            if !matches!(self.pending_reveal, Reveal::Quick) && !frame::visible(self.h) {
                web.deferred_layout = Some(v);
                return;
            }
            web.deferred_layout = None;
        }
        self.command(v);
        if layout && matches!(self.pending_reveal, Reveal::Quick) {
            self.open();
        }
    }
    pub fn forward(&mut self, v: Value) {
        if self.loaded {
            self.post(v)
        } else if self.web.is_some() && self.deferred.len() < 8 {
            self.deferred.push(v)
        }
    }
    pub fn post(&self, v: Value) {
        if let Some(web) = &self.web {
            web.send(v)
        }
    }
}
