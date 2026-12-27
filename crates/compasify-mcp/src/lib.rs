mod docs_tools;
mod rest_tools;
mod work_tools;

pub use rest_tools::{REST_TOOLS, RestTool, ToolGroup};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use integration_sdk::{SelfHostedHttpClient, SelfHostedTlsConfig};
use reqwest::{Client, Method, Response, Url};
use serde_json::{Value, json};

type Result<T> = std::result::Result<T, &'static str>;

const MAX_ERROR_DETAIL_CHARS: usize = 2000;

#[cfg(feature = "agent-runtime")]
const PROTOCOL_VERSION: &str = compasify_agent_runtime::mcp::PROTOCOL_VERSION;
#[cfg(not(feature = "agent-runtime"))]
const PROTOCOL_VERSION: &str = "2025-06-18";

pub struct Server {
    client: Client,
    base: Url,
    token: String,
    ready: bool,
}

fn is_read_only_legacy_tool(name: &str) -> bool {
    matches!(
        name,
        "identity"
            | "projects"
            | "search"
            | "work_queue"
            | "issue"
            | "event_subscriptions"
            | "ready_events"
            | "subtasks"
            | "transitions"
            | "document"
            | "context"
            | "memories"
    )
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
            "cql",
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
            "Read a project's background before working on it: the documents you can see and up to 100 pinned memory entries. If memories_truncated is true, page through memories for more",
            "project",
        ),
        (
            "memories",
            "List a project's approved memory entries, such as decisions, conventions and lessons. q searches their text",
            "project",
        ),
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
            "Propose one fact or decision with its reason for project memory. It stays pending until someone with the approve memory permission approves it. Everyone in the project can read it. source_ref is issue:KEY, doc:ID or, except for a decision, a short text. confidence is a percentage",
            "project category content source_ref confidence",
        ),
    ] {
        #[cfg(not(feature = "agent-runtime"))]
        if !is_read_only_legacy_tool(name) {
            continue;
        }
        #[cfg(feature = "agent-runtime")]
        let _ = is_read_only_legacy_tool(name);

        let mut props = json!({"dry_run":{"type":"boolean","description":"Preview the request locally without contacting the server"}});
        let fields: Vec<_> = required.split_whitespace().collect();
        for field in &fields {
            props[*field] = match *field {
                "page" | "project" | "lease_id" | "delivery_id" => json!({"type":"integer","minimum":1}),
                "attempts" => json!({"type":"integer","minimum":0,"maximum":2147483647}),
                "enabled" => json!({"type":"boolean"}),
                "event_kind" => json!({"type":"string","enum":[
                    "issue.assigned",
                    "issue.transitioned",
                    "comment.mentioned",
                    "doc.updated",
                    "approval.resolved",
                    "schedule.triggered",
                    "deal.won"
                ]}),
                "outcome" => json!({"type":"string","enum":["ack","retry"]}),
                "category" => json!({"type":"string","enum":[
                    "decision",
                    "architecture",
                    "conventions",
                    "runbook",
                    "domain_facts",
                    "lessons",
                    "active_context"
                ]}),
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

    #[cfg(feature = "agent-runtime")]
    {
        list.extend(
            compasify_agent_runtime::mcp::tools(None, true)
                .into_iter()
                .filter(|tool| !tool["name"].as_str().is_some_and(docs_tools::is_docs_tool)),
        );
    }

    #[cfg(not(feature = "agent-runtime"))]
    {
        let id = json!({"type":"integer","minimum":1});
        list.push(json!({
            "name": "agent_run_doc",
            "description": "Read a visible project document and record its reference",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "run_id": id,
                    "doc_id": id,
                    "dry_run": {"type":"boolean","description":"Show a local request preview without sending it"}
                },
                "required": ["run_id", "doc_id"],
                "additionalProperties": false
            }
        }));
    }

    list.extend(docs_tools::tool_definitions());
    list.extend(work_tools::tool_definitions());
    list.extend(rest_tools::tool_definitions());
    Value::Array(list)
}

/// Reduces every account profile in a tool result to its id and name, leaving user-authored values as they are.
pub fn trim_profiles(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(trim_profiles),
        Value::Object(map) => {
            let is_profile = map.contains_key("id")
                && map.contains_key("name")
                && ["email", "auth_source", "is_super_admin"]
                    .iter()
                    .any(|key| map.contains_key(*key));
            if is_profile {
                map.retain(|key, _| matches!(key.as_str(), "id" | "name"));
                return;
            }
            for (key, item) in map.iter_mut() {
                if !matches!(key.as_str(), "custom_fields" | "properties") && !key.ends_with("_json") {
                    trim_profiles(item);
                }
            }
        }
        _ => {}
    }
}

/// The parts of a refusal that tell the caller what to change; server faults stay generic.
async fn refusal_detail(response: Response) -> Option<String> {
    if !matches!(response.status().as_u16(), 403 | 409 | 422) {
        return None;
    }
    let Value::Object(body) = response.json().await.ok()? else {
        return None;
    };
    let detail: serde_json::Map<String, Value> = body
        .into_iter()
        .filter(|(key, value)| {
            matches!(
                key.as_str(),
                "message"
                    | "errors"
                    | "missing_fields"
                    | "requires_comment"
                    | "current_description_version"
                    | "current_version"
            ) && !value.is_null()
        })
        .collect();
    (!detail.is_empty()).then(|| {
        Value::Object(detail)
            .to_string()
            .chars()
            .take(MAX_ERROR_DETAIL_CHARS)
            .collect()
    })
}

const IMAGE_KEY: &str = "_mcp_image";

/// The `content` of a tool result: a picture as a picture, anything else as JSON text.
pub fn tool_content(result: std::result::Result<Value, String>) -> Value {
    match result {
        Ok(mut data) => match data.get_mut(IMAGE_KEY) {
            Some(image) => json!([image.take()]),
            None => json!([{ "type": "text", "text": data.to_string() }]),
        },
        Err(message) => json!([{ "type": "text", "text": message }]),
    }
}

async fn parse_response(response: Response, name: &str) -> std::result::Result<Value, String> {
    if !response.status().is_success() {
        let summary = match response.status().as_u16() {
            401 => "Unauthenticated",
            403 => "Access denied",
            404 => "Not found",
            409 if name == "work_queue" => "Assignments changed; retry the same page or cursor",
            409 if matches!(name, "claim_event" | "settle_event") => "Stale delivery or receipt; refresh ready_events",
            409 => "Conflict",
            422 => "Validation failed",
            423 => "Execution unavailable",
            429 => "Rate limited",
            _ => "API error",
        };
        return Err(match refusal_detail(response).await {
            Some(detail) => format!("{summary}: {detail}"),
            None => summary.to_owned(),
        });
    }
    let is_markdown = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| {
            ct.split(';')
                .next()
                .is_some_and(|media| media.trim().eq_ignore_ascii_case("text/markdown"))
        });
    if is_markdown {
        let text = response.text().await.map_err(|_| "Invalid text response")?;
        return Ok(json!({ "content_markdown": text }));
    }
    let image = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|kind| kind.to_str().ok())
        .filter(|kind| kind.starts_with("image/"))
        .map(ToOwned::to_owned);
    if let Some(mime) = image {
        let bytes = response.bytes().await.map_err(|_| "Invalid image response")?;
        return Ok(json!({ IMAGE_KEY: { "type": "image", "data": STANDARD.encode(&bytes), "mimeType": mime } }));
    }
    let mut data = response.json().await.map_err(|_| "Invalid JSON response")?;
    trim_profiles(&mut data);
    Ok(data)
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
        let client = SelfHostedHttpClient::build_client(
            &SelfHostedTlsConfig {
                // Making a design fetches its photos in the same call.
                timeout_secs: 120,
                ..SelfHostedTlsConfig::default()
            },
            None,
        )
        .map_err(|_| "Cannot initialize HTTP client")?;
        Ok(Self {
            client,
            base,
            token,
            ready: false,
        })
    }

    pub async fn call(&self, name: &str, mut args: Value) -> std::result::Result<Value, String> {
        if docs_tools::is_docs_tool(name) {
            validate(name, &args)?;
            let args = args.as_object_mut().ok_or("Expected arguments object")?;
            let dry_run = args.remove("dry_run") == Some(Value::Bool(true));
            let req = docs_tools::build_request(name, &self.base, args)?;
            if dry_run {
                let mut headers = serde_json::Map::new();
                headers.insert("Accept".to_owned(), json!(req.accept));
                if let Some(ref run_id) = req.agent_run_id {
                    headers.insert("X-Agent-Run-Id".to_owned(), json!(run_id));
                }
                if let Some(ref corr_id) = req.correlation_id {
                    headers.insert("X-Correlation-Id".to_owned(), json!(corr_id));
                }
                if let Some(ref idem) = req.idempotency_key {
                    headers.insert("Idempotency-Key".to_owned(), json!(idem));
                }
                return Ok(json!({
                    "method": req.method.as_str(),
                    "url": req.url.as_str(),
                    "headers": Value::Object(headers),
                    "body": req.body.unwrap_or_else(|| json!({})),
                }));
            }
            let mut request = self
                .client
                .request(req.method.clone(), req.url)
                .bearer_auth(&self.token)
                .header("Accept", req.accept);
            if let Some(run_id) = req.agent_run_id {
                request = request.header("X-Agent-Run-Id", run_id);
            }
            if let Some(corr_id) = req.correlation_id {
                request = request.header("X-Correlation-Id", corr_id);
            }
            if let Some(idem) = req.idempotency_key {
                request = request.header("Idempotency-Key", idem);
            }
            if req.method != Method::GET
                && let Some(body) = req.body
            {
                request = request.json(&body);
            }
            let response = request.send().await.map_err(|_| "API request failed")?;
            return parse_response(response, name).await;
        }

        let is_rest_tool = rest_tools::is_rest_tool(name);
        if is_rest_tool || work_tools::is_work_tool(name) {
            validate(name, &args)?;
            let args = args.as_object_mut().ok_or("Expected arguments object")?;
            let dry_run = args.remove("dry_run") == Some(Value::Bool(true));
            let mut req = if is_rest_tool {
                rest_tools::build_request(name, &self.base, args)?
            } else {
                work_tools::build_request(name, &self.base, args)?
            };
            if dry_run {
                if let Some(secret) = req.body.as_mut().and_then(|b| b.get_mut("secret")) {
                    *secret = json!("[redacted]");
                }
                return Ok(json!({
                    "method": req.method.as_str(),
                    "url": req.url.as_str(),
                    "body": req.body.unwrap_or_else(|| json!({})),
                }));
            }
            let mut request = self
                .client
                .request(req.method.clone(), req.url)
                .bearer_auth(&self.token)
                .header("Accept", "application/json");
            if let Some(idem) = req.idempotency_key {
                request = request.header("Idempotency-Key", idem);
            }
            if !matches!(req.method, Method::GET | Method::DELETE)
                && let Some(body) = req.body
            {
                request = request.json(&body);
            }
            let response = request.send().await.map_err(|_| "API request failed")?;
            return parse_response(response, name).await;
        }

        #[cfg(feature = "agent-runtime")]
        if let Some(kind) = compasify_agent_runtime::mcp::Kind::parse(name) {
            let dry_run = match args
                .as_object_mut()
                .ok_or("Expected arguments object")?
                .remove("dry_run")
            {
                None => false,
                Some(Value::Bool(value)) => value,
                _ => return Err("Invalid dry_run".to_owned()),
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
            return parse_response(response, name).await;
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
            return Err("Invalid issue key".to_owned());
        }
        let (method, path) = match name {
            "identity" => (Method::GET, "me".to_owned()),
            "projects" => (Method::GET, "projects".to_owned()),
            "search" => (Method::GET, "issues/search".to_owned()),
            "work_queue" => (Method::GET, "issues/work-queue".to_owned()),
            "event_subscriptions" => (Method::GET, "agent-events/subscriptions".to_owned()),
            #[cfg(feature = "agent-runtime")]
            "set_event_subscription" => (Method::POST, "agent-events/subscriptions".to_owned()),
            "ready_events" => (Method::GET, "agent-events/ready".to_owned()),
            #[cfg(feature = "agent-runtime")]
            "claim_event" => (Method::POST, "agent-events/claim".to_owned()),
            #[cfg(feature = "agent-runtime")]
            "settle_event" => (Method::POST, "agent-events/settle".to_owned()),
            "issue" => (Method::GET, format!("issues/{key}")),
            "subtasks" | "transitions" => (Method::GET, format!("issues/{key}/{name}")),
            "document" => (
                Method::GET,
                format!("docs/{}", args.remove("page").ok_or("Missing page")?),
            ),
            #[cfg(not(feature = "agent-runtime"))]
            "agent_run_doc" => {
                let run_id = args.remove("run_id").ok_or("Missing run_id")?;
                let doc_id = args.remove("doc_id").ok_or("Missing doc_id")?;
                (Method::GET, format!("agent-runs/{run_id}/docs/{doc_id}"))
            }
            "context" | "memories" => (Method::GET, format!("projects/{project}/{name}")),
            #[cfg(feature = "agent-runtime")]
            "claim_work" => (Method::POST, format!("issues/{key}/lease")),
            #[cfg(feature = "agent-runtime")]
            "heartbeat" => (Method::PATCH, format!("issues/{key}/lease")),
            #[cfg(feature = "agent-runtime")]
            "propose_memory" => (Method::POST, format!("projects/{project}/memories")),
            _ => return Err("Unknown tool".to_owned()),
        };
        let mut url = self.base.clone();
        url.set_path(&format!("/api/v1/{path}"));
        if let Some(cql) = args.remove("cql") {
            url.query_pairs_mut()
                .append_pair("cql", cql.as_str().ok_or("Invalid CQL")?);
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
        parse_response(response, name).await
    }

    pub async fn stream_events(
        &self,
        once: bool,
        last_event_id: Option<i64>,
        mut on_line: impl FnMut(&str) -> std::io::Result<()>,
    ) -> Result<()> {
        let mut url = self.base.clone();
        url.set_path("/api/v1/agent-events/stream");
        if once {
            url.query_pairs_mut().append_pair("once", "true");
        }
        let mut req = self
            .client
            .get(url)
            .bearer_auth(&self.token)
            .header("Accept", "text/event-stream");
        if let Some(id) = last_event_id {
            req = req.header("Last-Event-ID", id.to_string());
        }
        let mut response = req.send().await.map_err(|_| "API request failed")?;
        if !response.status().is_success() {
            return Err(match response.status().as_u16() {
                401 => "Unauthenticated",
                403 => "Access denied",
                404 => "Not found",
                429 => "Rate limited",
                _ => "API error",
            });
        }
        let mut buf = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| "Stream read failed")? {
            buf.extend_from_slice(&chunk);
            while let Some(pos) = buf.iter().position(|b| *b == b'\n') {
                let mut line = buf.drain(..=pos).collect::<Vec<u8>>();
                line.pop();
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                let text = String::from_utf8_lossy(&line);
                on_line(&text).map_err(|_| "Stream output write failed")?;
            }
        }
        if !buf.is_empty() {
            if buf.last() == Some(&b'\r') {
                buf.pop();
            }
            let text = String::from_utf8_lossy(&buf);
            on_line(&text).map_err(|_| "Stream output write failed")?;
        }
        Ok(())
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
                json!({"protocolVersion":PROTOCOL_VERSION,"capabilities":{"tools":{}},"serverInfo":{"name":"compasify-mcp","version":env!("CARGO_PKG_VERSION")}})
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
                let result = self.call(name, args).await;
                json!({"isError":result.is_err(),"content":tool_content(result)})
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
        // A nullable field lists its type first, then "null".
        let kind = rule["type"].as_array().map_or(&rule["type"], |kinds| &kinds[0]);
        if v.is_null()
            && rule["type"]
                .as_array()
                .is_some_and(|kinds| kinds.contains(&json!("null")))
        {
            continue;
        }
        let valid = match kind.as_str() {
            Some("integer") => v.as_u64().is_some_and(|n| {
                n >= rule["minimum"].as_u64().unwrap_or(0) && n <= rule["maximum"].as_u64().unwrap_or(i64::MAX as u64)
            }),
            Some("number") => v.is_number(),
            Some("boolean") => v.is_boolean(),
            Some("string") => v.as_str().is_some_and(|s| {
                let length = if key == "q" { s.chars().count() } else { s.len() };
                let min_len = rule["minLength"].as_u64().unwrap_or(1) as usize;
                (min_len == 0 || !s.trim().is_empty())
                    && length <= rule["maxLength"].as_u64().unwrap_or(65536) as usize
                    && length >= min_len
                    && rule["enum"].as_array().is_none_or(|choices| choices.contains(v))
            }),
            Some("array") => v.is_array(),
            Some("object") => v.is_object(),
            _ => false,
        };
        if !valid {
            return Err("Invalid or unexpected argument");
        }
    }
    if docs_tools::is_docs_tool(name) {
        docs_tools::validate_docs_args(name, args)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "agent-runtime")]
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
                json!({"cql":"summary ~ \"a&b\"", "page":2, "per_page":10, "dry_run":true}),
            )
            .await
            .unwrap();
        assert_eq!(
            result["url"],
            "https://example.org/api/v1/issues/search?cql=summary+%7E+%22a%26b%22&page=2&per_page=10"
        );
        assert!(validate("search", &json!({"cql":"assignee = currentUser()", "after_id":0})).is_err());
        assert!(validate("search", &json!({"cql":"project = QA", "per_page":101})).is_err());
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

    #[cfg(feature = "agent-runtime")]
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

    #[cfg(feature = "agent-runtime")]
    #[tokio::test]
    async fn issue_fields_clear_with_null_and_links_use_their_own_routes() {
        let server = Server::new("https://example.org", "test-token".into()).unwrap();
        let cleared = server
            .call(
                "update_issue",
                json!({"key":"A-1","assignee_id":null,"due_date":null,"dry_run":true}),
            )
            .await
            .unwrap();
        assert_eq!(cleared["body"], json!({"assignee_id":null,"due_date":null}));
        for refused in [
            json!({"key":"A-1","summary":null}),
            json!({"key":"A-1","assignee_id":"me"}),
        ] {
            assert!(server.call("update_issue", refused).await.is_err());
        }
        let unlinked = server
            .call("unlink_issue", json!({"key":"A-1","link_id":7,"dry_run":true}))
            .await
            .unwrap();
        assert_eq!(unlinked["method"], "DELETE");
        assert_eq!(unlinked["url"], "https://example.org/api/v1/issues/A-1/links/7");
        let worklogs = server
            .call("issue_worklogs", json!({"key":"A-1","dry_run":true}))
            .await
            .unwrap();
        assert_eq!(worklogs["url"], "https://example.org/api/v1/issues/A-1/worklogs");
    }

    #[test]
    fn profiles_keep_only_id_and_name() {
        let person = json!({"id":1,"name":"An","email":"an@example.org","is_super_admin":true});
        let mut data = json!({
            "id": 9,
            "name": "Not a person",
            "reporter": person,
            "comments": [{"id":2,"author":person}],
            "custom_fields": {"contact":person},
            "content_json": {"attrs":person}
        });
        trim_profiles(&mut data);
        let trimmed = json!({"id":1,"name":"An"});
        assert_eq!(
            data,
            json!({
                "id": 9,
                "name": "Not a person",
                "reporter": trimmed,
                "comments": [{"id":2,"author":trimmed}],
                "custom_fields": {"contact":person},
                "content_json": {"attrs":person}
            })
        );
    }

    #[tokio::test]
    async fn tools_explain_advisory_leases_and_sponsored_identity() {
        #[cfg(feature = "agent-runtime")]
        {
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
                .call("work_queue", json!({"cql":"project = OTHER","dry_run":true}))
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
        let preview = server.rpc(json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"document","arguments":{"page":7,"dry_run":true}}})).await.unwrap();
        assert!(preview.to_string().contains("/api/v1/docs/7"));
        assert!(!preview.to_string().contains("secret-token"));
        #[cfg(feature = "agent-runtime")]
        {
            let lease_preview = server.rpc(json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"claim_work","arguments":{"key":"ABC-7","lease_ttl":60,"dry_run":true}}})).await.unwrap();
            assert!(lease_preview.to_string().contains("/api/v1/issues/ABC-7/lease"));
            assert!(!lease_preview.to_string().contains("secret-token"));
        }
        for bad in [
            json!({"key":"../me"}),
            json!({"key":"X-1","url":"https://example.net"}),
            json!({"key":"X-1","dry_run":"true"}),
        ] {
            assert!(server.call("issue", bad).await.is_err());
        }
    }

    #[tokio::test]
    async fn docs_read_tools_handle_markdown_queries_and_no_default_features_gating() {
        use std::io::{BufRead, BufReader, Write};
        let catalog = tools();
        let names: Vec<&str> = catalog
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        for read_tool in [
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
            assert!(names.contains(&read_tool), "missing read tool {read_tool}");
        }
        assert_eq!(names.iter().filter(|&&n| n == "docs_read").count(), 1);

        #[cfg(not(feature = "agent-runtime"))]
        for write_tool in [
            "docs_create",
            "docs_update_section",
            "docs_comment",
            "docs_propose_change_request",
            "agent_run_start",
            "agent_run_command",
            "claim_work",
            "propose_memory",
        ] {
            assert!(!names.contains(&write_tool), "unexpected write tool {write_tool}");
        }

        let server = Server::new("https://example.org", "test-token".into()).unwrap();
        let search = server
            .call(
                "docs_search",
                json!({"q":"auth flow","project":"ENG","verified":true,"limit":5,"dry_run":true}),
            )
            .await
            .unwrap();
        assert_eq!(
            search["url"],
            "https://example.org/api/v1/docs/search?q=auth+flow&project=ENG&limit=5&verified=true"
        );
        let tree_proj = server
            .call("docs_tree", json!({"project_id":4,"dry_run":true}))
            .await
            .unwrap();
        assert_eq!(tree_proj["url"], "https://example.org/api/v1/projects/4/docs/tree");
        let keyed_tree = server
            .call("docs_tree", json!({"project":"ENG","dry_run":true}))
            .await
            .unwrap();
        assert_eq!(keyed_tree["url"], "https://example.org/api/v1/docs/projects/ENG/tree");
        let diff = server
            .call(
                "docs_diff",
                json!({"page_id":9,"from_version":1,"to_version":2,"dry_run":true}),
            )
            .await
            .unwrap();
        assert_eq!(
            diff["url"],
            "https://example.org/api/v1/docs/9/versions/diff?from=1&to=2"
        );
        let run_doc = server
            .call("agent_run_doc", json!({"run_id":3,"doc_id":11,"dry_run":true}))
            .await
            .unwrap();
        assert_eq!(run_doc["url"], "https://example.org/api/v1/agent-runs/3/docs/11");

        // Verify live text/markdown response decoding
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let md_server = Server::new(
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
            assert!(headers.starts_with("GET /api/v1/docs/42 HTTP/1.1"));
            assert!(headers.to_lowercase().contains("accept: text/markdown\r\n"));
            let body = "---\nid: 42\n---\n\n# Hello\n";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/markdown; charset=utf-8\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes()).unwrap();
        });
        let md_res = md_server
            .call("docs_read", json!({"page_id":42,"format":"markdown"}))
            .await
            .unwrap();
        worker.join().unwrap();
        assert_eq!(md_res, json!({"content_markdown":"---\nid: 42\n---\n\n# Hello\n"}));
    }

    #[cfg(feature = "agent-runtime")]
    #[tokio::test]
    async fn docs_write_tools_validate_headers_and_empty_markdown() {
        let server = Server::new("https://example.org", "test-token".into()).unwrap();
        let updated = server
            .call(
                "docs_update_section",
                json!({
                    "page_id": 15,
                    "heading": "API",
                    "content_markdown": "",
                    "create_if_missing": true,
                    "agent_run_id": 99,
                    "correlation_id": "corr_abc_123",
                    "idempotency_key": "idem-1",
                    "dry_run": true
                }),
            )
            .await
            .unwrap();
        assert_eq!(updated["method"], "POST");
        assert_eq!(updated["url"], "https://example.org/api/v1/docs/15/sections");
        assert_eq!(updated["headers"]["X-Agent-Run-Id"], "99");
        assert_eq!(updated["headers"]["X-Correlation-Id"], "corr_abc_123");
        assert_eq!(updated["headers"]["Idempotency-Key"], "idem-1");

        assert!(
            server
                .call(
                    "docs_update_section",
                    json!({"page_id":15,"heading":"   ","content_markdown":"ok","dry_run":true})
                )
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn work_protocol_parity_tools_and_sse_stream_work() {
        use std::io::{BufRead, BufReader, Write};
        let server = Server::new("https://example.org", "test-token".into()).unwrap();

        for (tool, method, url, mut args) in [
            (
                "project_docs",
                "GET",
                "https://example.org/api/v1/projects/3/docs",
                json!({"project":3}),
            ),
            (
                "project_workflows",
                "GET",
                "https://example.org/api/v1/projects/3/workflows",
                json!({"project_id":3}),
            ),
            (
                "issue_dev_links",
                "GET",
                "https://example.org/api/v1/issues/QA-9/dev-links",
                json!({"key":"QA-9"}),
            ),
            (
                "project_app_tools",
                "GET",
                "https://example.org/api/v1/projects/3/apps/tools",
                json!({"project_id":3}),
            ),
            (
                "schedule_evm",
                "GET",
                "https://example.org/api/v1/projects/3/schedule/evm",
                json!({"project_id":3}),
            ),
            (
                "schedule_what_if",
                "POST",
                "https://example.org/api/v1/projects/3/schedule/what-if",
                json!({"project":3,"document":{},"candidate":{}}),
            ),
            (
                "schedule_explain_date",
                "POST",
                "https://example.org/api/v1/projects/3/schedule/explain-date",
                json!({"project":3,"document":{},"task":1}),
            ),
            (
                "agent_webhook",
                "GET",
                "https://example.org/api/v1/agent-events/webhook",
                json!({}),
            ),
        ] {
            args["dry_run"] = json!(true);
            let res = server.call(tool, args).await.unwrap();
            assert_eq!(res["method"], method, "tool {tool}");
            assert_eq!(res["url"], url, "tool {tool}");
        }

        #[cfg(feature = "agent-runtime")]
        {
            for kind in [
                "issue.assigned",
                "issue.transitioned",
                "comment.mentioned",
                "doc.updated",
                "approval.resolved",
                "schedule.triggered",
                "deal.won",
            ] {
                let preview = server
                    .call(
                        "set_event_subscription",
                        json!({"event_kind": kind, "enabled": true, "dry_run": true}),
                    )
                    .await
                    .unwrap();
                assert_eq!(preview["url"], "https://example.org/api/v1/agent-events/subscriptions");
            }

            let webhook_preview = server
                .call(
                    "set_agent_webhook",
                    json!({"url":"https://agent.example.org/hook","secret":"super-secret-signing-key-12345","dry_run":true}),
                )
                .await
                .unwrap();
            assert_eq!(webhook_preview["method"], "PUT");
            assert_eq!(webhook_preview["body"]["secret"], "[redacted]");
            assert!(!webhook_preview.to_string().contains("super-secret-signing-key-12345"));

            for (tool, method, url, mut args) in [
                (
                    "create_issue",
                    "POST",
                    "https://example.org/api/v1/issues",
                    json!({"project_id":3,"summary":"Ship work protocol","issue_type_id":1}),
                ),
                (
                    "create_subtask",
                    "POST",
                    "https://example.org/api/v1/issues/QA-9/subtasks",
                    json!({"key":"QA-9","summary":"Subtask"}),
                ),
                (
                    "comment_issue",
                    "POST",
                    "https://example.org/api/v1/issues/QA-9/comments",
                    json!({"key":"QA-9","body":"@agent please review"}),
                ),
                (
                    "transition_issue",
                    "POST",
                    "https://example.org/api/v1/issues/QA-9/transitions",
                    json!({"key":"QA-9","transition_id":7,"fields":{"handoff":{"spec":11,"pr_link":22}}}),
                ),
                (
                    "update_doc",
                    "PATCH",
                    "https://example.org/api/v1/docs/44",
                    json!({"page":44,"title":"Updated Spec"}),
                ),
                (
                    "delete_agent_webhook",
                    "DELETE",
                    "https://example.org/api/v1/agent-events/webhook",
                    json!({}),
                ),
                (
                    "test_agent_webhook",
                    "POST",
                    "https://example.org/api/v1/agent-events/webhook/test",
                    json!({}),
                ),
            ] {
                args["dry_run"] = json!(true);
                let res = server.call(tool, args).await.unwrap();
                assert_eq!(res["method"], method, "tool {tool}");
                assert_eq!(res["url"], url, "tool {tool}");
            }
        }

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let sse_server = Server::new(
            &format!("http://{}", listener.local_addr().unwrap()),
            "sse-token".into(),
        )
        .unwrap();
        let worker = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&mut stream);
            let mut headers = String::new();
            while !headers.ends_with("\r\n\r\n") {
                assert_ne!(reader.read_line(&mut headers).unwrap(), 0);
            }
            assert!(headers.starts_with("GET /api/v1/agent-events/stream?once=true HTTP/1.1"));
            assert!(headers.to_lowercase().contains("authorization: bearer sse-token\r\n"));
            assert!(headers.to_lowercase().contains("last-event-id: 42\r\n"));
            assert!(headers.to_lowercase().contains("accept: text/event-stream\r\n"));
            let body = "id: 43\nevent: doc.updated\ndata: {\"delivery_id\":43}\n\n";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(resp.as_bytes()).unwrap();
        });
        let mut lines = Vec::new();
        sse_server
            .stream_events(true, Some(42), |line| {
                lines.push(line.to_owned());
                Ok(())
            })
            .await
            .unwrap();
        worker.join().unwrap();
        assert_eq!(
            lines,
            vec!["id: 43", "event: doc.updated", "data: {\"delivery_id\":43}", ""]
        );
    }
}
