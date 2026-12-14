use integration_sdk::{SelfHostedHttpClient, SelfHostedTlsConfig};
use reqwest::{Client, Method, Url};
use serde_json::{Value, json};

type Result<T> = std::result::Result<T, &'static str>;

pub struct Server {
    client: Client,
    base: Url,
    token: String,
    ready: bool,
}

pub fn tools() -> Value {
    let mut list = Vec::new();
    for (name, description, required) in [
        (
            "identity",
            "Inspect the authenticated user or sponsored project agent (read:user)",
            "",
        ),
        ("projects", "List visible projects", ""),
        (
            "search",
            "Search visible issues with page and per_page. Agents: use summary, not description, text or custom fields. User operands: positive IDs, currentUser() or EMPTY only.",
            "jql",
        ),
        (
            "work_queue",
            "Pull visible unresolved assignments (read:issues), without claiming. Use page for oldest update first or after_id=0 then next_after_id for ascending ID scans. Restart scans for new assignments to older issues.",
            "",
        ),
        ("issue", "Read an issue", "key"),
        (
            "event_subscriptions",
            "List this agent's event subscriptions (work:events and read:issues).",
            "",
        ),
        (
            "set_event_subscription",
            "Set one subscription for future events. Disabling deletes outstanding deliveries of this kind.",
            "event_kind enabled",
        ),
        (
            "ready_events",
            "Pull up to 25 ready events for visible assigned issues. Does not claim them.",
            "",
        ),
        (
            "claim_event",
            "Claim a delivery for 120 seconds using attempts from ready_events. Claims are capped by the server. Keep the receipt private; this is not an issue lease.",
            "delivery_id attempts",
        ),
        (
            "settle_event",
            "Use the current claim receipt to ack a processed delivery or retry after 30 seconds.",
            "delivery_id receipt outcome",
        ),
        ("subtasks", "List issue subtasks", "key"),
        ("transitions", "List available workflow transitions", "key"),
        ("document", "Read a native document", "page"),
        (
            "context",
            "Read visible Docs and up to 100 pins; check memories_truncated and page through memories for more",
            "project",
        ),
        ("memories", "List published project memories", "project"),
        (
            "claim_work",
            "Request an advisory issue lease for lease_ttl seconds (1–3600). Competing claims are blocked, not issue writes. Use a fresh idempotency_key for each new claim, including after expiry or release. Reuse only for retries of that claim; replay returns the original lease and expiry.",
            "key lease_ttl",
        ),
        (
            "heartbeat",
            "Renew an advisory lease or release with lease_ttl=0. Lease IDs do not fence issue writes.",
            "key lease_id lease_ttl",
        ),
        (
            "propose_memory",
            "Submit for independent review; categories: architecture, conventions, runbook, domain_facts, lessons, active_context",
            "project category content source_ref confidence",
        ),
    ] {
        let mut props = json!({"dry_run":{"type":"boolean","description":"Preview the request locally without contacting the server"}});
        let fields: Vec<_> = required.split_whitespace().collect();
        for field in &fields {
            props[*field] = match *field {
                "page" | "project" | "lease_id" | "delivery_id" => json!({"type":"integer","minimum":1}),
                "attempts" => json!({"type":"integer","minimum":0,"maximum":2147483647}),
                "enabled" => json!({"type":"boolean"}),
                "event_kind" => json!({"type":"string","enum":["issue.assigned","issue.transitioned"]}),
                "outcome" => json!({"type":"string","enum":["ack","retry"]}),
                "receipt" => json!({"type":"string","minLength":52,"maxLength":52}),
                "lease_ttl" => json!({"type":"integer","minimum":if name == "heartbeat" {0} else {1},"maximum":3600}),
                "confidence" => json!({"type":"integer","minimum":0,"maximum":100}),
                _ => json!({"type":"string","minLength":1}),
            };
        }
        if name == "propose_memory" {
            props["ttl_hours"] = json!({"type":"integer","minimum":1,"maximum":8760});
        }
        if name == "memories" {
            props["q"] = json!({"type":"string","minLength":1,"maxLength":200});
        }
        if matches!(name, "memories" | "work_queue" | "search") {
            props["page"] = json!({"type":"integer","minimum":1,"maximum":100000000});
        }
        if name == "work_queue" {
            props["after_id"] = json!({"type":"integer","minimum":0});
        }
        if matches!(name, "work_queue" | "search") {
            props["per_page"] = json!({"type":"integer","minimum":1,"maximum":100});
        }
        if matches!(name, "claim_work" | "heartbeat" | "propose_memory") {
            props["idempotency_key"] = json!({"type":"string","minLength":1,"maxLength":128});
        }
        list.push(json!({"name":name,"description":description,"inputSchema":{"type":"object","properties":props,"required":fields,"additionalProperties":false}}));
    }
    list.extend(compasify_agent_runtime::mcp::tools(None, true));
    Value::Array(list)
}

impl Server {
    pub fn new(origin: &str, token: String) -> Result<Self> {
        let base = Url::parse(origin).map_err(|_| "Invalid COMPASIFY_URL")?;
        let local = matches!(base.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        if !(base.scheme() == "https" || local && base.scheme() == "http")
            || base.path() != "/"
            || base.query().is_some()
            || base.fragment().is_some()
            || !base.username().is_empty()
            || base.password().is_some()
        {
            return Err("COMPASIFY_URL must be an HTTPS origin or HTTP loopback origin");
        }
        if token.trim().is_empty() {
            return Err("Missing COMPASIFY_TOKEN");
        }
        let client = SelfHostedHttpClient::build_client(&SelfHostedTlsConfig::default(), None)
            .map_err(|_| "Cannot initialize HTTP client")?;
        Ok(Self {
            client,
            base,
            token,
            ready: false,
        })
    }

    pub async fn call(&self, name: &str, mut args: Value) -> Result<Value> {
        if let Some(kind) = compasify_agent_runtime::mcp::Kind::parse(name) {
            let dry_run = match args
                .as_object_mut()
                .ok_or("Expected arguments object")?
                .remove("dry_run")
            {
                None => false,
                Some(Value::Bool(value)) => value,
                _ => return Err("Invalid dry_run"),
            };
            let call = compasify_agent_runtime::mcp::Call::parse(kind, args)?;
            let (path, mut body) = call.rest();
            let mut url = self.base.clone();
            url.set_path(&format!("/api/v1/{path}"));
            let method = if body.is_some() { Method::POST } else { Method::GET };
            if dry_run {
                if let Some(delivery) = body.as_mut().and_then(|b| b.get_mut("delivery"))
                    && let Some(receipt) = delivery.get_mut("receipt")
                {
                    *receipt = json!("[redacted]");
                }
                return Ok(json!({"method":method.as_str(),"url":url.as_str(),"body":body}));
            }
            let mut request = self
                .client
                .request(method, url)
                .bearer_auth(&self.token)
                .header("Accept", "application/json");
            if let Some(body) = body {
                request = request.json(&body);
            }
            let response = request.send().await.map_err(|_| "API request failed")?;
            if !response.status().is_success() {
                return Err(match response.status().as_u16() {
                    401 => "Unauthenticated",
                    403 => "Access denied",
                    404 => "Not found",
                    409 => "Conflict",
                    422 => "Validation failed",
                    423 => "Execution unavailable",
                    429 => "Rate limited",
                    _ => "API error",
                });
            }
            return response.json().await.map_err(|_| "Invalid JSON response");
        }
        validate(name, &args)?;
        let args = args.as_object_mut().ok_or("Expected arguments object")?;
        let dry_run = args.remove("dry_run") == Some(Value::Bool(true));
        let idem = args.remove("idempotency_key");
        let project = args.remove("project").unwrap_or_default();
        let key = args.remove("key").unwrap_or_default();
        let key = key.as_str().unwrap_or_default();
        if !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err("Invalid issue key");
        }
        let (method, path) = match name {
            "identity" => (Method::GET, "me".to_owned()),
            "projects" => (Method::GET, "projects".to_owned()),
            "search" => (Method::GET, "issues/search".to_owned()),
            "work_queue" => (Method::GET, "issues/work-queue".to_owned()),
            "event_subscriptions" => (Method::GET, "agent-events/subscriptions".to_owned()),
            "set_event_subscription" => (Method::POST, "agent-events/subscriptions".to_owned()),
            "ready_events" => (Method::GET, "agent-events/ready".to_owned()),
            "claim_event" => (Method::POST, "agent-events/claim".to_owned()),
            "settle_event" => (Method::POST, "agent-events/settle".to_owned()),
            "issue" => (Method::GET, format!("issues/{key}")),
            "subtasks" | "transitions" => (Method::GET, format!("issues/{key}/{name}")),
            "document" => (
                Method::GET,
                format!("docs/{}", args.remove("page").ok_or("Missing page")?),
            ),
            "context" | "memories" => (Method::GET, format!("projects/{project}/{name}")),
            "claim_work" => (Method::POST, format!("issues/{key}/lease")),
            "heartbeat" => (Method::PATCH, format!("issues/{key}/lease")),
            "propose_memory" => (Method::POST, format!("projects/{project}/memories")),
            _ => return Err("Unknown tool"),
        };
        let mut url = self.base.clone();
        url.set_path(&format!("/api/v1/{path}"));
        if let Some(jql) = args.remove("jql") {
            url.query_pairs_mut()
                .append_pair("jql", jql.as_str().ok_or("Invalid JQL")?);
        }
        if let Some(search) = args.remove("q") {
            url.query_pairs_mut()
                .append_pair("q", search.as_str().ok_or("Invalid search")?);
        }
        for field in ["page", "after_id", "per_page"] {
            if let Some(value) = args.remove(field) {
                url.query_pairs_mut().append_pair(field, &value.to_string());
            }
        }
        if dry_run {
            if let Some(receipt) = args.get_mut("receipt") {
                *receipt = json!("[redacted]");
            }
            return Ok(json!({"method":method.as_str(),"url":url.as_str(),"body":args}));
        }
        let mut req = self
            .client
            .request(method.clone(), url)
            .bearer_auth(&self.token)
            .header("Accept", "application/json");
        if method != Method::GET {
            req = req.json(args);
        }
        if let Some(idem) = idem {
            req = req.header("Idempotency-Key", idem.as_str().ok_or("Invalid key")?);
        }
        let response = req.send().await.map_err(|_| "API request failed")?;
        if !response.status().is_success() {
            return Err(match response.status().as_u16() {
                401 => "Unauthenticated",
                403 => "Access denied",
                404 => "Not found",
                409 if name == "work_queue" => "Assignments changed; retry the same page or cursor",
                409 if matches!(name, "claim_event" | "settle_event") => {
                    "Stale delivery or receipt; refresh ready_events"
                }
                409 => "Conflict",
                422 => "Validation failed",
                429 => "Rate limited",
                _ => "API error",
            });
        }
        response.json().await.map_err(|_| "Invalid JSON response")
    }

    pub async fn rpc(&mut self, message: Value) -> Option<Value> {
        let id = message["id"].clone();
        let error = |code, text: &str| json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":text}});
        if message["jsonrpc"] != "2.0" || !message["method"].is_string() {
            return Some(error(-32600, "Invalid request"));
        }
        message.get("id")?;
        let result = match message["method"].as_str()? {
            "initialize" => {
                self.ready = true;
                json!({"protocolVersion":compasify_agent_runtime::mcp::PROTOCOL_VERSION,"capabilities":{"tools":{}},"serverInfo":{"name":"compasify-mcp","version":env!("CARGO_PKG_VERSION")}})
            }
            "ping" => json!({}),
            _ if !self.ready => return Some(error(-32600, "Initialize first")),
            "tools/list" => json!({"tools":tools()}),
            "tools/call" => {
                let params = &message["params"];
                let Some(name) = params["name"].as_str() else {
                    return Some(error(-32602, "Missing tool name"));
                };
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                let (failed, text) = match self.call(name, args).await {
                    Ok(data) => (false, data.to_string()),
                    Err(e) => (true, e.to_owned()),
                };
                json!({"isError":failed,"content":[{"type":"text","text":text}]})
            }
            _ => return Some(error(-32601, "Method not found")),
        };
        Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }
}

fn validate(name: &str, args: &Value) -> Result<()> {
    if name == "work_queue" && args.get("after_id").is_some() && args.get("page").is_some() {
        return Err("Use either page or after_id");
    }
    let catalog = tools();
    let tool = catalog
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == name)
        .ok_or("Unknown tool")?;
    let schema = &tool["inputSchema"];
    for key in schema["required"].as_array().unwrap() {
        if args.get(key.as_str().unwrap()).is_none() {
            return Err("Missing required argument");
        }
    }
    for (key, v) in args.as_object().ok_or("Expected arguments object")? {
        let rule = &schema["properties"][key];
        let valid = match rule["type"].as_str() {
            Some("integer") => v.as_u64().is_some_and(|n| {
                n >= rule["minimum"].as_u64().unwrap_or(0) && n <= rule["maximum"].as_u64().unwrap_or(i64::MAX as u64)
            }),
            Some("boolean") => v.is_boolean(),
            Some("string") => v.as_str().is_some_and(|s| {
                let length = if key == "q" { s.chars().count() } else { s.len() };
                !s.trim().is_empty()
                    && length <= rule["maxLength"].as_u64().unwrap_or(65536) as usize
                    && length >= rule["minLength"].as_u64().unwrap_or(1) as usize
                    && rule["enum"].as_array().is_none_or(|choices| choices.contains(v))
            }),
            _ => false,
        };
        if !valid {
            return Err("Invalid or unexpected argument");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn forwards_only_the_scoped_lease_request() {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Server::new(
            &format!("http://{}", listener.local_addr().unwrap()),
            "test-token".into(),
        )
        .unwrap();
        let worker = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&mut stream);
            let mut headers = String::new();
            while !headers.ends_with("\r\n\r\n") {
                assert_ne!(reader.read_line(&mut headers).unwrap(), 0);
            }
            assert!(headers.starts_with("POST /api/v1/issues/QA-5/lease HTTP/1.1"));
            assert!(headers.to_lowercase().contains("authorization: bearer test-token\r\n"));
            assert!(headers.to_lowercase().contains("idempotency-key: attempt-1\r\n"));
            let mut body = [0; 16];
            reader.read_exact(&mut body).unwrap();
            assert_eq!(&body, br#"{"lease_ttl":60}"#);
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\n\r\n{\"id\":7}")
                .unwrap();
        });
        let response = server
            .call(
                "claim_work",
                json!({"key":"QA-5","lease_ttl":60,"idempotency_key":"attempt-1"}),
            )
            .await;
        worker.join().unwrap();
        assert_eq!(response.unwrap(), json!({"id":7}));
    }

    #[tokio::test]
    async fn paged_search_preserves_query_boundaries_and_rejects_cursor_arguments() {
        let server = Server::new("https://example.org", "test-token".into()).unwrap();
        let result = server
            .call(
                "search",
                json!({"jql":"summary ~ \"a&b\"", "page":2, "per_page":10, "dry_run":true}),
            )
            .await
            .unwrap();
        assert_eq!(
            result["url"],
            "https://example.org/api/v1/issues/search?jql=summary+%7E+%22a%26b%22&page=2&per_page=10"
        );
        assert!(validate("search", &json!({"jql":"assignee = currentUser()", "after_id":0})).is_err());
        assert!(validate("search", &json!({"jql":"project = QA", "per_page":101})).is_err());
    }

    #[tokio::test]
    async fn queue_cursor_does_not_accept_page_offsets_or_extra_filters() {
        let server = Server::new("https://example.org", "test-token".into()).unwrap();
        let preview = server
            .call("work_queue", json!({"after_id":0,"per_page":3,"dry_run":true}))
            .await
            .unwrap();
        assert_eq!(
            preview["url"],
            "https://example.org/api/v1/issues/work-queue?after_id=0&per_page=3"
        );
        for invalid in [
            json!({"after_id":1,"page":2}),
            json!({"after_id":-1}),
            json!({"per_page":101}),
            json!({"after_id":0,"assignee":12}),
        ] {
            assert!(validate("work_queue", &invalid).is_err());
        }
    }

    #[tokio::test]
    async fn event_tools_restrict_targets_and_hide_receipts_in_previews() {
        let server = Server::new("https://example.org", "test-token".into()).unwrap();
        let receipt = format!("jcr_{}", "x".repeat(48));
        for (name, method, path, mut args) in [
            ("event_subscriptions", "GET", "subscriptions", json!({})),
            (
                "set_event_subscription",
                "POST",
                "subscriptions",
                json!({"event_kind":"issue.assigned","enabled":true}),
            ),
            ("ready_events", "GET", "ready", json!({})),
            ("claim_event", "POST", "claim", json!({"delivery_id":5,"attempts":0})),
            (
                "settle_event",
                "POST",
                "settle",
                json!({"delivery_id":5,"outcome":"ack","receipt":receipt}),
            ),
        ] {
            args["dry_run"] = json!(true);
            let result = server.call(name, args).await.unwrap();
            assert_eq!(result["url"], format!("https://example.org/api/v1/agent-events/{path}"));
            assert_eq!(result["method"], method);
            assert!(!result.to_string().contains(&receipt));
        }
        assert!(validate("ready_events", &json!({"agent_id":5})).is_err());
        assert!(validate("claim_event", &json!({"delivery_id":5})).is_err());
        assert!(validate("set_event_subscription", &json!({"event_kind":"*","enabled":true})).is_err());
        assert!(
            validate(
                "settle_event",
                &json!({"delivery_id":5,"receipt":receipt,"outcome":"delete"})
            )
            .is_err()
        );
    }

    #[tokio::test]
    async fn tools_explain_advisory_leases_and_sponsored_identity() {
        let catalog = tools();
        for name in ["claim_work", "heartbeat"] {
            let tool = catalog
                .as_array()
                .unwrap()
                .iter()
                .find(|tool| tool["name"] == name)
                .unwrap();
            assert!(tool["description"].as_str().unwrap().contains("advisory"));
        }
        let server = Server::new("https://example.org", "test-token".into()).unwrap();
        let request = server.call("identity", json!({"dry_run":true})).await.unwrap();
        assert_eq!(request["url"], "https://example.org/api/v1/me");
        let queue = server
            .call("work_queue", json!({"page":2,"dry_run":true}))
            .await
            .unwrap();
        assert_eq!(queue["url"], "https://example.org/api/v1/issues/work-queue?page=2");
        assert!(
            server
                .call("work_queue", json!({"jql":"project = OTHER","dry_run":true}))
                .await
                .is_err()
        );
        assert!(
            server
                .call("identity", json!({"actor_type":"agent","dry_run":true}))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn memory_search_encodes_queries_without_changing_document_routes() {
        let server = Server::new("https://example.org", "test-token".into()).unwrap();
        let memory = server
            .call("memories", json!({"project":12,"q":"R&D 50%","page":2,"dry_run":true}))
            .await
            .unwrap();
        assert_eq!(
            memory["url"],
            "https://example.org/api/v1/projects/12/memories?q=R%26D+50%25&page=2"
        );
        assert_eq!(memory["body"], json!({}));
        let doc = server
            .call("document", json!({"page":27,"dry_run":true}))
            .await
            .unwrap();
        assert_eq!(doc["url"], "https://example.org/api/v1/docs/27");
        assert!(
            server
                .call("memories", json!({"project":12,"page":0,"dry_run":true}))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn stdio_handshake_and_preview_never_send_or_return_credentials() {
        assert!(Server::new("http://example.org", "test".into()).is_err());
        let mut server = Server::new("https://example.org", "secret-token".into()).unwrap();
        let list = json!({"jsonrpc":"2.0","id":1,"method":"tools/list"});
        assert!(server.rpc(list.clone()).await.unwrap()["error"].is_object());
        server
            .rpc(json!({"jsonrpc":"2.0","id":2,"method":"initialize"}))
            .await
            .unwrap();
        assert!(server.rpc(list).await.unwrap()["result"]["tools"].is_array());
        let preview = server.rpc(json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"claim_work","arguments":{"key":"ABC-7","lease_ttl":60,"dry_run":true}}})).await.unwrap();
        assert!(preview.to_string().contains("/api/v1/issues/ABC-7/lease"));
        assert!(!preview.to_string().contains("secret-token"));
        for bad in [
            json!({"key":"../me"}),
            json!({"key":"X-1","url":"https://example.net"}),
            json!({"key":"X-1","dry_run":"true"}),
        ] {
            assert!(server.call("issue", bad).await.is_err());
        }
    }
}
