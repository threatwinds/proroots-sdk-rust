//! Example: native async Rust client tools, policy-driven scoped approvals, and questions.
//!
//! Run:
//!     PROROOTS_URL=http://127.0.0.1:8080 cargo run --example client_tools

use proroots::{ApprovalDecision, Client, ClientToolDef, TurnCallbacks};
use serde_json::{json, Value};

#[tokio::main]
async fn main() -> proroots::Result<()> {
    let client = Client::from_env()?;
    let cfg = client.check_contract().await?;
    let conv = client
        .create_conversation("Client Tools & Approvals", None)
        .await?;
    let _ = client.set_conversation_tool_mode(&conv.id, "ask").await;

    client
        .declare_client_tools(
            &conv.id,
            &[
                ClientToolDef::new(
                    "lookup_incident",
                    "Fetch live incident details from our internal tracker by ID",
                    json!({
                        "type": "object",
                        "properties": { "incident_id": { "type": "string" } },
                        "required": ["incident_id"]
                    }),
                ),
                ClientToolDef::new(
                    "check_service_slo",
                    "Return current error budget burn rate for a named service",
                    json!({
                        "type": "object",
                        "properties": { "service": { "type": "string" } },
                        "required": ["service"]
                    }),
                ),
            ],
        )
        .await?;

    let callbacks = TurnCallbacks::default()
        .with_tool("lookup_incident", |input| async move {
            let id = input
                .get("incident_id")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            Ok(json!({
                "id": id,
                "service": "edge-gateway",
                "severity": "sev2",
                "summary": "Elevated 502 responses in EU-West after deploy #814"
            })
            .to_string())
        })
        .with_tool("check_service_slo", |input| async move {
            let svc = input
                .get("service")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            Ok(json!({
                "service": svc,
                "burn_rate_1h": 6.4,
                "budget_remain": "41%"
            })
            .to_string())
        })
        .with_approval(|ev| async move {
            if ev.tool == "shell" {
                println!("[policy] denied {}", ev.tool);
                ApprovalDecision::deny()
            } else {
                println!("[policy] approved {} (scope=session)", ev.tool);
                ApprovalDecision::allow_scoped("session")
            }
        })
        .with_question(|ev| async move {
            println!("[question] {}", ev.content);
            "Keep actions read-only; do not roll back yet.".to_string()
        });

    let result = client
        .run_turn(
            &conv.id,
            &cfg.default_agent,
            "Investigate incident INC-42, check the affected service's SLO burn rate, and recommend next steps.",
            &[],
            callbacks,
        )
        .await;

    let _ = client.clear_client_tools(&conv.id).await;
    let turn = result?;
    println!("{}", turn.text);
    Ok(())
}
