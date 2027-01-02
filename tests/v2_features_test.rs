use std::sync::Arc;

use proroots::{connect_or_spawn, HookDecision, SpawnOptions, TurnCallbacks};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::{Mutex, Notify};

#[derive(Debug, Deserialize)]
struct DoubleArgs {
    n: i64,
}

#[derive(Debug, Deserialize)]
struct TriageOut {
    severity: String,
    score: i64,
}

fn ws_text_frame(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + 10);
    out.push(0x81);
    if bytes.len() < 126 {
        out.push(bytes.len() as u8);
    } else {
        out.push(126);
        out.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
    }
    out.extend_from_slice(bytes);
    out
}

fn sha1_base64(input: &str) -> String {
    fn sha1(data: &[u8]) -> [u8; 20] {
        let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
        let mut msg = data.to_vec();
        let bit_len = (data.len() as u64) * 8;
        msg.push(0x80);
        while (msg.len() % 64) != 56 {
            msg.push(0);
        }
        msg.extend_from_slice(&bit_len.to_be_bytes());
        for chunk in msg.chunks_exact(64) {
            let mut w = [0u32; 80];
            for i in 0..16 {
                w[i] = u32::from_be_bytes([
                    chunk[4 * i],
                    chunk[4 * i + 1],
                    chunk[4 * i + 2],
                    chunk[4 * i + 3],
                ]);
            }
            for i in 16..80 {
                w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
            }
            let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
            for i in 0..80 {
                let (f, k) = match i {
                    0..=19 => ((b & c) | ((!b) & d), 0x5A827999),
                    20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                    40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                    _ => (b ^ c ^ d, 0xCA62C1D6),
                };
                let temp = a
                    .rotate_left(5)
                    .wrapping_add(f)
                    .wrapping_add(e)
                    .wrapping_add(k)
                    .wrapping_add(w[i]);
                e = d;
                d = c;
                c = b.rotate_left(30);
                b = a;
                a = temp;
            }
            h[0] = h[0].wrapping_add(a);
            h[1] = h[1].wrapping_add(b);
            h[2] = h[2].wrapping_add(c);
            h[3] = h[3].wrapping_add(d);
            h[4] = h[4].wrapping_add(e);
        }
        let mut out = [0u8; 20];
        for (i, word) in h.iter().enumerate() {
            out[4 * i..4 * i + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let digest = sha1(input.as_bytes());
    let mut out = String::new();
    for chunk in digest.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(CHARS[((n >> 18) & 63) as usize] as char);
        out.push(CHARS[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { CHARS[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { CHARS[(n & 63) as usize] as char } else { '=' });
    }
    out
}

#[tokio::test]
async fn connect_or_spawn_structured_output_typed_tool_and_hooks() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let captured = Arc::new(Mutex::new(json!({ "hooks": [] })));
    let pre_done = Arc::new(Notify::new());
    let tool_done = Arc::new(Notify::new());
    let post_done = Arc::new(Notify::new());

    let cap_srv = Arc::clone(&captured);
    let pre_srv = Arc::clone(&pre_done);
    let tool_srv = Arc::clone(&tool_done);
    let post_srv = Arc::clone(&post_done);

    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let cap = Arc::clone(&cap_srv);
            let pre_n = Arc::clone(&pre_srv);
            let tool_n = Arc::clone(&tool_srv);
            let post_n = Arc::clone(&post_srv);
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
                let mut headers = std::collections::HashMap::new();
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
                        headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
                    }
                }

                if headers.get("upgrade").map(|s| s.to_ascii_lowercase()) == Some("websocket".into()) {
                    let key = headers.get("sec-websocket-key").cloned().unwrap_or_default();
                    let accept = sha1_base64(&format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11"));
                    let mut sock = reader.into_inner();
                    let _ = sock
                        .write_all(
                            format!(
                                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
                            )
                            .as_bytes(),
                        )
                        .await;
                    let _ = sock
                        .write_all(&ws_text_frame(
                            &json!({"type":"hook_request","run_id":"run-v2","hook_id":"h-pre","hook_event":"pre_tool_use","tool":"double_n","input":{"n":10}}).to_string(),
                        ))
                        .await;
                    pre_n.notified().await;
                    let _ = sock
                        .write_all(&ws_text_frame(
                            &json!({"type":"client_tool_request","run_id":"run-v2","approval_id":"ct-1","tool":"double_n","input":{"n":21}}).to_string(),
                        ))
                        .await;
                    tool_n.notified().await;
                    let _ = sock
                        .write_all(&ws_text_frame(
                            &json!({"type":"hook_request","run_id":"run-v2","hook_id":"h-post","hook_event":"post_tool_use","tool":"double_n","output":"42"}).to_string(),
                        ))
                        .await;
                    post_n.notified().await;
                    let _ = sock
                        .write_all(&ws_text_frame(
                            &json!({
                                "type":"run_completed",
                                "prompt_tokens":80,
                                "completion_tokens":20,
                                "total_tokens":100,
                                "cost_usd":0.003,
                                "turns":2,
                                "structured_output":{"severity":"high","score":91},
                                "duration_ms":40
                            })
                            .to_string(),
                        ))
                        .await;
                    let _ = sock.flush().await;
                    return;
                }

                let content_len: usize = headers
                    .get("content-length")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                let mut body = vec![0u8; content_len];
                if content_len > 0 {
                    let _ = reader.read_exact(&mut body).await;
                }
                let mut sock = reader.into_inner();

                let reply = |code: u16, json_body: Option<Value>| -> Vec<u8> {
                    match json_body {
                        Some(v) => {
                            let b = v.to_string();
                            format!(
                                "HTTP/1.1 {code} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}",
                                b.len()
                            )
                            .into_bytes()
                        }
                        None => format!(
                            "HTTP/1.1 {code} No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        )
                        .into_bytes(),
                    }
                };

                let resp = match (method, path) {
                    ("GET", "/api/public/version") => {
                        reply(200, Some(json!({"version": "0.3.90", "api_contract": 2})))
                    }
                    ("POST", "/api/conversations/c1/messages") => {
                        cap.lock().await["message"] =
                            serde_json::from_slice(&body).unwrap_or(Value::Null);
                        reply(202, Some(json!({"run_id": "run-v2"})))
                    }
                    ("POST", "/api/runs/run-v2/hook-result") => {
                        let val: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                        if val["hook_id"] == "h-pre" {
                            pre_n.notify_one();
                        } else if val["hook_id"] == "h-post" {
                            post_n.notify_one();
                        }
                        cap.lock().await["hooks"].as_array_mut().unwrap().push(val);
                        reply(204, None)
                    }
                    ("POST", "/api/runs/run-v2/client-tool-result") => {
                        cap.lock().await["tool_result"] =
                            serde_json::from_slice(&body).unwrap_or(Value::Null);
                        tool_n.notify_one();
                        reply(204, None)
                    }
                    _ => reply(404, Some(json!({"error": "not found"}))),
                };
                let _ = sock.write_all(&resp).await;
                let _ = sock.flush().await;
            });
        }
    });

    let client = connect_or_spawn(SpawnOptions {
        base_url: Some(format!("http://{addr}")),
        auth_token: Some("tok-rs".into()),
        ..Default::default()
    })
    .await
    .unwrap();
    assert!(!client.spawned());

    let callbacks = TurnCallbacks::default()
        .with_typed_tool("double_n", |args: DoubleArgs| async move {
            Ok((args.n * 2).to_string())
        })
        .with_output_schema(json!({"type": "object"}))
        .with_system_prompt("Strict SRE")
        .with_model_ref("openai/gpt-4o")
        .with_allowed_tools(["double_n"])
        .with_max_turns(4)
        .with_max_cost_usd(0.25)
        .with_pre_tool_use(|_ev| async { HookDecision::modify_input(json!({"n": 21})) })
        .with_post_tool_use(|_ev| async {
            HookDecision::modify_output("42 (verified)").with_context("audited")
        });

    let turn = client
        .run_turn("c1", "a1", "Double 21", &[], callbacks)
        .await
        .unwrap();

    assert_eq!(turn.status, "completed");
    assert_eq!(turn.turns, 2);
    assert!((turn.cost_usd - 0.003).abs() < 1e-9);
    let parsed: TriageOut = turn.structured_as().unwrap();
    assert_eq!(parsed.severity, "high");
    assert_eq!(parsed.score, 91);

    let snap = captured.lock().await;
    assert_eq!(snap["message"]["system_prompt"], "Strict SRE");
    assert_eq!(snap["tool_result"]["output"], "42");
    assert_eq!(snap["hooks"].as_array().unwrap().len(), 2);
}
