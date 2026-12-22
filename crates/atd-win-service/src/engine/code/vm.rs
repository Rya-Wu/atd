//! One process per live cell. Pipes carry plain JSON, never native handles or
//! callbacks. A stuck parser or microtask loop cannot block the task broker.
use super::*;
use rquickjs::{Context, Function, Runtime};
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, SyncSender, sync_channel},
    time::{Duration, Instant},
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

const RESPONSE_LIMIT: u64 = 512 * 1024;

pub(crate) fn worker() -> Result<()> {
    let _job = tools::document::bound_memory(96 * 1024 * 1024).map_err(error)?;
    let rt = Runtime::new().map_err(error)?;
    rt.set_memory_limit(32 * 1024 * 1024);
    rt.set_max_stack_size(384 * 1024);
    let deadline = std::rc::Rc::new(std::cell::Cell::new(
        Instant::now() + Duration::from_secs(2),
    ));
    let timer = deadline.clone();
    rt.set_interrupt_handler(Some(Box::new(move || Instant::now() >= timer.get())));
    let ctx = Context::full(&rt).map_err(error)?;
    ctx.with(|ctx| {
        let driver: Function = ctx.eval(include_str!("runtime.js")).map_err(error)?;
        let mut stdout = std::io::stdout().lock();
        for line in std::io::stdin().lock().lines() {
            let line = line.map_err(error)?;
            deadline.set(Instant::now() + Duration::from_secs(2));
            driver.call::<_, ()>((line,)).map_err(error)?;
            ctx.drain_jobs().map_err(error)?;
            let packet: String = driver.call(()).map_err(error)?;
            if packet.len() >= RESPONSE_LIMIT as usize {
                return Err("Code Mode output limit".into());
            }
            writeln!(stdout, "{packet}").map_err(error)?;
            stdout.flush().map_err(error)?;
        }
        Ok(())
    })
}

pub(in crate::engine) struct Vm {
    child: Child,
    send: SyncSender<String>,
    receive: Receiver<String>,
    budget: Duration,
}

impl Drop for Vm {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Vm {
    pub(super) fn new() -> Result<Self> {
        let mut command = Command::new(std::env::current_exe().map_err(error)?);
        command.env_clear();
        if let Some(root) = std::env::var_os("SystemRoot") {
            command.env("SystemRoot", root);
        }
        let mut child = command
            .arg("--code-mode")
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(error)?;
        let mut stdin = child.stdin.take().ok_or("Missing script input pipe")?;
        let mut stdout = BufReader::new(child.stdout.take().ok_or("Missing script output pipe")?);
        let (send, input) = sync_channel::<String>(1);
        let (output, receive) = sync_channel(1);
        let vm = Self {
            child,
            send,
            receive,
            budget: Duration::from_secs(10),
        };
        std::thread::Builder::new()
            .spawn(move || {
                for message in input {
                    let mut packet = String::new();
                    if writeln!(stdin, "{message}").is_err()
                        || stdout
                            .by_ref()
                            .take(RESPONSE_LIMIT)
                            .read_line(&mut packet)
                            .is_err()
                        || !packet.ends_with('\n')
                        || output.send(packet).is_err()
                    {
                        break;
                    }
                }
            })
            .map_err(error)?;
        Ok(vm)
    }
    pub(super) fn exchange(&mut self, message: String) -> Result<Packet> {
        let start = Instant::now();
        self.send.try_send(message).map_err(|_| "脚本进程已退出")?;
        let raw = self
            .receive
            .recv_timeout(self.budget.min(Duration::from_secs(4)))
            .map_err(|_| "脚本已中断或超出时间、内存限制，请缩小任务范围")?;
        self.budget = self
            .budget
            .checked_sub(start.elapsed())
            .ok_or("脚本运行超时")?;
        serde_json::from_str(&raw).map_err(error)
    }
}
