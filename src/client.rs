use std::collections::HashMap;
use std::future::Future;
use std::net::IpAddr;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use hmac::{Hmac, Mac};
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use reqwest::redirect::Policy;
use reqwest::Method;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::Sha256;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;
use url::Url;

use crate::types::{
    Agent, ApprovalDecision, AutomationEvent, AutomationRun, AutomationRunDetail, ClientToolDef,
    Conversation, ConversationList, Error, HookDecision, Result, RunEvent, RunRecord,
    SendMessageOptions, ServerConfig, TurnResult, API_CONTRACT, DEFAULT_BASE_URL,
};

type HmacSha256 = Hmac<Sha256>;

/// Options for constructing a Proroots [`Client`].
#[derive(Debug, Clone)]
pub struct ClientOptions {
    pub base_url: Option<String>,
    pub auth_token: Option<String>,
    pub config_dir: Option<PathBuf>,
    pub timeout: Duration,
    pub upload_timeout: Duration,
}

impl Default for ClientOptions {
    fn default() -> Self {
        Self {
            base_url: None,
            auth_token: None,
            config_dir: None,
            timeout: Duration::from_secs(30),
            upload_timeout: Duration::from_secs(300),
        }
    }
}

/// Options for [`Client::run_automation`].
#[derive(Debug, Clone, Default, Serialize)]
pub struct RunAutomationOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inputs: Option<Value>,
    pub dry_run: bool,
    pub use_draft: bool,
}

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
pub type ToolHandler = Arc<dyn Fn(Value) -> BoxFuture<'static, std::result::Result<String, String>> + Send + Sync>;
pub type ApprovalHandler = Arc<dyn Fn(RunEvent) -> BoxFuture<'static, ApprovalDecision> + Send + Sync>;
pub type QuestionHandler = Arc<dyn Fn(RunEvent) -> BoxFuture<'static, String> + Send + Sync>;
pub type HookHandler = Arc<dyn Fn(RunEvent) -> BoxFuture<'static, HookDecision> + Send + Sync>;
pub type EventHandler = Arc<dyn Fn(&RunEvent) + Send + Sync>;

/// Callbacks and per-turn options for high-level [`Client::run_turn`] orchestration.
#[derive(Default, Clone)]
pub struct TurnCallbacks {
    pub tool_handlers: HashMap<String, ToolHandler>,
    pub on_pre_tool_use: Option<HookHandler>,
    pub on_post_tool_use: Option<HookHandler>,
    pub on_approval: Option<ApprovalHandler>,
    pub on_question: Option<QuestionHandler>,
    pub on_event: Option<EventHandler>,
    pub output_schema: Option<Value>,
    pub system_prompt: Option<String>,
    pub model_ref: Option<String>,
    pub allowed_tools: Option<Vec<String>>,
    pub max_turns: Option<u32>,
    pub max_cost_usd: Option<f64>,
}

impl TurnCallbacks {
    pub fn with_tool<F, Fut>(mut self, name: impl Into<String>, handler: F) -> Self
    where
        F: Fn(Value) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = std::result::Result<String, String>> + Send + 'static,
    {
        self.tool_handlers.insert(
            name.into(),
            Arc::new(move |input| Box::pin(handler(input))),
        );
        self
    }

    /// Registers a typed client-tool handler that automatically deserializes tool
    /// arguments into `In` before invoking `handler`.
    pub fn with_typed_tool<In, F, Fut>(mut self, name: impl Into<String>, handler: F) -> Self
    where
        In: DeserializeOwned + Send + 'static,
        F: Fn(In) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = std::result::Result<String, String>> + Send + 'static,
    {
        let h = Arc::new(handler);
        self.tool_handlers.insert(
            name.into(),
            Arc::new(move |input| {
                let h = Arc::clone(&h);
                Box::pin(async move {
                    let parsed: In = serde_json::from_value(input)
                        .map_err(|e| format!("invalid tool input: {e}"))?;
                    h(parsed).await
                })
            }),
        );
        self
    }

    pub fn with_pre_tool_use<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(RunEvent) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = HookDecision> + Send + 'static,
    {
        self.on_pre_tool_use = Some(Arc::new(move |ev| Box::pin(handler(ev))));
        self
    }

    pub fn with_post_tool_use<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(RunEvent) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = HookDecision> + Send + 'static,
    {
        self.on_post_tool_use = Some(Arc::new(move |ev| Box::pin(handler(ev))));
        self
    }

    pub fn with_output_schema(mut self, schema: Value) -> Self {
        self.output_schema = Some(schema);
        self
    }

    pub fn with_system_prompt(mut self, prompt: impl Into<String>) -> Self {
        self.system_prompt = Some(prompt.into());
        self
    }

    pub fn with_model_ref(mut self, model_ref: impl Into<String>) -> Self {
        self.model_ref = Some(model_ref.into());
        self
    }

    pub fn with_allowed_tools<I, S>(mut self, tools: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.allowed_tools = Some(tools.into_iter().map(Into::into).collect());
        self
    }

    pub fn with_max_turns(mut self, max_turns: u32) -> Self {
        self.max_turns = Some(max_turns);
        self
    }

    pub fn with_max_cost_usd(mut self, max_cost_usd: f64) -> Self {
        self.max_cost_usd = Some(max_cost_usd);
        self
    }

    pub fn with_approval<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(RunEvent) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = ApprovalDecision> + Send + 'static,
    {
        self.on_approval = Some(Arc::new(move |ev| Box::pin(handler(ev))));
        self
    }

    pub fn with_question<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(RunEvent) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = String> + Send + 'static,
    {
        self.on_question = Some(Arc::new(move |ev| Box::pin(handler(ev))));
        self
    }

    pub fn with_event_observer<F>(mut self, handler: F) -> Self
    where
        F: Fn(&RunEvent) + Send + Sync + 'static,
    {
        self.on_event = Some(Arc::new(handler));
        self
    }
}

/// Thin async client for a running Proroots server.
#[derive(Debug, Clone)]
pub struct Client {
    base_url: String,
    auth_token: String,
    http: reqwest::Client,
    upload_timeout: Duration,
}

impl Client {
    /// Creates a client using `PROROOTS_URL` and `PROROOTS_AUTH_TOKEN` / `PROROOTS_API_KEY`.
    pub fn from_env() -> Result<Self> {
        Self::new(ClientOptions::default())
    }

    /// Creates a client with explicit [`ClientOptions`].
    pub fn new(opts: ClientOptions) -> Result<Self> {
        let base_url = opts
            .base_url
            .filter(|s| !s.trim().is_empty())
            .or_else(|| std::env::var("PROROOTS_URL").ok().filter(|s| !s.trim().is_empty()))
            .or_else(|| crate::spawn::discover_runtime_url(opts.config_dir.as_deref()))
            .unwrap_or_else(|| DEFAULT_BASE_URL.to_string())
            .trim()
            .trim_end_matches('/')
            .to_string();

        let auth_token = opts
            .auth_token
            .or_else(|| std::env::var("PROROOTS_AUTH_TOKEN").ok())
            .or_else(|| std::env::var("PROROOTS_API_KEY").ok())
            .unwrap_or_default()
            .trim()
            .to_string();

        let http = reqwest::Client::builder()
            .redirect(Policy::none())
            .timeout(opts.timeout)
            .build()?;

        Ok(Self {
            base_url,
            auth_token,
            http,
            upload_timeout: opts.upload_timeout,
        })
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    fn check_transport_security(&self) -> Result<()> {
        if self.auth_token.is_empty() {
            return Ok(());
        }
        let parsed = Url::parse(&self.base_url)
            .map_err(|e| Error::InvalidInput(format!("invalid base URL: {e}")))?;
        let scheme = parsed.scheme().to_ascii_lowercase();
        if scheme == "https" || scheme == "wss" {
            return Ok(());
        }
        let host = parsed
            .host_str()
            .unwrap_or("")
            .trim_matches(|c| c == '[' || c == ']')
            .to_ascii_lowercase();
        if host == "localhost" || host == "127.0.0.1" || host == "::1" {
            return Ok(());
        }
        if let Ok(ip) = host.parse::<IpAddr>() {
            if ip.is_loopback() {
                return Ok(());
            }
        }
        Err(Error::InsecureTransport(format!(
            "refusing to transmit auth token over cleartext {scheme}:// to non-loopback host {host:?}; use https://"
        )))
    }

    pub(crate) fn escape_segment(seg: &str) -> Result<String> {
        if seg.is_empty()
            || seg == "."
            || seg == ".."
            || seg.bytes().any(|b| {
                b < 0x20 || b == 0x7f || matches!(b, b'/' | b'\\' | b'?' | b'#' | b'\r' | b'\n')
            })
        {
            return Err(Error::InvalidInput(format!("invalid identifier {seg:?}")));
        }
        Ok(url::form_urlencoded::byte_serialize(seg.as_bytes()).collect())
    }

    fn auth_header_value(&self) -> Result<Option<HeaderValue>> {
        if self.auth_token.is_empty() {
            return Ok(None);
        }
        let val = HeaderValue::from_str(&format!("Bearer {}", self.auth_token))
            .map_err(|e| Error::InvalidInput(format!("invalid auth token header: {e}")))?;
        Ok(Some(val))
    }

    pub(crate) async fn request_json<T: DeserializeOwned, B: Serialize + ?Sized>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
    ) -> Result<T> {
        self.check_transport_security()?;
        let mut req = self
            .http
            .request(method.clone(), format!("{}{}", self.base_url, path));
        if let Some(auth) = self.auth_header_value()? {
            req = req.header(AUTHORIZATION, auth);
        }
        if let Some(b) = body {
            req = req.json(b);
        }
        let resp = req.send().await?;
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(Error::Api {
                method: method.to_string(),
                path: path.to_string(),
                status: status.as_u16(),
                body: text.trim().chars().take(4096).collect(),
            });
        }
        Ok(resp.json::<T>().await?)
    }

    pub(crate) async fn request_empty<B: Serialize + ?Sized>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
    ) -> Result<()> {
        self.check_transport_security()?;
        let mut req = self
            .http
            .request(method.clone(), format!("{}{}", self.base_url, path));
        if let Some(auth) = self.auth_header_value()? {
            req = req.header(AUTHORIZATION, auth);
        }
        if let Some(b) = body {
            req = req.json(b);
        }
        let resp = req.send().await?;
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(Error::Api {
                method: method.to_string(),
                path: path.to_string(),
                status: status.as_u16(),
                body: text.trim().chars().take(4096).collect(),
            });
        }
        Ok(())
    }

    // --- Server / Agents / Models ---

    pub async fn get_config(&self) -> Result<ServerConfig> {
        self.request_json::<ServerConfig, ()>(Method::GET, "/api/config", None)
            .await
    }

    pub async fn check_contract(&self) -> Result<ServerConfig> {
        let cfg = self.get_config().await?;
        if cfg.api_contract != API_CONTRACT {
            return Err(Error::ContractMismatch {
                expected: API_CONTRACT,
                actual: cfg.api_contract,
                version: cfg.version,
            });
        }
        Ok(cfg)
    }

    pub async fn get_version(&self) -> Result<Value> {
        self.request_json::<Value, ()>(Method::GET, "/api/public/version", None)
            .await
    }

    pub async fn list_models(&self) -> Result<Vec<Value>> {
        self.request_json::<Vec<Value>, ()>(Method::GET, "/api/models", None)
            .await
    }

    pub async fn list_agents(&self) -> Result<Vec<Agent>> {
        self.request_json::<Vec<Agent>, ()>(Method::GET, "/api/agents", None)
            .await
    }

    pub async fn get_agent(&self, id: &str) -> Result<Agent> {
        let seg = Self::escape_segment(id)?;
        self.request_json::<Agent, ()>(Method::GET, &format!("/api/agents/{seg}"), None)
            .await
    }

    pub async fn create_agent_yaml(&self, id: &str, yaml: impl Into<Vec<u8>>) -> Result<Agent> {
        self.check_transport_security()?;
        let mut path = "/api/agents".to_string();
        if !id.is_empty() {
            let q: String = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("id", id)
                .finish();
            path.push('?');
            path.push_str(&q);
        }
        let mut req = self
            .http
            .post(format!("{}{}", self.base_url, path))
            .header(CONTENT_TYPE, "application/x-yaml")
            .body(yaml.into());
        if let Some(auth) = self.auth_header_value()? {
            req = req.header(AUTHORIZATION, auth);
        }
        let resp = req.send().await?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(Error::Api {
                method: "POST".into(),
                path,
                status: status.as_u16(),
                body: body.trim().to_string(),
            });
        }
        Ok(resp.json::<Agent>().await?)
    }

    pub async fn delete_agent(&self, id: &str) -> Result<()> {
        let seg = Self::escape_segment(id)?;
        self.request_empty::<()>(Method::DELETE, &format!("/api/agents/{seg}"), None)
            .await
    }

    pub async fn reload_agents(&self) -> Result<Value> {
        self.request_json::<Value, ()>(Method::POST, "/api/agents/reload", None)
            .await
    }

    // --- Conversations ---

    pub async fn create_conversation(&self, title: &str, cwd: Option<&str>) -> Result<Conversation> {
        let mut created: Conversation = self
            .request_json(Method::POST, "/api/conversations", Some(&json!({ "title": title })))
            .await?;
        if let Some(dir) = cwd.filter(|s| !s.is_empty()) {
            if let Err(err) = self.set_conversation_cwd(&created.id, dir).await {
                let _ = self.delete_conversation(&created.id).await;
                return Err(err);
            }
            created.cwd = dir.to_string();
        }
        Ok(created)
    }

    pub async fn get_conversation(&self, id: &str) -> Result<Conversation> {
        let seg = Self::escape_segment(id)?;
        self.request_json::<Conversation, ()>(Method::GET, &format!("/api/conversations/{seg}"), None)
            .await
    }

    pub async fn list_conversations(
        &self,
        cwd: Option<&str>,
        cursor: Option<&str>,
    ) -> Result<ConversationList> {
        let mut serializer = url::form_urlencoded::Serializer::new(String::new());
        if let Some(c) = cwd.filter(|s| !s.is_empty()) {
            serializer.append_pair("cwd", c);
        }
        if let Some(cur) = cursor.filter(|s| !s.is_empty()) {
            serializer.append_pair("cursor", cur);
        }
        let qs = serializer.finish();
        let path = if qs.is_empty() {
            "/api/conversations".to_string()
        } else {
            format!("/api/conversations?{qs}")
        };
        let raw: Value = self.request_json::<Value, ()>(Method::GET, &path, None).await?;
        if raw.is_array() {
            let conversations: Vec<Conversation> = serde_json::from_value(raw)?;
            return Ok(ConversationList {
                conversations,
                next_cursor: String::new(),
            });
        }
        Ok(serde_json::from_value(raw)?)
    }

    pub async fn delete_conversation(&self, id: &str) -> Result<()> {
        let seg = Self::escape_segment(id)?;
        self.request_empty::<()>(Method::DELETE, &format!("/api/conversations/{seg}"), None)
            .await
    }

    pub async fn set_conversation_title(&self, id: &str, title: &str) -> Result<()> {
        let seg = Self::escape_segment(id)?;
        self.request_empty(
            Method::PATCH,
            &format!("/api/conversations/{seg}/title"),
            Some(&json!({ "title": title })),
        )
        .await
    }

    pub async fn set_conversation_cwd(&self, id: &str, cwd: &str) -> Result<()> {
        let seg = Self::escape_segment(id)?;
        self.request_empty(
            Method::PATCH,
            &format!("/api/conversations/{seg}/cwd"),
            Some(&json!({ "cwd": cwd })),
        )
        .await
    }

    pub async fn set_conversation_tool_mode(&self, id: &str, mode: &str) -> Result<()> {
        let seg = Self::escape_segment(id)?;
        self.request_empty(
            Method::PATCH,
            &format!("/api/conversations/{seg}/tool-mode"),
            Some(&json!({ "tool_mode": mode })),
        )
        .await
    }

    /// Updates the conversation's reasoning effort (e.g. `"low"`, `"medium"`, `"high"`).
    pub async fn set_conversation_reasoning_effort(&self, id: &str, effort: &str) -> Result<()> {
        let seg = Self::escape_segment(id)?;
        self.request_empty(
            Method::PATCH,
            &format!("/api/conversations/{seg}/reasoning-effort"),
            Some(&json!({ "reasoning_effort": effort })),
        )
        .await
    }

    /// Sets per-thread isolation via `PATCH /api/conversations/{id}/run-mode`.
    /// Valid values are `""` (workspace default), `"sandbox"`, or `"full"`.
    pub async fn set_conversation_run_mode(&self, id: &str, run_mode: &str) -> Result<()> {
        let seg = Self::escape_segment(id)?;
        self.request_empty(
            Method::PATCH,
            &format!("/api/conversations/{seg}/run-mode"),
            Some(&json!({ "run_mode": run_mode })),
        )
        .await
    }

    pub async fn compact_conversation(&self, id: &str) -> Result<Value> {
        let seg = Self::escape_segment(id)?;
        self.request_json(
            Method::POST,
            &format!("/api/conversations/{seg}/compact"),
            Some(&json!({})),
        )
        .await
    }

    pub async fn undo_conversation(&self, id: &str) -> Result<Value> {
        let seg = Self::escape_segment(id)?;
        self.request_json(
            Method::POST,
            &format!("/api/conversations/{seg}/undo"),
            Some(&json!({})),
        )
        .await
    }

    pub async fn redo_conversation(&self, id: &str) -> Result<Value> {
        let seg = Self::escape_segment(id)?;
        self.request_json(
            Method::POST,
            &format!("/api/conversations/{seg}/redo"),
            Some(&json!({})),
        )
        .await
    }

    pub async fn fork_conversation(&self, id: &str) -> Result<Conversation> {
        let seg = Self::escape_segment(id)?;
        self.request_json::<Conversation, ()>(
            Method::POST,
            &format!("/api/conversations/{seg}/fork"),
            None,
        )
        .await
    }

    pub async fn send_message(
        &self,
        conversation_id: &str,
        agent_id: &str,
        content: &str,
        attachment_ids: &[String],
    ) -> Result<String> {
        self.send_message_with_options(
            conversation_id,
            agent_id,
            content,
            attachment_ids,
            &SendMessageOptions::default(),
        )
        .await
    }

    /// Appends a user message and starts a run with optional per-turn overrides
    /// (`output_schema`, `system_prompt`, `model_ref`, `allowed_tools`, `max_turns`,
    /// `max_cost_usd`, `client_hooks`).
    pub async fn send_message_with_options(
        &self,
        conversation_id: &str,
        agent_id: &str,
        content: &str,
        attachment_ids: &[String],
        opts: &SendMessageOptions,
    ) -> Result<String> {
        let seg = Self::escape_segment(conversation_id)?;
        let mut body = json!({ "agent_id": agent_id, "content": content });
        if !attachment_ids.is_empty() {
            body["attachment_ids"] = json!(attachment_ids);
        }
        if let Some(schema) = &opts.output_schema {
            body["output_schema"] = schema.clone();
        }
        if let Some(sp) = opts.system_prompt.as_deref().filter(|s| !s.is_empty()) {
            body["system_prompt"] = json!(sp);
        }
        if let Some(mr) = opts.model_ref.as_deref().filter(|s| !s.is_empty()) {
            body["model_ref"] = json!(mr);
        }
        if let Some(allowed) = &opts.allowed_tools {
            body["allowed_tools"] = json!(allowed);
        }
        if let Some(mt) = opts.max_turns.filter(|&v| v > 0) {
            body["max_turns"] = json!(mt);
        }
        if let Some(mc) = opts.max_cost_usd.filter(|&v| v > 0.0) {
            body["max_cost_usd"] = json!(mc);
        }
        if !opts.client_hooks.is_empty() {
            body["client_hooks"] = json!(opts.client_hooks);
        }
        let resp: Value = self
            .request_json(
                Method::POST,
                &format!("/api/conversations/{seg}/messages"),
                Some(&body),
            )
            .await?;
        let run_id = resp
            .get("run_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if run_id.is_empty() {
            return Err(Error::InvalidInput(
                "message accepted but server returned no run_id".into(),
            ));
        }
        Ok(run_id)
    }

    pub async fn upload_attachment(
        &self,
        conversation_id: &str,
        filename: &str,
        mime_type: &str,
        data: Vec<u8>,
    ) -> Result<String> {
        self.check_transport_security()?;
        let seg = Self::escape_segment(conversation_id)?;
        let path = format!("/api/conversations/{seg}/attachments");
        let part = reqwest::multipart::Part::bytes(data)
            .file_name(filename.to_string())
            .mime_str(if mime_type.is_empty() {
                "application/octet-stream"
            } else {
                mime_type
            })
            .map_err(|e| Error::InvalidInput(format!("invalid mime type: {e}")))?;
        let form = reqwest::multipart::Form::new().part("file", part);
        let mut req = self
            .http
            .post(format!("{}{}", self.base_url, path))
            .timeout(self.upload_timeout)
            .multipart(form);
        if let Some(auth) = self.auth_header_value()? {
            req = req.header(AUTHORIZATION, auth);
        }
        let resp = req.send().await?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(Error::Api {
                method: "POST".into(),
                path,
                status: status.as_u16(),
                body: body.trim().to_string(),
            });
        }
        let out: Value = resp.json().await?;
        Ok(out
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string())
    }

    // --- Client-Contributed Tools ---

    /// Registers conversation-scoped client tools executed inside this Rust process.
    pub async fn declare_client_tools(
        &self,
        conversation_id: &str,
        tools: &[ClientToolDef],
    ) -> Result<()> {
        let seg = Self::escape_segment(conversation_id)?;
        self.request_empty(
            Method::POST,
            &format!("/api/conversations/{seg}/client-tools"),
            Some(&json!({ "tools": tools })),
        )
        .await
    }

    /// Clears all client tools previously registered on `conversation_id`.
    pub async fn clear_client_tools(&self, conversation_id: &str) -> Result<()> {
        let seg = Self::escape_segment(conversation_id)?;
        self.request_empty::<()>(
            Method::DELETE,
            &format!("/api/conversations/{seg}/client-tools"),
            None,
        )
        .await
    }

    /// Delivers a local client-tool output or error back to an active run.
    pub async fn resolve_client_tool(
        &self,
        run_id: &str,
        request_id: &str,
        output: &str,
        error: &str,
    ) -> Result<()> {
        let seg = Self::escape_segment(run_id)?;
        self.request_empty(
            Method::POST,
            &format!("/api/runs/{seg}/client-tool-result"),
            Some(&json!({
                "request_id": request_id,
                "output": output,
                "error": error
            })),
        )
        .await
    }

    /// Delivers a synchronous `pre_tool_use` or `post_tool_use` hook decision via
    /// `POST /api/runs/{id}/hook-result`.
    pub async fn resolve_client_hook(
        &self,
        run_id: &str,
        hook_id: &str,
        decision: &HookDecision,
    ) -> Result<()> {
        let seg = Self::escape_segment(run_id)?;
        let action = if decision.action.is_empty() {
            "allow"
        } else {
            decision.action.as_str()
        };
        let mut body = json!({
            "hook_id": hook_id,
            "action": action,
        });
        if !decision.reason.is_empty() {
            body["reason"] = json!(decision.reason);
        }
        if let Some(inp) = &decision.updated_input {
            body["updated_input"] = inp.clone();
        }
        if let Some(out) = &decision.updated_output {
            body["updated_output"] = json!(out);
        }
        if !decision.inject_context.is_empty() {
            body["inject_context"] = json!(decision.inject_context);
        }
        self.request_empty(
            Method::POST,
            &format!("/api/runs/{seg}/hook-result"),
            Some(&body),
        )
        .await
    }

    // --- Runs & Live WebSocket Streaming ---

    pub async fn run_agent(
        &self,
        agent_id: &str,
        prompt: &str,
        conversation_id: Option<&str>,
    ) -> Result<String> {
        self.check_transport_security()?;
        let seg = Self::escape_segment(agent_id)?;
        let mut path = format!("/api/agents/{seg}/run");
        if let Some(cid) = conversation_id.filter(|s| !s.is_empty()) {
            let qs: String = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("conversation_id", cid)
                .finish();
            path.push('?');
            path.push_str(&qs);
        }
        let mut req = self
            .http
            .post(format!("{}{}", self.base_url, path))
            .header(CONTENT_TYPE, "text/plain; charset=utf-8")
            .body(prompt.to_string());
        if let Some(auth) = self.auth_header_value()? {
            req = req.header(AUTHORIZATION, auth);
        }
        let resp = req.send().await?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(Error::Api {
                method: "POST".into(),
                path,
                status: status.as_u16(),
                body: body.trim().to_string(),
            });
        }
        let out: Value = resp.json().await?;
        Ok(out
            .get("run_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string())
    }

    pub async fn get_run(&self, run_id: &str) -> Result<RunRecord> {
        let seg = Self::escape_segment(run_id)?;
        self.request_json::<RunRecord, ()>(Method::GET, &format!("/api/runs/{seg}"), None)
            .await
    }

    pub async fn list_runs(&self) -> Result<Vec<RunRecord>> {
        self.request_json::<Vec<RunRecord>, ()>(Method::GET, "/api/runs", None)
            .await
    }

    pub async fn get_run_events(&self, run_id: &str) -> Result<Vec<RunEvent>> {
        let seg = Self::escape_segment(run_id)?;
        self.request_json::<Vec<RunEvent>, ()>(Method::GET, &format!("/api/runs/{seg}/events"), None)
            .await
    }

    pub async fn cancel_run(&self, run_id: &str) -> Result<()> {
        let seg = Self::escape_segment(run_id)?;
        self.request_empty::<()>(Method::POST, &format!("/api/runs/{seg}/cancel"), None)
            .await
    }

    pub async fn approve_tool_call(
        &self,
        run_id: &str,
        approval_id: &str,
        allowed: bool,
        scope: Option<&str>,
    ) -> Result<()> {
        let seg = Self::escape_segment(run_id)?;
        let mut body = json!({ "approval_id": approval_id, "allowed": allowed });
        if let Some(sc) = scope.filter(|s| !s.is_empty()) {
            body["scope"] = json!(sc);
        }
        self.request_empty(Method::POST, &format!("/api/runs/{seg}/approve"), Some(&body))
            .await
    }

    pub async fn answer_question(
        &self,
        run_id: &str,
        question_id: &str,
        answer: &str,
    ) -> Result<()> {
        let seg = Self::escape_segment(run_id)?;
        self.request_empty(
            Method::POST,
            &format!("/api/runs/{seg}/answer-question"),
            Some(&json!({ "question_id": question_id, "answer": answer })),
        )
        .await
    }

    fn ws_run_url(&self, run_id: &str) -> Result<String> {
        let seg = Self::escape_segment(run_id)?;
        let mut parsed = Url::parse(&self.base_url)
            .map_err(|e| Error::InvalidInput(format!("invalid base URL: {e}")))?;
        match parsed.scheme().to_ascii_lowercase().as_str() {
            "http" | "ws" => {
                let _ = parsed.set_scheme("ws");
            }
            "https" | "wss" => {
                let _ = parsed.set_scheme("wss");
            }
            other => {
                return Err(Error::InvalidInput(format!("unsupported scheme {other:?}")));
            }
        }
        let base_path = parsed.path().trim_end_matches('/').to_string();
        parsed.set_path(&format!("{base_path}/api/runs/{seg}/stream"));
        parsed.set_query(None);
        Ok(parsed.to_string())
    }

    /// Streams live [`RunEvent`]s over WebSocket until `run_completed` / `run_failed` or EOF.
    pub async fn stream_run(&self, run_id: &str) -> Result<mpsc::Receiver<Result<RunEvent>>> {
        self.check_transport_security()?;
        let ws_url = self.ws_run_url(run_id)?;
        let mut req = ws_url
            .into_client_request()
            .map_err(|e| Error::InvalidInput(format!("build WS request: {e}")))?;
        if let Some(auth) = self.auth_header_value()? {
            req.headers_mut().insert(AUTHORIZATION, auth);
        }
        let (ws_stream, _) = tokio_tungstenite::connect_async(req).await?;
        let (_, mut read) = ws_stream.split();
        let (tx, rx) = mpsc::channel(64);

        tokio::spawn(async move {
            while let Some(msg) = read.next().await {
                match msg {
                    Ok(Message::Text(txt)) => match serde_json::from_str::<RunEvent>(&txt) {
                        Ok(ev) => {
                            let terminal = ev.event_type == "run_completed" || ev.event_type == "run_failed";
                            if tx.send(Ok(ev)).await.is_err() || terminal {
                                break;
                            }
                        }
                        Err(e) => {
                            let _ = tx.send(Err(Error::Json(e))).await;
                            break;
                        }
                    },
                    Ok(Message::Binary(bin)) => match serde_json::from_slice::<RunEvent>(&bin) {
                        Ok(ev) => {
                            let terminal = ev.event_type == "run_completed" || ev.event_type == "run_failed";
                            if tx.send(Ok(ev)).await.is_err() || terminal {
                                break;
                            }
                        }
                        Err(e) => {
                            let _ = tx.send(Err(Error::Json(e))).await;
                            break;
                        }
                    },
                    Ok(Message::Close(_)) => break,
                    Ok(_) => continue,
                    Err(e) => {
                        let _ = tx.send(Err(Error::WebSocket(e))).await;
                        break;
                    }
                }
            }
        });

        Ok(rx)
    }

    /// Sends a message, streams live events, invokes registered client tool,
    /// approval, and question callbacks, and returns the completed [`TurnResult`].
    pub async fn run_turn(
        &self,
        conversation_id: &str,
        agent_id: &str,
        content: &str,
        attachment_ids: &[String],
        callbacks: TurnCallbacks,
    ) -> Result<TurnResult> {
        let mut client_hooks = Vec::new();
        if callbacks.on_pre_tool_use.is_some() {
            client_hooks.push("pre_tool_use".to_string());
        }
        if callbacks.on_post_tool_use.is_some() {
            client_hooks.push("post_tool_use".to_string());
        }
        let msg_opts = SendMessageOptions {
            output_schema: callbacks.output_schema.clone(),
            system_prompt: callbacks.system_prompt.clone(),
            model_ref: callbacks.model_ref.clone(),
            allowed_tools: callbacks.allowed_tools.clone(),
            max_turns: callbacks.max_turns,
            max_cost_usd: callbacks.max_cost_usd,
            client_hooks,
        };
        let run_id = self
            .send_message_with_options(conversation_id, agent_id, content, attachment_ids, &msg_opts)
            .await?;
        let mut rx = self.stream_run(&run_id).await?;
        let mut res = TurnResult {
            run_id: run_id.clone(),
            status: "cancelled".to_string(),
            ..Default::default()
        };
        let mut join_handles = Vec::new();

        while let Some(item) = rx.recv().await {
            let ev = item?;
            if let Some(obs) = &callbacks.on_event {
                obs(&ev);
            }
            match ev.event_type.as_str() {
                "model_chunk" => res.text.push_str(&ev.content),
                "thinking_chunk" => res.thinking.push_str(&ev.content),
                "client_tool_request" => {
                    let client = self.clone();
                    let rid = run_id.clone();
                    let req_id = ev.approval_id.clone();
                    let tool = ev.tool.clone();
                    let input = ev.input.clone();
                    let handler = callbacks.tool_handlers.get(&tool).cloned();
                    join_handles.push(tokio::spawn(async move {
                        let (out, err_msg) = match handler {
                            Some(h) => match h(input).await {
                                Ok(o) => (o, String::new()),
                                Err(e) => (String::new(), e),
                            },
                            None => (
                                String::new(),
                                format!("no client tool handler registered for {tool:?}"),
                            ),
                        };
                        let _ = client.resolve_client_tool(&rid, &req_id, &out, &err_msg).await;
                    }));
                }
                "approval_request" => {
                    let client = self.clone();
                    let rid = run_id.clone();
                    let ev_clone = ev.clone();
                    let handler = callbacks.on_approval.clone();
                    join_handles.push(tokio::spawn(async move {
                        let dec = match handler {
                            Some(h) => h(ev_clone.clone()).await,
                            None => ApprovalDecision::deny(),
                        };
                        let _ = client
                            .approve_tool_call(
                                &rid,
                                &ev_clone.approval_id,
                                dec.allowed,
                                dec.scope.as_deref(),
                            )
                            .await;
                    }));
                }
                "hook_request" => {
                    let client = self.clone();
                    let rid = run_id.clone();
                    let ev_clone = ev.clone();
                    let pre = callbacks.on_pre_tool_use.clone();
                    let post = callbacks.on_post_tool_use.clone();
                    join_handles.push(tokio::spawn(async move {
                        let dec = match ev_clone.hook_event.as_str() {
                            "pre_tool_use" => match pre {
                                Some(h) => h(ev_clone.clone()).await,
                                None => HookDecision::allow(),
                            },
                            "post_tool_use" => match post {
                                Some(h) => h(ev_clone.clone()).await,
                                None => HookDecision::allow(),
                            },
                            _ => HookDecision::allow(),
                        };
                        let _ = client
                            .resolve_client_hook(&rid, &ev_clone.hook_id, &dec)
                            .await;
                    }));
                }
                "question_request" => {
                    let client = self.clone();
                    let rid = run_id.clone();
                    let ev_clone = ev.clone();
                    let handler = callbacks.on_question.clone();
                    join_handles.push(tokio::spawn(async move {
                        let ans = match handler {
                            Some(h) => h(ev_clone.clone()).await,
                            None => String::new(),
                        };
                        let _ = client
                            .answer_question(&rid, &ev_clone.question_id, &ans)
                            .await;
                    }));
                }
                "run_completed" => {
                    res.status = "completed".to_string();
                    res.prompt_tokens = ev.prompt_tokens;
                    res.completion_tokens = ev.completion_tokens;
                    res.total_tokens = ev.total_tokens;
                    res.cost_usd = ev.cost_usd;
                    res.turns = ev.turns;
                    if !ev.structured_output.is_null() {
                        res.structured_output = Some(ev.structured_output.clone());
                    }
                    res.duration_ms = ev.duration_ms;
                }
                "run_failed" => {
                    res.status = "failed".to_string();
                    res.error = ev.error.clone();
                }
                _ => {}
            }
            res.events.push(ev);
        }

        for h in join_handles {
            let _ = h.await;
        }
        Ok(res)
    }

    // --- Automations & Webhooks ---

    pub async fn list_automations(&self) -> Result<Vec<Value>> {
        self.request_json::<Vec<Value>, ()>(Method::GET, "/api/automations", None)
            .await
    }

    pub async fn get_automation(&self, id: &str) -> Result<Value> {
        let seg = Self::escape_segment(id)?;
        self.request_json::<Value, ()>(Method::GET, &format!("/api/automations/{seg}"), None)
            .await
    }

    pub async fn create_automation(&self, payload: &Value) -> Result<Value> {
        self.request_json(Method::POST, "/api/automations", Some(payload))
            .await
    }

    pub async fn update_automation(&self, id: &str, payload: &Value) -> Result<Value> {
        let seg = Self::escape_segment(id)?;
        self.request_json(Method::PUT, &format!("/api/automations/{seg}"), Some(payload))
            .await
    }

    pub async fn delete_automation(&self, id: &str) -> Result<()> {
        let seg = Self::escape_segment(id)?;
        self.request_empty::<()>(Method::DELETE, &format!("/api/automations/{seg}"), None)
            .await
    }

    pub async fn publish_automation(&self, id: &str) -> Result<Value> {
        let seg = Self::escape_segment(id)?;
        self.request_json::<Value, ()>(
            Method::POST,
            &format!("/api/automations/{seg}/publish"),
            None,
        )
        .await
    }

    pub async fn run_automation(
        &self,
        id: &str,
        opts: &RunAutomationOptions,
    ) -> Result<AutomationRun> {
        let seg = Self::escape_segment(id)?;
        self.request_json(Method::POST, &format!("/api/automations/{seg}/run"), Some(opts))
            .await
    }

    pub async fn get_automation_run(&self, run_id: &str) -> Result<AutomationRunDetail> {
        let seg = Self::escape_segment(run_id)?;
        self.request_json::<AutomationRunDetail, ()>(
            Method::GET,
            &format!("/api/automation-runs/{seg}"),
            None,
        )
        .await
    }

    pub async fn cancel_automation_run(&self, run_id: &str) -> Result<()> {
        let seg = Self::escape_segment(run_id)?;
        self.request_empty::<()>(
            Method::POST,
            &format!("/api/automation-runs/{seg}/cancel"),
            None,
        )
        .await
    }

    pub async fn approve_automation_run(&self, run_id: &str, note: &str) -> Result<AutomationRun> {
        let seg = Self::escape_segment(run_id)?;
        self.request_json(
            Method::POST,
            &format!("/api/automation-runs/{seg}/approve"),
            Some(&json!({ "note": note })),
        )
        .await
    }

    pub async fn reject_automation_run(&self, run_id: &str, note: &str) -> Result<AutomationRun> {
        let seg = Self::escape_segment(run_id)?;
        self.request_json(
            Method::POST,
            &format!("/api/automation-runs/{seg}/reject"),
            Some(&json!({ "note": note })),
        )
        .await
    }

    /// Fires `POST /api/hooks/automation/{id}`, signing the JSON body with
    /// `X-Proroots-Signature: sha256=<hex>` when `webhook_secret` is provided.
    pub async fn trigger_automation_webhook(
        &self,
        id: &str,
        payload: &Value,
        webhook_secret: Option<&str>,
    ) -> Result<AutomationRun> {
        self.check_transport_security()?;
        let seg = Self::escape_segment(id)?;
        let path = format!("/api/hooks/automation/{seg}");
        let raw = serde_json::to_vec(payload)?;
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        if let Some(auth) = self.auth_header_value()? {
            headers.insert(AUTHORIZATION, auth);
        }
        if let Some(secret) = webhook_secret.filter(|s| !s.is_empty()) {
            let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
                .map_err(|e| Error::InvalidInput(format!("invalid webhook secret: {e}")))?;
            mac.update(&raw);
            let sig = format!("sha256={}", hex::encode(mac.finalize().into_bytes()));
            headers.insert(
                "X-Proroots-Signature",
                HeaderValue::from_str(&sig)
                    .map_err(|e| Error::InvalidInput(format!("signature header: {e}")))?,
            );
        }
        let resp = self
            .http
            .post(format!("{}{}", self.base_url, path))
            .headers(headers)
            .body(raw)
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(Error::Api {
                method: "POST".into(),
                path,
                status: status.as_u16(),
                body: body.trim().to_string(),
            });
        }
        Ok(resp.json::<AutomationRun>().await?)
    }

    /// Streams live SSE [`AutomationEvent`] updates from
    /// `GET /api/automation-runs/{run_id}/events` until `run_finished`.
    pub async fn stream_automation_run(
        &self,
        run_id: &str,
    ) -> Result<mpsc::Receiver<Result<AutomationEvent>>> {
        self.check_transport_security()?;
        let seg = Self::escape_segment(run_id)?;
        let path = format!("/api/automation-runs/{seg}/events");
        let mut req = self
            .http
            .get(format!("{}{}", self.base_url, path))
            .header(ACCEPT, "text/event-stream");
        if let Some(auth) = self.auth_header_value()? {
            req = req.header(AUTHORIZATION, auth);
        }
        let resp = req.send().await?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(Error::Api {
                method: "GET".into(),
                path,
                status: status.as_u16(),
                body: body.trim().to_string(),
            });
        }

        let (tx, rx) = mpsc::channel(32);
        let mut bytes_stream = resp.bytes_stream();
        tokio::spawn(async move {
            let mut buf = String::new();
            while let Some(chunk) = bytes_stream.next().await {
                match chunk {
                    Ok(bytes) => {
                        buf.push_str(&String::from_utf8_lossy(&bytes));
                        while let Some(idx) = buf.find('\n') {
                            let line = buf[..idx].trim_end_matches('\r').to_string();
                            buf.drain(..=idx);
                            if let Some(rest) = line.strip_prefix("data:") {
                                let data = rest.trim();
                                if data.is_empty() {
                                    continue;
                                }
                                if let Ok(raw_val) = serde_json::from_str::<Value>(data) {
                                    if let Ok(mut ev) =
                                        serde_json::from_value::<AutomationEvent>(raw_val.clone())
                                    {
                                        ev.raw = raw_val;
                                        let done = ev.event_type == "run_finished";
                                        if tx.send(Ok(ev)).await.is_err() || done {
                                            return;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Err(Error::Http(e))).await;
                        return;
                    }
                }
            }
        });
        Ok(rx)
    }

    // --- Recall & Teams ---

    pub async fn search_recall(&self, query: &str, limit: Option<u32>) -> Result<Vec<Value>> {
        let mut s = url::form_urlencoded::Serializer::new(String::new());
        s.append_pair("q", query);
        if let Some(l) = limit.filter(|&v| v > 0) {
            s.append_pair("limit", &l.to_string());
        }
        let path = format!("/api/recall?{}", s.finish());
        self.request_json::<Vec<Value>, ()>(Method::GET, &path, None)
            .await
    }

    pub async fn list_team(&self) -> Result<Value> {
        self.request_json::<Value, ()>(Method::GET, "/api/team", None)
            .await
    }

    pub async fn list_channels(&self) -> Result<Vec<Value>> {
        self.request_json::<Vec<Value>, ()>(Method::GET, "/api/team/channels", None)
            .await
    }

    pub async fn send_channel_message(&self, channel_id: &str, content: &str) -> Result<Value> {
        let seg = Self::escape_segment(channel_id)?;
        self.request_json(
            Method::POST,
            &format!("/api/team/channels/{seg}/messages"),
            Some(&json!({ "content": content })),
        )
        .await
    }
}
