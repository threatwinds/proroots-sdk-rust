use std::sync::Arc;

use hmac::{Hmac, Mac};
use proroots::{ApprovalDecision, Client, ClientOptions, ClientToolDef, Error, TurnCallbacks};
use serde_json::{json, Value};
use sha2::Sha256;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::{Mutex, Notify};

type HmacSha256 = Hmac<Sha256>;

fn ws_text_frame(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + 10);
    out.push(0x81);
    if bytes.len() < 126 {
        out.push(bytes.len() as u8);
    } else if bytes.len() < 65536 {
        out.push(126);
        out.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
    } else {
        out.push(127);
        out.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
    }
    out.extend_from_slice(bytes);
    out
}

fn sha1_base64(input: &str) -> String {
    // Minimal RFC 6455 accept key helper using pure Rust SHA-1.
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
    const TBL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let digest = sha1(input.as_bytes());
    let mut out = String::new();
    for chunk in digest.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TBL[((n >> 18) & 63) as usize] as char);
        out.push(TBL[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TBL[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TBL[(n & 63) as usize] as char } else { '=' });
    }
    out
}

#[tokio::test]
async fn refuses_cleartext_remote_token() {
    let client = Client::new(ClientOptions {
        base_url: Some("http://example.com:8080".into()),
        auth_token: Some("secret".into()),
        ..Default::default()
    })
    .unwrap();
    let err = client.get_config().await.unwrap_err();
    assert!(matches!(err, Error::InsecureTransport(_)), "got {err:?}");
}

#[tokio::test]
async fn run_turn_client_tools_approvals_questions_and_sse() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let tool_notify = Arc::new(Notify::new());
    let appr_notify = Arc::new(Notify::new());
    let q_notify = Arc::new(Notify::new());
    let captured = Arc::new(Mutex::new(json!({})));
    let secret = "whsec_rust_test";

    let tn = tool_notify.clone();
    let an = appr_notify.clone();
    let qn = q_notify.clone();
    let cap = captured.clone();

    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let tn = tn.clone();
            let an = an.clone();
            let qn = qn.clone();
            let cap = cap.clone();
            tokio::spawn(async move {
                let mut reader = BufReader::new(stream);
                let mut req_line = String::new();
                if reader.read_line(&mut req_line).await.unwrap_or(0) == 0 {
                    return;
                }
                let parts: Vec<&str> = req_line.split_whitespace().collect();
                if parts.len() < 2 {
                    return;
                }
                let (method, path) = (parts[0].to_string(), parts[1].to_string());
                let mut headers = std::collections::HashMap::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).await.unwrap_or(0) == 0 {
                        break;
                    }
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        break;
                    }
                    if let Some((k, v)) = trimmed.split_once(':') {
                        headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
                    }
                }
                let cl: usize = headers
                    .get("content-length")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0);
                let mut body = vec![0u8; cl];
                if cl > 0 {
                    let _ = reader.read_exact(&mut body).await;
                }
                let mut sock = reader.into_inner();

                if headers
                    .get("upgrade")
                    .map(|v| v.eq_ignore_ascii_case("websocket"))
                    .unwrap_or(false)
                    && path == "/api/runs/run-1/stream"
                {
                    {
                        let mut c = cap.lock().await;
                        c["ws_auth"] = json!(headers.get("authorization").cloned().unwrap_or_default());
                    }
                    let key = headers.get("sec-websocket-key").cloned().unwrap_or_default();
                    let accept = sha1_base64(&format!(
                        "{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
                    ));
                    let resp = format!(
                        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;

                    let _ = sock
                        .write_all(&ws_text_frame(
                            &json!({"type": "run_started", "run_id": "run-1"}).to_string(),
                        ))
                        .await;
                    let _ = sock
                        .write_all(&ws_text_frame(
                            &json!({
                                "type": "client_tool_request",
                                "run_id": "run-1",
                                "tool": "double_num",
                                "approval_id": "req-1",
                                "input": {"n": 21}
                            })
                            .to_string(),
                        ))
                        .await;
                    tn.notified().await;
                    let _ = sock
                        .write_all(&ws_text_frame(
                            &json!({
                                "type": "approval_request",
                                "run_id": "run-1",
                                "tool": "browser_tabs",
                                "approval_id": "appr-1",
                                "input": {"request": "Allow JS?"}
                            })
                            .to_string(),
                        ))
                        .await;
                    an.notified().await;
                    let _ = sock
                        .write_all(&ws_text_frame(
                            &json!({
                                "type": "question_request",
                                "run_id": "run-1",
                                "question_id": "q-1",
                                "input": {"question": "Confirm?"}
                            })
                            .to_string(),
                        ))
                        .await;
                    qn.notified().await;
                    let _ = sock
                        .write_all(&ws_text_frame(
                            &json!({"type": "model_chunk", "run_id": "run-1", "content": "Result is 42."})
                                .to_string(),
                        ))
                        .await;
                    let _ = sock
                        .write_all(&ws_text_frame(
                            &json!({
                                "type": "run_completed",
                                "run_id": "run-1",
                                "prompt_tokens": 10,
                                "completion_tokens": 5,
                                "total_tokens": 15,
                                "duration_ms": 42
                            })
                            .to_string(),
                        ))
                        .await;
                    let _ = sock.write_all(&[0x88, 0x02, 0x03, 0xe8]).await;
                    return;
                }

                let (status, reason, ctype, resp_body): (u16, &str, &str, Vec<u8>) =
                    match (method.as_str(), path.as_str()) {
                        ("GET", "/api/config") => (
                            200,
                            "OK",
                            "application/json",
                            json!({"version": "v0.3.9", "api_contract": 1, "default_agent": "crew-general"})
                                .to_string()
                                .into_bytes(),
                        ),
                        ("GET", "/api/conversations/missing") => {
                            (404, "Not Found", "text/plain", b"not found".to_vec())
                        }
                        ("POST", "/api/conversations") => (
                            201,
                            "Created",
                            "application/json",
                            json!({"id": "conv-1", "title": "Rust Test"})
                                .to_string()
                                .into_bytes(),
                        ),
                        ("POST", "/api/conversations/conv-1/client-tools") => {
                            (204, "No Content", "application/json", Vec::new())
                        }
                        ("POST", "/api/conversations/conv-1/messages") => (
                            202,
                            "Accepted",
                            "application/json",
                            json!({"run_id": "run-1"}).to_string().into_bytes(),
                        ),
                        ("POST", "/api/runs/run-1/client-tool-result") => {
                            let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                            cap.lock().await["tool_result"] = v;
                            tn.notify_one();
                            (204, "No Content", "application/json", Vec::new())
                        }
                        ("POST", "/api/runs/run-1/approve") => {
                            let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                            cap.lock().await["approval"] = v;
                            an.notify_one();
                            (
                                200,
                                "OK",
                                "application/json",
                                json!({"status": "ok"}).to_string().into_bytes(),
                            )
                        }
                        ("POST", "/api/runs/run-1/answer-question") => {
                            let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                            cap.lock().await["question"] = v;
                            qn.notify_one();
                            (
                                200,
                                "OK",
                                "application/json",
                                json!({"status": "ok"}).to_string().into_bytes(),
                            )
                        }
                        ("POST", "/api/hooks/automation/scan") => {
                            let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).unwrap();
                            mac.update(&body);
                            let want = format!("sha256={}", hex::encode(mac.finalize().into_bytes()));
                            let got = headers
                                .get("x-proroots-signature")
                                .cloned()
                                .unwrap_or_default();
                            cap.lock().await["sig_ok"] = json!(got == want);
                            (
                                202,
                                "Accepted",
                                "application/json",
                                json!({"id": "arun-1", "automation_id": "scan", "status": "running"})
                                    .to_string()
                                    .into_bytes(),
                            )
                        }
                        ("GET", "/api/automation-runs/arun-1/events") => (
                            200,
                            "OK",
                            "text/event-stream",
                            b"data: {\"type\":\"snapshot\",\"run\":{\"id\":\"arun-1\",\"status\":\"running\"}}\n\ndata: {\"type\":\"run_finished\",\"status\":\"completed\"}\n\n".to_vec(),
                        ),
                        _ => (404, "Not Found", "text/plain", b"unhandled".to_vec()),
                    };

                let head = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    resp_body.len()
                );
                let _ = sock.write_all(head.as_bytes()).await;
                let _ = sock.write_all(&resp_body).await;
            });
        }
    });

    let client = Client::new(ClientOptions {
        base_url: Some(format!("http://{addr}")),
        auth_token: Some("tok-rs".into()),
        ..Default::default()
    })
    .unwrap();

    let cfg = client.check_contract().await.unwrap();
    assert_eq!(cfg.default_agent, "crew-general");

    let missing_err = client.get_conversation("missing").await.unwrap_err();
    assert!(missing_err.is_not_found());

    let conv = client.create_conversation("Rust Test", None).await.unwrap();
    client
        .declare_client_tools(
            &conv.id,
            &[ClientToolDef::new("double_num", "Double a number", json!({"type": "object"}))],
        )
        .await
        .unwrap();

    let callbacks = TurnCallbacks::default()
        .with_tool("double_num", |input| async move {
            let n = input.get("n").and_then(Value::as_i64).unwrap_or(0);
            Ok((n * 2).to_string())
        })
        .with_approval(|_ev| async { ApprovalDecision::allow_scoped("site") })
        .with_question(|_ev| async { "confirmed".to_string() });

    let turn = client
        .run_turn(&conv.id, &cfg.default_agent, "Double 21", &[], callbacks)
        .await
        .unwrap();

    assert_eq!(turn.status, "completed");
    assert_eq!(turn.text, "Result is 42.");
    assert_eq!(turn.total_tokens, 15);

    let run = client
        .trigger_automation_webhook("scan", &json!({"host": "example.org"}), Some(secret))
        .await
        .unwrap();
    assert_eq!(run.id, "arun-1");

    let mut sse_rx = client.stream_automation_run(&run.id).await.unwrap();
    let mut sse_types = Vec::new();
    while let Some(ev) = sse_rx.recv().await {
        sse_types.push(ev.unwrap().event_type);
    }
    assert_eq!(sse_types, vec!["snapshot", "run_finished"]);

    let snap = captured.lock().await;
    assert_eq!(snap["ws_auth"], "Bearer tok-rs");
    assert_eq!(snap["tool_result"]["output"], "42");
    assert_eq!(snap["approval"]["scope"], "site");
    assert_eq!(snap["question"]["answer"], "confirmed");
    assert_eq!(snap["sig_ok"], true);
}
