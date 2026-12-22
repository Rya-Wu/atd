use super::*;
mod schema;
pub(in crate::engine) use schema::{handles, jobs, schemas};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

#[derive(Default, Clone, Serialize, Deserialize)]
pub(in crate::engine) struct Members {
    entries: BTreeMap<String, Member>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Member {
    worker: Worker,
    dependencies: Vec<String>,
    #[serde(default)]
    unread: bool,
    // Only the owning service process has live handles. A missing handle on
    // recovery is an interruption, never permission to resubmit a model call.
    #[serde(skip)]
    handle: Option<Arc<Mutex<JoinHandle<Result<String>>>>>,
    #[serde(skip)]
    stage: Arc<Mutex<String>>,
}

impl Member {
    fn start(&mut self, s: &Store, evidence: &str) -> Result<()> {
        let worker = &mut self.worker;
        worker.assigned();
        // Inline jobs receive only their assigned data and upstream results.
        // Existing workspace-enabled specialists still use the read broker.
        let job = worker.prepare(s, &[], "", evidence, true)?;
        let dir = s.dir.clone();
        let stage = self.stage.clone();
        let handle = std::thread::Builder::new()
            .spawn(move || {
                job.run(&dir, |update| {
                    if let Update::Stage(label) = update {
                        *stage.lock().map_err(|_| "进度不可用")? = label;
                    }
                    Ok(())
                })
            })
            .map_err(error)?;
        self.handle = Some(Arc::new(Mutex::new(handle)));
        worker.state = "working".into();
        Ok(())
    }
    fn collect(&mut self, wait: bool) -> Result<()> {
        if self.worker.state != "working" {
            return Ok(());
        }
        let Some(handle) = &self.handle else {
            self.worker.finish(Err("成员请求已中断".into()));
            return Ok(());
        };
        if !wait && !handle.lock().map_err(|_| "成员状态不可用")?.is_finished() {
            return Ok(());
        }
        let handle = self.handle.take().ok_or("成员已结束")?;
        let job = Arc::try_unwrap(handle)
            .map_err(|_| "成员仍被占用")?
            .into_inner()
            .map_err(|_| "成员状态不可用")?;
        self.worker
            .finish(job.join().unwrap_or_else(|_| Err("成员执行中断".into())));
        Ok(())
    }
    fn status(&self, id: &str, include_output: bool) -> Value {
        let w = &self.worker;
        let mut value = json!({"id":id,"role":w.name,"bot":w.bot.as_ref().map(|b|&b.name),"state":w.state,"revision":w.revision});
        if w.state == "working"
            && let Ok(stage) = self.stage.lock()
        {
            value["stage"] = json!(*stage);
        }
        if include_output || w.state == "error" {
            value["output"] = json!(w.result);
        }
        value
    }
}

impl Members {
    pub(super) fn check_id(&self, id: &str) -> Result<()> {
        if self.entries.len() >= 12 || self.entries.contains_key(id) {
            return Err("本轮成员编号重复或已满 12 人，请先移除不再使用的成员".into());
        }
        Ok(())
    }
    pub(in crate::engine) fn unread_calls(&self, op: Id, steps: usize) -> Vec<Value> {
        self.entries
            .iter()
            .filter(|(_, m)| m.unread)
            .enumerate()
            .map(|(i, (id, _))| {
                json!({
                    "id":format!("atd_result_{:x}_{steps}_{i}",op.get()),
                    "type":"function",
                    "function":{"name":"subagent_output","arguments":json!({"id":id}).to_string()}
                })
            })
            .collect()
    }
    pub(super) fn remember(&mut self, id: String, worker: Worker) {
        self.entries.insert(
            id,
            Member {
                worker,
                dependencies: vec![],
                unread: false,
                handle: None,
                stage: Default::default(),
            },
        );
    }
    pub(in crate::engine) fn advance(&mut self, s: &Store, wait: bool) -> Result<()> {
        loop {
            for member in self.entries.values_mut() {
                member.collect(wait)?;
            }
            let active = self.entries.values().filter(|m| m.handle.is_some()).count();
            let ids = self
                .entries
                .iter()
                .filter(|(_, m)| m.worker.state == "queued")
                .map(|(id, _)| id.clone())
                .collect::<Vec<_>>();
            let mut capacity = 4usize.saturating_sub(active);
            let mut changed = false;
            for id in ids {
                if capacity == 0 {
                    break;
                }
                let mut evidence = String::new();
                let mut ready = true;
                let mut missing = false;
                for parent in &self.entries[&id].dependencies {
                    match self.entries.get(parent).map(|m| &m.worker) {
                        Some(w) if w.state == "done" => {
                            evidence.push_str(&format!("\n{parent}: {}\n", w.result))
                        }
                        Some(w) if w.state == "working" || w.state == "queued" => ready = false,
                        _ => missing = true,
                    }
                }
                let member = self.entries.get_mut(&id).ok_or("成员已移除")?;
                if missing {
                    member.worker.finish(Err("上游成员失败或已被移除".into()));
                } else if ready {
                    if let Err(reason) = member.start(s, &evidence) {
                        member.worker.finish(Err(reason));
                    } else {
                        capacity -= 1;
                    }
                } else {
                    continue;
                }
                changed = true;
            }
            if !changed || !wait {
                return Ok(());
            }
        }
    }

    fn get(&self, args: &Value) -> Result<(&str, &Member)> {
        let id = args["id"].as_str().ok_or("需要成员编号")?;
        self.entries
            .get_key_value(id)
            .map(|(id, m)| (id.as_str(), m))
            .ok_or_else(|| "找不到本轮成员".into())
    }

    pub(in crate::engine) fn preview(&self, s: &Store, name: &str, args: &Value) -> Result<String> {
        let description = match name {
            "workflow" | "botflow" => schema::graph(s, self, name, args)?.preview()?,
            "monitor" if args.get("id").is_none() => "查看本轮成员进度".into(),
            "monitor" | "subagent_output" | "delete_subagent" | "send_message" => {
                let (id, m) = self.get(args)?;
                if name == "send_message" {
                    let text = args["message"]
                        .as_str()
                        .filter(|v| {
                            !v.trim().is_empty() && v.chars().count() <= 8192 && !v.contains('\0')
                        })
                        .ok_or("请提供成员消息")?;
                    format!("发送给 {} · {id}\n{text}", m.worker.name)
                } else {
                    format!("{name} · {} · {id}", m.worker.name)
                }
            }
            _ => return Err("未知成员操作".into()),
        };
        Ok(description)
    }

    pub(in crate::engine) fn execute(
        &mut self,
        s: &Store,
        name: &str,
        args: &Value,
        approved: &str,
    ) -> Result<String> {
        if !matches!(name, "workflow" | "botflow") && self.preview(s, name, args)? != approved {
            return Err("成员任务已改变，请重新核对".into());
        }
        let mut selected = Vec::new();
        let mut output = true;
        let wait = match name {
            "workflow" | "botflow" => {
                let graph = schema::graph(s, self, name, args)?;
                if graph.preview()? != approved {
                    return Err("成员任务已改变，请重新核对".into());
                }
                for job in graph.jobs {
                    let worker = Worker::session(job.role, job.task, job.bot);
                    selected.push(job.id.clone());
                    self.entries.insert(
                        job.id,
                        Member {
                            worker,
                            dependencies: job.depends_on,
                            unread: graph.background,
                            handle: None,
                            stage: Default::default(),
                        },
                    );
                }
                !graph.background
            }
            "delete_subagent" => {
                let id = self.get(args)?.0.to_owned();
                if self
                    .entries
                    .values()
                    .any(|m| m.worker.state == "queued" && m.dependencies.contains(&id))
                {
                    return Err("仍有成员依赖该任务".into());
                }
                // A network call already on the wire cannot be withdrawn.
                // Keep it inside the concurrency budget until it returns.
                self.entries
                    .get_mut(&id)
                    .ok_or("找不到成员")?
                    .collect(true)?;
                self.entries.remove(&id);
                return Ok(format!("已移除成员 {id}，已提交的请求无法撤回"));
            }
            "send_message" => {
                let id = self.get(args)?.0.to_owned();
                let m = self.entries.get_mut(&id).ok_or("找不到成员")?;
                m.collect(true)?;
                let message = args["message"].as_str().ok_or("缺少消息")?;
                m.worker.guide(message);
                m.worker.guidance = excerpt(
                    &format!("{}\n补充要求：{message}", m.worker.guidance),
                    16384,
                );
                m.worker.state = "queued".into();
                m.worker.result.clear();
                selected.push(id);
                true
            }
            _ => {
                output = name == "subagent_output";
                if args.get("id").is_some() {
                    selected.push(self.get(args)?.0.to_owned());
                }
                match args.get("wait") {
                    Some(value) => value.as_bool().ok_or("wait 需要布尔值")?,
                    None => output,
                }
            }
        };
        self.advance(s, wait)?;
        let rows: Vec<_> = self
            .entries
            .iter_mut()
            .filter(|(id, _)| selected.is_empty() || selected.contains(id))
            .map(|(id, m)| {
                if output && matches!(m.worker.state.as_str(), "done" | "error") {
                    m.unread = false;
                }
                m.status(id, output)
            })
            .collect();
        Ok(json!(rows).to_string())
    }
}

impl Worker {
    pub(super) fn session(name: String, task: String, bot: Option<Bot>) -> Self {
        Self {
            name,
            task,
            bot,
            source: String::new(),
            label: String::new(),
            state: "queued".into(),
            result: String::new(),
            activity: vec![],
            tasks: vec![],
            guidance: String::new(),
            revision: 0,
            history: vec![],
        }
    }
}
