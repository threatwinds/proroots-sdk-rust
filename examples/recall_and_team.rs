//! Example: query cross-session recall memory and post a message to a team channel.
//!
//! Run:
//!     RECALL_QUERY=incident CHANNEL_ID=optional-id cargo run --example recall_and_team

use proroots::Client;

#[tokio::main]
async fn main() -> proroots::Result<()> {
    let query = std::env::var("RECALL_QUERY").unwrap_or_else(|_| "incident".to_string());
    let channel_id = std::env::var("CHANNEL_ID").ok();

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

    let channels = client.list_channels().await?;
    println!("\nTeam channels ({}):", channels.len());
    for ch in &channels {
        println!(
            "  - id={} name={}",
            ch["id"].as_str().unwrap_or(""),
            ch["name"].as_str().unwrap_or("")
        );
    }

    if let Some(cid) = channel_id.filter(|s| !s.is_empty()) {
        client
            .send_channel_message(&cid, "Automated status check completed from Rust SDK.")
            .await?;
        println!("\nPosted message to channel {cid}");
    }
    Ok(())
}
