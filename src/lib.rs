//! Thin, MIT-licensed async Rust SDK for building agentic workflows on top of a
//! running [Proroots](https://github.com/threatwinds/proroots) server (`API_CONTRACT = 1`).
//!
//! Construct a [`Client`] with [`Client::from_env`], [`Client::new`], or
//! [`connect_or_spawn`] (auto-discovers any live local `runtime.json` listener or
//! spawns a headless `proroots` subprocess), verify server compatibility with
//! [`Client::check_contract`], and drive interactive or unattended runs via
//! [`Client::run_turn`], [`Client::stream_run`], [`Client::declare_client_tools`],
//! Stateful Workspace tabs, Workspaces, Team & Multi-Project Crew, Cognitive Memory
//! & Hybrid Knowledge Graph, Code Audit, Reverse Lab, Traffic Lab, and the
//! multi-step Automations API.
//!
//! # Transport Security
//!
//! As a built-in safety guard, [`Client`] refuses to send bearer tokens over
//! cleartext `http://` to non-loopback hosts, disables automatic HTTP redirects,
//! and validates/escapes URL path segments.

pub mod client;
mod extensions;
pub mod spawn;
pub mod types;

pub use client::{Client, ClientOptions, RunAutomationOptions, TurnCallbacks};
pub use spawn::{connect_or_spawn, discover_runtime_url, ManagedClient, SpawnOptions};
#[cfg(feature = "schema")]
pub use types::schema_for;
pub use types::{
    ActiveRunInfo, Agent, ApprovalDecision, AutomationEvent, AutomationRun, AutomationRunDetail,
    ClientToolDef, CloneTeammateOptions, CodeAuditFindingFilter, Conversation, ConversationList,
    ConversationMessage, ConversationMessagesPage, ConversationTabsState, CrewProvisionOptions,
    Error, HireCrewTeammateOptions, HireTeammateOptions, HookDecision, KnowledgeSearchOptions,
    Memory, ProxyExchangeFilter, Result, RunEvent, RunRecord, SendMessageOptions, ServerConfig,
    TabActionRequest, TabDescriptor, Teammate, TurnResult, UserProfile, Workspace,
    WorkspaceOptions, AGENT_EXPLORE, AGENT_GENERAL, AGENT_PLAN, API_CONTRACT, DEFAULT_BASE_URL,
};
