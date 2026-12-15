# Proroots Rust SDK (`proroots`)

[![CI](https://github.com/threatwinds/proroots-sdk-rust/actions/workflows/ci.yml/badge.svg)](https://github.com/threatwinds/proroots-sdk-rust/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

Thin, MIT-licensed async Rust SDK for building agentic workflows on top of a running [Proroots](https://github.com/threatwinds/proroots) server (`API_CONTRACT = 1`).

`proroots` handles the runtime (LLM routing, memory/recall, Docker sandboxing, browser/shell/LSP tools, vaults, policy enforcement, persistence); this crate lets your Rust services orchestrate conversations, expose native async Rust closures as agent tools, stream live WebSocket/SSE events, and trigger multi-step automations.

## Installation

Add directly from GitHub (`v0.2.0`) in `Cargo.toml`:

```toml
[dependencies]
proroots = { git = "https://github.com/threatwinds/proroots-sdk-rust", tag = "v0.2.0" }
tokio = { version = "1", features = ["full"] }
serde_json = "1"
```

*(Enable the optional `schema` feature — `features = ["schema"]` — to derive JSON Schemas directly from `schemars::JsonSchema` structs via `schema_for::<T>()` and `ClientToolDef::from_type::<T>()`. Once published to crates.io: `proroots = "0.2"`.)*

## Configuration & Transport Security

`Client::from_env()` (and `Client::new(ClientOptions::default())`) read environment variables automatically:

| `ClientOptions` Field | Environment Variable | Default | Notes |
|---|---|---|---|
| `base_url` | `PROROOTS_URL` | `http://127.0.0.1:8080` | Trailing slash stripped automatically |
| `auth_token` | `PROROOTS_AUTH_TOKEN`, then `PROROOTS_API_KEY` | *(empty)* | Sent as `Authorization: Bearer <token>` on HTTP, WebSocket, and SSE |
| `timeout` | — | `30s` | Per-request JSON API timeout |
| `upload_timeout` | — | `300s` | Multipart attachment upload timeout |

**Built-in safety defaults:**
- Refuses to transmit bearer tokens over cleartext `http://` to any non-loopback host (use `https://` for remote servers).
- Disables automatic HTTP redirects (`reqwest::redirect::Policy::none()`) so credentials cannot leak across origins.
- Validates and escapes URL path segments (rejecting `/`, `\`, `..`, control chars).

## Quickstart: Agentic Turn with a Native Rust Tool

```rust
use proroots::{ApprovalDecision, Client, ClientToolDef, TurnCallbacks};
use serde_json::{json, Value};

#[tokio::main]
async fn main() -> proroots::Result<()> {
    let client = Client::from_env()?; // reads PROROOTS_URL & PROROOTS_AUTH_TOKEN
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
        .with_approval(|_ev| async { ApprovalDecision::allow_scoped("session") })
        .with_question(|_ev| async { "Keep diagnostics read-only.".to_string() })
        .with_event_observer(|ev| {
            if ev.event_type == "model_chunk" {
                print!("{}", ev.content);
            }
        });

    let turn = client
        .run_turn(&conv.id, &cfg.default_agent, "Check payments service health", &[], callbacks)
        .await?;

    println!("\n[{} — {} tokens, {}ms]", turn.status, turn.total_tokens, turn.duration_ms);
    client.clear_client_tools(&conv.id).await?;
    Ok(())
}
```

## Runnable Examples

Every example under `examples/` is compile-checked in CI (`cargo test --all-targets`) and runs via Cargo:

| Example | What it demonstrates | Run command |
|---|---|---|
| [streaming_chat.rs](examples/streaming_chat.rs) | Contract check, attachment upload, live streaming of `thinking_chunk`, `model_chunk`, and tool calls | `cargo run --example streaming_chat` |
| [client_tools.rs](examples/client_tools.rs) | Async native Rust client tools, policy-based scoped approvals, and `with_question` | `cargo run --example client_tools` |
| [fork_branches.rs](examples/fork_branches.rs) | Forking a git-backed conversation into parallel Tokio tasks (`fork_conversation`) | `WORKSPACE_CWD=/path/to/repo cargo run --example fork_branches` |
| [automations_sse.rs](examples/automations_sse.rs) | HMAC-SHA256 webhook trigger (`trigger_automation_webhook`), live SSE stream, and approval gate | `AUTOMATION_ID=my-flow cargo run --example automations_sse` |
| [recall_and_team.rs](examples/recall_and_team.rs) | Cross-session `search_recall`, listing channels, and posting to a team channel | `cargo run --example recall_and_team` |
| [structured_hooks.rs](examples/structured_hooks.rs) | `connect_or_spawn`, `with_typed_tool`, `with_output_schema` + `turn.structured_as::<T>()`, `with_pre_tool_use`/`with_post_tool_use` hooks, and `with_max_cost_usd` | `cargo run --example structured_hooks` |

## API Reference

### Config, Models & Agents
- `check_contract()` / `get_config()` / `get_version()` / `list_models()`
- `list_agents()` / `get_agent(id)` / `create_agent_yaml(id, yaml)` / `delete_agent(id)` / `reload_agents()`

### Conversations & Workspace Control
- `create_conversation(title, cwd)` / `get_conversation(id)` / `list_conversations(cwd, cursor)` / `delete_conversation(id)`
- `set_conversation_title(id, title)` / `set_conversation_cwd(id, cwd)`
- `set_conversation_tool_mode(id, mode)` — `"auto"` or `"ask"`
- `set_conversation_reasoning_effort(id, effort)` — e.g. `"low"`, `"medium"`, `"high"`
- `set_conversation_run_mode(id, run_mode)` — `""` (workspace default), `"sandbox"`, or `"full"`
- `compact_conversation(id)` / `undo_conversation(id)` / `redo_conversation(id)` / `fork_conversation(id)`
- `upload_attachment(conv_id, filename, mime_type, data)` / `send_message(conv_id, agent_id, content, attachment_ids)`

### Typed Tools, Structured Outputs, Hooks & Managed Server
- `TurnCallbacks::with_typed_tool::<In, _, _>(name, handler)` automatically deserializes tool inputs into `In: DeserializeOwned`. Enable `features = ["schema"]` for `ClientToolDef::from_type::<T>()` and `schema_for::<T>()` via `schemars`.
- `with_output_schema(schema)` requests schema-constrained JSON output and decodes cleanly via `let out: MyStruct = turn.structured_as()?;`.
- `with_pre_tool_use` / `with_post_tool_use` intercept tools synchronously via `HookDecision::allow()`, `HookDecision::deny(reason)`, `HookDecision::modify_input(...)`, `HookDecision::modify_output(...)`, and `.with_context(...)`.
- Inline per-turn controls on `TurnCallbacks`: `with_system_prompt`, `with_model_ref`, `with_allowed_tools`, `with_max_turns`, `with_max_cost_usd` (with `turn.cost_usd` & `turn.turns` reported on completion).
- `connect_or_spawn(SpawnOptions::default()).await?` attaches to a running server or spawns a local `proroots` subprocess (terminated automatically on `Drop` or `.shutdown()`).

### Runs, Approvals & Streaming
- `run_turn(conv_id, agent_id, content, attachment_ids, TurnCallbacks)` — high-level orchestrator.
- `run_agent(agent_id, prompt, conv_id)` / `stream_run(run_id)` / `get_run(run_id)` / `list_runs()` / `get_run_events(run_id)` / `cancel_run(run_id)`
- `approve_tool_call(run_id, approval_id, allowed, scope)` — `scope` is `None`, `Some("site")`, or `Some("session")`.
- `answer_question(run_id, question_id, answer)`

### `RunEvent.event_type` Values

| Event Type | Meaning / Key Fields |
|---|---|
| `run_started` | Run began (`run_id`, `agent`) |
| `model_chunk` | Streamed assistant text delta (`content`) |
| `thinking_chunk` | Streamed reasoning delta (`content`) |
| `tool_call` | Tool invocation started (`tool`, `tool_call_id`, `input`) |
| `tool_result` | Tool finished (`tool`, `tool_call_id`, `output`) |
| `approval_request` | Waiting for `approve_tool_call` (`approval_id`, `tool`, `input`) |
| `approval_granted` / `approval_denied` | Approval resolved (`approval_id`, `tool`) |
| `question_request` | Waiting for `answer_question` (`question_id`, `content`, `input`) |
| `question_answered` | Question resolved (`question_id`) |
| `client_tool_request` | Waiting for `resolve_client_tool` (`approval_id` = request ID, `tool`, `input`) |
| `hook_request` | Waiting for `resolve_client_hook` (`hook_id`, `hook_event`: `pre_tool_use` / `post_tool_use`, `tool`, `input`, `output`) |
| `delegate_started` / `delegate_completed` / `delegate_failed` | Sub-agent delegation lifecycle (`delegation_id`, `agent`) |
| `run_completed` | Terminal success (`prompt_tokens`, `completion_tokens`, `total_tokens`, `cost_usd`, `turns`, `structured_output`, `duration_ms`) |
| `run_failed` | Terminal failure or cancellation (`error`, `duration_ms`) |

### Automations, Recall & Team Channels
- `list_automations` / `get_automation` / `create_automation` / `update_automation` / `delete_automation` / `publish_automation`
- `run_automation(id, &RunAutomationOptions)` / `get_automation_run(run_id)` / `cancel_automation_run(run_id)`
- `approve_automation_run(run_id, note)` / `reject_automation_run(run_id, note)`
- `trigger_automation_webhook(id, &payload, webhook_secret)` — signs JSON body with `X-Proroots-Signature: sha256=<hex>`.
- `stream_automation_run(run_id)` — returns an `mpsc::Receiver<Result<AutomationEvent>>` streaming SSE until `run_finished`.
- `search_recall(query, limit)` / `list_team()` / `list_channels()` / `send_channel_message(channel_id, content)`

### Error Handling

```rust
match client.get_conversation("missing-id").await {
    Ok(conv) => println!("Found {}", conv.title),
    Err(err) if err.is_not_found() => eprintln!("Conversation not found (404)"),
    Err(proroots::Error::Api { status, method, path, body }) => {
        eprintln!("HTTP {status} on {method} {path}: {body}");
    }
    Err(err) => return Err(err),
}
```

## Related Repositories

| Repository | Description |
|---|---|
| [threatwinds/proroots](https://github.com/threatwinds/proroots) | Proroots self-hosted agent runtime + ACP IDE bridge ([docs/acp.md](https://github.com/threatwinds/proroots/blob/main/docs/acp.md)) |
| [threatwinds/proroots-sdk-go](https://github.com/threatwinds/proroots-sdk-go) | Go SDK (`github.com/threatwinds/proroots-sdk-go`) |
| [threatwinds/proroots-sdk-python](https://github.com/threatwinds/proroots-sdk-python) | Python SDK (`proroots`) |
| [threatwinds/proroots-sdk-ts](https://github.com/threatwinds/proroots-sdk-ts) | TypeScript / Node.js SDK (`@threatwinds/proroots`) |

## License

MIT — see [LICENSE](LICENSE).
