use super::{Config, Profile, Result, policy_bytes, vault};
use atd_win_contracts::{Detection, GatewayFeatures as Features};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, path::Path, time::SystemTime};

const FILE: &str = "gateways.json";

#[derive(Clone, Serialize, Deserialize)]
struct Connection {
    #[serde(default)]
    detected_limit: Option<usize>,
    id: String,
    binding: String,
    local_only: bool,
    features: Features,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub(super) struct State {
    pub(super) config: Config,
    pub(super) revision: u128,
    // A default-model selection advances the global revision (including
    // automation consent), but does not edit the previously reviewed route.
    #[serde(default)]
    configured_at: Option<u128>,
    credentials: BTreeMap<String, u128>,
    // Mirror the selected profile for existing installations and manual rollback.
    #[serde(default)]
    features: Features,
    #[serde(default)]
    connections: BTreeMap<String, Connection>,
}

impl State {
    pub(super) fn approval_binding(&self) -> String {
        format!(
            "{}:{}",
            self.configured_at.unwrap_or(self.revision),
            self.config.selected
        )
    }

    pub(super) fn restore_route(&mut self, id: &str) -> Result<()> {
        let (name, route) = self
            .connections
            .iter()
            .find(|(_, c)| c.id == id)
            .ok_or("原模型连接已变更")?;
        self.config.selected.clone_from(name);
        self.config.local_only = route.local_only;
        self.features = route.features;
        self.config.active()?;
        Ok(())
    }

    fn bind(&mut self, upgrade: bool) -> Result<()> {
        let policy = policy_bytes()?.map(Sha256::digest);
        let mut previous = std::mem::take(&mut self.connections);
        let selected = self.config.profiles.get(&self.config.selected).cloned();
        for (name, p) in &mut self.config.profiles {
            let active = name == &self.config.selected;
            p.credential = self.credentials.get(name).copied();
            let saved = previous.remove(name);
            let local_only = if active || selected.as_ref().is_some_and(|s| s.shares_gateway(p)) {
                self.config.local_only
            } else {
                saved.as_ref().is_none_or(|c| c.local_only)
            };
            let binding = destination(name, p, local_only, policy.as_deref())?;
            let mut connection = if let Some(c) = saved.filter(|c| c.binding == binding) {
                c
            } else if active && upgrade {
                Connection {
                    detected_limit: None,
                    id: format!("{}:{name}", self.revision),
                    binding,
                    local_only,
                    features: self.features,
                }
            } else {
                Connection {
                    detected_limit: None,
                    id: format!("v2:{}:{binding}", self.revision),
                    binding,
                    local_only,
                    features: Features::default(),
                }
            };
            if let Some(features) = p.capabilities {
                connection.features = features;
            }
            self.connections.insert(name.clone(), connection);
        }
        if !self.connections.contains_key(&self.config.selected) {
            return Err("当前模型连接不存在".into());
        }
        self.features = self.connections[&self.config.selected].features;
        Ok(())
    }

    pub(super) fn features(&self) -> Features {
        self.features
    }

    pub(super) fn detect(&mut self, features: Features) -> Result<()> {
        self.connections
            .get_mut(&self.config.selected)
            .ok_or("当前模型连接不存在")?
            .features = features;
        self.features = features;
        Ok(())
    }
}

// A token budget or timeout change cannot redirect data. Every model route, credential
// generation, authorization header and policy must still match, including on reactivation.
fn destination(name: &str, p: &Profile, local: bool, policy: Option<&[u8]>) -> Result<String> {
    let mut digest = Sha256::new();
    serde_json::to_writer(
        &mut digest,
        &(
            name,
            local,
            policy,
            p.allow_public,
            p.binding(),
            p.credential,
            &p.model,
            &p.vision_model,
            &p.tool_model,
            &p.agent_model,
        ),
    )
    .map_err(|_| "Gateway encoding failed")?;
    Ok(format!("{:x}", digest.finalize()))
}

pub(super) fn load(dir: &Path) -> Result<State> {
    let path = crate::config::home(dir)?.join(FILE);
    atd_win_contracts::config::exists(&path).map_err(|e| e.to_string())?;
    let mut state: State = match fs::read(path) {
        Ok(bytes) => crate::config::parse_json(FILE, &bytes)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => State::default(),
        Err(e) => return Err(format!("无法读取 {FILE}，{e}")),
    };
    let upgrade = state.revision != 0 && state.connections.is_empty();
    state.bind(upgrade)?;
    if upgrade {
        // Pin the legacy active identity before a policy or profile can change.
        save(dir, &state)?;
    }
    Ok(state)
}

pub(super) fn save(dir: &Path, state: &State) -> Result<()> {
    let dir = crate::config::home(dir)?;
    let bytes = serde_json::to_vec_pretty(state).map_err(|_| "Gateway encoding failed")?;
    let mut file =
        tempfile::NamedTempFile::new_in(dir).map_err(|_| "Cannot stage gateway configuration")?;
    use std::io::Write;
    file.write_all(&bytes)
        .and_then(|()| file.as_file().sync_all())
        .map_err(|_| "Cannot write gateway configuration")?;
    file.persist(dir.join(FILE))
        .map_err(|_| "Cannot save gateway configuration")?;
    Ok(())
}

pub fn conversation_id(dir: &Path) -> Result<String> {
    let state = super::load(dir)?;
    state.config.active()?;
    Ok(state.connections[&state.config.selected].id.clone())
}

// Automation authorization retains the entire configuration and its independent global revision.
pub fn authorization_settings(dir: &Path) -> Result<String> {
    serde_json::to_string_pretty(&load(dir)?.config).map_err(|_| "Gateway encoding failed".into())
}

pub fn settings(dir: &Path) -> Result<String> {
    display(&load(dir)?)
}

pub(super) fn display(state: &State) -> Result<String> {
    let mut data = serde_json::to_value(&state.config).map_err(|_| "Gateway encoding failed")?;
    let connections: serde_json::Map<_, _> = state
        .connections
        .iter()
        .map(|(name, c)| {
            (
                name.clone(),
                serde_json::json!({"id": c.id,"detected_limit":c.detected_limit,"vision":c.features.vision,"features":c.features}),
            )
        })
        .collect();
    data["connections"] = serde_json::Value::Object(connections);
    serde_json::to_string_pretty(&data).map_err(|_| "Gateway encoding failed".into())
}

fn next_revision(old: u128) -> Result<u128> {
    Ok(SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(|_| "Invalid clock")?
        .as_nanos()
        .max(old.checked_add(1).ok_or("Invalid revision")?))
}

// Selecting an existing route never edits profiles, credentials, or capabilities.
pub fn select_model(
    dir: &Path,
    name: String,
    connection: &str,
    local_only: bool,
) -> Result<String> {
    let mut state = load(dir)?;
    if state
        .connections
        .get(&name)
        .is_none_or(|c| c.id != connection)
    {
        return Err("模型连接已更新，请重新选择。".into());
    }
    state.config.selected = name;
    state.config.local_only = local_only;
    state.config.active()?;
    state.configured_at.get_or_insert(state.revision);
    state.revision = next_revision(state.revision)?;
    state.bind(false)?;
    save(dir, &state)?;
    display(&state)
}

pub fn configure(
    dir: &Path,
    config: &str,
    key: Option<&str>,
    detection: Option<Detection>,
) -> Result<String> {
    let old = load(dir)?;
    let mut config = Config::draft(&old.config, config)?;
    let reset = config.profiles.is_empty() && config.selected.is_empty() && key.is_none();
    if reset {
        config = Config::default();
    } else {
        config.active()?;
    }
    if key.is_none() && config == old.config && detection.is_none() {
        return settings(dir);
    }
    let revision = next_revision(old.revision)?;
    let mut credentials: BTreeMap<_, _> = config
        .profiles
        .iter()
        .filter_map(|(name, profile)| profile.credential.map(|id| (name.clone(), id)))
        .collect();
    // Only share a vault entry between models of the edited gateway with
    // exactly the same destination and authentication headers.
    if !reset {
        let active = config.active()?;
        let members: Vec<_> = config
            .profiles
            .iter()
            .filter(|(name, p)| **name == config.selected || active.shares_gateway(p))
            .map(|(name, _)| name.clone())
            .collect();
        let retained = members
            .iter()
            .find_map(|name| credentials.get(name).copied());
        let credential = match key {
            Some("") => None,
            Some(_) => Some(revision),
            None => retained,
        };
        for name in members {
            if let Some(id) = credential {
                credentials.insert(name, id);
            } else {
                credentials.remove(&name);
            }
        }
    }
    let mut state = State {
        config,
        revision,
        configured_at: Some(revision),
        credentials,
        connections: old.connections,
        features: Features::default(),
    };
    state.bind(false)?;
    if let Some(result) = detection
        && result.binding == state.config.probe_binding(old.revision, key)?
    {
        state.detect(result.features)?;
        if let Some(limit) = result.context_limit {
            let name = &state.config.selected;
            let p = state.config.profiles.get_mut(name).ok_or("Missing model")?;
            p.context_limit = limit;
            p.reply_reserve = p.reply_reserve.min(limit / 2);
            state
                .connections
                .get_mut(name)
                .ok_or("Missing connection")?
                .detected_limit = Some(limit);
        }
    }
    if let Some(key) = key.filter(|k| !k.is_empty()) {
        vault::write(state.config.active()?, revision, key)?;
    }
    if let Err(e) = save(dir, &state) {
        if state.credentials.values().any(|i| *i == revision) {
            vault::remove(revision)?;
        }
        return Err(e);
    }
    for id in old.credentials.into_values() {
        if !state.credentials.values().any(|remaining| *remaining == id) {
            vault::remove(id)?;
        }
    }
    settings(dir)
}

pub fn clear(dir: &Path) -> Result<()> {
    for id in load(dir)?.credentials.values() {
        vault::remove(*id)?;
    }
    match fs::remove_file(crate::config::home(dir)?.join(FILE)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("Cannot remove gateway configuration".into()),
    }
}
