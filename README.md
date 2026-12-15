# Proroots Rust SDK (`proroots`)

Thin, MIT-licensed async Rust SDK for building agentic workflows on top of a running [Proroots](https://github.com/threatwinds/proroots) server (API contract `1`).

## Install

```toml
[dependencies]
proroots = "0.1"
tokio = { version = "1", features = ["full"] }
serde_json = "1"
```

## Quickstart: Agentic Turn with a Native Rust Client Tool

```rust
use proroots::{ApprovalDecision, Client, ClientToolDef, TurnCallbacks};
use serde_json::{json, Value};

#[tokio::main]
async fn main() -> proroots::Result<()> {
    let client = Client::from_env()?; // PROROOTS_URL & PROROOTS_AUTH_TOKEN
    let cfg = client.check_contract().await?;
    let conv = client.create_conversation("Rust Workflow", None).await?;

    client
        .declare_client_tools(
            &conv.id,
            &[ClientToolDef::new(
                "lookup_service_health",
                "Check internal service health by name",
                json!({
                    "type": "object",
                    "properties": { "service": { "type": "string" } },
                    "required": ["service"]
                }),
            )],
        )
        .await?;

    let callbacks = TurnCallbacks::default()
        .with_tool("lookup_service_health", |input| async move {
            let svc = input.get("service").and_then(Value::as_str).unwrap_or("unknown");
            Ok(format!(r#"{{"service":"{svc}","status":"healthy"}}"#))
        })
        .with_approval(|_ev| async { ApprovalDecision::allow_scoped("session") });

    let turn = client
        .run_turn(&conv.id, &cfg.default_agent, "Check payments service health", &[], callbacks)
        .await?;

    println!("{}", turn.text);
    client.clear_client_tools(&conv.id).await?;
    Ok(())
}
```

## License

MIT — see [LICENSE](LICENSE).
