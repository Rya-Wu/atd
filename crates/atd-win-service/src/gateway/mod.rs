mod art;
pub(crate) mod connectors;
mod network;
pub(crate) mod recognition;
mod response;
pub(crate) use art::{generate, image_destination, image_generator, render};
mod state;
mod vault;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use state::State;
use std::{collections::BTreeMap, fs, path::Path};
pub mod agents;
pub(crate) const OUTPUT_LIMIT: &str = "网关报告已达到单次生成长度上限，未收到完整回复。";
pub(crate) const TOOL_LIMIT: &str = "工具调用因达到生成长度上限而中断，本次调用未执行。";
pub(crate) const PARTIAL_TEXT: &str = "本次文本回复达到长度上限。";
mod chat;
pub(crate) use chat::IMAGE_COST;
pub(crate) use chat::history_cost;
pub use chat::{ChatEvent, Usage, chat, models, probe};
pub(crate) use response::{Metrics, valid_arguments};
pub use state::{
    authorization_settings, clear, configure, conversation_id, select_model, settings,
};

type Result<T> = std::result::Result<T, String>;

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
struct Profile {
    #[serde(skip_serializing_if = "String::is_empty")]
    gateway: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    model_order: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    capabilities: Option<atd_win_contracts::GatewayFeatures>,
    #[serde(skip_serializing_if = "Option::is_none")]
    can_generate: Option<bool>,
    allow_public: bool,
    base_url: String,
    model: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    image_model: String,
    vision_model: String,
    tool_model: String,
    agent_model: String,
    auth_header: String,
    auth_prefix: String,
    timeout_ms: u32,
    context_limit: usize,
    // Keep the persisted key for existing profiles and the workbench's context meter.
    #[serde(rename = "max_tokens")]
    reply_reserve: usize,
    #[serde(skip)]
    credential: Option<u128>,
    #[serde(skip)]
    disable_thinking: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            gateway: String::new(),
            model_order: None,
            capabilities: None,
            can_generate: None,
            allow_public: false,
            base_url: "http://127.0.0.1:11434/v1".into(),
            model: String::new(),
            image_model: String::new(),
            vision_model: String::new(),
            tool_model: String::new(),
            agent_model: String::new(),
            auth_header: "Authorization".into(),
            auth_prefix: "Bearer ".into(),
            timeout_ms: 60000,
            context_limit: 8192,
            reply_reserve: 1024,
            credential: None,
            disable_thinking: false,
        }
    }
}

impl Profile {
    fn route(&self, model: &str) -> Self {
        let mut profile = self.clone();
        if !model.is_empty() {
            profile.model = model.to_owned();
        }
        profile
    }

    fn tool_route(&self, features: atd_win_contracts::GatewayFeatures) -> Self {
        let mut profile = self.route(&self.tool_model);
        // Existing connections predate the roundtrip probe. Preserve their
        // previous wire format until the next successful capability check.
        profile.disable_thinking = features.disable_thinking.unwrap_or_else(|| {
            let model = profile.model.to_ascii_lowercase();
            let id = model.rsplit('/').next().unwrap_or_default();
            id.starts_with("deepseek-v4")
                || id.starts_with("deepseek-flash")
                || id == "deepseek-chat"
        });
        profile
    }

    fn valid_model(&self) -> bool {
        !self.model.is_empty()
            && self.model.trim() == self.model
            && self.model.len() <= 256
            && !self.model.chars().any(char::is_control)
            && (256..=2_000_000).contains(&self.context_limit)
            && (1..self.context_limit).contains(&self.reply_reserve)
    }

    fn shares_gateway(&self, other: &Self) -> bool {
        !self.gateway.is_empty()
            && self.gateway == other.gateway
            && self.binding() == other.binding()
    }

    fn binding(&self) -> (&str, &str, &str) {
        (&self.base_url, &self.auth_header, &self.auth_prefix)
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Config {
    local_only: bool,
    selected: String,
    profiles: BTreeMap<String, Profile>,
}

impl Default for Config {
    fn default() -> Self {
        let selected = "default".to_string();
        Self {
            local_only: true,
            profiles: BTreeMap::from([(selected.clone(), Profile::default())]),
            selected,
        }
    }
}

fn policy_bytes() -> Result<Option<Vec<u8>>> {
    let path = std::env::current_exe()
        .map_err(|_| "Cannot locate policy")?
        .with_file_name("gateway-policy.json");
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("Cannot read organization policy".into()),
    }
}

fn check_policy(profile: &Profile, local: bool) -> Result<()> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Policy {
        local_only: bool,
        allowed_base_urls: Vec<String>,
    }
    if let Some(bytes) = policy_bytes()? {
        let policy: Policy =
            serde_json::from_slice(&bytes).map_err(|_| "Invalid gateway policy")?;
        if policy.local_only && !local || !policy.allowed_base_urls.contains(&profile.base_url) {
            return Err("Gateway blocked by organization policy".into());
        }
    }
    Ok(())
}

impl Config {
    fn draft(saved: &Self, input: &str) -> Result<Self> {
        let mut raw: serde_json::Value = serde_json::from_str(input).map_err(|_| "网关配置无效")?;
        // Display identities are generated by the service and never trusted on input.
        raw.as_object_mut()
            .ok_or("网关配置无效")?
            .remove("connections");
        let mut draft: Self = serde_json::from_value(raw).map_err(|_| "网关配置无效")?;
        for (name, profile) in &mut draft.profiles {
            if let Some(prior) = saved.profiles.get(name)
                && prior.binding() == profile.binding()
            {
                profile.credential = prior.credential;
            }
        }
        if let Some(active) = draft.profiles.get(&draft.selected)
            && !active.gateway.is_empty()
        {
            let mut ids = std::collections::BTreeSet::new();
            for p in draft
                .profiles
                .values()
                .filter(|p| p.gateway == active.gateway)
            {
                if !active.shares_gateway(p) || !ids.insert(&p.model) || !p.valid_model() {
                    return Err("请检查网关、模型 ID 和上下文长度".into());
                }
            }
        }
        Ok(draft)
    }

    // A later save must match both the exact draft and the vault revision seen by the probe.
    fn probe_binding(&self, revision: u128, key: Option<&str>) -> Result<[u8; 32]> {
        let mut digest = Sha256::new();
        serde_json::to_writer(&mut digest, &(revision, self, key, policy_bytes()?))
            .map_err(|_| "Gateway encoding failed")?;
        Ok(digest.finalize().into())
    }

    fn active(&self) -> Result<&Profile> {
        let p = self.connection()?;
        if p.model.is_empty() {
            return Err("请先选择或填写模型 ID".into());
        }
        Ok(p)
    }
    fn connection(&self) -> Result<&Profile> {
        let p = self
            .profiles
            .get(&self.selected)
            .ok_or("Select a gateway profile")?;
        if [
            &p.model,
            &p.vision_model,
            &p.tool_model,
            &p.agent_model,
            &p.image_model,
        ]
        .iter()
        .any(|m| m.len() > 256 || m.chars().any(char::is_control) || m.trim() != m.as_str())
            || !(1000..=600000).contains(&p.timeout_ms)
            || !(256..=2_000_000).contains(&p.context_limit)
            || !(1..p.context_limit).contains(&p.reply_reserve)
            || !p
                .auth_prefix
                .bytes()
                .all(|c| c.is_ascii_graphic() || c == b' ')
            || !(p.auth_header.eq_ignore_ascii_case("authorization")
                || (p.auth_header.to_ascii_lowercase().starts_with("x-")
                    && p.auth_header
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'-')))
        {
            return Err("Check model, token limits, timeout and credential header".into());
        }
        check_policy(p, self.local_only)?;
        network::validate(p, self.local_only)?;
        Ok(p)
    }
}

// channel::serve handles one request per process. Worker threads spawned by a
// turn must keep its route even if the next conversation selects another one.
static TURN: std::sync::RwLock<Option<State>> = std::sync::RwLock::new(None);

pub(crate) fn pin(dir: &Path, expected: Option<&str>) -> Result<()> {
    let state = state::load(dir)?;
    if let Some(expected) = expected
        && state::display(&state)? != expected
    {
        return Err("模型设置已变化，请重新确认。".into());
    }
    *TURN.write().map_err(|_| "无法锁定本轮模型")? = Some(state);
    Ok(())
}

pub(crate) fn unpin() -> Result<()> {
    *TURN.write().map_err(|_| "无法读取模型配置")? = None;
    Ok(())
}

pub(crate) fn approval_binding(dir: &Path) -> Result<String> {
    Ok(load(dir)?.approval_binding())
}

// Resume the reviewed turn in this process only. Never change the next
// turn's selection or accept a new credential, destination, or policy.
pub(crate) fn pin_approval(dir: &Path, id: &str, expected: &str) -> Result<()> {
    let mut state = load(dir)?;
    state.restore_route(id)?;
    if state.approval_binding() != expected {
        return Err("原模型设置已变更".into());
    }
    *TURN.write().map_err(|_| "无法锁定本轮模型")? = Some(state);
    Ok(())
}

fn load(dir: &Path) -> Result<State> {
    match TURN.read().map_err(|_| "无法读取本轮模型")?.as_ref() {
        Some(state) => Ok(state.clone()),
        None => state::load(dir),
    }
}

pub fn local_only(dir: &Path) -> Result<bool> {
    let state = load(dir)?;
    if !state.config.local_only {
        state.config.active()?;
    }
    Ok(state.config.local_only)
}

pub fn selected_model(dir: &Path) -> Result<String> {
    Ok(load(dir)?.config.active()?.model.clone())
}

pub fn input_limit(dir: &Path) -> Result<usize> {
    let state = load(dir)?;
    let p = state
        .config
        .profiles
        .get(&state.config.selected)
        .ok_or("Missing profile")?;
    p.context_limit
        .checked_sub(p.reply_reserve)
        .filter(|v| *v > 0 && *v <= 2_000_000)
        .ok_or_else(|| "Invalid context budget".into())
}

pub fn image_enabled(dir: &Path) -> Result<bool> {
    Ok(load(dir)?.features().vision)
}

pub(crate) fn separate_vision(dir: &Path) -> Result<bool> {
    let state = load(dir)?;
    let p = state.config.active()?;
    Ok(state.features().tools && p.route(&p.vision_model).model != p.route(&p.tool_model).model)
}

pub fn tools_enabled(dir: &Path) -> Result<bool> {
    let state = load(dir)?;
    state.config.active()?;
    Ok(state.features().tools)
}

pub fn fingerprint(dir: &Path) -> Result<String> {
    let state = load(dir)?;
    state.config.active()?;
    Ok(format!("{}:{}", state.revision, state.config.selected))
}
