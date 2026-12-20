use super::{Config, Profile, Result, policy_bytes, vault};
use atd_win_contracts::{Detection, GatewayFeatures as Features};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, path::Path, time::SystemTime};

const FILE: &str = "gateways.json";

#[derive(Serialize, Deserialize)]
struct Connection {
    #[serde(default)]
    detected_limit: Option<usize>,
    id: String,
    binding: String,
    local_only: bool,
    features: Features,
}

#[derive(Serialize, Deserialize, Default)]
pub(super) struct State {
    pub(super) config: Config,
    pub(super) revision: u128,
    credentials: BTreeMap<String, u128>,
    // Mirror the selected profile for existing installations and manual rollback.
    #[serde(default)]
    features: Features,
    #[serde(default)]
    connections: BTreeMap<String, Connection>,
}

impl State {
    fn bind(&mut self, upgrade: bool) -> Result<()> {
        let policy = policy_bytes()?.map(Sha256::digest);
        let mut previous = std::mem::take(&mut self.connections);
        for (name, p) in &mut self.config.profiles {
            let active = name == &self.config.selected;
            p.credential = self.credentials.get(name).copied();
            let saved = previous.remove(name);
            let local_only = if active {
                self.config.local_only
            } else {
                saved.as_ref().is_none_or(|c| c.local_only)
            };
            let binding = destination(name, p, local_only, policy.as_deref())?;
            let connection = if let Some(c) = saved.filter(|c| c.binding == binding) {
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
    let mut state: State = match fs::read(dir.join(FILE)) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| "Invalid gateway storage")?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => State::default(),
        Err(_) => return Err("Cannot read gateway settings".into()),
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
    let state = load(dir)?;
    state.config.active()?;
    Ok(state.connections[&state.config.selected].id.clone())
}

// Automation authorization retains the entire configuration and its independent global revision.
pub fn authorization_settings(dir: &Path) -> Result<String> {
    serde_json::to_string_pretty(&load(dir)?.config).map_err(|_| "Gateway encoding failed".into())
}

pub fn settings(dir: &Path) -> Result<String> {
    let state = load(dir)?;
    let mut data = serde_json::to_value(&state.config).map_err(|_| "Gateway encoding failed")?;
    let connections: serde_json::Map<_, _> = state
        .connections
        .iter()
        .map(|(name, c)| {
            (
                name.clone(),
                serde_json::json!({"id": c.id,"detected_limit":c.detected_limit,"vision":c.features.vision}),
            )
        })
        .collect();
    data["connections"] = serde_json::Value::Object(connections);
    serde_json::to_string_pretty(&data).map_err(|_| "Gateway encoding failed".into())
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
    let revision = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(|_| "Invalid clock")?
        .as_nanos()
        .max(old.revision.checked_add(1).ok_or("Invalid revision")?);
    let mut credentials: BTreeMap<_, _> = config
        .profiles
        .iter()
        .filter_map(|(name, profile)| profile.credential.map(|id| (name.clone(), id)))
        .collect();
    if let Some(key) = key {
        credentials.remove(&config.selected);
        if !key.is_empty() {
            credentials.insert(config.selected.clone(), revision);
        }
    }
    let mut state = State {
        config,
        revision,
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
            p.max_tokens = p.max_tokens.min(limit / 2);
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
    for (name, id) in old.credentials {
        if state.credentials.get(&name) != Some(&id) {
            vault::remove(id)?;
        }
    }
    settings(dir)
}

pub fn clear(dir: &Path) -> Result<()> {
    for id in load(dir)?.credentials.values() {
        vault::remove(*id)?;
    }
    match fs::remove_file(dir.join(FILE)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("Cannot remove gateway configuration".into()),
    }
}
