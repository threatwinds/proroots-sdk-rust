//! Example: upload an attachment and stream thinking/text/tool events live.
//!
//! Run:
//!     PROROOTS_URL=http://127.0.0.1:8080 cargo run --example streaming_chat

use std::io::{self, Write};

use proroots::{Client, TurnCallbacks};

#[tokio::main]
async fn main() -> proroots::Result<()> {
    let client = Client::from_env()?;
    let cfg = client.check_contract().await?;
    println!(
        "Connected to Proroots {} (default agent: {})",
        cfg.version, cfg.default_agent
    );

    let cwd = std::env::var("WORKSPACE_CWD").ok();
    let conv = client
        .create_conversation("Rust Streaming Example", cwd.as_deref())
        .await?;

    let sample_log = b"2026-12-15T10:01:02Z ERROR edge-eu upstream 502 latency_ms=4210\n\
                       2026-12-15T10:01:05Z WARN edge-eu retry succeeded attempt=2\n"
        .to_vec();
    let att_id = client
        .upload_attachment(&conv.id, "edge.log", "text/plain", sample_log)
        .await?;

    let callbacks = TurnCallbacks::default().with_event_observer(|ev| match ev.event_type.as_str() {
        "thinking_chunk" => {
            eprint!("\x1b[2m{}\x1b[0m", ev.content);
            let _ = io::stderr().flush();
        }
        "model_chunk" => {
            print!("{}", ev.content);
            let _ = io::stdout().flush();
        }
        "tool_call" => eprintln!("\n[tool] calling {}", ev.tool),
        _ => {}
    });

    let turn = client
        .run_turn(
            &conv.id,
            &cfg.default_agent,
            "Inspect the attached log snippet and give a two-bullet summary.",
            &[att_id],
            callbacks,
        )
        .await?;

    println!(
        "\n\nStatus: {} | Tokens: {} (prompt={}, completion={}) | Duration: {}ms",
        turn.status, turn.total_tokens, turn.prompt_tokens, turn.completion_tokens, turn.duration_ms
    );
    Ok(())
}
