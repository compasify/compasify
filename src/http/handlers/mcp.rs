use compasify_agent_runtime::mcp::{self, Call, Kind, PROTOCOL_VERSION};
use laravel::http::{Next, middleware};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::actions::{agent_continuations, agent_runs};
use crate::http::guards::TokenScopeContext;
use crate::http::handlers::api_v1::{agent_runs::principal, work_leases::lease_credential_digest};
use crate::http::middleware::api_rate_limit::{McpDenial, McpOperationClass};
use crate::models::User;

pub(crate) const MAX_MESSAGE_BYTES: usize = 64 * 1024;

#[derive(Clone)]
struct Envelope {
    id: Option<Value>,
    method: String,
    params: Value,
}

impl Envelope {
    fn parse(value: Value) -> Option<Self> {
        let obj = value.as_object()?;
        if obj.get("jsonrpc")?.as_str()? != "2.0"
            || obj
                .keys()
                .any(|key| !matches!(key.as_str(), "id" | "jsonrpc" | "method" | "params"))
        {
            return None;
        }
        let method = obj.get("method")?.as_str()?.to_owned();
        if method.is_empty() || method.len() > 80 {
            return None;
        }
        let id = obj.get("id").cloned();
        if id.as_ref().is_some_and(|id| {
            !(id.is_i64() || id.is_u64() || id.as_str().is_some_and(|s| !s.is_empty() && s.len() <= 128))
        }) {
            return None;
        }
        let params = obj.get("params").cloned().unwrap_or_else(|| json!({}));
        if !params.is_object() {
            return None;
        }
        Some(Self { id, method, params })
    }

    fn writes(&self) -> bool {
        self.method == "tools/call"
            && self.params["name"]
                .as_str()
                .and_then(Kind::parse)
                .is_none_or(Kind::writes)
    }
}

fn json_error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

fn env_flag(key: &str) -> bool {
    std::env::var(key)
        .as_deref()
        .is_ok_and(|s| s == "1" || s.eq_ignore_ascii_case("true"))
}

fn allowed_origin(origin: Option<&str>, allowed: &str) -> bool {
    origin.is_none_or(|origin| {
        !origin.is_empty() && origin != "null" && allowed.split(',').map(str::trim).any(|r| r == origin)
    })
}

fn accepts(header: &str, media: &str) -> bool {
    header.split(',').any(|entry| {
        let mut fields = entry.trim().split(';');
        fields.next().is_some_and(|s| s.trim().eq_ignore_ascii_case(media))
            && fields
                .filter_map(|f| f.trim().strip_prefix("q="))
                .all(|q| q.parse::<f32>().is_ok_and(|n| n > 0.0 && n <= 1.0))
    })
}

fn check_channel(request: &Request) -> laravel::Result<()> {
    laravel::abort_unless(env_flag("COMPASIFY_MCP_HTTP_ENABLED"), 404)?;
    let loopback = env_flag("COMPASIFY_MCP_LOOPBACK_HTTP")
        && request.ip().is_loopback()
        && matches!(request.host().as_str(), "localhost" | "127.0.0.1" | "::1" | "[::1]");
    laravel::abort_unless(request.is_secure() || loopback, 403)?;
    let mut origins = request.headers().get_all("origin").iter();
    let origin = origins
        .next()
        .map(|value| value.to_str())
        .transpose()
        .map_err(|_| laravel::abort(403))?;
    laravel::abort_unless(
        origins.next().is_none()
            && allowed_origin(
                origin,
                &std::env::var("COMPASIFY_MCP_ALLOWED_ORIGINS").unwrap_or_default(),
            ),
        403,
    )?;
    laravel::abort_unless(
        request.uri().query().is_none() && !request.headers().contains_key("mcp-session-id"),
        400,
    )?;
    Ok(())
}

#[middleware]
pub(crate) async fn prepare(mut request: Request, next: Next) -> laravel::Result<Response> {
    check_channel(&request)?;
    laravel::abort_unless(
        request.header("content-type").is_some_and(|s| {
            s.split(';')
                .next()
                .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("application/json"))
        }),
        415,
    )?;
    let accept = request.header("accept").unwrap_or_default();
    laravel::abort_unless(
        accepts(accept, "application/json") && accepts(accept, "text/event-stream"),
        406,
    )?;
    if let Err(error) = request.load_input().await {
        if error.status() == StatusCode::BAD_REQUEST {
            return Ok((
                StatusCode::BAD_REQUEST,
                Json(json_error(Value::Null, -32700, "Invalid JSON")),
            )
                .into_response());
        }
        return Err(error);
    }
    let raw = request.content().or_abort(400)?;
    laravel::abort_unless(raw.len() <= MAX_MESSAGE_BYTES, 413)?;
    let Ok(body) = serde_json::from_slice(raw) else {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(json_error(Value::Null, -32700, "Invalid JSON")),
        )
            .into_response());
    };
    let Some(envelope) = Envelope::parse(body) else {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(json_error(Value::Null, -32600, "Invalid request")),
        )
            .into_response());
    };
    let version = request.header("mcp-protocol-version");
    laravel::abort_unless(
        if envelope.method == "initialize" {
            version.is_none_or(|v| v == PROTOCOL_VERSION) && envelope.params["protocolVersion"] == PROTOCOL_VERSION
        } else {
            version == Some(PROTOCOL_VERSION)
        },
        400,
    )?;
    request.extensions_mut().insert(McpOperationClass(envelope.writes()));
    request.extensions_mut().insert(envelope);
    Ok(next.run(request).await)
}

pub(crate) async fn no_stream(request: Request) -> laravel::Result<Response> {
    check_channel(&request)?;
    Ok(StatusCode::METHOD_NOT_ALLOWED
        .into_response()
        .with_header("allow", "POST"))
}

pub(crate) async fn handle(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let who = principal(&user, &request)?;
    let scope = request.extension::<TokenScopeContext>().or_abort(403)?;
    let envelope = request.extension::<Envelope>().or_abort(400)?;
    let Some(id) = &envelope.id else {
        if envelope.method == "notifications/initialized" {
            return Ok(StatusCode::ACCEPTED
                .into_response()
                .with_header("cache-control", "private, no-store"));
        }
        return Err(laravel::abort(400));
    };

    let mut denial = None;
    let result = match envelope.method.as_str() {
        "initialize" => json!({
            "protocolVersion":PROTOCOL_VERSION,
            "capabilities":{"tools":{"listChanged":false}},
            "serverInfo":{"name":"compasify-mcp","version":env!("CARGO_PKG_VERSION")}
        }),
        "ping" => json!({}),
        "tools/list" => {
            if !envelope
                .params
                .as_object()
                .is_some_and(|params| params.keys().all(|k| k == "_meta"))
            {
                return Ok(Json(json_error(id.clone(), -32602, "Invalid listing arguments")).into_response());
            }
            json!({"tools":mcp::tools(Some(&scope.scopes),false)})
        }
        "tools/call" => {
            if !envelope.params.as_object().is_some_and(|params| {
                params
                    .keys()
                    .all(|k| matches!(k.as_str(), "name" | "arguments" | "_meta"))
            }) {
                return Ok(Json(json_error(id.clone(), -32602, "Invalid call arguments")).into_response());
            }
            let Some(kind) = envelope.params["name"].as_str().and_then(Kind::parse) else {
                return Ok(Json(json_error(id.clone(), -32602, "Tool unavailable")).into_response());
            };
            if !kind.visible(&scope.scopes) {
                let mut response = Json(json_error(id.clone(), -32602, "Tool unavailable")).into_response();
                response.extensions_mut().insert(McpDenial(403));
                return Ok(response);
            }
            let args = envelope.params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let Ok(call) = Call::parse(kind, args) else {
                return Ok(Json(json_error(id.clone(), -32602, "Invalid tool arguments")).into_response());
            };
            let digest = lease_credential_digest(request.bearer_token().or_abort(401)?);
            match dispatch(who, &digest, call).await {
                Ok(data) => json!({"content":[{"type":"text","text":data.to_string()}]}),
                Err(err) => {
                    if err.status().is_client_error() {
                        denial = Some(McpDenial(err.status().as_u16()));
                    }
                    let text = match err.status().as_u16() {
                        401 => "Unauthenticated",
                        403 => "Access denied",
                        404 => "Not found",
                        409 => "Conflict or expired authority",
                        422 => "Validation failed",
                        423 => "Execution unavailable",
                        429 => "Rate or runtime limit reached",
                        _ => "The operation could not be completed",
                    };
                    json!({"isError":true,"content":[{"type":"text","text":text}]})
                }
            }
        }
        _ => return Ok(Json(json_error(id.clone(), -32601, "Method not found")).into_response()),
    };
    let mut response = Json(json!({"jsonrpc":"2.0","id":id,"result":result}))
        .into_response()
        .with_header("cache-control", "private, no-store");
    if let Some(status) = denial {
        response.extensions_mut().insert(status);
    }
    Ok(response)
}

async fn dispatch(who: agent_runs::Principal, digest: &str, call: Call) -> laravel::Result<Value> {
    match call {
        Call::Start(input) => {
            let claim = input.delivery.as_ref().map(|d| agent_runs::DeliveryClaim {
                id: d.id,
                receipt: &d.receipt,
            });
            serde_json::to_value(agent_runs::start(who, input.issue_id as u64, input.lease_id, digest, claim).await?)
                .map_err(|_| laravel::abort(500))
        }
        Call::Status(id) => serde_json::to_value(agent_runs::show(who, id).await?).map_err(|_| laravel::abort(500)),
        Call::Doc(id, doc) => {
            agent_runs::read_context(who, id, digest, agent_runs::ContextReference::Doc(doc as u64)).await
        }
        Call::Memory(id, memory) => {
            agent_runs::read_context(who, id, digest, agent_runs::ContextReference::Memory(memory as u64)).await
        }
        Call::Command(id, input) => match agent_runs::submit_command(
            who,
            id,
            &input.operation_key,
            &input.expected_revision,
            digest,
            &input.action,
        )
        .await?
        {
            agent_runs::CommandResult::Disabled => Err(laravel::abort(423)),
            agent_runs::CommandResult::Applied => Ok(json!({"code":"applied"})),
            agent_runs::CommandResult::Preview(data) => Ok(json!({"code":"preview","preview":data})),
            agent_runs::CommandResult::Approval { id, state } => {
                Ok(json!({"code":"approval_required","approval_id":id,"state":state}))
            }
        },
        Call::Continuations => Ok(json!({"data":agent_continuations::ready(who).await?})),
        Call::ClaimContinuation(id, input) => {
            agent_continuations::claim(who, id, input.lease_id, input.observed_claims, digest).await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denied_tools_keep_json_rpc_status_but_count_against_denial_limits() {
        use crate::http::middleware::api_rate_limit::operation_status;
        let mut response = Json(json!({"jsonrpc":"2.0","id":7,"result":{"isError":true}})).into_response();
        assert_eq!(operation_status(&response), 200);
        response.extensions_mut().insert(McpDenial(403));
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(operation_status(&response), 403);
        response.extensions_mut().insert(McpDenial(429));
        assert_eq!(operation_status(&response), 429);
    }

    #[test]
    fn validates_origins_and_wire_envelopes() {
        assert!(allowed_origin(None, ""));
        assert!(allowed_origin(Some("https://pm.example"), "https://pm.example"));
        assert!(!allowed_origin(Some("https://pm.example.evil"), "https://pm.example"));
        assert!(!allowed_origin(Some("null"), "null"));
        assert!(!accepts("application/json;q=0", "application/json"));
        for malformed in [
            json!([]),
            json!({"jsonrpc":"2.0","method":"ping","id":null}),
            json!({"jsonrpc":"2.0","method":"ping","id":0.5}),
            json!({"jsonrpc":"2.0","method":"ping","params":[]}),
        ] {
            assert!(Envelope::parse(malformed).is_none());
        }
        let read =
            Envelope::parse(json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"agent_run_status"}}))
                .unwrap();
        assert!(!read.writes());
        let write = Envelope::parse(
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"agent_run_command"}}),
        )
        .unwrap();
        assert!(write.writes());
    }
}
