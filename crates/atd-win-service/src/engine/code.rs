//! The script sees only tool names and result strings. The broker validates
//! every request, including requests from a resumed or compromised worker.
mod catalogue;
pub(super) mod custom;
mod vm;
use super::*;
pub(super) use catalogue::{advertise, focus, guidance};
use std::collections::BTreeMap;
use tools::reads::Read;
pub(super) use vm::Vm;
pub(crate) use vm::worker;

const MAX_HISTORY: usize = 2 * 1024 * 1024;
type Saved = BTreeMap<String, Value>;

#[derive(Deserialize)]
struct Packet {
    #[serde(default)]
    calls: Vec<Read>,
    #[serde(default)]
    output: String,
    #[serde(default)]
    progress: String,
    error: Option<String>,
    saved: Option<Saved>,
    #[serde(default)]
    pause: bool,
}

#[derive(Clone, Serialize, Deserialize)]
struct Reply {
    pub ok: bool,
    pub output: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct Wave {
    calls: Vec<Read>,
    replies: Vec<Reply>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Script {
    source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    input: Option<Value>,
    names: Vec<String>,
    history: Vec<Wave>,
    bytes: usize,
}

impl Script {
    fn packet(&self, vm: &mut Option<Vm>, saved: &Saved) -> Result<Packet> {
        if self.bytes > MAX_HISTORY {
            return Err("脚本已达到结果大小上限，请缩小查询范围".into());
        }
        if let Some(wave) = self.history.last()
            && wave.replies.len() != wave.calls.len()
        {
            return Err("部分步骤已取消，未重放已完成的操作".into());
        }
        if let Some(worker) = vm.as_mut() {
            let wave = self.history.last().ok_or("脚本没有待处理的结果")?;
            return worker.exchange(serde_json::to_string(&wave.replies).map_err(error)?);
        }
        // After a process boundary (approval, pause or restart), reconstruct
        // only the JS stack. Never submit recorded calls to the broker again.
        let mut worker = Vm::new()?;
        let mut packet = worker.exchange(
            json!({
                "code": self.source, "names": self.names, "saved": saved, "input":self.input
            })
            .to_string(),
        )?;
        for wave in &self.history {
            if packet.calls != wave.calls
                || packet.pause != wave.calls.is_empty()
                || packet.error.is_some()
            {
                return Err("恢复时脚本产生了不同的步骤，已停止以防重复操作".into());
            }
            packet = worker.exchange(serde_json::to_string(&wave.replies).map_err(error)?)?;
        }
        *vm = Some(worker);
        Ok(packet)
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Cell {
    id: String,
    script: Script,
    // None while the model is deciding whether to continue a yield.
    outer: Option<Value>,
    #[serde(skip)]
    deadline: Option<std::time::Instant>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct State {
    saved: Saved,
    cell: Option<Cell>,
    serial: u32,
}

pub(super) enum Step {
    Requests(Vec<Read>, String),
    Finished(String),
}

impl State {
    pub(super) fn cancel(&mut self) {
        self.cell = None;
        self.saved.clear();
    }

    pub(super) fn running(&self) -> bool {
        self.cell.as_ref().is_some_and(|c| c.outer.is_some())
    }

    pub(super) fn outer(&self) -> Option<&Value> {
        self.cell.as_ref()?.outer.as_ref()
    }

    pub(super) fn start(
        &mut self,
        call: &Value,
        schemas: &[Value],
        namespace: &str,
    ) -> Result<bool> {
        let (name, args) = arguments(call)?;
        if name == "code_wait" {
            let cell = self
                .cell
                .as_mut()
                .filter(|c| c.outer.is_none() && args["cell_id"] == c.id)
                .ok_or("脚本编号无效或已结束")?;
            cell.outer = Some(call.clone());
            cell.deadline = None;
            return Ok(args["terminate"] == true);
        }
        if name != "code_mode" {
            return Err("无效的脚本调用".into());
        }
        let source = args["code"]
            .as_str()
            .filter(|code| !code.trim().is_empty() && code.len() <= 32 * 1024)
            .ok_or("请提供 1 至 32768 字节的 JavaScript 函数体")?;
        let names = catalogue::names(schemas).map(str::to_owned).collect();
        self.begin(call, namespace, source.to_owned(), names, None)
    }

    fn begin(
        &mut self,
        call: &Value,
        namespace: &str,
        source: String,
        names: Vec<String>,
        input: Option<Value>,
    ) -> Result<bool> {
        if self.cell.is_some() {
            return Err("请先用 code_wait 继续或终止上个脚本".into());
        }
        self.serial += 1;
        self.cell = Some(Cell {
            id: format!("piu_{namespace}_{}", self.serial),
            script: Script {
                source,
                input,
                names,
                history: vec![],
                bytes: 0,
            },
            outer: Some(call.clone()),
            deadline: None,
        });
        Ok(false)
    }

    pub(super) fn advance(&mut self, vm: &mut Option<Vm>, schemas: &[Value]) -> Result<Step> {
        let cell = self.cell.as_mut().ok_or("脚本已结束")?;
        // Yield only between waves. A deadline must not split an approved
        // operation, and a resumed slice must make progress before yielding.
        if vm.is_some()
            && cell
                .deadline
                .is_some_and(|deadline| std::time::Instant::now() >= deadline)
            && cell.script.history.last().is_some_and(|wave| {
                !wave.calls.is_empty() && wave.replies.len() == wave.calls.len()
            })
        {
            cell.outer = None;
            return Ok(Step::Finished(cell.suspended("已完成本批操作。")));
        }
        if cell.script.input.is_none()
            && cell.deadline.is_none()
            && let Some(call) = &cell.outer
        {
            let (_, args) = arguments(call)?;
            cell.deadline = args["yield_time_ms"]
                .as_u64()
                .map(|ms| std::time::Instant::now() + std::time::Duration::from_millis(ms));
        }
        let script = &mut cell.script;
        let packet = script.packet(vm, &self.saved)?;
        if packet.pause && !packet.calls.is_empty() {
            return Err("脚本暂停时仍有未提交的步骤".into());
        }
        if let Some(reason) = packet.error {
            return Err(format!("{}\n脚本错误：{reason}", packet.output));
        }
        if packet.calls.is_empty() && !packet.pause {
            let saved = packet.saved.ok_or("脚本未提交结果")?;
            if serde_json::to_vec(&saved).map_err(error)?.len() > 65536 {
                return Err("脚本存储上限为 64 KiB".into());
            }
            self.saved = saved;
            return Ok(Step::Finished(packet.output));
        }
        for req in &packet.calls {
            if !script.names.contains(&req.name) || !catalogue::valid(req, schemas) {
                return Err(format!("工具不可用或参数无效：{}", req.name));
            }
        }
        script.bytes += serde_json::to_vec(&packet.calls).map_err(error)?.len();
        if script.bytes > MAX_HISTORY {
            return Err("脚本参数总量超出上限".into());
        }
        script.history.push(Wave {
            calls: packet.calls.clone(),
            replies: vec![],
        });
        if packet.pause {
            cell.outer = None;
            return Ok(Step::Finished(cell.suspended(&packet.output)));
        }
        Ok(Step::Requests(packet.calls, packet.progress))
    }

    pub(super) fn close(&mut self, vm: &mut Option<Vm>) {
        if self.running() {
            self.cell = None;
            *vm = None;
        }
    }

    fn pending(&self) -> Option<(&Cell, &Wave)> {
        let cell = self.cell.as_ref()?;
        Some((cell, cell.script.history.last()?))
    }

    pub(super) fn queue(&self) -> Vec<Value> {
        let Some((cell, wave)) = self.pending().filter(|(cell, _)| cell.outer.is_some()) else {
            return vec![];
        };
        wave.calls
            .iter()
            .enumerate()
            .skip(wave.replies.len())
            .map(|(index, req)| {
                json!({"id":cell.call_id(index),"type":"function","function":{
                    "name":req.name,"arguments":req.args.to_string()
                }})
            })
            .collect()
    }

    pub(super) fn capture(&mut self, call: &Value, state: &str, output: &str) -> Result<bool> {
        if !self.running() {
            return Ok(false);
        }
        let cell = self.cell.as_mut().ok_or("缺少脚本")?;
        let index = cell
            .script
            .history
            .last()
            .ok_or("缺少脚本步骤")?
            .replies
            .len();
        if call["id"] != cell.call_id(index) {
            return Err("脚本步骤顺序已改变".into());
        }
        cell.script.bytes += output.len();
        cell.script
            .history
            .last_mut()
            .ok_or("缺少脚本步骤")?
            .replies
            .push(Reply {
                ok: state == "done",
                output: output.to_owned(),
            });
        Ok(true)
    }
}

impl Cell {
    fn suspended(&self, output: &str) -> String {
        json!({"state":"paused","cell_id":self.id,"output":output,"next":"code_wait"}).to_string()
    }

    fn call_id(&self, index: usize) -> String {
        format!("{}_{}_{}", self.id, self.script.history.len(), index)
    }
}
