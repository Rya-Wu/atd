use super::*;
mod connections;
pub(super) use connections::{changed, finish_change, prepare_direct};
mod mcp;
use mcp::normalize_mcp;
pub(super) use mcp::starts_stdio;
use sha2::{Digest, Sha256};

mod schema;
pub(super) use schema::{handles, normalize, schema, specialized};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    area: String,
    action: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    data: serde_json::Map<String, Value>,
}
impl Request {
    fn parse(args: &Value) -> Result<Self> {
        let mut input = args.clone();
        if input["area"] == "mcp" {
            normalize_mcp(&mut input)?;
        }
        let mut r: Self = serde_json::from_value(input).map_err(error)?;
        let area = r.area.as_str();
        let action = r.action.as_str();
        if area == "bot"
            && action == "save"
            && let Some(name) = r.data.remove("name")
            && name.as_str() != Some(r.name.as_str())
        {
            return Err("Bot 名称冲突，请只在顶层提供 name".into());
        }
        if r.name.trim() != r.name
            || r.name.chars().any(char::is_control)
            || r.name.len() > 128
            || r.name.is_empty()
                && action != "list"
                && !matches!(
                    (area, action),
                    ("automation", "save") | ("mcp", "probe") | ("skill", "preview")
                )
        {
            return Err(if area == "mcp" {
                "请在顶层 name 指定 MCP 服务名称，连接参数放在 data"
            } else {
                "请指定有效名称"
            }
            .into());
        }
        let allowed: &[&str] = match (area, action) {
            (
                "bot" | "command" | "skill" | "model" | "automation" | "mcp" | "tool",
                "list" | "remove",
            )
            | ("bot" | "skill" | "command" | "automation" | "mcp" | "tool", "get")
            | ("model", "probe" | "select")
            | ("automation", "pause") => &[],
            ("bot", "save") => &[
                "prompt",
                "keywords",
                "skills",
                "caps",
                "mcp",
                "background",
                "model",
            ],
            ("skill", "save") => &["description", "body"],
            ("skill", "preview") => &["path"],
            ("skill", "import") => &["path", "digest", "description", "body"],
            ("command", "save") => &["body"],
            ("mcp", "probe") => &["transport", "url", "command", "args", "cwd"],
            ("mcp", "save") => &["transport", "url", "command", "args", "cwd", "tools"],
            ("mcp", "toggle") => &["enabled"],
            ("model", "save") => &[
                "base_url",
                "model",
                "context_limit",
                "max_tokens",
                "image_model",
                "vision_model",
                "tool_model",
                "agent_model",
            ],
            ("automation", "save") => &["kind", "param", "prompt", "bot"],
            _ => return Err("不支持此配置操作".into()),
        };
        if r.data.keys().any(|k| !allowed.contains(&k.as_str()))
            || action == "save" && r.data.is_empty()
        {
            return Err(format!(
                "请检查 data，仅可使用 {}，不要提供密钥",
                allowed.join(", ")
            ));
        }
        if area == "mcp" && action == "save" && !r.data.get("tools").is_some_and(Value::is_array) {
            return Err("请先 probe，再把原连接参数和返回的 tools 一起放入 data".into());
        }
        Ok(r)
    }
    fn value(&self, key: &str) -> Result<&str> {
        self.data
            .get(key)
            .and_then(Value::as_str)
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| format!("缺少 {key}"))
    }
}
fn parse(raw: String) -> Result<Value> {
    serde_json::from_str(&raw).map_err(error)
}
fn state(s: &Store, r: &Request) -> Result<Value> {
    match r.area.as_str() {
        "model" => connections::profiles(s),
        "mcp" => parse(tools::mcp::manage(s, "list")?),
        "automation" => connections::rules(s),
        kind if r.action == "list" => Ok(json!(library::names(s, kind)?)),
        kind => Ok(json!(library::get(s, kind, &r.name)?)),
    }
}
pub(super) fn preview(s: &Store, args: &Value) -> Result<String> {
    prepare(s, &Request::parse(args)?).map(|(preview, _)| preview)
}

fn prepare(s: &Store, r: &Request) -> Result<(String, Option<tools::mcp::Prepared>)> {
    let launch = if r.area == "mcp" && matches!(r.action.as_str(), "probe" | "save") {
        tools::mcp::prepare_model(&s.dir, &Value::Object(r.data.clone()))?
    } else {
        None
    };
    let snapshot = state(s, r)?;
    let binding = Sha256::digest(snapshot.to_string());
    let area = match r.area.as_str() {
        "skill" => "技能",
        "tool" => "自定义工具",
        "bot" => "Bot",
        "command" => "快捷指令",
        "mcp" => "MCP 服务",
        "model" => "模型连接",
        _ => "自动化任务",
    };
    let verb = match r.action.as_str() {
        "list" | "get" => "读取并提供给当前模型",
        "save" => "保存或覆盖",
        "preview" => "读取技能文件清单与 SKILL.md 并提供给模型",
        "import" => "导入技能及附带文件",
        "toggle" => "更改启用状态",
        "probe" if launch.is_some() => "启动并检测",
        "probe" => "联网检测",
        "select" => "切换至",
        "pause" => "暂停",
        _ => "删除",
    };
    let mut fields = serde_json::to_string_pretty(&r.data).map_err(error)?;
    if r.area == "model" && matches!(r.action.as_str(), "select" | "probe" | "save") {
        let current = &snapshot["profiles"][&r.name];
        let url = r.data.get("base_url").unwrap_or(&current["base_url"]);
        fields.push_str(&format!("\n检测目标 {url}"));
        if r.action != "probe" {
            fields.push_str("\n检测成功后将切换默认连接，本轮对话结束。");
        }
    }
    if r.area == "automation" && r.action == "save" {
        fields.push_str("\n启用后将自动执行并替换同一类型的任务。");
    }
    if r.area == "bot" && r.action == "get" && snapshot.is_null() {
        return Err("未找到 Bot".into());
    }
    if matches!(r.action.as_str(), "preview" | "import") {
        let path = Path::new(r.value("path")?);
        if !matches!(path.components().next(),Some(std::path::Component::Prefix(prefix)) if matches!(prefix.kind(),std::path::Prefix::Disk(_)))
            || !path.is_absolute()
            || r.value("path")?[2..].contains(':')
        {
            return Err("请提供本机技能文件夹或 ZIP 的绝对路径".into());
        }
    }
    if let Some(local) = &launch {
        fields.push_str(&format!(
            "\n{}\n将以当前账户权限启动本地程序，可访问文件和网络。",
            local.preview()
        ));
    }
    let msg = format!("{verb} {area} {}\n{fields}\n配置校验 {binding:x}", r.name);
    if msg.len() > 60000 {
        return Err("配置内容过长，请在设置中操作".into());
    }
    Ok((msg, launch))
}

pub(super) fn execute(
    s: &Store,
    task: Id,
    op: Id,
    args: &Value,
    approved: &str,
    emit: &mut Sink<'_>,
) -> Result<String> {
    let r = Request::parse(args)?;
    // Chat turns share active.lock. Serialize their configuration commits only,
    // releasing the writer before the next model request.
    let _guard = if !matches!(r.action.as_str(), "get" | "list" | "preview") {
        let lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .read(true)
            .open(s.dir.join("settings-write.lock"))
            .map_err(error)?;
        lock.try_lock()
            .map_err(|_| "另一会话正在修改设置，请稍后重试")?;
        Some(lock)
    } else {
        None
    };
    let (current, launch) = prepare(s, &r)?;
    if current != approved {
        return Err("配置已变更，请重新确认".into());
    }
    let area = r.area.as_str();
    let action = r.action.as_str();
    let name = &r.name;
    if action == "list" || (action == "get" && matches!(area, "automation" | "mcp")) {
        let all = state(s, &r)?;
        if action == "list" {
            return Ok(all.to_string());
        }
        let (rows, key) = if area == "mcp" {
            (&all["servers"], "name")
        } else {
            (&all, "id")
        };
        return rows
            .as_array()
            .and_then(|items| items.iter().find(|item| item[key] == *name))
            .map(Value::to_string)
            .ok_or_else(|| "找不到指定配置".into());
    }
    if matches!(area, "skill" | "bot" | "command" | "tool")
        && action == "remove"
        && library::get(s, area, name)?.is_none()
    {
        return Err("未找到此项".into());
    }
    let result = match (area, action) {
        ("bot", "get" | "save") => {
            let mut b = library::get(s, "bot", name)?
                .map(parse)
                .transpose()?
                .unwrap_or_else(|| json!({"name":name}));
            if action == "get" {
                b.as_object_mut().ok_or("Bot 数据无效")?.remove("avatar");
                return Ok(b.to_string());
            }
            b.as_object_mut()
                .ok_or("Bot 数据无效")?
                .extend(r.data.clone());
            library::manage(s, &format!("bot save {b}"))?;
            "已保存 Bot".to_owned()
        }
        ("skill" | "command" | "tool", "get") => {
            return library::get(s, area, name)?.ok_or("未找到此项".into());
        }
        ("command", "save") => {
            if matches!(
                name.as_str(),
                "new" | "compact" | "skills" | "swarm" | "goal" | "ocr" | "translate"
            ) {
                return Err("此名称由内置指令使用".into());
            }
            for kind in ["skill", "plugin", "app"] {
                if library::get(s, kind, name)?.is_some() {
                    return Err("名称已使用".into());
                }
            }
            library::put(s, "command", name, r.value("body")?)?
        }
        ("command" | "tool", "remove") => {
            s.db.execute(
                "DELETE FROM library WHERE kind=? AND name=?",
                params![area, name],
            )
            .map_err(error)?;
            if area == "tool" {
                "已移除自定义工具".into()
            } else {
                "已移除快捷指令".into()
            }
        }
        ("skill", "preview") => {
            return library::manage(s, &format!("skill preview {}", r.value("path")?));
        }
        ("skill", "import") => {
            let reviewed = if r.data.contains_key("description") || r.data.contains_key("body") {
                Some((r.value("description")?, r.value("body")?))
            } else {
                None
            };
            library::skills::import(s, r.value("path")?, name, r.value("digest")?, reviewed)?
        }
        ("skill", "save") => {
            library::skills::author(s, name, r.value("description")?, r.value("body")?)?
        }
        ("skill" | "bot", "remove") => {
            library::manage(s, &format!("{area} remove {name}"))?;
            "已移除".into()
        }
        ("mcp", _) => {
            let mut data = Value::Object(r.data.clone());
            data["name"] = json!(name);
            let output = tools::mcp::manage_prepared(s, &format!("{action} {data}"), launch)?;
            if action == "probe" {
                return Ok(parse(output)?["preview"].to_string());
            }
            emit(Event::Servers {
                names: tools::server_names(&s.dir).ok(),
            })?;
            "MCP 已更新".into()
        }
        ("automation", _) => connections::automate(s, task, op, &r)?,
        ("model", _) => connections::model(s, &r)?,
        _ => return Err("不支持此操作".into()),
    };
    if matches!(area, "skill" | "command") {
        context::skills(s, emit)?
    }
    if matches!(area, "bot" | "model" | "automation") {
        emit(Event::Workspace {
            entries: s.history()?,
            json: gateway::settings(&s.dir)?,
            bots: library::manage(s, "bot list")?,
            flows: library::flow::list(s)?,
        })?;
    }
    Ok(result)
}
