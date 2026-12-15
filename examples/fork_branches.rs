//! Example: fork a git-backed conversation into two parallel review branches.
//!
//! Run:
//!     WORKSPACE_CWD=/path/to/git/repo cargo run --example fork_branches

use proroots::{Client, TurnCallbacks};

#[tokio::main]
async fn main() -> proroots::Result<()> {
    let cwd = std::env::var("WORKSPACE_CWD").expect("set WORKSPACE_CWD to a git repository path");
    let client = Client::from_env()?;
    let cfg = client.check_contract().await?;

    let base = client
        .create_conversation("Base Review Context", Some(&cwd))
        .await?;

    client
        .run_turn(
            &base.id,
            &cfg.default_agent,
            "Briefly identify the main modules and entrypoints of this repository.",
            &[],
            TurnCallbacks::default(),
        )
        .await?;

    let branches = [
        (
            "Security",
            "Audit the codebase for auth, injection, or path-traversal risks. Return top 3 findings.",
        ),
        (
            "Performance",
            "Identify the top 3 potential bottlenecks or memory hot spots.",
        ),
    ];

    let mut handles = Vec::new();
    for (label, prompt) in branches {
        let forked = client.fork_conversation(&base.id).await?;
        let _ = client
            .set_conversation_title(&forked.id, &format!("{label} Branch"))
            .await;

        let c = client.clone();
        let agent = cfg.default_agent.clone();
        handles.push(tokio::spawn(async move {
            let res = c
                .run_turn(&forked.id, &agent, prompt, &[], TurnCallbacks::default())
                .await;
            (label, res)
        }));
    }

    for h in handles {
        let (label, res) = h.await.expect("branch task panicked");
        match res {
            Ok(turn) => println!("\n=== {label} ===\n{}", turn.text),
            Err(err) => eprintln!("\n=== {label} ERROR ===\n{err}"),
        }
    }
    Ok(())
}
