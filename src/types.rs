use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

/// API contract version targeted by this SDK.
pub const API_CONTRACT: i64 = 1;

/// Default local Proroots server URL.
pub const DEFAULT_BASE_URL: &str = "http://127.0.0.1:8080";

/// Standard built-in General agent ID.
pub const AGENT_GENERAL: &str = "crew-general";
/// Standard built-in Plan agent ID.
pub const AGENT_PLAN: &str = "plan";
/// Standard built-in Explore agent ID.
pub const AGENT_EXPLORE: &str = "explore";

/// Errors returned by the Proroots SDK.
#[derive(Debug, Error)]
pub enum Error {
    #[error("proroots: invalid configuration or argument: {0}")]
    InvalidInput(String),

    #[error("proroots: transport security violation: {0}")]
    InsecureTransport(String),

    #[error("proroots: {method} {path}: HTTP {status} {body}")]
    Api {
        method: String,
        path: String,
        status: u16,
        body: String,
    },

    #[error("proroots: HTTP request error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("proroots: WebSocket error: {0}")]
    WebSocket(#[from] tokio_tungstenite::tungstenite::Error),

    #[error("proroots: JSON decode/encode error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("proroots: contract mismatch: SDK expects {expected}, server reports {actual} (version {version})")]
    ContractMismatch {
        expected: i64,
        actual: i64,
        version: String,
    },
}

impl Error {
    /// Returns true if the server answered HTTP 404.
    pub fn is_not_found(&self) -> bool {
        matches!(self, Error::Api { status: 404, .. })
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ServerConfig {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub api_contract: i64,
    #[serde(default)]
    pub default_agent: String,
    #[serde(default)]
    pub default_model: String,
    #[serde(default)]
    pub needs_setup: bool,
    #[serde(default)]
    pub crew_done: bool,
    #[serde(default)]
    pub channel: String,
    #[serde(default)]
    pub update_available: bool,
    #[serde(default)]
    pub latest_version: String,
    #[serde(default)]
    pub browser_engine: String,
    #[serde(default)]
    pub browser_profile_mode: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Agent {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub model_ref: String,
    #[serde(default)]
    pub system_prompt: String,
    #[serde(default)]
    pub tools: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ConversationMessage {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub agent_id: String,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ActiveRunInfo {
    #[serde(default)]
    pub run_id: String,
    #[serde(default)]
    pub agent_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Conversation {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub cwd: String,
    #[serde(default)]
    pub workspace_id: String,
    #[serde(default)]
    pub ephemeral_workspace: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub fork_of: String,
    #[serde(default)]
    pub agent_id: String,
    #[serde(default)]
    pub model_ref: String,
    #[serde(default)]
    pub context_mode: String,
    #[serde(default)]
    pub tool_mode: String,
    #[serde(default)]
    pub reasoning_effort: String,
    #[serde(default)]
    pub run_mode: String,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub bookmarked: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub messages: Vec<ConversationMessage>,
    #[serde(default)]
    pub has_more_messages: bool,
    #[serde(default)]
    pub total_messages: i64,
    #[serde(default)]
    pub active_run: Option<ActiveRunInfo>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ConversationMessagesPage {
    #[serde(default)]
    pub messages: Vec<ConversationMessage>,
    #[serde(default)]
    pub has_more: bool,
    #[serde(default)]
    pub total_messages: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TabDescriptor {
    #[serde(default)]
    pub tab_id: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub offset_line: i64,
    #[serde(default)]
    pub limit_lines: i64,
    #[serde(default)]
    pub total_lines: i64,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ConversationTabsState {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub context_mode: String,
    #[serde(default)]
    pub effective_mode: String,
    #[serde(default)]
    pub tabs: Vec<TabDescriptor>,
    #[serde(default)]
    pub estimated_tokens: i64,
    #[serde(default)]
    pub limits: Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TabActionRequest {
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tab_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pinned: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ConversationList {
    #[serde(default)]
    pub conversations: Vec<Conversation>,
    #[serde(default)]
    pub next_cursor: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientToolDef {
    pub name: String,
    pub description: String,
    #[serde(default = "default_object_schema")]
    pub schema: Value,
}

fn default_object_schema() -> Value {
    serde_json::json!({"type": "object"})
}

impl ClientToolDef {
    pub fn new(name: impl Into<String>, description: impl Into<String>, schema: Value) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            schema: if schema.is_null() { default_object_schema() } else { schema },
        }
    }

    /// Derives a [`ClientToolDef`] automatically from a `schemars::JsonSchema` type
    /// (requires the optional `schema` Cargo feature).
    #[cfg(feature = "schema")]
    pub fn from_type<T: schemars::JsonSchema>(
        name: impl Into<String>,
        description: impl Into<String>,
    ) -> Self {
        Self::new(name, description, schema_for::<T>())
    }
}

/// Generates a JSON Schema [`Value`] from a `schemars::JsonSchema` type
/// (requires the optional `schema` Cargo feature).
#[cfg(feature = "schema")]
pub fn schema_for<T: schemars::JsonSchema>() -> Value {
    serde_json::to_value(schemars::schema_for!(T)).unwrap_or_else(|_| default_object_schema())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RunEvent {
    #[serde(default)]
    pub sequence: i64,
    #[serde(rename = "type", default)]
    pub event_type: String,
    #[serde(default)]
    pub run_id: String,
    #[serde(default)]
    pub agent: String,
    #[serde(default)]
    pub delegation_id: String,
    #[serde(default)]
    pub parent_delegation_id: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub tool: String,
    #[serde(default)]
    pub tool_call_id: String,
    #[serde(default)]
    pub input: Value,
    #[serde(default)]
    pub output: String,
    #[serde(default)]
    pub approval_id: String,
    #[serde(default)]
    pub question_id: String,
    #[serde(default)]
    pub hook_id: String,
    #[serde(default)]
    pub hook_event: String,
    #[serde(default)]
    pub message_id: i64,
    #[serde(default)]
    pub prompt_tokens: i64,
    #[serde(default)]
    pub completion_tokens: i64,
    #[serde(default)]
    pub total_tokens: i64,
    #[serde(default)]
    pub cost_usd: f64,
    #[serde(default)]
    pub turns: i64,
    #[serde(default)]
    pub structured_output: Value,
    #[serde(default)]
    pub receipt: String,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub duration_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RunRecord {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub agent_id: String,
    #[serde(default)]
    pub conversation_id: String,
    #[serde(default)]
    pub trigger: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub input: String,
    #[serde(default)]
    pub output: String,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub started_at: String,
    #[serde(default)]
    pub finished_at: String,
}

#[derive(Debug, Clone, Default)]
pub struct ApprovalDecision {
    pub allowed: bool,
    pub scope: Option<String>,
}

impl ApprovalDecision {
    pub fn allow() -> Self {
        Self { allowed: true, scope: None }
    }
    pub fn allow_scoped(scope: impl Into<String>) -> Self {
        Self { allowed: true, scope: Some(scope.into()) }
    }
    pub fn deny() -> Self {
        Self { allowed: false, scope: None }
    }
}

/// Decision returned by a synchronous `pre_tool_use` or `post_tool_use` hook handler.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HookDecision {
    pub action: String,
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub updated_input: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub updated_output: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub inject_context: String,
}

impl HookDecision {
    pub fn allow() -> Self {
        Self { action: "allow".into(), ..Default::default() }
    }

    pub fn deny(reason: impl Into<String>) -> Self {
        Self { action: "deny".into(), reason: reason.into(), ..Default::default() }
    }

    pub fn modify_input(updated_input: Value) -> Self {
        Self {
            action: "modify".into(),
            updated_input: Some(updated_input),
            ..Default::default()
        }
    }

    pub fn modify_output(updated_output: impl Into<String>) -> Self {
        Self {
            action: "modify".into(),
            updated_output: Some(updated_output.into()),
            ..Default::default()
        }
    }

    pub fn with_context(mut self, ctx: impl Into<String>) -> Self {
        self.inject_context = ctx.into();
        self
    }
}

/// Optional per-turn overrides, structured outputs, cost caps, and client hooks
/// for [`crate::Client::send_message_with_options`].
#[derive(Debug, Clone, Default)]
pub struct SendMessageOptions {
    pub output_schema: Option<Value>,
    pub system_prompt: Option<String>,
    pub model_ref: Option<String>,
    pub allowed_tools: Option<Vec<String>>,
    pub max_turns: Option<u32>,
    pub max_cost_usd: Option<f64>,
    pub client_hooks: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct TurnResult {
    pub run_id: String,
    pub status: String,
    pub text: String,
    pub thinking: String,
    pub structured_output: Option<Value>,
    pub error: String,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub total_tokens: i64,
    pub cost_usd: f64,
    pub turns: i64,
    pub duration_ms: i64,
    pub events: Vec<RunEvent>,
}

impl TurnResult {
    /// Deserializes `structured_output` (or falls back to `text`) into `T`.
    pub fn structured_as<T: serde::de::DeserializeOwned>(&self) -> Result<T> {
        if let Some(val) = &self.structured_output {
            if !val.is_null() {
                return Ok(serde_json::from_value(val.clone())?);
            }
        }
        let trimmed = self.text.trim();
        if trimmed.is_empty() {
            return Err(Error::InvalidInput("turn result contains no structured output".into()));
        }
        Ok(serde_json::from_str(trimmed)?)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AutomationRun {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub automation_id: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub trigger_kind: String,
    #[serde(default)]
    pub dry_run: bool,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub started_at: String,
    #[serde(default)]
    pub finished_at: String,
    #[serde(default)]
    pub output: Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AutomationRunDetail {
    pub run: AutomationRun,
    #[serde(default)]
    pub steps: Vec<Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AutomationEvent {
    #[serde(rename = "type", default)]
    pub event_type: String,
    #[serde(default)]
    pub run: Option<AutomationRun>,
    #[serde(default)]
    pub steps: Vec<Value>,
    #[serde(default)]
    pub step_id: String,
    #[serde(default)]
    pub status: String,
    #[serde(skip)]
    pub raw: Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Workspace {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub sandbox: bool,
    #[serde(default)]
    pub sandbox_image: String,
    #[serde(default)]
    pub sandbox_setup: String,
    #[serde(default)]
    pub conversation_count: i64,
    #[serde(default)]
    pub is_repo: bool,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkspaceOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sandbox_image: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sandbox_setup: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Teammate {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub agent_id: String,
    #[serde(default)]
    pub workspace_id: String,
    #[serde(default)]
    pub home_conversation_id: String,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub structure_access: String,
    #[serde(default)]
    pub instructions: String,
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub reports_to: String,
    #[serde(default)]
    pub tier: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub department: String,
    #[serde(default)]
    pub can_notify_human: String,
    #[serde(default)]
    pub schedules: Vec<Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HireTeammateOptions {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template_member: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub structure_access: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reports_to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub department: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_notify_human: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CloneTeammateOptions {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CrewProvisionOptions {
    pub categories: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub teammates: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_suffix: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub skip_always_general: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HireCrewTeammateOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_suffix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Memory {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub agent_id: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UserProfile {
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub draft_content: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Default)]
pub struct KnowledgeSearchOptions {
    pub query: Option<String>,
    pub domain: Option<String>,
    pub language: Option<String>,
    pub kind: Option<String>,
    pub tag: Option<String>,
    pub space: Option<String>,
    pub workspace_id: Option<String>,
    pub teammate_id: Option<String>,
    pub agent_id: Option<String>,
    pub verified_only: bool,
    pub include_superseded: bool,
    pub expand_related: bool,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct CodeAuditFindingFilter {
    pub pillar: Option<String>,
    pub severity: Option<String>,
    pub verdict: Option<String>,
    pub triage_status: Option<String>,
    pub path: Option<String>,
    pub cwe: Option<String>,
    pub query: Option<String>,
    pub include_fp: bool,
    pub only_new: bool,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct ProxyExchangeFilter {
    pub session_id: Option<String>,
    pub conversation_id: Option<String>,
    pub in_scope_only: bool,
    pub method: Option<String>,
    pub status_class: Option<String>,
    pub mime_category: Option<String>,
    pub hide_static: bool,
    pub source: Option<String>,
    pub modified_only: bool,
    pub intercepted_only: bool,
    pub query: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}
