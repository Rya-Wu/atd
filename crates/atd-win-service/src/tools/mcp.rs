mod call;
mod catalog;
mod launch;
mod stdio;
pub(super) use call::{call, search_enabled};
pub(crate) use catalog::{authorized, lookup};
pub(super) use catalog::{catalog, description, grant};
use launch::Launch;

use super::{arg, process};
use crate::{
    gateway::connectors::Mcp,
    library::bot,
    store::{Result, Store, error},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Read, Write},
    path::Path,
};

type Tools = BTreeMap<String, Value>;
pub(crate) const TOOL_ERROR: &str = "MCP 工具返回错误\n";

#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Settings {
    disabled: BTreeSet<String>,
    remote: BTreeMap<String, Remote>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    stdio: BTreeMap<String, Personal>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Remote {
    url: String,
    tools: Tools,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Personal {
    launch: String,
    tools: Tools,
}

impl Settings {
    fn open(dir: &Path) -> Result<Self> {
        let path = crate::config::home(dir)?.join("mcp.json");
        if !atd_win_contracts::config::exists(&path).map_err(error)? {
            return Ok(Self::default());
        }
        let mut raw = Vec::new();
        super::files::Local::new(&path)?
            .open()?
            .take(524289)
            .read_to_end(&mut raw)
            .map_err(error)?;
        if raw.len() > 524288 {
            return Err("MCP 配置超过 512 KiB".into());
        }
        let settings: Self = crate::config::parse_json("mcp.json", &raw)?;
        if settings
            .stdio
            .keys()
            .any(|name| settings.remote.contains_key(name))
        {
            return Err("MCP 配置中有重名服务".into());
        }
        Ok(settings)
    }
    fn save(&self, dir: &Path) -> Result<()> {
        let dir = crate::config::home(dir)?;
        let raw = serde_json::to_vec(self).map_err(error)?;
        if raw.len() > 524288 {
            return Err("MCP 配置超过 512 KiB".into());
        }
        let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(error)?;
        temp.write_all(&raw).map_err(error)?;
        temp.as_file().sync_all().map_err(error)?;
        temp.persist(dir.join("mcp.json")).map_err(error)?;
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    #[serde(default)]
    name: String,
    #[serde(alias = "type")]
    transport: Option<String>,
    url: Option<String>,
    command: Option<String>,
    args: Option<Vec<String>>,
    cwd: Option<std::path::PathBuf>,
    env: Option<BTreeMap<String, String>>,
    tools: Option<Vec<String>>,
    enabled: Option<bool>,
}

pub(crate) struct Prepared {
    launch: Launch,
    plan: process::Plan,
}

impl Prepared {
    pub(crate) fn preview(&self) -> &str {
        &self.plan.preview
    }
}

impl Input {
    fn prepare(&self, dir: &Path, allowed: bool) -> Result<Option<Prepared>> {
        if self.command.is_some() || self.transport.as_deref() == Some("stdio") {
            if self.url.is_some() || self.transport.as_deref().is_some_and(|v| v != "stdio") {
                return Err("本地 stdio 与远程服务地址不能同时设置".into());
            }
            if !allowed {
                return Err("当前设备策略仅允许管理员配置本地 MCP 服务".into());
            }
            let launch = Launch::resolve(self)?;
            let plan = launch.prepare(dir)?;
            return Ok(Some(Prepared { launch, plan }));
        }
        if self.args.is_some()
            || self.cwd.is_some()
            || self.env.is_some()
            || !matches!(
                self.transport.as_deref(),
                None | Some("http" | "streamable-http")
            )
            || self.url.as_ref().is_none_or(|s| s.trim().is_empty())
        {
            return Err("请提供 HTTP(S) 服务地址，或 stdio 的启动命令和参数".into());
        }
        Ok(None)
    }
}

pub(crate) fn prepare_model(dir: &Path, data: &Value) -> Result<Option<Prepared>> {
    let input: Input = serde_json::from_value(data.clone())
        .map_err(|_| "请检查 MCP 服务类型、命令、参数和工作目录")?;
    if input.env.is_some() {
        return Err("环境变量只能由用户在设置中填写".into());
    }
    input.prepare(dir, process::policy()?.personal_mcp)
}

fn check_references(store: &Store, name: &str) -> Result<()> {
    let prefix = format!("{name} · ");
    if bot::list(store)?.iter().any(|bot| {
        bot.mcp
            .iter()
            .any(|key| key == name || key.starts_with(&prefix))
    }) {
        return Err("请先解除 Bot 对该服务的引用".into());
    }
    Ok(())
}

pub(crate) fn manage(store: &Store, command: &str) -> Result<String> {
    let prepared = if let Some(args) = command
        .strip_prefix("probe ")
        .or_else(|| command.strip_prefix("save "))
    {
        let input: Input = serde_json::from_str(args).map_err(|_| "请检查 MCP 启动配置")?;
        input.prepare(&store.dir, process::policy()?.personal_mcp)?
    } else {
        None
    };
    manage_prepared(store, command, prepared)
}

pub(crate) fn manage_prepared(
    store: &Store,
    command: &str,
    prepared: Option<Prepared>,
) -> Result<String> {
    let mut settings = Settings::open(&store.dir)?;
    let mut managed: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let policy = process::policy()?;
    let allowed = policy.personal_mcp;
    for entry in policy.mcp {
        managed.entry(entry.server).or_default().push(entry.tool);
    }
    let mut preview = Value::Null;
    if command != "list" {
        let (verb, args) = command.split_once(' ').ok_or("Missing MCP action")?;
        let Input {
            name,
            url,
            tools,
            enabled,
            ..
        } = serde_json::from_str(args).map_err(|_| "请检查 MCP 配置")?;
        let personal = settings.stdio.contains_key(&name);
        let exists = managed.contains_key(&name) || settings.remote.contains_key(&name) || personal;
        match verb {
            "probe" | "save" if !managed.contains_key(&name) => {
                if verb == "save" && exists {
                    check_references(store, &name)?;
                }
                if (verb == "save" && name.is_empty())
                    || name.trim() != name
                    || name.len() > 100
                    || name.contains('·')
                    || name.chars().any(char::is_control)
                {
                    return Err("请检查 MCP 名称".into());
                }
                let (found, launch) = if let Some(Prepared { launch, plan }) = prepared {
                    if !allowed {
                        return Err("设备策略已更改，无法启动本地 MCP 服务".into());
                    }
                    (stdio::run(plan, catalog::discover)?, Some(launch))
                } else {
                    let mut connection = Mcp::connect(url.as_deref().ok_or("请填写 MCP URL")?)?;
                    (catalog::discover(&mut |req| connection.send(req))?, None)
                };
                let names: Vec<_> = found.keys().cloned().collect();
                if verb == "probe" {
                    preview = json!({"name":name,"tools":names});
                    if let Some(url) = url {
                        preview["url"] = json!(url);
                    }
                } else {
                    if Some(names) != tools {
                        return Err("工具列表发生变化，请重新检测".into());
                    }
                    settings.disabled.remove(&name);
                    if let Some(launch) = launch {
                        let launch = launch.protect(&name)?;
                        settings.remote.remove(&name);
                        settings.stdio.insert(
                            name,
                            Personal {
                                launch,
                                tools: found,
                            },
                        );
                    } else {
                        settings.stdio.remove(&name);
                        settings.remote.insert(
                            name,
                            Remote {
                                url: url.ok_or("请填写 MCP URL")?,
                                tools: found,
                            },
                        );
                    }
                }
            }
            "probe" | "save" => return Err("已有同名 MCP 服务".into()),
            "toggle" if exists => {
                if personal && !allowed && !managed.contains_key(&name) {
                    return Err("设备策略已禁止此本地 MCP 服务".into());
                }
                if enabled.ok_or("请选择启用状态")? {
                    settings.disabled.remove(&name);
                } else {
                    settings.disabled.insert(name);
                }
            }
            "remove" if exists && !managed.contains_key(&name) => {
                check_references(store, &name)?;
                settings.remote.remove(&name);
                settings.stdio.remove(&name);
                settings.disabled.remove(&name);
            }
            _ => return Err("MCP 服务或操作无效".into()),
        }
        if verb != "probe" {
            settings.save(&store.dir)?;
        }
    }
    let mut servers = Vec::new();
    for (name, tools) in &managed {
        servers.push(json!({"name":name,"kind":"stdio","managed":true,"tools":tools,"enabled":!settings.disabled.contains(name)}));
    }
    for (name, remote) in &settings.remote {
        if !managed.contains_key(name) {
            servers.push(json!({"name":name,"kind":"http","url":remote.url,"tools":remote.tools.keys().collect::<Vec<_>>(),"enabled":!settings.disabled.contains(name)}));
        }
    }
    for (name, local) in &settings.stdio {
        if !managed.contains_key(name) {
            servers.push(json!({"name":name,"kind":"stdio","managed":false,"tools":local.tools.keys().collect::<Vec<_>>(),"enabled":allowed && !settings.disabled.contains(name)}));
        }
    }
    Ok(json!({"servers":servers,"preview":preview,"allowStdio":allowed}).to_string())
}
