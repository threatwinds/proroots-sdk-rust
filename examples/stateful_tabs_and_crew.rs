//! Example: auto-discover a running Proroots server via `runtime.json`,
//! configure Stateful Workspace tabs, inspect Workspaces & the 15-category Crew
//! catalog, and read Hybrid Knowledge Graph stats.
//!
//! Run:
//!   cargo run --example stateful_tabs_and_crew

use proroots::{connect_or_spawn, SpawnOptions, AGENT_GENERAL};

#[tokio::main]
async fn main() -> proroots::Result<()> {
    let mut client = connect_or_spawn(SpawnOptions::default()).await?;
    let cfg = client.check_contract().await?;
    println!(
        "Connected to Proroots {} at {} (default_agent={})",
        cfg.version,
        client.base_url(),
        if cfg.default_agent.is_empty() {
            AGENT_GENERAL
        } else {
            &cfg.default_agent
        }
    );

    let workspaces = client.list_workspaces().await?;
    println!("Registered workspaces: {}", workspaces.len());

    let crew = client.get_crew_catalog().await?;
    println!("Crew categories available: {}", crew.len());

    let conv = client
        .create_conversation("Rust Stateful Tabs Demo", None)
        .await?;
    let tabs = client
        .set_conversation_context_mode(&conv.id, "stateful")
        .await?;
    println!(
        "Conversation {} effective context mode: {} (open tabs: {})",
        conv.id,
        tabs.effective_mode,
        tabs.tabs.len()
    );
    client.delete_conversation(&conv.id).await?;

    let k_stats = client.get_knowledge_stats().await?;
    println!("Knowledge graph stats: {k_stats}");

    client.shutdown();
    Ok(())
}
