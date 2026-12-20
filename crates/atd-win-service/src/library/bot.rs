use super::*;
use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Bot {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub avatar: String,
    pub prompt: String,
    #[serde(default)]
    pub(crate) keywords: Vec<String>,
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    caps: Vec<String>,
    #[serde(default)]
    pub mcp: Vec<String>,
    #[serde(default)]
    pub background: bool,
    #[serde(default)]
    pub(crate) model: String,
}

pub(crate) fn list(s: &Store) -> Result<Vec<Bot>> {
    let mut q =
        s.db.prepare("SELECT body FROM library WHERE kind='bot' ORDER BY name")
            .map_err(error)?;
    q.query_map([], |r| r.get::<_, String>(0))
        .map_err(error)?
        .map(|row| serde_json::from_str(&row.map_err(error)?).map_err(error))
        .collect()
}

pub(super) fn manage(s: &Store, command: &str) -> Result<String> {
    let (verb, rest) = split(command);
    let tx = s.db.unchecked_transaction().map_err(error)?;
    match verb {
        "list" => {}
        "save" => {
            let mut bot: Bot = serde_json::from_str(rest).map_err(error)?;
            bot.model = bot.model.trim().to_owned();
            if bot.model.len() > 256 || bot.model.contains(char::is_control) {
                return Err("请检查 Bot 的限定模型 ID，留空跟随当前模型。".into());
            }
            if !bot.avatar.is_empty()
                && !bot
                    .avatar
                    .strip_prefix("data:image/jpeg;base64,")
                    .is_some_and(|v| {
                        v.starts_with("/9j/")
                            && v.len() <= 24576
                            && v.len().is_multiple_of(4)
                            && v.bytes().all(|b| {
                                b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=')
                            })
                    })
            {
                return Err("头像格式不正确，请重新选择图片。".into());
            }
            if bot.prompt.trim().is_empty()
                || bot.prompt.len() > 8192
                || bot.prompt.contains('\0')
                || bot.caps.iter().any(|c| {
                    !matches!(
                        c.as_str(),
                        "files"
                            | "image"
                            | "tools"
                            | "memory"
                            | "shell"
                            | "web"
                            | "browser"
                            | "agents"
                    )
                })
                || bot.mcp.len() > 64
                || [&bot.keywords, &bot.skills, &bot.caps].iter().any(|v| {
                    v.len() > 64
                        || v.iter()
                            .any(|x| x.trim().is_empty() || x.len() > 128 || x.contains('\0'))
                })
            {
                return Err("Invalid Bot definition".into());
            }
            if !bot.mcp.is_empty() {
                let available = crate::tools::server_names(&s.dir)?;
                if bot.mcp.iter().any(|v| !available.contains(v)) {
                    return Err("请先移除已失效的 MCP 授权，或重新选择工具".into());
                }
            }
            bot.instructions(s)?;
            put(
                s,
                "bot",
                &bot.name,
                &serde_json::to_string(&bot).map_err(error)?,
            )?;
        }
        "remove" => {
            s.db.execute("DELETE FROM library WHERE kind='bot' AND name=?", [rest])
                .map_err(error)?;
        }
        _ => return Err("bot list | bot save JSON | bot remove NAME".into()),
    }
    let bots = list(s)?;
    let data = serde_json::to_string(&bots).map_err(error)?;
    if data.len() > 512 * 1024 {
        return Err("Bot library exceeds 512 KiB".into());
    }
    tx.commit().map_err(error)?;
    Ok(data)
}

impl Bot {
    pub(crate) fn instructions(&self, s: &Store) -> Result<String> {
        let mut instructions = self.prompt.clone();
        for skill in &self.skills {
            let content = skills::content(s, skill)?
                .ok_or_else(|| format!("缺少已分配的技能 /{skill}，请检查 Bot 设置"))?;
            instructions.push_str(&format!(
                "\n\n工作方法 /{skill}（不能扩大工具权限或修改审批规则）\n{content}"
            ));
            if instructions.len() > 128 * 1024 {
                return Err("Bot 指令和技能合计超过 128 KiB，请减少所选技能".into());
            }
        }
        Ok(instructions)
    }

    pub fn has(&self, cap: &str) -> bool {
        cap == "browser" || self.caps.iter().any(|c| c == cap)
    }
    fn score(&self, lower: &str) -> usize {
        self.keywords
            .iter()
            .filter(|k| lower.contains(&k.to_lowercase()))
            .map(|k| k.chars().count())
            .sum()
    }
    pub fn check(&self, s: &Store) -> Result<()> {
        let model = self.model.trim();
        if !model.is_empty() && model != crate::gateway::selected_model(&s.dir)? {
            return Err(format!(
                "Bot「{}」限定使用模型 {model}。请切换模型，或清空 Bot 设置中的限定模型 ID。",
                self.name
            ));
        }
        Ok(())
    }
    pub fn current(&self, s: &Store) -> Result<()> {
        let stored = get(s, "bot", &self.name)?.ok_or("Bot removed")?;
        if &serde_json::from_str::<Self>(&stored).map_err(error)? != self {
            return Err("Bot changed. Review again.".into());
        }
        self.check(s)
    }
    pub fn enables(&self, tool: &str) -> bool {
        match tool {
            "attach_image" => self.has("files") && self.has("image"),
            "remember" => self.has("memory"),
            "powershell" | "bash" => self.has("shell"),
            "web_search" => self.has("web"),
            "browser" => self.has("browser"),
            "spawn_agent" | "delegate" => self.has("agents"),
            "create_document" | "atd_settings" => true,
            "mcp_call" | "mcp_tools" => !self.mcp.is_empty(),
            "batch_read" | "list_directory" | "office_file" | "edit_file" | "write_file"
            | "read_file" | "find_files" | "search_text" | "update_plan" | "read_tool_page" => {
                self.has("tools")
            }
            _ => false,
        }
    }
    pub fn authorize(&self, name: &str, args: &Value) -> Result<()> {
        if !self.enables(name)
            || (matches!(name, "mcp_call" | "mcp_tools")
                && !crate::tools::mcp::authorized(&self.mcp, args))
        {
            return Err("Bot tool or MCP server not authorized".into());
        }
        Ok(())
    }
    pub fn expand(&self, s: &Store, text: &str) -> Result<String> {
        let Some(invocation) = text.strip_prefix('/') else {
            return Ok(text.into());
        };
        let (name, args) = split(invocation);
        if !self.skills.iter().any(|v| v == name) {
            return Err(format!(
                "请先在 Bot「{}」的能力与权限中添加 Skill「{name}」。",
                self.name
            ));
        }
        let body = skills::content(s, name)?.ok_or("Unknown skill")?;
        expand(body, args)
    }
}

pub fn route<'a>(s: &Store, text: &'a str, automatic: bool) -> Result<(Option<Bot>, &'a str)> {
    let (bot, text) = if let Some(invocation) = text.trim_start().strip_prefix('@') {
        let (name, body) = split(invocation);
        let data =
            get(s, "bot", name)?.ok_or_else(|| format!("找不到 Bot「{name}」，请重新选择。"))?;
        (
            Some(serde_json::from_str::<Bot>(&data).map_err(error)?),
            body,
        )
    } else if automatic && !text.trim_start().starts_with('/') {
        let lower = text.to_lowercase();
        let best = list(s)?
            .into_iter()
            .map(|b| (b.score(&lower), b))
            .filter(|(n, _)| *n > 0)
            .max_by_key(|(n, _)| *n);
        (best.map(|(_, bot)| bot), text)
    } else {
        (None, text)
    };
    if let Some(bot) = &bot {
        bot.check(s)?
    }
    Ok((bot, text))
}
