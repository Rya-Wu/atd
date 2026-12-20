use super::*;

const WIDTH: usize = 4;
const MAX: usize = 16;

// A bounded read program works even on gateways that return one function call
// per round. The filter is literal and runs before the per-item output limit.
pub(super) fn schema() -> Value {
    json!({"type":"function","function":{
        "name":"batch_read",
        "description":"Run independent workspace reads in parallel, in order of input. Each item uses the named tool's fields. Optional filter keeps lines containing literal text, limit caps returned lines per item. No skill URLs.",
        "parameters":{"type":"object","required":["calls"],"additionalProperties":false,"properties":{
            "calls":{"type":"array","minItems":1,"maxItems":MAX,"items":{
                "type":"object","required":["tool"],"additionalProperties":false,"properties":{
                    "tool":{"type":"string","enum":["find_files","search_text","read_file"]},
                    "path":{"type":"string"},"query":{"type":"string"},
                    "start_line":{"type":"integer","minimum":1},"end_line":{"type":"integer","minimum":1},
                    "filter":{"type":"string"},"limit":{"type":"integer","minimum":1,"maximum":400}
                }
            }}
        }}
    }})
}

struct Read {
    name: String,
    args: Value,
    preview: Result<String>,
}

fn prepare(
    s: &Store,
    task: Id,
    run: &Run,
    schemas: &[Value],
    name: &str,
    args: Value,
) -> Result<Read> {
    if !matches!(
        name,
        "read_file"
            | "find_files"
            | "search_text"
            | "read_tool_page"
            | "list_directory"
            | "web_search"
    ) || approval::resource(name, &args)
        || !schemas.iter().any(|t| t["function"]["name"] == name)
        || ((name == "web_search" || (name == "list_directory" && args["path"] != "."))
            && !run.scope.automatic(s, name)?)
        || !approval::allowed(s, run, name, &args)?
    {
        return Err("该操作需要单独调用或审批".into());
    }
    if let Some(bot) = &run.bot {
        bot.current(s)?;
        bot.authorize(name, &args)?;
    }
    let preview = review(s, task, run, name, &args);
    Ok(Read {
        name: name.into(),
        args,
        preview,
    })
}

fn parallel(s: &Store, task: Id, run: &Run, reads: &[Read], project: bool) -> Vec<Result<String>> {
    let dir = &s.dir;
    let root = run.scope.root.as_deref();
    std::thread::scope(|scope| {
        let jobs: Vec<_> = reads
            .iter()
            .map(|r| {
                scope.spawn(move || {
                    let preview = r.preview.as_ref().map_err(Clone::clone)?;
                    if project {
                        tools::workspace_read(
                            dir,
                            root.ok_or("Select a workspace")?,
                            &r.name,
                            &r.args,
                            preview,
                            task.get(),
                        )
                    } else {
                        tools::execute(dir, root, &r.name, &r.args, preview, task.get())
                    }
                })
            })
            .collect();
        jobs.into_iter()
            .map(|job| {
                job.join()
                    .unwrap_or_else(|_| Err("读取线程意外中止".into()))
            })
            .collect()
    })
}

pub(super) fn native(
    s: &Store,
    task: Id,
    op: Id,
    run: &mut Run,
    schemas: &[Value],
    emit: &mut Sink<'_>,
) -> Result<bool> {
    if run.calls.len() < 2 {
        return Ok(false);
    }
    let mut reads = Vec::new();
    for call in run.calls.iter().take(WIDTH.min(64 - run.steps)) {
        let (name, args) = arguments(call)?;
        let Ok(read) = prepare(s, task, run, schemas, name, args) else {
            break;
        };
        reads.push(read);
    }
    if reads.len() < 2 {
        return Ok(false);
    }
    // Keep queued calls intact until each result is committed in request order.
    run.save(s, task, op, "running")?;
    for call in run.calls.iter().take(reads.len()) {
        activity::stage(call, "working", "执行中", emit)?;
    }
    for result in parallel(s, task, run, &reads, false) {
        let call = run.calls.remove(0);
        review::record(s, task, op, run, &call, result, emit)?;
    }
    Ok(true)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    tool: String,
    path: Option<String>,
    query: Option<String>,
    start_line: Option<usize>,
    end_line: Option<usize>,
    filter: Option<String>,
    limit: Option<usize>,
}
impl Item {
    fn args(&self) -> Result<Value> {
        let mut args = json!({});
        match self.tool.as_str() {
            "read_file" => {
                args["path"] = json!(self.path.as_ref().ok_or("缺少 path")?);
                if let Some(v) = self.start_line {
                    args["start_line"] = json!(v);
                }
                if let Some(v) = self.end_line {
                    args["end_line"] = json!(v);
                }
            }
            "find_files" | "search_text" => {
                args["query"] = json!(self.query.as_ref().ok_or("缺少 query")?);
                if let Some(path) = &self.path
                    && self.tool == "search_text"
                {
                    args["path"] = json!(path);
                }
            }
            _ => return Err("批处理只支持工作区文件读取和搜索".into()),
        }
        if self.limit.is_some_and(|n| !(1..=400).contains(&n)) {
            return Err("limit 应为 1 至 400".into());
        }
        Ok(args)
    }

    fn project(&self, text: &str, bytes: usize) -> String {
        let mut lines = text
            .lines()
            .filter(|line| self.filter.as_ref().is_none_or(|f| line.contains(f)));
        let mut result = String::new();
        for line in lines.by_ref().take(self.limit.unwrap_or(400)) {
            if result.len() + line.len() >= bytes {
                result.push_str(&line[..line.floor_char_boundary(bytes - result.len())]);
                result.push_str("\n[…节选，单独读取可查看全文]");
                return result;
            }
            result.push_str(line);
            result.push('\n');
        }
        if lines.next().is_some() {
            result.push_str("[…已限制行数]");
        }
        result
    }
}

pub(super) fn program(
    s: &Store,
    task: Id,
    run: &Run,
    schemas: &[Value],
    call: &mut Value,
    emit: &mut Sink<'_>,
) -> Result<String> {
    let (_, args) = arguments(call)?;
    if args.as_object().is_none_or(|o| o.len() != 1) {
        return Err("批处理只接受 calls 数组".into());
    }
    let items: Vec<Item> = serde_json::from_value(args["calls"].clone()).map_err(error)?;
    if items.is_empty() || items.len() > MAX {
        return Err("批处理需要 1 至 16 个操作".into());
    }
    let reads = items
        .iter()
        .map(|item| prepare(s, task, run, schemas, &item.tool, item.args()?))
        .collect::<Result<Vec<_>>>()?;
    let mut steps: Vec<_> = reads
        .iter()
        .map(|r| json!({"name":r.name,"input":r.args.to_string(),"state":"queued","output":""}))
        .collect();
    // Bound the whole program, not just individual outputs, so a large batch
    // leaves space for the next model request on small-context connections.
    let bytes = (gateway::input_limit(&s.dir)? / items.len()).clamp(128, 4096);
    let mut results = Vec::new();
    for group in reads.chunks(WIDTH) {
        if let Some(bot) = &run.bot {
            bot.current(s)?;
        }
        let offset = results.len();
        for step in &mut steps[offset..offset + group.len()] {
            step["state"] = json!("working");
        }
        let mut details = activity::details(call, "working");
        details["steps"] = json!(steps);
        emit(activity::event(&details, "")?)?;
        for result in parallel(s, task, run, group, true) {
            let i = results.len();
            let (state, text) = match result {
                Ok(text) => ("done", items[i].project(&text, bytes)),
                Err(e) => ("error", e),
            };
            steps[i]["state"] = json!(state);
            steps[i]["output"] = json!(text);
            results.push(json!({"index":i+1,"state":state,"output":text}));
        }
    }
    call["atd_steps"] = json!(steps);
    Ok(Value::Array(results).to_string())
}
