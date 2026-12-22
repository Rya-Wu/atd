//! User-installed Piu tools reuse the Code Mode broker. Only metadata goes
//! into the model catalogue. Script source is saved locally and never run on install.
use super::*;
use std::collections::BTreeSet;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    name: String,
    description: String,
    parameters: Vec<Parameter>,
    uses: Vec<String>,
    code: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Parameter {
    name: String,
    description: String,
    #[serde(rename = "type")]
    kind: String,
}

const TYPES: [&str; 5] = ["string", "number", "boolean", "object", "array"];

// Only the user's instruction (or latest steer) is eligible. Never scan
// expanded commands, pasted materials, the conversation or tool output.
pub(in crate::engine) fn requested(instruction: &str) -> bool {
    let text = instruction.trim().to_ascii_lowercase();
    if text.starts_with('/') {
        return false;
    }
    // Match the requested addition and its object together. "Use a Piu
    // tool to add a task" and "load an existing tool" are ordinary requests.
    text.split(['。', '！', '？', '\n', ';', '；'])
        .any(|sentence| {
            let has = |terms: &[&str]| terms.iter().any(|term| sentence.contains(term));
            let target = has(&[
                "piu",
                "给你",
                "给助手",
                "以后你",
                "自定义工具",
                "custom tool",
                "add_tool",
                "addtool",
                "可复用工具",
                "reusable tool",
                "做成工具",
                "封装成工具",
                "保存为工具",
                "做成一个工具",
                "save as a tool",
            ]);
            if !target
                || has(&[
                    "只解释",
                    "仅说明",
                    "如何",
                    "怎么",
                    "是否",
                    "how to ",
                    "how do ",
                    "explain ",
                ])
            {
                return false;
            }
            const ACTIONS: &[&str] = &[
                "新增",
                "添加",
                "增加",
                "新建",
                "创建",
                "做成",
                "封装成",
                "保存为",
                "注册",
                "扩展",
                "加一个",
                "加个",
                "加上",
                "加入",
                "学会",
                "add ",
                "create ",
                "register ",
                "save as ",
                "build a ",
                "extend piu",
                "teach piu",
            ];
            ACTIONS.iter().any(|action| {
                let Some((before, after)) = sentence.split_once(action) else {
                    return false;
                };
                if [
                    "不要",
                    "无需",
                    "不用",
                    "不需要",
                    "禁止",
                    "别给",
                    "先别",
                    "do not ",
                    "don't ",
                ]
                .iter()
                .any(|term| before.contains(term))
                {
                    return false;
                }
                matches!(*action, "学会" | "teach piu" | "extend piu")
                    || ["工具", "能力", "功能", "tool", "capability", "feature"]
                        .iter()
                        .any(|noun| after.contains(noun))
                    || before.contains("add_tool") && !has(&["加载", "load "])
            })
        })
}

fn registration(schemas: &[Value]) -> Value {
    let names = catalogue::names(schemas).collect::<Vec<_>>();
    let uses = if names.is_empty() {
        json!({"type":"array","maxItems":0,"items":{"type":"string"}})
    } else {
        json!({"type":"array","uniqueItems":true,"items":{"type":"string","enum":names}})
    };
    json!({"type":"function","function":{
        "name":"add_tool",
        "description":concat!(
            "Only when the user explicitly asks to add a new reusable capability to Piu. ",
            "Never use to load built-ins, complete a one-off task or bypass permissions. ",
            "Install a new local custom_NAME tool for future conversations. It will not run now. ",
            "Describe its purpose and required parameters. code is an async JavaScript function body ",
            "using input.PARAM and return. Declare only needed dependencies in uses, or [] for pure computation. ",
            "await tools.NAME(args) returns text. No Node, network or filesystem APIs, secrets or stored user data. ",
            "No overwrite. Use piu_settings area=tool to list, inspect or remove installed tools."
        ),
        "parameters":{"type":"object","required":["name","description","parameters","uses","code"],
            "additionalProperties":false,"properties":{
                "name":{"type":"string","pattern":"^custom_[a-z][a-z0-9_]{0,56}$"},
                "description":{"type":"string","maxLength":512},
                "parameters":{"type":"array","maxItems":16,"items":{"type":"object",
                    "required":["name","description","type"],"additionalProperties":false,
                    "properties":{"name":{"type":"string","pattern":"^[a-z][a-z0-9_]{0,63}$"},
                        "description":{"type":"string","maxLength":512},"type":{"type":"string","enum":TYPES}}}},
                "uses":uses,
                "code":{"type":"string","maxLength":32768}
            }}
    }})
}

fn identifier(name: &str) -> bool {
    name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn label(text: &str) -> bool {
    !text.trim().is_empty() && text.chars().count() <= 512 && !text.contains(char::is_control)
}

impl Definition {
    fn validate(&self) -> Result<()> {
        if !identifier(&self.name)
            || !self.name.strip_prefix("custom_").is_some_and(identifier)
            || !label(&self.description)
            || self.code.trim().is_empty()
            || self.code.len() > 32768
            || self.code.contains('\0')
        {
            return Err("请提供 custom_ 开头的工具名、单行用途和不超过 32 KiB 的函数体".into());
        }
        let mut seen = BTreeSet::new();
        if self.parameters.len() > 16
            || self.parameters.iter().any(|p| {
                !identifier(&p.name)
                    || !label(&p.description)
                    || !TYPES.contains(&p.kind.as_str())
                    || !seen.insert(&p.name)
            })
        {
            return Err("工具参数无效，最多支持 16 个不重名的参数".into());
        }
        if self.uses.iter().any(|name| !catalogue::exposed(name))
            || self.uses.iter().collect::<BTreeSet<_>>().len() != self.uses.len()
        {
            return Err("只能声明不重复的 Code Mode 工具依赖".into());
        }
        Ok(())
    }

    fn available(&self, schemas: &[Value]) -> bool {
        self.uses
            .iter()
            .all(|name| catalogue::names(schemas).any(|n| n == name))
    }

    fn schema(&self) -> Value {
        let mut fields = json!({});
        let mut required = vec![];
        for p in &self.parameters {
            let mut field = json!({"type":p.kind,"description":p.description});
            if p.kind == "array" {
                field["items"] = json!({});
            }
            fields[&p.name] = field;
            required.push(&p.name);
        }
        json!({"type":"function","function":{"name":self.name,
            "description":format!("User-installed Piu tool. Call alone. {}",self.description),
            "parameters":{"type":"object","properties":fields,"required":required,"additionalProperties":false}
        }})
    }

    fn accepts(&self, args: &Value) -> bool {
        args.as_object().is_some_and(|args| {
            args.len() == self.parameters.len()
                && self.parameters.iter().all(|p| {
                    args.get(&p.name).is_some_and(|v| match p.kind.as_str() {
                        "string" => v.is_string(),
                        "number" => v.is_number(),
                        "boolean" => v.is_boolean(),
                        "object" => v.is_object(),
                        "array" => v.is_array(),
                        _ => false,
                    })
                })
        })
    }
}

pub(in crate::engine) fn advertise(s: &Store, run: &Run, schemas: &mut Vec<Value>) -> Result<()> {
    if run.code.cell.is_some() {
        return Ok(());
    }
    if requested(&run.work.request_text) {
        schemas.insert(0, registration(schemas));
    }
    let mut stmt =
        s.db.prepare("SELECT name,body FROM library WHERE kind='tool' ORDER BY name")
            .map_err(error)?;
    let mut rows = stmt.query([]).map_err(error)?;
    while let Some(row) = rows.next().map_err(error)? {
        let name: String = row.get(0).map_err(error)?;
        let raw: String = row.get(1).map_err(error)?;
        if let Ok(tool) = serde_json::from_str::<Definition>(&raw)
            && tool.name == name
            && tool.validate().is_ok()
            && tool.available(schemas)
        {
            schemas.push(tool.schema());
        }
    }
    Ok(())
}

fn proposal(s: &Store, task: Id, run: &Run, args: &Value) -> Result<Definition> {
    if !requested(&run.work.request_text) {
        return Err("只有用户明确要求为 Piu 新增可复用能力时才能注册工具".into());
    }
    let tool: Definition = serde_json::from_value(args.clone()).map_err(error)?;
    tool.validate()?;
    if library::get(s, "tool", &tool.name)?.is_some() {
        return Err("该工具已存在，不能覆盖".into());
    }
    let schemas = runner::schemas(s, task, run)?;
    if !schemas.iter().any(|v| v["function"]["name"] == "add_tool") || !tool.available(&schemas) {
        return Err("当前没有注册权限或所需工具不可用".into());
    }
    Ok(tool)
}

pub(in crate::engine) fn preview(s: &Store, task: Id, run: &Run, args: &Value) -> Result<String> {
    let tool = proposal(s, task, run, args)?;
    Ok(format!(
        "为 Piu 新增工具 {}\n保存在本机，后续对话可调用。保存时不运行。\n{}\n参数：{}\n依赖：{}\n\n{}",
        tool.name,
        tool.description,
        serde_json::to_string(&tool.parameters).map_err(error)?,
        tool.uses.join(", "),
        tool.code
    ))
}

pub(in crate::engine) fn install(
    s: &Store,
    task: Id,
    run: &Run,
    args: &Value,
    approved: &str,
) -> Result<String> {
    if preview(s, task, run, args)? != approved {
        return Err("工具定义已变化，请重新确认".into());
    }
    let packet =
        Vm::new()?.exchange(json!({"code":args["code"],"check":true,"names":[]}).to_string())?;
    if let Some(reason) = packet.error {
        return Err(format!("函数体无法编译，未保存：{reason}"));
    }
    let name = args["name"].as_str().ok_or("缺少工具名")?;
    let inserted = s.db.execute(
        "INSERT INTO library(kind,name,body) VALUES('tool',?,?) ON CONFLICT(kind,name) DO NOTHING",
        params![name,args.to_string()],
    ).map_err(error)?;
    if inserted == 0 {
        return Err("该工具已存在，不能覆盖".into());
    }
    Ok(format!("已新增 {name}，后续对话可用。尚未运行。"))
}

impl State {
    pub(in crate::engine) fn start_custom(
        &mut self,
        s: &Store,
        call: &Value,
        schemas: &[Value],
        namespace: &str,
    ) -> Result<bool> {
        let (name, args) = arguments(call)?;
        let raw = library::get(s, "tool", name)?.ok_or("工具已移除")?;
        let tool: Definition = serde_json::from_str(&raw).map_err(error)?;
        tool.validate()?;
        if name != tool.name || !tool.available(schemas) || !tool.accepts(&args) {
            return Err("自定义工具参数或依赖无效".into());
        }
        self.begin(call, namespace, tool.code, tool.uses, Some(args))
    }
}
