use super::*;
use tools::reads::{CONCURRENCY, Read, parallel};

// A read program works even on gateways that return one function call
// per round. The filter is literal and runs before the per-item output limit.
pub(super) fn schema(schemas: &[Value], policy: catalog::Policy) -> Value {
    let names: Vec<_> = schemas
        .iter()
        .filter_map(|s| s["function"]["name"].as_str())
        .filter(|n| {
            (*n != "web_search" || policy.permits("web_search"))
                && matches!(
                    *n,
                    "find_files"
                        | "grep"
                        | "read_file"
                        | "list_directory"
                        | "web_search"
                        | "read_tool_page"
                )
        })
        .collect();
    json!({"type":"function","function":{
        "name":"batch_read",
        "description":"Submit all known reads in one call. Runs in parallel, shares scans and returns results in order. read_file: path, optional start_line/end_line. grep: query, optional path, regex and context_lines (0–8 around hits). filter keeps literal lines; limit caps lines. list_directory: only path . unless fully authorized. No skill URLs or items requiring approval.",
        "parameters":{"type":"object","required":["calls"],"additionalProperties":false,"properties":{
            "calls":{"type":"array","minItems":1,"items":{
                "type":"object","required":["tool"],"additionalProperties":false,"properties":{
                    "tool":{"type":"string","enum":names},
                    "path":{"type":"string"},"query":{"type":"string"},
                    "regex":{"type":"boolean"},"context_lines":{"type":"integer","minimum":0,"maximum":8},
                    "id":{"type":"string"},"page":{"type":"integer","minimum":0},
                    "start_line":{"type":"integer","minimum":1},"end_line":{"type":"integer","minimum":1},
                    "filter":{"type":"string"},"limit":{"type":"integer","minimum":1,"maximum":400}
                }
            }}
        }}
    }})
}

fn prepare(s: &Store, run: &Run, schemas: &[Value], name: &str, args: Value) -> Result<Read> {
    if !matches!(
        name,
        "read_file" | "find_files" | "grep" | "read_tool_page" | "list_directory" | "web_search"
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
    Ok(Read {
        name: name.into(),
        args,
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
    for call in run.calls.iter().take(CONCURRENCY) {
        let (name, args) = arguments(call)?;
        let Ok(read) = prepare(s, run, schemas, name, args) else {
            break;
        };
        reads.push(read);
    }
    if reads.len() < 2 {
        return Ok(false);
    }
    run.save(s, task, op, "running")?;
    for call in run.calls.iter().take(reads.len()) {
        activity::stage(call, "working", "执行中", emit)?;
    }
    let results = parallel(&s.dir, run.scope.root.as_deref(), task.get(), &reads, false);
    let calls = run.calls.drain(..reads.len()).collect::<Vec<_>>();
    let tx = s.write_tx()?;
    let mut records = review::Records::default();
    for (call, result) in calls.into_iter().zip(results) {
        records.append(run, &call, result)?;
    }
    let events = records.save(s, task, op)?;
    s.status(op, "active")?;
    run.save(s, task, op, "running")?;
    tx.commit().map_err(error)?;
    for event in events {
        emit(event)?;
    }
    Ok(true)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    tool: String,
    path: Option<String>,
    query: Option<String>,
    regex: Option<bool>,
    context_lines: Option<usize>,
    id: Option<String>,
    page: Option<usize>,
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
            "read_tool_page" => {
                args["id"] = json!(self.id.as_ref().ok_or("缺少 id")?);
                args["page"] = json!(self.page.ok_or("缺少 page")?);
            }
            "list_directory" => args["path"] = json!(self.path.as_ref().ok_or("缺少 path")?),
            "find_files" | "grep" | "web_search" => {
                args["query"] = json!(self.query.as_ref().ok_or("缺少 query")?);
                if self.tool == "grep" {
                    if let Some(path) = &self.path {
                        args["path"] = json!(path);
                    }
                    if let Some(regex) = self.regex {
                        args["regex"] = json!(regex);
                    }
                    if let Some(context) = self.context_lines {
                        args["context_lines"] = json!(context);
                    }
                }
            }
            _ => return Err("批处理只支持已授权的读取和搜索".into()),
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
    if items.is_empty() {
        return Err("批处理至少需要一个操作".into());
    }
    let reads = items
        .iter()
        .map(|item| prepare(s, run, schemas, &item.tool, item.args()?))
        .collect::<Result<Vec<_>>>()?;
    let mut steps: Vec<_> = reads
        .iter()
        .map(|r| json!({"name":r.name,"input":r.args.to_string(),"state":"working","output":""}))
        .collect();
    // Bound the whole program, not just individual outputs, so a large batch
    // leaves space for the next model request on small-context connections.
    let bytes = (gateway::input_limit(&s.dir)? / items.len()).clamp(128, 4096);
    if let Some(bot) = &run.bot {
        bot.current(s)?;
    }
    let mut details = activity::details(call, "working");
    details["steps"] = json!(steps);
    emit(activity::event(&details, "")?)?;
    let outputs = reads
        .chunks(CONCURRENCY)
        .flat_map(|group| parallel(&s.dir, run.scope.root.as_deref(), task.get(), group, true));
    let mut results = Vec::new();
    for (i, result) in outputs.enumerate() {
        let (state, text) = match result {
            Ok(text) => ("done", items[i].project(&text, bytes)),
            Err(e) => ("error", e),
        };
        steps[i]["state"] = json!(state);
        steps[i]["output"] = json!(text);
        results.push(json!({"index":i+1,"state":state,"output":text}));
    }
    call["atd_steps"] = json!(steps);
    Ok(Value::Array(results).to_string())
}
