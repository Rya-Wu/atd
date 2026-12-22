use serde::{Deserialize, Serialize};
use std::num::NonZeroU64;

pub type Id = NonZeroU64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Host,
    Service,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    pub version: u16,
    pub generation: Id,
    pub request_id: Id,
    pub message: Message,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Message {
    Hello {
        role: Role,
        pid: std::num::NonZeroU32,
    },
    Request {
        task_id: Id,
        operation_id: Id,
        action: Action,
    },
    Event {
        task_id: Id,
        sequence: Id,
        event: Event,
    },
    Error {
        code: ErrorCode,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GatewayFeatures {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_stream: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disable_thinking: Option<bool>,
    pub stream: bool,
    pub vision: bool,
    pub tools: bool,
}

/// Passed only between service processes through the native host, never to the renderer.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Detection {
    pub binding: [u8; 32],
    pub features: GatewayFeatures,
    pub context_limit: Option<usize>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Chat {
        expected_config: String,
        #[serde(default)]
        supersedes: Option<Id>,
        #[serde(default)]
        workspace: String,
        task: Option<Id>,
        prompt: String,
        #[serde(default)]
        material: String,
        #[serde(default)]
        source: String,
        files: Vec<String>,
        image: Option<String>,
        root: Option<String>,
    },
    StopTurn {
        task: Id,
        operation: Id,
    },
    Compact {
        task: Id,
    },
    Workspace,
    Space {
        operation: String,
        id: String,
        value: String,
    },
    ConversationEdit {
        task: Id,
        operation: String,
        value: String,
    },
    Continue {
        task: Id,
    },
    Member {
        task: Id,
        data: String,
    },
    Signal {
        task: Id,
        run: String,
        text: String,
        pause: bool,
    },
    WorkspaceBranch {
        id: String,
    },
    PreviewInput {
        path: String,
    },
    BrowserSettings {
        disconnect: bool,
    },
    Quick {
        operation: String,
        expected_config: String,
        material: String,
        image: Option<String>,
    },
    Suggest {
        task: Id,
        run: String,
        profile: String,
    },
    History,
    Earlier {
        task: Id,
        before: u64,
    },
    Open {
        task: Id,
    },
    Settings,
    SelectModel {
        name: String,
        connection: String,
        local_only: bool,
    },
    Configure {
        config: String,
        key: Option<String>,
        detection: Option<Detection>,
    },
    Models {
        config: String,
        key: Option<String>,
    },
    Probe {
        config: Option<String>,
        key: Option<String>,
    },
    Library {
        command: String,
    },
    Diagnostics,
    Clear {
        scope: String,
    },
    Start {
        connection_id: Id,
        model: String,
        prompt: String,
        resources: Vec<Id>,
    },
    Resume {
        after_sequence: u64,
    },
    Cancel {
        target_operation: Id,
    },
    Decide {
        approval_id: Id,
        decision: Decision,
    },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Once,
    Deny,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityStep {
    pub name: String,
    pub state: String,
    pub input: String,
    pub output: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Event {
    MessageTime {
        id: String,
        at: u64,
    },
    Task {
        id: Id,
    },
    Info {
        text: String,
    },
    Detected {
        result: Detection,
    },
    Bot {
        name: String,
    },
    Checkpoint {
        count: usize,
        records: usize,
        summary: String,
    },
    Metrics {
        data: String,
    },
    Context {
        used: usize,
        limit: usize,
        trimmed: bool,
    },
    Servers {
        names: Option<Vec<String>>,
    },
    Skills {
        names: Vec<String>,
        #[serde(default)]
        commands: Vec<String>,
    },
    Config {
        json: String,
    },
    Catalog {
        archived: Vec<(Id, String)>,
        spaces: String,
        active: Vec<(Id, String)>,
    },
    Progress {
        run: String,
        state: String,
        text: String,
    },
    Swarm {
        graph: String,
    },
    Suggestion {
        task: String,
        run: String,
        text: String,
    },
    Workspace {
        entries: Vec<(Id, String)>,
        json: String,
        bots: String,
        flows: String,
    },
    History {
        entries: Vec<(Id, String)>,
    },
    Conversation {
        profile: String,
        before: String,
    },
    Activity {
        id: String,
        name: String,
        state: String,
        input: String,
        output: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        steps: Vec<ActivityStep>,
    },
    InputPreview {
        index: usize,
        body: String,
    },
    Replay {
        #[serde(default)]
        steer: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        partial: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        incomplete: bool,
        #[serde(default)]
        material: String,
        #[serde(default)]
        source: String,
        #[serde(default)]
        at: u64,
        role: String,
        name: String,
        text: String,
        refs: Vec<String>,
    },
    Image {
        data: String,
    },
    Delta {
        text: String,
    },
    Approval {
        approval_id: Id,
        operation_id: Id,
        description: String,
    },
    Finished {
        outcome: Outcome,
    },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Completed,
    Stopped,
    Interrupted,
    Failed,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    Forbidden,
    InvalidRequest,
    VersionMismatch,
    Busy,
    Conflict,
    Unavailable,
}
