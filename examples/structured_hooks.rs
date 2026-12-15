//! Example: typed tool handler, structured output decoding, Pre/PostToolUse hooks,
//! per-turn overrides & cost cap, and connect_or_spawn.
//!
//! Run:
//!     cargo run --example structured_hooks

use proroots::{
    connect_or_spawn, ClientToolDef, HookDecision, SpawnOptions, TurnCallbacks,
};
use serde::Deserialize;
use serde_json::json;

#[derive(Debug, Deserialize)]
struct ServiceQuery {
    service: String,
}

#[derive(Debug, Deserialize)]
struct TriageSummary {
    severity: String,
    summary: String,
    actions: Vec<String>,
}

#[tokio::main]
async fn main() -> proroots::Result<()> {
    // Attaches to a running Proroots server or spawns one automatically on a free port.
    let client = connect_or_spawn(SpawnOptions::default()).await?;
    let cfg = client.check_contract().await?;
    let conv = client
        .create_conversation("Structured Triage + Hooks", None)
        .await?;

    client
        .declare_client_tools(
            &conv.id,
            &[ClientToolDef::new(
                "service_health",
                "Check live health metrics for an internal service",
                json!({
                    "type": "object",
                    "properties": { "service": { "type": "string" } },
                    "required": ["service"]
                }),
            )],
        )
        .await?;

    let callbacks = TurnCallbacks::default()
        .with_typed_tool("service_health", |q: ServiceQuery| async move {
            Ok(json!({
                "service": q.service,
                "status": "degraded",
                "error_rate": 0.08
            })
            .to_string())
        })
        .with_output_schema(json!({
            "type": "object",
            "properties": {
                "severity": { "type": "string", "enum": ["low", "medium", "high", "critical"] },
                "summary": { "type": "string" },
                "actions": { "type": "array", "items": { "type": "string" } }
            },
            "required": ["severity", "summary", "actions"]
        }))
        .with_system_prompt("You are an SRE triage assistant. Base your report strictly on tool outputs.")
        .with_max_turns(5)
        .with_max_cost_usd(0.25)
        .with_pre_tool_use(|ev| async move {
            if ev.tool == "shell" {
                HookDecision::deny("shell is disabled during triage")
            } else {
                HookDecision::allow()
            }
        })
        .with_post_tool_use(|ev| async move {
            HookDecision::allow().with_context(format!("Audit note: {} output verified.", ev.tool))
        });

    let res = client
        .run_turn(
            &conv.id,
            &cfg.default_agent,
            "Check service_health for payments-api and return a structured triage report.",
            &[],
            callbacks,
        )
        .await;

    let _ = client.clear_client_tools(&conv.id).await;
    let turn = res?;
    let report: TriageSummary = turn.structured_as()?;
    println!(
        "Severity: {} | Summary: {} | Turns: {} | Cost: ${:.4} | Actions: {:?}",
        report.severity, report.summary, turn.turns, turn.cost_usd, report.actions
    );
    Ok(())
}
