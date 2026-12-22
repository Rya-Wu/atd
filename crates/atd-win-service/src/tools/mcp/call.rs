use super::{Mcp, Result, Settings, arg, launch::Launch, process, stdio};
use serde_json::{Value, json};
use std::path::Path;

const SEARCH_URL: &str = "https://mcp.exa.ai/mcp";

pub(in crate::tools) fn search_enabled(dir: &Path) -> Result<bool> {
    if !crate::gateway::connectors::public_tool_allowed(dir, SEARCH_URL)? {
        return Ok(false);
    }
    let settings = Settings::open(dir)?;
    Ok(!settings
        .remote
        .iter()
        .any(|(name, remote)| remote.url == SEARCH_URL && settings.disabled.contains(name)))
}

enum Transport {
    Http(String),
    Stdio(Box<process::Plan>),
}

pub(in crate::tools) struct Call {
    transport: Transport,
    tool: String,
    arguments: Value,
}

impl Call {
    pub(in crate::tools) fn preview(&self) -> String {
        let target = match &self.transport {
            Transport::Http(url) => url,
            Transport::Stdio(plan) => &plan.preview,
        };
        format!(
            "MCP · {}\n工具 {}\n向该服务发送以下参数，可能产生外部影响。\n{}",
            target, self.tool, self.arguments
        )
    }

    pub(in crate::tools) fn run(self, dir: &Path, task: u64) -> Result<String> {
        let request = json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
            "params":{"name":self.tool,"arguments":self.arguments}});
        let result = match self.transport {
            Transport::Http(url) => Mcp::connect(&url)?.send(request)?,
            Transport::Stdio(plan) => stdio::run(*plan, move |send| send(request))?,
        };
        let output = crate::tools::pages::spill(dir, task, result.to_string())?;
        // A protocol-level tool error is a known result. Preserve it for
        // the model instead of treating it as a lost reply to a mutation.
        if result["isError"] == true {
            Ok(format!("{}{output}", super::TOOL_ERROR))
        } else {
            Ok(output)
        }
    }
}

pub(in crate::tools) fn call(
    dir: &Path,
    root: Option<&Path>,
    operation: &str,
    args: &Value,
) -> Result<Option<Call>> {
    if operation == "web_search" {
        if !search_enabled(dir)? {
            return Err("当前连接或组织策略未允许公网搜索".into());
        }
        let query = arg(args, "query")?.trim();
        if query.is_empty() || query.chars().count() > 512 || query.chars().any(char::is_control) {
            return Err("搜索内容应为 1 到 512 个字符的单行文本".into());
        }
        return Ok(Some(Call {
            transport: Transport::Http(SEARCH_URL.into()),
            tool: "web_search_exa".into(),
            arguments: json!({"query":query,"numResults":5}),
        }));
    }
    if operation != "mcp_call" {
        return Ok(None);
    }
    let name = arg(args, "server")?;
    let tool = arg(args, "tool")?;
    if name.contains('·') || tool.is_empty() || !args["arguments"].is_object() {
        return Err("请检查 MCP 服务、工具及参数".into());
    }
    let settings = Settings::open(dir)?;
    if settings.disabled.contains(name) {
        return Err("该 MCP 服务已停用".into());
    }
    let policy = process::policy()?;
    let transport = if policy.mcp.iter().any(|s| s.server == name) {
        let server = policy
            .mcp
            .iter()
            .find(|s| s.server == name && s.tool == tool)
            .ok_or("未授权的受管 MCP 工具")?;
        let mut plan = process::prepare(
            &server.program,
            root.ok_or("Select a workspace")?,
            &server.args,
            false,
        )?;
        plan.preview.push_str(&format!(
            "\n受管 stdio · {name}\nArguments: {}",
            json!(server.args)
        ));
        Transport::Stdio(Box::new(plan))
    } else if let Some(local) = settings.stdio.get(name) {
        if !policy.personal_mcp || root.is_none() || !local.tools.contains_key(tool) {
            return Err("未授权的本地 MCP 工具".into());
        }
        let mut plan = Launch::open(name, &local.launch)?.prepare(dir)?;
        plan.preview.push_str(&format!(
            "\n本地 stdio · {name}，程序将以当前用户权限运行。"
        ));
        Transport::Stdio(Box::new(plan))
    } else {
        let remote = settings.remote.get(name).ok_or("未授权的 MCP 服务")?;
        if !remote.tools.contains_key(tool) {
            return Err("未授权的 MCP 工具".into());
        }
        Transport::Http(remote.url.clone())
    };
    Ok(Some(Call {
        transport,
        tool: tool.into(),
        arguments: args["arguments"].clone(),
    }))
}
