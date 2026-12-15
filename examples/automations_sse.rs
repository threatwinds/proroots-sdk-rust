//! Example: trigger an automation (HMAC webhook or direct run), stream SSE, handle approvals.
//!
//! Run:
//!     AUTOMATION_ID=my-automation WEBHOOK_SECRET=optional-secret cargo run --example automations_sse

use proroots::{Client, RunAutomationOptions};
use serde_json::json;

#[tokio::main]
async fn main() -> proroots::Result<()> {
    let automation_id =
        std::env::var("AUTOMATION_ID").expect("set AUTOMATION_ID to an existing automation ID");
    let webhook_secret = std::env::var("WEBHOOK_SECRET").ok();
    let auto_approve = std::env::var("AUTO_APPROVE").as_deref() == Ok("true");

    let client = Client::from_env()?;
    client.check_contract().await?;

    let run = match webhook_secret.as_deref().filter(|s| !s.is_empty()) {
        Some(secret) => {
            client
                .trigger_automation_webhook(
                    &automation_id,
                    &json!({ "source": "rust-sdk-example", "target": "staging" }),
                    Some(secret),
                )
                .await?
        }
        None => {
            client
                .run_automation(
                    &automation_id,
                    &RunAutomationOptions {
                        inputs: Some(json!({ "target": "staging" })),
                        ..Default::default()
                    },
                )
                .await?
        }
    };
    println!("Started automation run {} (status={})", run.id, run.status);

    let mut rx = client.stream_automation_run(&run.id).await?;
    while let Some(item) = rx.recv().await {
        let ev = item?;
        let status = if !ev.status.is_empty() {
            ev.status.as_str()
        } else {
            ev.run.as_ref().map(|r| r.status.as_str()).unwrap_or("")
        };
        println!(
            "[sse] type={} step={} status={}",
            ev.event_type, ev.step_id, status
        );
        if status == "waiting_approval" && auto_approve {
            let _ = client
                .approve_automation_run(&run.id, "auto-approved by Rust SDK example")
                .await;
        }
    }

    let detail = client.get_automation_run(&run.id).await?;
    println!(
        "Final status: {} ({} steps)",
        detail.run.status,
        detail.steps.len()
    );
    Ok(())
}
