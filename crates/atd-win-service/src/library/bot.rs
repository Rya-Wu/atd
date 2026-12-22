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

const FILE: &str = "bot.json";
const LIMIT: usize = 512 * 1024;

pub(crate) fn list(s: &Store) -> Result<Vec<Bot>> {
    read(crate::config::home(&s.dir)?)
}

fn read(home: &Path) -> Result<Vec<Bot>> {
    use std::io::Read;
    let path = home.join(FILE);
    if !atd_win_contracts::config::exists(&path).map_err(error)? {
        return Ok(Vec::new());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(error)?
        .take((2 * LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(error)?;
    if bytes.len() > 2 * LIMIT {
        return Err("bot.json 超过 1 MiB".into());
    }
    let mut bots: Vec<Bot> =
        serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes))
            .map_err(|e| format!("bot.json 格式有误，{e}"))?;
    bots.sort_by(|a, b| a.name.cmp(&b.name));
    if bots.windows(2).any(|pair| pair[0].name == pair[1].name) {
        return Err("bot.json 中的 Bot 名称不能重复".into());
    }
    for bot in &mut bots {
        bot.model = bot.model.trim().to_owned();
        bot.validate()?;
    }
    Ok(bots)
}

pub(super) fn find(s: &Store, name: &str) -> Result<Option<Bot>> {
    Ok(list(s)?.into_iter().find(|b| b.name == name))
}

fn encode(bots: &[Bot]) -> Result<String> {
    let data = serde_json::to_string(bots).map_err(error)?;
    if data.len() > LIMIT {
        return Err("Bot library exceeds 512 KiB".into());
    }
    Ok(data)
}

fn save(home: &Path, bots: &[Bot], replace: bool) -> Result<()> {
    use std::io::Write;
    let mut temp = tempfile::NamedTempFile::new_in(home).map_err(error)?;
    let bytes = serde_json::to_vec_pretty(bots).map_err(error)?;
    if bytes.len() > 2 * LIMIT {
        return Err("bot.json 超过 1 MiB".into());
    }
    temp.write_all(&bytes).map_err(error)?;
    temp.as_file().sync_all().map_err(error)?;
    let path = home.join(FILE);
    if replace {
        temp.persist(path).map_err(error)?;
    } else {
        temp.persist_noclobber(path).map_err(error)?;
    }
    Ok(())
}

pub(crate) fn migrate(db: &rusqlite::Connection, home: &Path, library: bool) -> Result<()> {
    let existing = atd_win_contracts::config::exists(&home.join(FILE)).map_err(error)?;
    let mut bots = read(home)?;
    let original = bots.len();
    if library {
        let mut query = db
            .prepare("SELECT body FROM library WHERE kind='bot' ORDER BY name")
            .map_err(error)?;
        let mut rows = query.query([]).map_err(error)?;
        while let Some(row) = rows.next().map_err(error)? {
            let body: String = row.get(0).map_err(error)?;
            let bot: Bot = serde_json::from_str(&body).map_err(error)?;
            bot.validate()?;
            if let Err(i) = bots.binary_search_by(|b| b.name.cmp(&bot.name)) {
                bots.insert(i, bot);
            }
        }
    }
    if existing && bots.len() == original {
        return Ok(());
    }
    encode(&bots)?;
    save(home, &bots, existing)
}

pub(super) fn manage(s: &Store, command: &str) -> Result<String> {
    let (verb, rest) = split(command);
    let mut bots = list(s)?;
    match verb {
        "list" => return encode(&bots),
        "save" => {
            let mut bot: Bot = serde_json::from_str(rest).map_err(error)?;
            bot.model = bot.model.trim().to_owned();
            bot.validate()?;
            if !bot.mcp.is_empty() {
                let available = crate::tools::server_names(&s.dir)?;
                if bot.mcp.iter().any(|v| !available.contains(v)) {
                    return Err("请先移除已失效的 MCP 授权，或重新选择工具".into());
                }
            }
            bot.instructions(s)?;
            match bots.binary_search_by(|b| b.name.cmp(&bot.name)) {
                Ok(i) => bots[i] = bot,
                Err(i) => bots.insert(i, bot),
            }
        }
        "remove" => {
            super::flow::check_remove(s, rest)?;
            bots.retain(|bot| bot.name != rest);
        }
        _ => return Err("bot list | bot save JSON | bot remove NAME".into()),
    }
    let data = encode(&bots)?;
    save(crate::config::home(&s.dir)?, &bots, true)?;
    Ok(data)
}

impl Bot {
    fn validate(&self) -> Result<()> {
        if self.name.is_empty()
            || self.name.len() > 100
            || !self
                .name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
            || serde_json::to_vec(self).map_err(error)?.len() > 65536
        {
            return Err("Bot 名称或内容无效".into());
        }
        if self.model.len() > 256 || self.model.contains(char::is_control) {
            return Err("请检查 Bot 的限定模型 ID，留空跟随当前模型。".into());
        }
        if !self.avatar.is_empty()
            && !self
                .avatar
                .strip_prefix("data:image/jpeg;base64,")
                .is_some_and(|v| {
                    v.starts_with("/9j/")
                        && v.len() <= 24576
                        && v.len().is_multiple_of(4)
                        && v.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
                })
        {
            return Err("头像格式不正确，请重新选择图片。".into());
        }
        if self.prompt.trim().is_empty()
            || self.prompt.len() > 8192
            || self.prompt.contains('\0')
            || self.caps.iter().any(|c| {
                !matches!(
                    c.as_str(),
                    "files" | "image" | "tools" | "memory" | "shell" | "web" | "browser" | "agents"
                )
            })
            || self.mcp.len() > 64
            || [&self.keywords, &self.skills, &self.caps].iter().any(|v| {
                v.len() > 64
                    || v.iter()
                        .any(|x| x.trim().is_empty() || x.len() > 128 || x.contains('\0'))
            })
        {
            return Err("Invalid Bot definition".into());
        }
        Ok(())
    }

    pub(crate) fn instructions(&self, s: &Store) -> Result<String> {
        let mut instructions = self.prompt.clone();
        if self.skills.is_empty() {
            return Ok(instructions);
        }
        let catalog = skills::catalog(s)?;
        for skill in &self.skills {
            let installed = catalog
                .items
                .get(skill)
                .ok_or_else(|| format!("缺少已分配的技能 /{skill}，请检查 Bot 设置"))?;
            let content = skills::instructions(skill, installed)?;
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
    pub(crate) fn score(&self, lower: &str) -> usize {
        self.keywords
            .iter()
            .chain(&self.skills)
            .chain(std::iter::once(&self.name))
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
        self.unchanged(s)?;
        self.check(s)
    }
    pub fn unchanged(&self, s: &Store) -> Result<()> {
        let stored = find(s, &self.name)?.ok_or("Bot removed")?;
        if &stored != self {
            return Err("Bot changed. Review again.".into());
        }
        Ok(())
    }
    pub fn enables(&self, tool: &str) -> bool {
        match tool {
            name if matches!(name, "code_mode" | "code_wait" | "add_tool")
                || name.starts_with("custom_") =>
            {
                self.has("tools")
                    || self.has("shell")
                    || self.has("web")
                    || self.has("browser")
                    || !self.mcp.is_empty()
            }
            "generate_image" | "edit_image" => self.has("image"),
            "attach_image" => self.has("files") && self.has("image"),
            "remember" => self.has("memory"),
            "run_terminal" | "powershell" | "bash" => self.has("shell"),
            "web_search" => self.has("web"),
            "browser" => self.has("browser"),
            "spawn_agent" | "delegate" | "workflow" | "monitor" | "subagent_output"
            | "send_message" | "delete_subagent" => self.has("agents"),
            "create_document" | "piu_settings" | "botflow" | "delete_bot" | "manage_mcp"
            | "scheduled_task" => true,
            "mcp_call" | "mcp_tools" => !self.mcp.is_empty(),
            "batch_read" | "list_directory" | "office_file" | "edit_file" | "write_file"
            | "read_file" | "find_files" | "grep" | "todo_plan" | "read_tool_page" => {
                self.has("tools")
            }
            _ => false,
        }
    }
    pub fn authorize(&self, name: &str, args: &Value) -> Result<()> {
        if !self.enables(name)
            || name == "botflow" && args["action"] == "run" && !self.has("agents")
            || (matches!(name, "mcp_call" | "mcp_tools")
                && !crate::tools::mcp::authorized(&self.mcp, name, args))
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

pub fn route<'a>(s: &Store, text: &'a str) -> Result<(Option<Bot>, &'a str)> {
    let (bot, text) = if let Some(invocation) = text.trim_start().strip_prefix('@') {
        let (name, body) = split(invocation);
        let bot = find(s, name)?.ok_or_else(|| format!("找不到 Bot「{name}」，请重新选择。"))?;
        (Some(bot), body)
    } else {
        (None, text)
    };
    if let Some(bot) = &bot {
        bot.check(s)?
    }
    Ok((bot, text))
}
