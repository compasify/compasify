#[cfg(feature = "agent-runtime")]
use std::io::Read;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;

use compasify_mcp::Server;
#[cfg(feature = "agent-runtime")]
use compasify_mcp::tools;
use serde_json::{Value, json};

#[tokio::test]
async fn stdio_json_rpc_tools_list_and_read_calls_work_across_feature_modes() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();

    let worker = std::thread::spawn(move || {
        // Expect 3 HTTP requests: docs_search, docs_read(markdown), docs_read(404)
        for idx in 0..3 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&mut stream);
            let mut headers = String::new();
            while !headers.ends_with("\r\n\r\n") {
                assert_ne!(reader.read_line(&mut headers).unwrap(), 0);
            }
            let lower = headers.to_ascii_lowercase();
            assert!(lower.contains("authorization: bearer mcp-secret-tok\r\n"));

            let resp = match idx {
                0 => {
                    assert!(headers.starts_with("GET /api/v1/docs/search?"));
                    assert!(headers.contains("cql=space"));
                    let body = r#"{"pages":[{"id":10,"title":"Auth RFC"}]}"#;
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                        body.len(),
                        body
                    )
                }
                1 => {
                    assert!(headers.starts_with("GET /api/v1/docs/10 HTTP/1.1"));
                    assert!(lower.contains("accept: text/markdown\r\n"));
                    let body = "---\nid: 10\ntitle: Auth RFC\n---\n\n# Auth RFC\n\nUse mTLS.\n";
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/markdown; charset=utf-8\r\nContent-Length: {}\r\n\r\n{}",
                        body.len(),
                        body
                    )
                }
                _ => {
                    assert!(headers.starts_with("GET /api/v1/docs/999 HTTP/1.1"));
                    let body = r#"{"message":"Not found"}"#;
                    format!(
                        "HTTP/1.1 404 Not Found\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                        body.len(),
                        body
                    )
                }
            };
            stream.write_all(resp.as_bytes()).unwrap();
        }
    });

    let mut server = Server::new(&format!("http://{addr}"), "mcp-secret-tok".to_owned()).unwrap();

    // Pre-init calls must fail cleanly
    let pre_init = server
        .rpc(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
        .await
        .unwrap();
    assert!(pre_init["error"].is_object());

    // Initialize handshake
    let init = server
        .rpc(json!({ "jsonrpc": "2.0", "id": 2, "method": "initialize" }))
        .await
        .unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");

    // tools/list returns catalog respecting feature gate
    let list = server
        .rpc(json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" }))
        .await
        .unwrap();
    let list_names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    for read_name in [
        "document",
        "context",
        "agent_run_doc",
        "docs_search",
        "docs_tree",
        "docs_read",
        "docs_comments",
        "docs_versions",
        "docs_diff",
    ] {
        assert!(list_names.contains(&read_name), "missing {read_name}");
    }

    #[cfg(feature = "agent-runtime")]
    for write_name in [
        "docs_create",
        "docs_update_section",
        "docs_comment",
        "docs_propose_change_request",
    ] {
        assert!(list_names.contains(&write_name), "missing {write_name}");
    }

    #[cfg(not(feature = "agent-runtime"))]
    {
        for write_name in [
            "docs_create",
            "docs_update_section",
            "docs_comment",
            "docs_propose_change_request",
        ] {
            assert!(!list_names.contains(&write_name), "unexpected {write_name}");
        }
        let blocked = server
            .rpc(json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": {
                    "name": "docs_update_section",
                    "arguments": { "page_id": 10, "heading": "Auth", "content_markdown": "x" }
                }
            }))
            .await
            .unwrap();
        assert_eq!(blocked["result"]["isError"], json!(true));
        assert_eq!(blocked["result"]["content"][0]["text"], "Unknown tool");
    }

    // Live tools/call: docs_search -> docs_read(markdown) -> docs_read(404)
    let search_rpc = server
        .rpc(json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "docs_search",
                "arguments": { "cql": "space = \"ENG\"" }
            }
        }))
        .await
        .unwrap();
    assert_eq!(search_rpc["result"]["isError"], json!(false));
    let search_payload: Value =
        serde_json::from_str(search_rpc["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(search_payload["pages"][0]["id"], 10);

    let read_rpc = server
        .rpc(json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": {
                "name": "docs_read",
                "arguments": { "page_id": 10, "format": "markdown" }
            }
        }))
        .await
        .unwrap();
    assert_eq!(read_rpc["result"]["isError"], json!(false));
    let read_payload: Value = serde_json::from_str(read_rpc["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(read_payload["content_markdown"].as_str().unwrap().contains("Use mTLS."));

    let not_found_rpc = server
        .rpc(json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/call",
            "params": {
                "name": "docs_read",
                "arguments": { "page_id": 999 }
            }
        }))
        .await
        .unwrap();
    assert_eq!(not_found_rpc["result"]["isError"], json!(true));
    assert_eq!(not_found_rpc["result"]["content"][0]["text"], "Not found");

    worker.join().unwrap();
}

#[cfg(feature = "agent-runtime")]
#[tokio::test]
async fn stdio_json_rpc_docs_write_tools_forward_provenance_and_hitl_202_payload() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();

    let worker = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(&mut stream);
        let mut headers = String::new();
        while !headers.ends_with("\r\n\r\n") {
            assert_ne!(reader.read_line(&mut headers).unwrap(), 0);
        }
        let lower = headers.to_ascii_lowercase();
        assert!(headers.starts_with("POST /api/v1/docs/15/sections HTTP/1.1"));
        assert!(lower.contains("x-agent-run-id: 42\r\n"));
        assert!(lower.contains("x-correlation-id: corr-stdio-1\r\n"));
        assert!(lower.contains("idempotency-key: idem-stdio-1\r\n"));

        let content_len: usize = headers
            .lines()
            .find_map(|l| {
                let (k, v) = l.split_once(':')?;
                k.eq_ignore_ascii_case("content-length")
                    .then(|| v.trim().parse().ok())
                    .flatten()
            })
            .unwrap_or(0);
        let mut req_body = vec![0_u8; content_len];
        reader.read_exact(&mut req_body).unwrap();
        let parsed: Value = serde_json::from_slice(&req_body).unwrap();
        assert_eq!(parsed["heading"], "Security");
        assert_eq!(parsed["content_markdown"], "Enforce hardware keys.");

        let resp_body = r#"{"queued_for_approval":true,"mode":"change_request","change_request":{"id":77}}"#;
        let resp = format!(
            "HTTP/1.1 202 Accepted\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            resp_body.len(),
            resp_body
        );
        stream.write_all(resp.as_bytes()).unwrap();
    });

    let mut server = Server::new(&format!("http://{addr}"), "mcp-write-tok".to_owned()).unwrap();
    server
        .rpc(json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" }))
        .await
        .unwrap();

    let res = server
        .rpc(json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "docs_update_section",
                "arguments": {
                    "page_id": 15,
                    "heading": "Security",
                    "content_markdown": "Enforce hardware keys.",
                    "agent_run_id": 42,
                    "correlation_id": "corr-stdio-1",
                    "idempotency_key": "idem-stdio-1"
                }
            }
        }))
        .await
        .unwrap();
    worker.join().unwrap();

    assert_eq!(res["result"]["isError"], json!(false));
    let payload: Value = serde_json::from_str(res["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(payload["queued_for_approval"], json!(true));
    assert_eq!(payload["change_request"]["id"], 77);
    assert!(!tools().to_string().contains("mcp-write-tok"));
}
