mod assist;
mod automation;
mod bridge;
mod capture;
mod conversations;
mod delivery;
mod drafts;
mod extra;
mod folders;
mod frame;
mod import;
mod paste;
mod pin;
mod popup;
mod preferences;
mod preview;
mod prompts;
mod resize;
mod resource;
mod screen;
mod selection;
mod shell_image;
mod shortcuts;
mod web;
use delivery::Pending;
mod document;
mod opacity;
mod tray;
mod workflow;

use atd_win_contracts::{Action, Decision, Event, Id};
use std::{
    io,
    ptr::{null, null_mut},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

const CLASS: *const u16 = w!("Atd.ReactWindow");
const SHOW: u32 = WM_APP + 1;
const SHELL_EVENT: u32 = WM_APP + 8;
const TRAY: u32 = WM_APP + 2;
const RESPONSE: u32 = WM_APP + 3;
const CLICK: u32 = WM_APP + 4;
const DROP: u32 = WM_APP + 6;
const CLOSE: u32 = WM_APP + 7;
pub use prompts::alert;
use prompts::{confirm, tr, wide};
// Keep all mutable state on the message loop's stack. Synchronous window callbacks
// can nest during file pickers and native prompts, so defer work to the outer loop.
unsafe extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: the OS supplies window and callback parameters.
    unsafe {
        let code = match m {
            WM_COPYDATA => return shell_image::on_copy(h, w, l),
            WM_NCHITTEST => return frame::edges(h, l),
            WM_NCCALCSIZE => return 0,
            WM_SYSCOMMAND
                if frame::launcher() && matches!(w as u32 & 0xfff0, SC_SIZE | SC_MAXIMIZE) =>
            {
                return 0;
            }
            WM_HOTKEY => shortcuts::DEFERRED,
            WM_CLOSE => CLOSE,
            WM_SYSCOMMAND if w as u32 & 0xfff0 == SC_MINIMIZE => CLOSE,
            WM_DRAWITEM | WM_MEASUREITEM if w == 0 && tray::style::render(h, m, l) => return 1,
            SHELL_EVENT => TRAY,
            WM_DPICHANGED => {
                frame::dpi_changed(h, &*(l as *const RECT));
                return 0;
            }
            WM_MOVE => {
                web::moved();
                return 0;
            }
            WM_SIZE => {
                web::size_changed(h);
                return 0;
            }
            WM_COMMAND => CLICK,
            WM_DROPFILES => DROP,
            WM_GETMINMAXINFO => {
                frame::limits(h, &mut *(l as *mut MINMAXINFO));
                return 0;
            }
            WM_EXITSIZEMOVE => {
                frame::remember(h);
                return 0;
            }
            _ => return DefWindowProcW(h, m, w, l),
        };
        PostMessageW(h, code, w, l);
        0
    }
}

struct App {
    web: Option<web::Surface>,
    h: HWND,
    entries: Vec<(Id, String)>,
    archived: Vec<(Id, String)>,
    loaded: bool,
    pending_reveal: web::Reveal,
    skill_source: Option<String>,
    detection: Option<atd_win_contracts::Detection>,
    deferred: Vec<serde_json::Value>,
    drafts: drafts::Shelf,
    files: Vec<String>,
    image: Option<String>,
    root: Option<String>,
    task: Option<Id>,
    approval: Option<(Id, String)>,
    cancel: Option<Arc<AtomicBool>>,
    parked: Vec<conversations::Turn>,
    replies: mpsc::SyncSender<Reply>,
    pending: Pending,

    hotkey: u32,
    backup_registered: bool,
    shortcuts: shortcuts::Bindings,
}

enum Reply {
    Routed(Arc<AtomicBool>, Box<Reply>),
    Query(windows::core::HSTRING),
    Folders(serde_json::Value),
    Message(Event),
    End(Result<(), String>),
}

pub fn run() -> io::Result<()> {
    // SAFETY: all Win32 UI operations run on this one thread. Window class and
    // named mutex outlive the event loop and no callback borrows app state.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        windows_sys::Win32::System::Com::CoInitializeEx(null(), 2);
        let mutex = CreateMutexW(null(), 0, w!("Local\\Atd.Win.Host"));
        if mutex.is_null() {
            return Err(io::Error::last_os_error());
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let h = FindWindowW(CLASS, null());
            if !shell_image::handoff(h) && !h.is_null() {
                PostMessageW(h, SHOW, 0, 0);
            }
            CloseHandle(mutex);
            return Ok(());
        }
        preferences::initialize()?;
        let png = include_bytes!("../../../../apps/windows/brand/32.png");
        let icon =
            CreateIconFromResourceEx(png.as_ptr(), png.len() as u32, 1, 0x00030000, 32, 32, 0);
        let class = WNDCLASSW {
            style: CS_DROPSHADOW,
            hInstance: GetModuleHandleW(null()),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: if icon.is_null() {
                LoadIconW(null_mut(), IDI_APPLICATION)
            } else {
                icon
            },
            lpfnWndProc: Some(procedure),
            hbrBackground: GetSysColorBrush(COLOR_WINDOW),
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(io::Error::last_os_error());
        }
        let h = CreateWindowExW(
            WS_EX_ACCEPTFILES | WS_EX_TOOLWINDOW,
            CLASS,
            w!("Piu"),
            WS_POPUP | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU,
            0,
            0,
            760,
            280,
            null_mut(),
            null_mut(),
            class.hInstance,
            null(),
        );
        if h.is_null() {
            return Err(io::Error::last_os_error());
        }
        let (replies, inbox) = mpsc::sync_channel(8);
        let restart = RegisterWindowMessageW(w!("TaskbarCreated"));
        let mut app = App {
            web: None,
            h,
            entries: vec![],
            archived: vec![],
            loaded: false,
            pending_reveal: web::Reveal::Idle,
            skill_source: None,
            detection: None,
            deferred: vec![],
            drafts: drafts::Shelf::default(),
            files: vec![],
            image: None,
            root: None,
            task: None,
            approval: None,
            cancel: None,
            parked: Vec::new(),
            replies,
            pending: Pending::Other,
            hotkey: tray::saved_hotkey(),
            backup_registered: false,
            shortcuts: shortcuts::Bindings::load(),
        };
        app.tray(NIM_ADD, None);
        let selection_gesture = selection::install(h)
            .map_err(|_| {
                app.tray(
                    NIM_MODIFY,
                    Some("无法注册选区右键操作，请使用划词快捷键获取选区。"),
                );
            })
            .ok();
        app.register_shortcuts();
        if !shell_image::startup(&mut app)
            && (!std::env::args_os().any(|s| s == "--tray")
                || !(app.shortcuts.primary() || app.backup_registered))
        {
            app.reveal()
        }
        let mut scheduler = automation::Scheduler::default();
        scheduler.reload(&app);
        let mut msg = MSG::default();
        loop {
            app.sync_window();
            // Dispatch queued window commands between replies, even if a model
            // keeps refilling the inbox. Also recover wakeups consumed by modal loops.
            if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE) == 0
                && let Ok(reply) = inbox.try_recv()
            {
                scheduler.receive(&mut app, reply);
                continue;
            }
            if !scheduler.wait(&mut app) {
                continue;
            }
            if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) == 0 {
                continue;
            }
            if msg.message == WM_QUIT {
                break;
            }
            if msg.hwnd != h {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
                continue;
            }
            let id = msg.wParam as u16;
            match msg.message {
                m if m == restart && restart != 0 => app.tray(NIM_ADD, None),
                web::MESSAGE => app.web_message(),
                WM_TIMER
                    if msg.wParam == frame::QUICK_TIMEOUT
                        && matches!(app.pending_reveal, web::Reveal::Quick) =>
                {
                    app.hide();
                    app.tray(NIM_MODIFY, Some("输入框未响应，请从托盘打开 Piu。"));
                }
                WM_TIMER if msg.wParam == web::BOOT && app.web.is_some() && !app.loaded => {
                    app.fail("React 启动超时，未收到工作台就绪消息。")
                }
                web::FAILED if app.web.is_some() && !app.loaded => {
                    app.fail(&format!("本地页面加载失败 · WebErrorStatus {}", msg.wParam))
                }
                prompts::SHOW_PROMPT => {
                    if app.loaded {
                        prompts::show()
                    } else {
                        app.open();
                        app.forward(serde_json::json!({"type":"assistReady"}));
                    }
                }
                shell_image::READY => shell_image::finish(&mut app),
                WM_COPYDATA => {} // Never dereference posted pointers.
                selection::TRIGGER => selection::start(&mut app),
                selection::READY => selection::finish(&mut app),
                SHOW => app.open(),
                import::READY => app.read_clipboard(),
                WM_TIMER if msg.wParam == shortcuts::SNIP => app.start_snip(),
                WM_HOTKEY | shortcuts::DEFERRED => app.hotkey(id, msg.lParam),
                assist::READY => assist::finish(&mut app),
                screen::READY => screen::finish(&mut app),
                CLOSE => app.hide(),
                TRAY if msg.lParam == WM_LBUTTONUP as isize => app.open(),
                TRAY if msg.lParam == WM_RBUTTONUP as isize => app.menu(),
                CLICK if id == tray::EXIT => {
                    if !app.can_exit() {
                        continue;
                    }
                    app.stop_all();
                    while app.running() {
                        let Ok(reply) = inbox.recv() else { break };
                        scheduler.receive(&mut app, reply);
                    }
                    break;
                }
                CLICK if id == automation::MENU => {
                    app.open();
                    app.forward(serde_json::json!({"type":"automation"}));
                }
                CLICK => app.click(id),
                DROP => app.drop_files(msg.wParam as HDROP),
                RESPONSE => {
                    if let Ok(reply) = inbox.try_recv() {
                        scheduler.receive(&mut app, reply)
                    }
                }
                _ => {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        screen::cancel(&app);
        drop(selection_gesture);
        app.tray(NIM_DELETE, None);
        UnregisterHotKey(h, 1);
        app.shortcuts.release(h);
        app.web = None;
        DestroyWindow(h);
        UnregisterClassW(CLASS, class.hInstance);
        if !icon.is_null() {
            DestroyIcon(icon);
        }
        CloseHandle(mutex);
        Ok(())
    }
}
