//! Example: query cross-session recall memory and inspect standing memories.
//!
//! Run:
//!     RECALL_QUERY=incident cargo run --example recall_and_team

use proroots::Client;

#[tokio::main]
async fn main() -> proroots::Result<()> {
    let query = std::env::var("RECALL_QUERY").unwrap_or_else(|_| "incident".to_string());

    let client = Client::from_env()?;
    client.check_contract().await?;

    let hits = client.search_recall(&query, Some(5)).await?;
    println!("Recall hits for {query:?}: {}", hits.len());
    for hit in &hits {
        println!(
            "  - [{}] {}: {}",
            hit["conversation_id"].as_str().unwrap_or(""),
            hit["title"].as_str().unwrap_or(""),
            hit["snippet"].as_str().unwrap_or("")
        );
    }

    let memories = client.list_memories().await?;
    println!("\nStanding memories ({}):", memories.len());
    for mem in &memories {
        println!("  - [{}] {}", mem.status, mem.content);
    }
    Ok(())
}
