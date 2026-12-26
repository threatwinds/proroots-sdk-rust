use reqwest::Method;
use serde_json::{json, Value};

use crate::client::Client;
use crate::types::{
    CloneTeammateOptions, CodeAuditFindingFilter, ConversationMessage, ConversationMessagesPage,
    ConversationTabsState, CrewProvisionOptions, Error, HireCrewTeammateOptions,
    HireTeammateOptions, KnowledgeSearchOptions, Memory, ProxyExchangeFilter, Result,
    TabActionRequest, Teammate, UserProfile, Workspace, WorkspaceOptions,
};

impl Client {
    // --- Conversations & Stateful Workspace Tabs ---

    /// Binds a conversation to a workspace ID (`PATCH /api/conversations/{id}/workspace`).
    /// Pass `""` to unbind back to an ephemeral workspace.
    pub async fn set_conversation_workspace(&self, id: &str, workspace_id: &str) -> Result<()> {
        let seg = Self::escape_segment(id)?;
        self.request_empty(
            Method::PATCH,
            &format!("/api/conversations/{seg}/workspace"),
            Some(&json!({ "workspace_id": workspace_id })),
        )
        .await
    }

    /// Arms (or clears with `""`) a conversation's selected model (`PATCH /api/conversations/{id}/model`).
    pub async fn set_conversation_model(&self, id: &str, model_ref: &str) -> Result<()> {
        let seg = Self::escape_segment(id)?;
        self.request_empty(
            Method::PATCH,
            &format!("/api/conversations/{seg}/model"),
            Some(&json!({ "model_ref": model_ref })),
        )
        .await
    }

    /// Selects an agent on a conversation (`PATCH /api/conversations/{id}/agent`).
    pub async fn set_conversation_agent(&self, id: &str, agent_id: &str) -> Result<()> {
        let seg = Self::escape_segment(id)?;
        self.request_empty(
            Method::PATCH,
            &format!("/api/conversations/{seg}/agent"),
            Some(&json!({ "agent_id": agent_id })),
        )
        .await
    }

    /// Fetches paginated transcript messages (`GET /api/conversations/{id}/messages`).
    pub async fn list_conversation_messages(
        &self,
        id: &str,
        limit: Option<u32>,
        before_id: Option<i64>,
    ) -> Result<ConversationMessagesPage> {
        let seg = Self::escape_segment(id)?;
        let mut s = url::form_urlencoded::Serializer::new(String::new());
        if let Some(l) = limit.filter(|&v| v > 0) {
            s.append_pair("limit", &l.to_string());
        }
        if let Some(b) = before_id.filter(|&v| v > 0) {
            s.append_pair("before_id", &b.to_string());
        }
        let qs = s.finish();
        let path = if qs.is_empty() {
            format!("/api/conversations/{seg}/messages")
        } else {
            format!("/api/conversations/{seg}/messages?{qs}")
        };
        self.request_json::<ConversationMessagesPage, ()>(Method::GET, &path, None)
            .await
    }

    /// Inspects Stateful Workspace tabs and context mode (`GET /api/conversations/{id}/tabs`).
    pub async fn get_conversation_tabs(&self, id: &str) -> Result<ConversationTabsState> {
        let seg = Self::escape_segment(id)?;
        self.request_json::<ConversationTabsState, ()>(
            Method::GET,
            &format!("/api/conversations/{seg}/tabs"),
            None,
        )
        .await
    }

    /// Reads one Stateful Workspace tab's live viewport (`GET /api/conversations/{id}/tabs/content`).
    pub async fn get_conversation_tab_content(&self, id: &str, tab_id: &str) -> Result<Value> {
        let seg = Self::escape_segment(id)?;
        if tab_id.trim().is_empty() {
            return Err(Error::InvalidInput("tab_id is required".into()));
        }
        let qs: String = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("tab_id", tab_id)
            .finish();
        self.request_json::<Value, ()>(
            Method::GET,
            &format!("/api/conversations/{seg}/tabs/content?{qs}"),
            None,
        )
        .await
    }

    /// Executes a Stateful Workspace tab action (`POST /api/conversations/{id}/tabs`).
    pub async fn update_conversation_tabs(
        &self,
        id: &str,
        req: &TabActionRequest,
    ) -> Result<ConversationTabsState> {
        let seg = Self::escape_segment(id)?;
        self.request_json(
            Method::POST,
            &format!("/api/conversations/{seg}/tabs"),
            Some(req),
        )
        .await
    }

    /// Sets per-conversation context mode (`""`, `"classic"`, or `"stateful"`).
    pub async fn set_conversation_context_mode(
        &self,
        id: &str,
        context_mode: &str,
    ) -> Result<ConversationTabsState> {
        self.update_conversation_tabs(
            id,
            &TabActionRequest {
                action: "set_mode".to_string(),
                context_mode: Some(context_mode.to_string()),
                ..Default::default()
            },
        )
        .await
    }

    // --- Workspaces ---

    pub async fn list_workspaces(&self) -> Result<Vec<Workspace>> {
        self.request_json::<Vec<Workspace>, ()>(Method::GET, "/api/workspaces", None)
            .await
    }

    pub async fn get_workspace(&self, workspace_id: &str) -> Result<Workspace> {
        let seg = Self::escape_segment(workspace_id)?;
        self.request_json::<Workspace, ()>(Method::GET, &format!("/api/workspaces/{seg}"), None)
            .await
    }

    pub async fn create_workspace(&self, opts: &WorkspaceOptions) -> Result<Workspace> {
        self.request_json(Method::POST, "/api/workspaces", Some(opts))
            .await
    }

    pub async fn update_workspace(
        &self,
        workspace_id: &str,
        opts: &WorkspaceOptions,
    ) -> Result<Workspace> {
        let seg = Self::escape_segment(workspace_id)?;
        self.request_json(Method::PATCH, &format!("/api/workspaces/{seg}"), Some(opts))
            .await
    }

    pub async fn delete_workspace(&self, workspace_id: &str) -> Result<()> {
        let seg = Self::escape_segment(workspace_id)?;
        self.request_empty::<()>(Method::DELETE, &format!("/api/workspaces/{seg}"), None)
            .await
    }

    // --- Team, Multi-Project Crew, Channels, Work Orders & Peer Activity ---

    pub async fn hire_teammate(&self, opts: &HireTeammateOptions) -> Result<Teammate> {
        self.request_json(Method::POST, "/api/team/teammates", Some(opts))
            .await
    }

    pub async fn clone_teammate(
        &self,
        teammate_id: &str,
        opts: &CloneTeammateOptions,
    ) -> Result<Teammate> {
        let seg = Self::escape_segment(teammate_id)?;
        self.request_json(
            Method::POST,
            &format!("/api/team/teammates/{seg}/clone"),
            Some(opts),
        )
        .await
    }

    pub async fn get_teammate(&self, teammate_id: &str) -> Result<Teammate> {
        let seg = Self::escape_segment(teammate_id)?;
        self.request_json::<Teammate, ()>(
            Method::GET,
            &format!("/api/team/teammates/{seg}"),
            None,
        )
        .await
    }

    pub async fn update_teammate(&self, teammate_id: &str, patch: &Value) -> Result<Teammate> {
        let seg = Self::escape_segment(teammate_id)?;
        self.request_json(
            Method::PUT,
            &format!("/api/team/teammates/{seg}"),
            Some(patch),
        )
        .await
    }

    pub async fn delete_teammate(&self, teammate_id: &str) -> Result<()> {
        let seg = Self::escape_segment(teammate_id)?;
        self.request_empty::<()>(
            Method::DELETE,
            &format!("/api/team/teammates/{seg}"),
            None,
        )
        .await
    }

    pub async fn create_channel(
        &self,
        name: &str,
        description: &str,
        workspace_id: Option<&str>,
    ) -> Result<Value> {
        let mut body = json!({ "name": name, "description": description });
        if let Some(ws) = workspace_id.filter(|s| !s.is_empty()) {
            body["workspace_id"] = json!(ws);
        }
        self.request_json(Method::POST, "/api/team/channels", Some(&body))
            .await
    }

    pub async fn get_channel(&self, channel_id: &str) -> Result<Value> {
        let seg = Self::escape_segment(channel_id)?;
        self.request_json::<Value, ()>(Method::GET, &format!("/api/team/channels/{seg}"), None)
            .await
    }

    pub async fn list_channel_messages(
        &self,
        channel_id: &str,
        limit: Option<u32>,
        before_id: Option<i64>,
    ) -> Result<Vec<ConversationMessage>> {
        let seg = Self::escape_segment(channel_id)?;
        let mut s = url::form_urlencoded::Serializer::new(String::new());
        if let Some(l) = limit.filter(|&v| v > 0) {
            s.append_pair("limit", &l.to_string());
        }
        if let Some(b) = before_id.filter(|&v| v > 0) {
            s.append_pair("before_id", &b.to_string());
        }
        let qs = s.finish();
        let path = if qs.is_empty() {
            format!("/api/team/channels/{seg}/messages")
        } else {
            format!("/api/team/channels/{seg}/messages?{qs}")
        };
        let raw: Value = self.request_json::<Value, ()>(Method::GET, &path, None).await?;
        if raw.is_array() {
            return Ok(serde_json::from_value(raw)?);
        }
        let page: ConversationMessagesPage = serde_json::from_value(raw)?;
        Ok(page.messages)
    }

    pub async fn set_channel_workspace(
        &self,
        channel_id: &str,
        workspace_id: &str,
    ) -> Result<Value> {
        let seg = Self::escape_segment(channel_id)?;
        self.request_json(
            Method::PUT,
            &format!("/api/team/channels/{seg}/workspace"),
            Some(&json!({ "workspace_id": workspace_id })),
        )
        .await
    }

    pub async fn add_channel_member(
        &self,
        channel_id: &str,
        teammate_id: &str,
        role: Option<&str>,
    ) -> Result<()> {
        let seg = Self::escape_segment(channel_id)?;
        let mut body = json!({ "kind": "teammate", "ref_id": teammate_id });
        if let Some(r) = role.filter(|s| !s.is_empty()) {
            body["role"] = json!(r);
        }
        self.request_empty(
            Method::POST,
            &format!("/api/team/channels/{seg}/members"),
            Some(&body),
        )
        .await
    }

    pub async fn remove_channel_member(&self, channel_id: &str, teammate_id: &str) -> Result<()> {
        let c_seg = Self::escape_segment(channel_id)?;
        let t_seg = Self::escape_segment(teammate_id)?;
        self.request_empty::<()>(
            Method::DELETE,
            &format!("/api/team/channels/{c_seg}/members/teammate/{t_seg}"),
            None,
        )
        .await
    }

    pub async fn delete_channel(&self, channel_id: &str) -> Result<()> {
        let seg = Self::escape_segment(channel_id)?;
        self.request_empty::<()>(Method::DELETE, &format!("/api/team/channels/{seg}"), None)
            .await
    }

    pub async fn list_work_orders(
        &self,
        status: Option<&str>,
        teammate_id: Option<&str>,
        batch_id: Option<&str>,
    ) -> Result<Vec<Value>> {
        let mut s = url::form_urlencoded::Serializer::new(String::new());
        if let Some(st) = status.filter(|v| !v.is_empty()) {
            s.append_pair("status", st);
        }
        if let Some(tm) = teammate_id.filter(|v| !v.is_empty()) {
            s.append_pair("teammate_id", tm);
        }
        if let Some(b) = batch_id.filter(|v| !v.is_empty()) {
            s.append_pair("batch_id", b);
        }
        let qs = s.finish();
        let path = if qs.is_empty() {
            "/api/team/work-orders".to_string()
        } else {
            format!("/api/team/work-orders?{qs}")
        };
        let raw: Value = self.request_json::<Value, ()>(Method::GET, &path, None).await?;
        Ok(raw
            .get("work_orders")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default())
    }

    pub async fn list_peer_threads(&self) -> Result<Vec<Value>> {
        let raw: Value = self
            .request_json::<Value, ()>(Method::GET, "/api/team/peer-threads", None)
            .await?;
        Ok(raw
            .get("peer_threads")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default())
    }

    pub async fn get_peer_thread_messages(
        &self,
        thread_id: &str,
        limit: Option<u32>,
    ) -> Result<Value> {
        let seg = Self::escape_segment(thread_id)?;
        let path = match limit.filter(|&v| v > 0) {
            Some(l) => format!("/api/team/peer-threads/{seg}/messages?limit={l}"),
            None => format!("/api/team/peer-threads/{seg}/messages"),
        };
        self.request_json::<Value, ()>(Method::GET, &path, None)
            .await
    }

    pub async fn get_crew_catalog(&self) -> Result<Vec<Value>> {
        self.request_json::<Vec<Value>, ()>(Method::GET, "/api/admin/crew", None)
            .await
    }

    pub async fn provision_crew(&self, opts: &CrewProvisionOptions) -> Result<Value> {
        self.request_json(Method::POST, "/api/admin/crew/provision", Some(opts))
            .await
    }

    pub async fn hire_crew_teammate(
        &self,
        template_name: &str,
        opts: &HireCrewTeammateOptions,
    ) -> Result<Value> {
        let seg = Self::escape_segment(template_name)?;
        self.request_json(
            Method::POST,
            &format!("/api/admin/crew/teammates/{seg}/hire"),
            Some(opts),
        )
        .await
    }

    // --- Cognitive Memory, Profile & Hybrid Knowledge Graph ---

    pub async fn get_user_profile(&self) -> Result<UserProfile> {
        self.request_json::<UserProfile, ()>(Method::GET, "/api/user-profile", None)
            .await
    }

    pub async fn save_user_profile(&self, content: &str) -> Result<UserProfile> {
        self.request_json(
            Method::POST,
            "/api/user-profile",
            Some(&json!({ "content": content })),
        )
        .await
    }

    pub async fn list_memories(&self) -> Result<Vec<Memory>> {
        self.request_json::<Vec<Memory>, ()>(Method::GET, "/api/memories", None)
            .await
    }

    pub async fn create_memory(&self, content: &str) -> Result<Memory> {
        self.request_json(
            Method::POST,
            "/api/memories",
            Some(&json!({ "content": content })),
        )
        .await
    }

    pub async fn approve_memory(&self, memory_id: &str) -> Result<Memory> {
        let seg = Self::escape_segment(memory_id)?;
        self.request_json::<Memory, ()>(
            Method::POST,
            &format!("/api/memories/{seg}/approve"),
            None,
        )
        .await
    }

    pub async fn delete_memory(&self, memory_id: &str) -> Result<()> {
        let seg = Self::escape_segment(memory_id)?;
        self.request_empty::<()>(Method::DELETE, &format!("/api/memories/{seg}"), None)
            .await
    }

    pub async fn list_agent_memories(&self, agent_id: &str) -> Result<Vec<Memory>> {
        let seg = Self::escape_segment(agent_id)?;
        self.request_json::<Vec<Memory>, ()>(
            Method::GET,
            &format!("/api/agents/{seg}/memories"),
            None,
        )
        .await
    }

    pub async fn create_agent_memory(&self, agent_id: &str, content: &str) -> Result<Memory> {
        let seg = Self::escape_segment(agent_id)?;
        self.request_json(
            Method::POST,
            &format!("/api/agents/{seg}/memories"),
            Some(&json!({ "content": content })),
        )
        .await
    }

    pub async fn search_knowledge(&self, opts: &KnowledgeSearchOptions) -> Result<Value> {
        let mut s = url::form_urlencoded::Serializer::new(String::new());
        for (k, v) in [
            ("q", opts.query.as_deref()),
            ("domain", opts.domain.as_deref()),
            ("language", opts.language.as_deref()),
            ("kind", opts.kind.as_deref()),
            ("tag", opts.tag.as_deref()),
            ("space", opts.space.as_deref()),
            ("workspace_id", opts.workspace_id.as_deref()),
            ("teammate_id", opts.teammate_id.as_deref()),
            ("agent_id", opts.agent_id.as_deref()),
        ] {
            if let Some(val) = v.filter(|x| !x.is_empty()) {
                s.append_pair(k, val);
            }
        }
        if opts.verified_only {
            s.append_pair("verified", "true");
        }
        if opts.include_superseded {
            s.append_pair("include_superseded", "true");
        }
        if opts.expand_related {
            s.append_pair("expand_related", "true");
        }
        if let Some(l) = opts.limit.filter(|&v| v > 0) {
            s.append_pair("limit", &l.to_string());
        }
        if let Some(o) = opts.offset.filter(|&v| v > 0) {
            s.append_pair("offset", &o.to_string());
        }
        let qs = s.finish();
        let path = if qs.is_empty() {
            "/api/knowledge".to_string()
        } else {
            format!("/api/knowledge?{qs}")
        };
        self.request_json::<Value, ()>(Method::GET, &path, None)
            .await
    }

    pub async fn get_knowledge_stats(&self) -> Result<Value> {
        self.request_json::<Value, ()>(Method::GET, "/api/knowledge/stats", None)
            .await
    }

    pub async fn get_knowledge(&self, entry_id: &str) -> Result<Value> {
        let seg = Self::escape_segment(entry_id)?;
        self.request_json::<Value, ()>(Method::GET, &format!("/api/knowledge/{seg}"), None)
            .await
    }

    pub async fn create_knowledge(&self, payload: &Value) -> Result<Value> {
        self.request_json(Method::POST, "/api/knowledge", Some(payload))
            .await
    }

    pub async fn delete_knowledge(&self, entry_id: &str) -> Result<()> {
        let seg = Self::escape_segment(entry_id)?;
        self.request_empty::<()>(Method::DELETE, &format!("/api/knowledge/{seg}"), None)
            .await
    }

    pub async fn get_knowledge_graph(
        &self,
        space: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Value> {
        let mut s = url::form_urlencoded::Serializer::new(String::new());
        if let Some(sp) = space.filter(|v| !v.is_empty()) {
            s.append_pair("space", sp);
        }
        if let Some(l) = limit.filter(|&v| v > 0) {
            s.append_pair("limit", &l.to_string());
        }
        let qs = s.finish();
        let path = if qs.is_empty() {
            "/api/knowledge/graph".to_string()
        } else {
            format!("/api/knowledge/graph?{qs}")
        };
        self.request_json::<Value, ()>(Method::GET, &path, None)
            .await
    }

    // --- Code Audit, Reverse Lab & Traffic Lab ---

    pub async fn start_code_audit(&self, workspace_id: &str, options: &Value) -> Result<Value> {
        let seg = Self::escape_segment(workspace_id)?;
        self.request_json(
            Method::POST,
            &format!("/api/workspaces/{seg}/audits"),
            Some(options),
        )
        .await
    }

    pub async fn list_workspace_code_audits(
        &self,
        workspace_id: &str,
        branch: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Vec<Value>> {
        let seg = Self::escape_segment(workspace_id)?;
        let mut s = url::form_urlencoded::Serializer::new(String::new());
        if let Some(br) = branch.filter(|v| !v.is_empty()) {
            s.append_pair("branch", br);
        }
        if let Some(l) = limit.filter(|&v| v > 0) {
            s.append_pair("limit", &l.to_string());
        }
        let qs = s.finish();
        let path = if qs.is_empty() {
            format!("/api/workspaces/{seg}/audits")
        } else {
            format!("/api/workspaces/{seg}/audits?{qs}")
        };
        let raw: Value = self.request_json::<Value, ()>(Method::GET, &path, None).await?;
        Ok(raw
            .get("scans")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default())
    }

    pub async fn list_workspace_code_audit_branches(&self, workspace_id: &str) -> Result<Value> {
        let seg = Self::escape_segment(workspace_id)?;
        self.request_json::<Value, ()>(
            Method::GET,
            &format!("/api/workspaces/{seg}/audits/branches"),
            None,
        )
        .await
    }

    pub async fn list_code_audits(
        &self,
        workspace_id: Option<&str>,
        branch: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Vec<Value>> {
        let mut s = url::form_urlencoded::Serializer::new(String::new());
        if let Some(ws) = workspace_id.filter(|v| !v.is_empty()) {
            s.append_pair("workspace_id", ws);
        }
        if let Some(br) = branch.filter(|v| !v.is_empty()) {
            s.append_pair("branch", br);
        }
        if let Some(l) = limit.filter(|&v| v > 0) {
            s.append_pair("limit", &l.to_string());
        }
        let qs = s.finish();
        let path = if qs.is_empty() {
            "/api/audits".to_string()
        } else {
            format!("/api/audits?{qs}")
        };
        let raw: Value = self.request_json::<Value, ()>(Method::GET, &path, None).await?;
        Ok(raw
            .get("scans")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default())
    }

    pub async fn get_code_audit(&self, scan_id: &str) -> Result<Value> {
        let seg = Self::escape_segment(scan_id)?;
        self.request_json::<Value, ()>(Method::GET, &format!("/api/audits/{seg}"), None)
            .await
    }

    pub async fn cancel_code_audit(&self, scan_id: &str) -> Result<Value> {
        let seg = Self::escape_segment(scan_id)?;
        self.request_json::<Value, ()>(
            Method::POST,
            &format!("/api/audits/{seg}/cancel"),
            None,
        )
        .await
    }

    pub async fn list_code_audit_findings(
        &self,
        scan_id: &str,
        f: &CodeAuditFindingFilter,
    ) -> Result<Value> {
        let seg = Self::escape_segment(scan_id)?;
        let mut s = url::form_urlencoded::Serializer::new(String::new());
        for (k, v) in [
            ("pillar", f.pillar.as_deref()),
            ("severity", f.severity.as_deref()),
            ("verdict", f.verdict.as_deref()),
            ("triage_status", f.triage_status.as_deref()),
            ("path", f.path.as_deref()),
            ("cwe", f.cwe.as_deref()),
            ("q", f.query.as_deref()),
        ] {
            if let Some(val) = v.filter(|x| !x.is_empty()) {
                s.append_pair(k, val);
            }
        }
        if f.include_fp {
            s.append_pair("include_fp", "true");
        }
        if f.only_new {
            s.append_pair("only_new", "true");
        }
        if let Some(l) = f.limit.filter(|&v| v > 0) {
            s.append_pair("limit", &l.to_string());
        }
        if let Some(o) = f.offset.filter(|&v| v > 0) {
            s.append_pair("offset", &o.to_string());
        }
        let qs = s.finish();
        let path = if qs.is_empty() {
            format!("/api/audits/{seg}/findings")
        } else {
            format!("/api/audits/{seg}/findings?{qs}")
        };
        self.request_json::<Value, ()>(Method::GET, &path, None)
            .await
    }

    pub async fn triage_code_audit_finding(
        &self,
        scan_id: &str,
        finding_id: &str,
        triage_status: &str,
        note: &str,
    ) -> Result<Value> {
        let s_seg = Self::escape_segment(scan_id)?;
        let f_seg = Self::escape_segment(finding_id)?;
        self.request_json(
            Method::PATCH,
            &format!("/api/audits/{s_seg}/findings/{f_seg}"),
            Some(&json!({ "triage_status": triage_status, "note": note })),
        )
        .await
    }

    pub async fn remediate_code_audit_findings(
        &self,
        scan_id: &str,
        options: &Value,
    ) -> Result<Value> {
        let seg = Self::escape_segment(scan_id)?;
        self.request_json(
            Method::POST,
            &format!("/api/audits/{seg}/remediate"),
            Some(options),
        )
        .await
    }

    pub async fn list_specimens(
        &self,
        workspace_id: Option<&str>,
        conversation_id: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Vec<Value>> {
        let mut s = url::form_urlencoded::Serializer::new(String::new());
        if let Some(ws) = workspace_id.filter(|v| !v.is_empty()) {
            s.append_pair("workspace_id", ws);
        }
        if let Some(cid) = conversation_id.filter(|v| !v.is_empty()) {
            s.append_pair("conversation_id", cid);
        }
        if let Some(l) = limit.filter(|&v| v > 0) {
            s.append_pair("limit", &l.to_string());
        }
        let qs = s.finish();
        let path = if qs.is_empty() {
            "/api/relab/specimens".to_string()
        } else {
            format!("/api/relab/specimens?{qs}")
        };
        let raw: Value = self.request_json::<Value, ()>(Method::GET, &path, None).await?;
        Ok(raw
            .get("specimens")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default())
    }

    pub async fn ingest_specimen(&self, payload: &Value) -> Result<Value> {
        self.request_json(Method::POST, "/api/relab/specimens", Some(payload))
            .await
    }

    pub async fn get_specimen(&self, specimen_id: &str) -> Result<Value> {
        let seg = Self::escape_segment(specimen_id)?;
        self.request_json::<Value, ()>(
            Method::GET,
            &format!("/api/relab/specimens/{seg}"),
            None,
        )
        .await
    }

    pub async fn delete_specimen(&self, specimen_id: &str) -> Result<()> {
        let seg = Self::escape_segment(specimen_id)?;
        self.request_empty::<()>(
            Method::DELETE,
            &format!("/api/relab/specimens/{seg}"),
            None,
        )
        .await
    }

    pub async fn start_specimen_scan(
        &self,
        specimen_id: &str,
        options: &Value,
    ) -> Result<Value> {
        let seg = Self::escape_segment(specimen_id)?;
        self.request_json(
            Method::POST,
            &format!("/api/relab/specimens/{seg}/scans"),
            Some(options),
        )
        .await
    }

    pub async fn get_specimen_scan(&self, scan_id: &str) -> Result<Value> {
        let seg = Self::escape_segment(scan_id)?;
        self.request_json::<Value, ()>(Method::GET, &format!("/api/relab/scans/{seg}"), None)
            .await
    }

    pub async fn get_proxy_status(&self) -> Result<Value> {
        self.request_json::<Value, ()>(Method::GET, "/api/proxy/status", None)
            .await
    }

    pub async fn update_proxy_config(&self, cfg: &Value) -> Result<Value> {
        self.request_json(Method::PUT, "/api/proxy/config", Some(cfg))
            .await
    }

    pub async fn list_proxy_exchanges(&self, f: &ProxyExchangeFilter) -> Result<Value> {
        let mut s = url::form_urlencoded::Serializer::new(String::new());
        for (k, v) in [
            ("session_id", f.session_id.as_deref()),
            ("conversation_id", f.conversation_id.as_deref()),
            ("method", f.method.as_deref()),
            ("status_class", f.status_class.as_deref()),
            ("mime", f.mime_category.as_deref()),
            ("source", f.source.as_deref()),
            ("q", f.query.as_deref()),
        ] {
            if let Some(val) = v.filter(|x| !x.is_empty()) {
                s.append_pair(k, val);
            }
        }
        if f.in_scope_only {
            s.append_pair("in_scope", "true");
        }
        if f.hide_static {
            s.append_pair("hide_static", "true");
        }
        if f.modified_only {
            s.append_pair("modified_only", "true");
        }
        if f.intercepted_only {
            s.append_pair("intercepted_only", "true");
        }
        if let Some(l) = f.limit.filter(|&v| v > 0) {
            s.append_pair("limit", &l.to_string());
        }
        if let Some(o) = f.offset.filter(|&v| v > 0) {
            s.append_pair("offset", &o.to_string());
        }
        let qs = s.finish();
        let path = if qs.is_empty() {
            "/api/proxy/exchanges".to_string()
        } else {
            format!("/api/proxy/exchanges?{qs}")
        };
        self.request_json::<Value, ()>(Method::GET, &path, None)
            .await
    }

    pub async fn get_proxy_exchange(&self, exchange_id: &str) -> Result<Value> {
        let seg = Self::escape_segment(exchange_id)?;
        self.request_json::<Value, ()>(
            Method::GET,
            &format!("/api/proxy/exchanges/{seg}"),
            None,
        )
        .await
    }

    pub async fn list_proxy_rules(&self, session_id: Option<&str>) -> Result<Value> {
        let path = match session_id.filter(|s| !s.is_empty()) {
            Some(sid) => {
                let qs: String = url::form_urlencoded::Serializer::new(String::new())
                    .append_pair("session_id", sid)
                    .finish();
                format!("/api/proxy/rules?{qs}")
            }
            None => "/api/proxy/rules".to_string(),
        };
        self.request_json::<Value, ()>(Method::GET, &path, None)
            .await
    }

    pub async fn create_proxy_rule(&self, rule: &Value) -> Result<Value> {
        self.request_json(Method::POST, "/api/proxy/rules", Some(rule))
            .await
    }

    pub async fn update_proxy_rule(&self, rule_id: &str, rule: &Value) -> Result<Value> {
        let seg = Self::escape_segment(rule_id)?;
        self.request_json(Method::PUT, &format!("/api/proxy/rules/{seg}"), Some(rule))
            .await
    }

    pub async fn delete_proxy_rule(&self, rule_id: &str) -> Result<()> {
        let seg = Self::escape_segment(rule_id)?;
        self.request_empty::<()>(Method::DELETE, &format!("/api/proxy/rules/{seg}"), None)
            .await
    }

    pub async fn list_proxy_intercepts(&self) -> Result<Value> {
        self.request_json::<Value, ()>(Method::GET, "/api/proxy/intercepts", None)
            .await
    }

    pub async fn decide_proxy_intercept(&self, hold_id: &str, decision: &Value) -> Result<Value> {
        let seg = Self::escape_segment(hold_id)?;
        self.request_json(
            Method::POST,
            &format!("/api/proxy/intercepts/{seg}/decide"),
            Some(decision),
        )
        .await
    }

    pub async fn replay_proxy_request(&self, req: &Value) -> Result<Value> {
        self.request_json(Method::POST, "/api/proxy/replay", Some(req))
            .await
    }

    pub async fn run_proxy_param_study(&self, req: &Value) -> Result<Value> {
        self.request_json(Method::POST, "/api/proxy/studies", Some(req))
            .await
    }
}
