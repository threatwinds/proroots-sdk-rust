//! Thin, MIT-licensed async Rust SDK for building agentic workflows on top of a
//! running [Proroots](https://github.com/threatwinds/proroots) server (`API_CONTRACT = 1`).
//!
//! Construct a [`Client`] with [`Client::from_env`] (reads `PROROOTS_URL` and
//! `PROROOTS_AUTH_TOKEN` / `PROROOTS_API_KEY`) or [`Client::new`], verify server
//! compatibility with [`Client::check_contract`], and drive interactive or
//! unattended runs via [`Client::run_turn`], [`Client::stream_run`],
//! [`Client::declare_client_tools`], and the multi-step Automations API.
//!
//! # Transport Security
//!
//! As a built-in safety guard, [`Client`] refuses to send bearer tokens over
//! cleartext `http://` to non-loopback hosts, disables automatic HTTP redirects,
//! and validates/escapes URL path segments.

pub mod client;
pub mod types;

pub use client::{Client, ClientOptions, RunAutomationOptions, TurnCallbacks};
pub use types::{
    Agent, ApprovalDecision, AutomationEvent, AutomationRun, AutomationRunDetail, ClientToolDef,
    Conversation, ConversationList, ConversationMessage, Error, Result, RunEvent, RunRecord,
    ServerConfig, TurnResult, API_CONTRACT, DEFAULT_BASE_URL,
};
