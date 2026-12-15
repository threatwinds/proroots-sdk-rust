//! Thin, MIT-licensed Rust SDK for building agentic workflows with Proroots.

pub mod client;
pub mod types;

pub use client::{Client, ClientOptions, RunAutomationOptions, TurnCallbacks};
pub use types::{
    Agent, ApprovalDecision, AutomationEvent, AutomationRun, AutomationRunDetail, ClientToolDef,
    Conversation, ConversationList, ConversationMessage, Error, Result, RunEvent, RunRecord,
    ServerConfig, TurnResult, API_CONTRACT, DEFAULT_BASE_URL,
};
