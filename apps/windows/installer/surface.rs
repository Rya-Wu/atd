mod window;
use serde_json::{Value, json};
use std::{ptr::null_mut, sync::mpsc};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use window::*;
use windows::core::{HRESULT, HSTRING, Interface, PCWSTR, PWSTR};
use windows_sys::Win32::{Foundation::*, System::LibraryLoader::*, UI::WindowsAndMessaging::*};

type Fallible<T> = std::result::Result<T, Box<dyn std::error::Error>>;
struct Loader(HMODULE, tempfile::TempDir);
impl Drop for Loader {
    fn drop(&mut self) {
        // SAFETY: the setup controller and WebView have been released before the loader.
        unsafe {
            FreeLibrary(self.0);
        }
    }
}
type Create = unsafe extern "system" fn(
    PCWSTR,
    PCWSTR,
    *mut std::ffi::c_void,
    *mut std::ffi::c_void,
) -> HRESULT;
impl Loader {
    fn open() -> Fallible<Self> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join(super::payload::LOADER);
        std::fs::write(
            &file,
            include_bytes!(concat!(env!("ATD_PAYLOAD"), "/WebView2Loader.dll")),
        )?;
        // SAFETY: the absolute path identifies the bundled loader in a fresh directory.
        let module = unsafe {
            LoadLibraryExW(
                HSTRING::from(file.as_os_str()).as_ptr(),
                null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
            )
        };
        if module.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(Self(module, dir))
    }
    fn controller(&self, h: HWND) -> Fallible<ICoreWebView2Controller> {
        // SAFETY: the export's ABI matches the pinned WebView2 SDK. Loader outlives both callbacks.
        let create: Create = unsafe {
            let p = GetProcAddress(
                self.0,
                c"CreateCoreWebView2EnvironmentWithOptions".as_ptr().cast(),
            )
            .ok_or("loader")?;
            std::mem::transmute::<unsafe extern "system" fn() -> isize, Create>(p)
        };
        let folder = HSTRING::from(self.1.path().join("profile").as_os_str());
        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            // SAFETY: arguments live through the call and the callback is retained by WebView2.
            Box::new(move |cb| unsafe {
                create(
                    PCWSTR::null(),
                    PCWSTR(folder.as_ptr()),
                    null_mut(),
                    cb.as_raw(),
                )
                .ok()
                .map_err(Into::into)
            }),
            Box::new(move |hr, env| {
                hr?;
                let _ = tx.send(env);
                Ok(())
            }),
        )?;
        let env = rx.recv()?.ok_or("environment")?;
        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            // SAFETY: parent window and environment belong to this STA.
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
        Ok(rx.recv()?.ok_or("controller")?)
    }
}

pub struct Surface {
    window: Window,
    view: ICoreWebView2,
    _loader: Loader,
}
impl Surface {
    pub fn open() -> Fallible<Self> {
        let loader = Loader::open()?;
        let window = Window::new()?;
        let h = window.0;
        let controller = loader.controller(h)?;
        CONTROLLER.with(|slot| slot.replace(Some(controller.clone())));
        resize(h);
        ACTION.set(0);
        // SAFETY: all COM operations are on the owning STA and callbacks end with the controller.
        unsafe {
            let view = controller.CoreWebView2()?;
            let opts = view.Settings()?;
            opts.SetAreDefaultContextMenusEnabled(false)?;
            opts.SetAreDevToolsEnabled(false)?;
            opts.SetAreHostObjectsAllowed(false)?;
            opts.SetAreDefaultScriptDialogsEnabled(false)?;
            opts.SetIsZoomControlEnabled(false)?;
            let mut token = 0;
            // NavigateToString is the only navigation. Runtimes can report its
            // initial URI differently. Never admit a second document or redirect.
            let first = std::cell::Cell::new(true);
            view.add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(a) = args
                        && (!first.replace(false) || {
                            let mut redirected = windows::core::BOOL::default();
                            a.IsRedirected(&mut redirected)?;
                            redirected.as_bool()
                        })
                    {
                        a.SetCancel(true)?;
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            view.add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(|_, a| {
                    if let Some(a) = a {
                        a.SetHandled(true)?;
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            view.add_WebMessageReceived(
                &WebMessageReceivedEventHandler::create(Box::new(move |sender, args| {
                    let (Some(view), Some(a)) = (sender, args) else {
                        return Ok(());
                    };
                    let mut source = PWSTR::null();
                    a.Source(&mut source)?;
                    let origin = CoTaskMemPWSTR::from(source);
                    let mut current = PWSTR::null();
                    view.Source(&mut current)?;
                    if origin.to_string() != CoTaskMemPWSTR::from(current).to_string() {
                        return Ok(());
                    }
                    let mut raw = PWSTR::null();
                    a.WebMessageAsJson(&mut raw)?;
                    match CoTaskMemPWSTR::from(raw).to_string().parse::<i32>() {
                        Ok(3) => {
                            PostMessageW(h, WM_SYSCOMMAND, SC_MINIMIZE as usize, 0);
                        }
                        Ok(4) => {
                            PostMessageW(h, WM_SYSCOMMAND, (SC_MOVE + 2) as usize, 0);
                        }
                        Ok(id @ (1 | 2 | 100 | 101)) if !BUSY.get() && ACTION.get() == 0 => {
                            ACTION.set(id);
                            PostMessageW(h, WM_NULL, 0, 0);
                        }
                        _ => {}
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            controller.SetIsVisible(true)?;
            view.NavigateToString(&HSTRING::from(include_str!("surface/setup.html")))?;
            if SetTimer(h, 42, 20000, None) == 0 {
                return Err("timer".into());
            }
            while ACTION.get() == 0 {
                pump()
            }
            KillTimer(h, 42);
            if ACTION.get() != 1 {
                return Err("安装页面未完成初始化".into());
            }
            Ok(Self {
                window,
                view,
                _loader: loader,
            })
        }
    }
    pub fn handle(&self) -> HWND {
        self.window.0
    }
    fn send(&self, mut data: Value) -> bool {
        data["version"] = env!("CARGO_PKG_VERSION").into();
        // SAFETY: WebView copies the serialized JSON on the same STA.
        unsafe {
            self.view
                .PostWebMessageAsJson(&HSTRING::from(data.to_string()))
                .is_ok()
        }
    }
    pub fn ask(&self, data: Value) -> i32 {
        ACTION.set(0);
        if !self.send(data) {
            return IDCANCEL;
        }
        // SAFETY: the window remains live while the STA pumps messages.
        unsafe {
            ShowWindow(self.handle(), SW_SHOW);
        }
        while ACTION.get() == 0 {
            pump()
        }
        ACTION.get()
    }
    pub fn work<R: Send>(
        &self,
        job: impl FnOnce(&mut dyn FnMut(crate::progress::Progress)) -> R + Send,
    ) -> R {
        BUSY.set(true);
        let h = self.handle() as usize;
        let result = std::thread::scope(|scope| {
            let (tx, rx) = mpsc::channel();
            let worker = scope.spawn(move || {
                let notify = |value| {
                    let _ = tx.send(value);
                    // SAFETY: the scoped worker only posts a wakeup, with no borrowed pointers.
                    unsafe {
                        PostMessageW(h as HWND, WM_NULL, 0, 0);
                    }
                };
                let out = job(&mut |name| notify(Some(name)));
                notify(None);
                out
            });
            loop {
                match rx.try_recv() {
                    Ok(Some(progress)) => {
                        self.send(json!({
                            "kind":"progress", "stage":progress.stage,
                            "detail":progress.detail, "percent":progress.percent,
                        }));
                    }
                    Err(mpsc::TryRecvError::Empty) => pump(),
                    _ => break,
                }
            }
            worker.join().expect("installer worker")
        });
        BUSY.set(false);
        result
    }
}
