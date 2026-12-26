use std::net::TcpListener as StdTcpListener;

use proroots::{
    discover_runtime_url, Client, ClientOptions, CloneTeammateOptions, HireTeammateOptions,
    KnowledgeSearchOptions, WorkspaceOptions, AGENT_EXPLORE, AGENT_GENERAL, AGENT_PLAN,
    DEFAULT_BASE_URL,
};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

#[test]
fn discover_runtime_url_live_and_stale() {
    let tmp = std::env::temp_dir().join(format!("proroots-rs-test-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp);

    let dead_ln = StdTcpListener::bind("127.0.0.1:0").unwrap();
    let dead_addr = dead_ln.local_addr().unwrap();
    drop(dead_ln);

    std::fs::write(
        tmp.join("runtime.json"),
        json!({
            "url": format!("http://{dead_addr}"),
            "addr": dead_addr.to_string(),
            "port": dead_addr.port()
        })
        .to_string(),
    )
    .unwrap();
    assert_eq!(discover_runtime_url(Some(&tmp)), None);

    let fallback = Client::new(ClientOptions {
        config_dir: Some(tmp.clone()),
        ..Default::default()
    })
    .unwrap();
    if std::env::var("PROROOTS_URL").unwrap_or_default().is_empty() {
        assert_eq!(fallback.base_url(), DEFAULT_BASE_URL);
    }

    let live_ln = StdTcpListener::bind("127.0.0.1:0").unwrap();
    let live_addr = live_ln.local_addr().unwrap();
    let expected = format!("http://{live_addr}");
    std::fs::write(
        tmp.join("runtime.json"),
        json!({
            "url": expected,
            "addr": live_addr.to_string(),
            "port": live_addr.port()
        })
        .to_string(),
    )
    .unwrap();
    assert_eq!(discover_runtime_url(Some(&tmp)).as_deref(), Some(expected.as_str()));

    let auto = Client::new(ClientOptions {
        config_dir: Some(tmp.clone()),
        ..Default::default()
    })
    .unwrap();
    if std::env::var("PROROOTS_URL").unwrap_or_default().is_empty() {
        assert_eq!(auto.base_url(), expected);
    }

    drop(live_ln);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn v3_stateful_tabs_workspaces_team_knowledge_and_workbenches() {
    assert_eq!(
        (AGENT_GENERAL, AGENT_PLAN, AGENT_EXPLORE),
        ("crew-general", "plan", "explore")
    );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut reader = BufReader::new(stream);
                let mut req_line = String::new();
                if reader.read_line(&mut req_line).await.unwrap_or(0) == 0 {
                    return;
                }
                let parts: Vec<&str> = req_line.trim().split_whitespace().collect();
                if parts.len() < 2 {
                    return;
                }
                let (method, path) = (parts[0], parts[1]);
                let mut content_len = 0usize;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).await.unwrap_or(0) == 0 {
                        break;
                    }
                    let t = line.trim();
                    if t.is_empty() {
                        break;
                    }
                    if let Some((k, v)) = t.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("content-length") {
                            content_len = v.trim().parse().unwrap_or(0);
                        }
                    }
                }
                let mut body = vec![0u8; content_len];
                if content_len > 0 {
                    let _ = reader.read_exact(&mut body).await;
                }
                let mut sock = reader.into_inner();
                let req_json: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);

                let (code, resp_json) = match (method, path) {
                    ("POST", "/api/conversations/conv-1/tabs") => (
                        200,
                        json!({
                            "enabled": true,
                            "context_mode": req_json["context_mode"],
                            "effective_mode": req_json["context_mode"],
                            "tabs": [{"tab_id": "editor:src/lib.rs", "kind": "editor", "path": "src/lib.rs"}],
                            "estimated_tokens": 280
                        }),
                    ),
                    ("POST", "/api/workspaces") => (
                        201,
                        json!({"id": "ws-1", "name": "Core", "path": "/tmp/core", "is_repo": true}),
                    ),
                    ("POST", "/api/team/teammates") => (
                        201,
                        json!({"id": "tm-1", "name": req_json["name"], "agent_id": "crew-cyber"}),
                    ),
                    ("POST", "/api/team/teammates/tm-1/clone") => (
                        201,
                        json!({"id": "tm-2", "name": req_json["name"], "agent_id": "crew-cyber"}),
                    ),
                    ("GET", "/api/admin/crew") => (200, json!([{"id": "cyber"}])),
                    ("POST", "/api/memories") => {
                        (201, json!({"id": "m-1", "content": req_json["content"], "status": "active"}))
                    }
                    ("GET", p) if p.starts_with("/api/knowledge") => {
                        (200, json!({"count": 1, "total": 1, "results": [{"id": "k-1"}]}))
                    }
                    ("POST", "/api/workspaces/ws-1/audits") => {
                        (201, json!({"id": "audit-1", "status": "running"}))
                    }
                    ("GET", p) if p.starts_with("/api/relab/specimens") => {
                        (200, json!({"specimens": [{"id": "sp-1", "name": "sample.bin"}]}))
                    }
                    ("GET", "/api/proxy/status") => {
                        (200, json!({"status": {"active_session_id": "default"}}))
                    }
                    _ => (404, json!({"error": "not found"})),
                };
                let b = resp_json.to_string();
                let wire = format!(
                    "HTTP/1.1 {code} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}",
                    b.len()
                );
                let _ = sock.write_all(wire.as_bytes()).await;
                let _ = sock.flush().await;
            });
        }
    });

    let client = Client::new(ClientOptions {
        base_url: Some(format!("http://{addr}")),
        ..Default::default()
    })
    .unwrap();

    let tabs = client
        .set_conversation_context_mode("conv-1", "stateful")
        .await
        .unwrap();
    assert_eq!(tabs.effective_mode, "stateful");
    assert_eq!(tabs.tabs.len(), 1);

    let ws = client
        .create_workspace(&WorkspaceOptions {
            name: Some("Core".into()),
            path: Some("/tmp/core".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(ws.id, "ws-1");

    let tm = client
        .hire_teammate(&HireTeammateOptions {
            name: "schneier-core".into(),
            category_id: Some("cyber".into()),
            template_member: Some("schneier-1".into()),
            workspace_id: Some(ws.id.clone()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(tm.id, "tm-1");

    let cloned = client
        .clone_teammate(
            &tm.id,
            &CloneTeammateOptions {
                name: "schneier-api".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(cloned.name, "schneier-api");

    let crew = client.get_crew_catalog().await.unwrap();
    assert_eq!(crew.len(), 1);

    let mem = client.create_memory("Use rustls").await.unwrap();
    assert_eq!(mem.id, "m-1");

    let khits = client
        .search_knowledge(&KnowledgeSearchOptions {
            query: Some("sqlite-vec".into()),
            expand_related: true,
            limit: Some(5),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(khits["count"], 1);

    let audit = client
        .start_code_audit(&ws.id, &json!({"scan_mode": "incremental"}))
        .await
        .unwrap();
    assert_eq!(audit["id"], "audit-1");

    let specs = client
        .list_specimens(Some(&ws.id), None, Some(10))
        .await
        .unwrap();
    assert_eq!(specs.len(), 1);

    let proxy = client.get_proxy_status().await.unwrap();
    assert_eq!(proxy["status"]["active_session_id"], "default");
}
