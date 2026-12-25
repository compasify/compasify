use std::collections::{HashMap, HashSet};

use compasify_agent_runtime::mcp::{self, Call, Kind, PROTOCOL_VERSION};
use compasify_mcp::ToolGroup;
use laravel::auth::Access;
use laravel::broadcast;
use laravel::db;
use laravel::http::{Next, middleware};
use laravel::model::create;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::agent_continuations;
use crate::actions::agent_runs;
use crate::actions::issues::create::resolve_mentioned_targets;
use crate::config::modules::{ModulesConfig, optional_module};
use crate::events::{PageCommentChanged, PageCommented};
use crate::http::guards::TokenScopeContext;
use crate::http::handlers::api_v1::{agent_runs::principal, work_leases::lease_credential_digest};
use crate::http::handlers::pages::{
    build_import_link_context, comment_dto, comments_for, version_summary, versions_for,
};
use crate::http::middleware::api_rate_limit::{McpDenial, McpOperationClass};
use crate::models::{
    AgentAccount, AgentRun, Issue, Page, PageAccess, PageApprovalStatus, PageChangeRequestPolicy, PageComment,
    PageCommentPolicy, PageContentType, PagePolicy, PageSpacePolicy, PageVerificationStatus, PageVersion,
    PersonalApiToken, Project, ProjectPolicy, User, space_requires_change_requests,
};
use crate::services::docs::{self, NewSpacePage};
use crate::services::docs_collab::{self, SectionPatchError};
use crate::services::page_search::PageSearchService;
use crate::services::{
    agent_runtime_settings, docs_approval_content, docs_change_requests, docs_cql, docs_diff, docs_notifications,
    docs_permissions, docs_spaces, tiptap,
};
use crate::support::provenance::{self, ActorType};

/// The hand-written tools a person's own AI assistant may use, next to those in `REST_TOOLS`: name,
/// scope, group and whether a new key offers it. Agent-run and lease tools stay with sponsored agents.
const PERSONAL_TOOLS: &[(&str, &str, ToolGroup, bool)] = &[
    ("identity", "read:user", ToolGroup::Admin, true),
    ("projects", "read:projects", ToolGroup::Admin, true),
    ("project_workflows", "read:projects", ToolGroup::Admin, true),
    ("users", "read:user", ToolGroup::Admin, true),
    ("context", "read:projects", ToolGroup::Admin, true),
    ("memories", "read:projects", ToolGroup::Admin, true),
    ("propose_memory", "write:projects", ToolGroup::Admin, true),
    ("sprints", "read:projects", ToolGroup::Planning, true),
    ("search", "read:issues", ToolGroup::Issues, true),
    ("issue", "read:issues", ToolGroup::Issues, true),
    ("subtasks", "read:issues", ToolGroup::Issues, true),
    ("transitions", "read:issues", ToolGroup::Issues, true),
    ("issue_comments", "read:comments", ToolGroup::Issues, true),
    ("issue_dev_links", "read:issues", ToolGroup::Issues, true),
    ("issue_links", "read:issues", ToolGroup::Issues, true),
    ("issue_worklogs", "read:issues", ToolGroup::Issues, true),
    ("create_issue", "write:issues", ToolGroup::Issues, true),
    ("create_subtask", "write:issues", ToolGroup::Issues, true),
    ("update_issue", "write:issues", ToolGroup::Issues, true),
    ("transition_issue", "write:issues", ToolGroup::Issues, true),
    ("comment_issue", "write:comments", ToolGroup::Issues, true),
    ("log_work", "write:issues", ToolGroup::Issues, true),
    ("link_issue", "write:issues", ToolGroup::Issues, true),
    ("unlink_issue", "write:issues", ToolGroup::Issues, true),
    ("docs_spaces", "read:docs", ToolGroup::Docs, true),
    ("docs_search", "read:docs", ToolGroup::Docs, true),
    ("docs_tree", "read:docs", ToolGroup::Docs, true),
    ("docs_read", "read:docs", ToolGroup::Docs, true),
    ("docs_comments", "read:docs", ToolGroup::Docs, true),
    ("docs_versions", "read:docs", ToolGroup::Docs, true),
    ("docs_diff", "read:docs", ToolGroup::Docs, true),
    ("docs_create", "write:docs", ToolGroup::Docs, true),
    ("update_doc", "write:docs", ToolGroup::Docs, true),
    ("docs_update_section", "write:docs", ToolGroup::Docs, true),
    ("docs_comment", "write:docs", ToolGroup::Docs, true),
    ("docs_propose_change_request", "write:docs", ToolGroup::Review, true),
    ("schedule_compute", "read:projects", ToolGroup::Planning, false),
    ("schedule_level_resources", "read:projects", ToolGroup::Planning, false),
    ("schedule_monte_carlo", "read:projects", ToolGroup::Planning, false),
    ("schedule_evm", "read:projects", ToolGroup::Planning, false),
];

#[derive(Clone, Copy, Serialize)]
pub(crate) struct PersonalTool {
    pub name: &'static str,
    pub scope: &'static str,
    #[serde(serialize_with = "group_name")]
    pub group: ToolGroup,
    pub everyday: bool,
}

fn group_name<S: serde::Serializer>(group: &ToolGroup, serializer: S) -> std::result::Result<S::Ok, S::Error> {
    serializer.serialize_str(group.as_str())
}

impl PersonalTool {
    /// `chosen` is the key's own selection; without one the everyday tools are on.
    fn is_on(&self, scopes: &[String], chosen: Option<&[String]>) -> bool {
        chosen.map_or(self.everyday, |names| names.iter().any(|name| name == self.name)) && self.is_permitted(scopes)
    }

    fn is_permitted(&self, scopes: &[String]) -> bool {
        self.scope
            .split(' ')
            .all(|scope| PersonalApiToken::scope_satisfied(scopes, scope))
    }
}

/// Whether a key may name this tool in its selection, even while the module behind it is off.
pub(crate) fn is_personal_tool(name: &str) -> bool {
    PERSONAL_TOOLS.iter().any(|tool| tool.0 == name) || compasify_mcp::REST_TOOLS.iter().any(|tool| tool.name == name)
}

/// Every tool a person can turn on for a key, in the order the profile page lists them. Tools of a
/// module this installation has not turned on are left out.
pub(crate) fn personal_catalog() -> impl Iterator<Item = PersonalTool> {
    let modules = laravel::config().section::<ModulesConfig>().clone();
    PERSONAL_TOOLS
        .iter()
        .map(|&(name, scope, group, everyday)| PersonalTool {
            name,
            scope,
            group,
            everyday,
        })
        .chain(
            compasify_mcp::REST_TOOLS
                .iter()
                .filter(move |tool| {
                    optional_module(&format!("/{}", tool.path)).is_none_or(|module| modules.is_enabled(module))
                })
                .map(|tool| PersonalTool {
                    name: tool.name,
                    scope: tool.scope,
                    group: tool.group,
                    everyday: tool.everyday,
                }),
        )
}

fn personal_tool(name: &str) -> Option<PersonalTool> {
    personal_catalog().find(|tool| tool.name == name)
}

fn personal_tools(scopes: &[String], chosen: Option<&[String]>) -> Vec<Value> {
    let Value::Array(mut tools) = compasify_mcp::tools() else {
        return Vec::new();
    };
    let on: HashSet<&str> = personal_catalog()
        .filter(|tool| tool.is_on(scopes, chosen))
        .map(|tool| tool.name)
        .collect();
    tools.retain(|tool| tool["name"].as_str().is_some_and(|name| on.contains(name)));
    for tool in &mut tools {
        if let Some(properties) = tool["inputSchema"]["properties"].as_object_mut() {
            properties.retain(|name, _| !matches!(name.as_str(), "dry_run" | "agent_run_id" | "correlation_id"));
        }
    }
    tools
}

async fn chosen_tools(scope: &TokenScopeContext) -> laravel::Result<Option<Vec<String>>> {
    let Some(id) = scope.token_id else {
        return Ok(None);
    };
    Ok(PersonalApiToken::find(id)
        .await?
        .and_then(|token| token.mcp_tools)
        .map(|names| names.0))
}

/// Forwards to this server's own REST API with the caller's token, so scopes, project limits,
/// policies, workflows and idempotency are decided in one place.
async fn call_as_person(token: &str, name: &str, arguments: Value) -> Result<Value, String> {
    let origin = format!("http://127.0.0.1:{}", laravel::config().server.port);
    compasify_mcp::Server::new(&origin, token.to_owned())?
        .call(name, arguments)
        .await
}

pub(crate) fn is_enabled() -> bool {
    env_flag("COMPASIFY_MCP_HTTP_ENABLED")
}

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
            && self.params["name"].as_str().is_none_or(|name| match Kind::parse(name) {
                Some(kind) => kind.writes(),
                None => personal_tool(name).is_none_or(|tool| tool.scope.starts_with("write:")),
            })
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
    laravel::abort_unless(is_enabled(), 404)?;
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
            // A client that knows a newer revision offers it here and accepts the one we answer with.
            envelope.params["protocolVersion"].is_string()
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
    let who = if user.is_agent() {
        Some(principal(&user, &request)?)
    } else {
        None
    };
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
            let tools = match who {
                Some(_) => mcp::tools(Some(&scope.scopes), false),
                None => personal_tools(&scope.scopes, chosen_tools(scope).await?.as_deref()),
            };
            json!({ "tools": tools })
        }
        "tools/call" => {
            if !envelope.params.as_object().is_some_and(|params| {
                params
                    .keys()
                    .all(|k| matches!(k.as_str(), "name" | "arguments" | "_meta"))
            }) {
                return Ok(Json(json_error(id.clone(), -32602, "Invalid call arguments")).into_response());
            }
            let Some(who) = who else {
                let name = envelope.params["name"].as_str().unwrap_or_default();
                let tool = personal_tool(name).filter(|tool| tool.is_permitted(&scope.scopes));
                let chosen = chosen_tools(scope).await?;
                if tool.is_some_and(|tool| !tool.is_on(&scope.scopes, chosen.as_deref())) {
                    let message = "This tool is turned off for this key. Its owner can turn it on in their Compasify profile, under AI & API.";
                    let mut response = Json(json_error(id.clone(), -32602, message)).into_response();
                    response.extensions_mut().insert(McpDenial(403));
                    return Ok(response);
                }
                if tool.is_none() {
                    let mut response = Json(json_error(id.clone(), -32602, "Tool unavailable")).into_response();
                    response.extensions_mut().insert(McpDenial(403));
                    return Ok(response);
                }
                let arguments = envelope.params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                let (failed, text) = match call_as_person(request.bearer_token().or_abort(401)?, name, arguments).await
                {
                    Ok(data) => (false, data.to_string()),
                    Err(message) => (true, message),
                };
                return Ok(Json(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": { "isError": failed, "content": [{ "type": "text", "text": text }] }
                }))
                .into_response()
                .with_header("cache-control", "private, no-store"));
            };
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
            match dispatch(&user, who, &digest, call).await {
                Ok(mut data) => {
                    compasify_mcp::trim_profiles(&mut data);
                    json!({"content":[{"type":"text","text":data.to_string()}]})
                }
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

async fn resolve_agent_project(user: &User, who: agent_runs::Principal) -> laravel::Result<(AgentAccount, Project)> {
    let account = AgentAccount::for_user(user)
        .await?
        .filter(|a| a.id == who.account_id && a.user_id == user.id && a.revoked_at.is_none())
        .or_abort(403)?;
    let project = Project::find(account.project_id).await?.or_abort(404)?;
    laravel::abort_unless(project.organization_id == account.organization_id, 404)?;
    Ok((account, project))
}

async fn resolve_scoped_project_page(user: &User, account: &AgentAccount, page_id: i64) -> laravel::Result<Page> {
    let page = Page::find(page_id as u64)
        .await?
        .filter(|p| !p.is_deleted() && p.organization_id == account.organization_id)
        .or_abort(404)?;
    let page_project_id = page.project_id().await?;
    laravel::abort_unless(page_project_id == Some(account.project_id), 403)?;
    user.authorize(PagePolicy::view, &page).await?;
    Ok(page)
}

async fn ensure_agent_docs_write_admission(
    user: &User,
    who: agent_runs::Principal,
    account: &AgentAccount,
    digest: &str,
    agent_run_id: Option<i64>,
) -> laravel::Result<()> {
    let sponsor_id = account.sponsor_id.or_abort(403)?;
    let settings = agent_runtime_settings::current_admission(account.project_id, sponsor_id)
        .await?
        .or_abort(403)?;
    let Some(run_id) = agent_run_id.filter(|id| *id > 0) else {
        return Err(laravel::abort(403));
    };
    let account_id = account.id as i64;
    let project_id = account.project_id as i64;
    let org_id = account.organization_id as i64;
    let active_run = db::query!(
        "SELECT * FROM agent_runs
         WHERE id = {run_id}
           AND agent_account_id = {account_id}
           AND project_id = {project_id}
           AND organization_id = {org_id}
           AND state = 'running'
           AND ended_at IS NULL"
    )
    .select_one_as::<AgentRun>()
    .await?
    .or_abort(403)?;
    laravel::abort_unless(active_run.credential_id == who.credential_id as i64, 403)?;
    agent_runs::require_run_settings(&active_run, settings)?;
    let issue = Issue::find(active_run.issue_id as u64)
        .await?
        .filter(|i| i.project_id == account.project_id)
        .or_abort(409)?;
    agent_runs::require_lease(&issue, user, active_run.lease_id, digest).await?;
    Ok(())
}

fn sanitize_correlation(raw: Option<&str>) -> String {
    raw.and_then(provenance::sanitize_correlation_id)
        .filter(|id| {
            !["jca_", "jco_", "jc_", "jcr_", "runline_"]
                .iter()
                .any(|prefix| id.contains(prefix))
        })
        .or_else(provenance::current_correlation_id)
        .unwrap_or_else(provenance::generate_correlation_id)
}

#[derive(Serialize)]
struct AgentMarkdownFrontmatter<'a> {
    id: u64,
    title: &'a str,
    content_type: &'a str,
    verification_status: &'a str,
    approval_status: &'a str,
    updated_at: String,
}

fn map_section_patch_abort(err: SectionPatchError) -> laravel::Error {
    match err {
        SectionPatchError::NotFound | SectionPatchError::SectionNotFound(_) => laravel::abort(404),
        SectionPatchError::Forbidden(_) => laravel::abort(403),
        SectionPatchError::ChangeRequestRequired => laravel::abort(409),
        SectionPatchError::Validation(_) => laravel::abort(422),
    }
}

async fn dispatch(user: &User, who: agent_runs::Principal, digest: &str, call: Call) -> laravel::Result<Value> {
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
        Call::DocsSearch(input) => {
            let (account, _project) = resolve_agent_project(user, who).await?;
            if let Some(pid) = input.project_id {
                laravel::abort_unless(pid as u64 == account.project_id, 403)?;
            }
            let limit = input.limit.unwrap_or(10).clamp(1, 50) as usize;
            let verified = input.verified.map(|v| if v { "true" } else { "false" }.to_owned());
            let mut hits = if let Some(raw_cql) = input.cql.as_deref() {
                docs_cql::search(user, account.organization_id, raw_cql.trim(), limit * 2, false)
                    .await
                    .map_err(|err| match err {
                        docs_cql::CqlExecError::Cql(_) => laravel::abort(422),
                        docs_cql::CqlExecError::Framework(e) => e,
                    })?
            } else {
                let structured = docs_cql::StructuredSearchFilter {
                    q: input.q.clone(),
                    space: input.space,
                    label: input.label,
                    author: None,
                    updated_after: None,
                    status: input.status,
                    verified,
                    access: None,
                    content_type: None,
                };
                if structured.has_filters() {
                    docs_cql::search_structured(user, account.organization_id, &structured, limit * 2, false)
                        .await
                        .map_err(|err| match err {
                            docs_cql::CqlExecError::Cql(_) => laravel::abort(422),
                            docs_cql::CqlExecError::Framework(e) => e,
                        })?
                } else {
                    PageSearchService::search(
                        user,
                        account.organization_id,
                        input.q.as_deref().unwrap_or(""),
                        limit * 2,
                        false,
                    )
                    .await?
                }
            };
            hits.retain(|hit| hit.project_id == Some(account.project_id));
            hits.truncate(limit);
            Ok(json!({ "pages": hits }))
        }
        Call::DocsTree(input) => {
            let (account, project) = resolve_agent_project(user, who).await?;
            if let Some(pid) = input.project_id {
                laravel::abort_unless(pid as u64 == account.project_id, 403)?;
            }
            let space = if let Some(ref sp_param) = input.space {
                let sp = docs_spaces::resolve_space(account.organization_id, sp_param)
                    .await?
                    .or_abort(404)?;
                laravel::abort_unless(sp.project_id == Some(account.project_id), 403)?;
                sp
            } else {
                docs_spaces::ensure_project_space(&project, user.id).await?
            };
            user.authorize(PageSpacePolicy::view, &space).await?;
            let pages = docs::tree_items_in_space(user, &space, false).await?;
            Ok(json!({
                "scope": "project",
                "project_id": project.id,
                "space": docs_spaces::space_dto(&space, Some(&project)),
                "pages": pages,
            }))
        }
        Call::DocsRead(input) => {
            let (account, project) = resolve_agent_project(user, who).await?;
            let page = resolve_scoped_project_page(user, &account, input.page_id).await?;
            user.authorize(ProjectPolicy::browse, &project).await?;
            let safe_doc = tiptap::agent_document(&page.content_json);
            if input.format.as_deref() == Some("markdown") {
                let fm = AgentMarkdownFrontmatter {
                    id: page.id,
                    title: &page.title,
                    content_type: page.content_type.as_str(),
                    verification_status: page.verification_status.as_str(),
                    approval_status: page.approval_status.as_str(),
                    updated_at: page.updated_at.to_string(),
                };
                let yaml = serde_yml::to_string(&fm).unwrap_or_default();
                let body = tiptap::to_markdown_body(&safe_doc, false, &HashMap::new());
                let md = format!("---\n{yaml}---\n\n{body}");
                Ok(json!({ "content_markdown": md }))
            } else {
                Ok(json!({
                    "id": page.id,
                    "project_id": project.id,
                    "title": page.title,
                    "content_json": safe_doc,
                    "content_version": page.content_version,
                    "updated_at": page.updated_at,
                }))
            }
        }
        Call::DocsComments(page_id) => {
            let (account, _project) = resolve_agent_project(user, who).await?;
            let page = resolve_scoped_project_page(user, &account, page_id).await?;
            Ok(json!({ "comments": comments_for(&page, user).await? }))
        }
        Call::DocsVersions(page_id) => {
            let (account, _project) = resolve_agent_project(user, who).await?;
            let page = resolve_scoped_project_page(user, &account, page_id).await?;
            Ok(json!({ "versions": versions_for(&page).await? }))
        }
        Call::DocsDiff(input) => {
            let (account, _project) = resolve_agent_project(user, who).await?;
            let page = resolve_scoped_project_page(user, &account, input.page_id).await?;
            let mut from_version = PageVersion::find(input.from_version as u64).await?.or_abort(404)?;
            let mut to_version = PageVersion::find(input.to_version as u64).await?.or_abort(404)?;
            laravel::abort_unless(from_version.page_id == page.id && to_version.page_id == page.id, 404)?;
            for version in [&from_version, &to_version] {
                docs_approval_content::ensure_version_readable(user, &page, version).await?;
            }
            from_version.load(PageVersion::author).await?;
            to_version.load(PageVersion::author).await?;
            for version in [&mut from_version, &mut to_version] {
                version.content_json = crate::http::handlers::page_synced_blocks::redact_synced_blocks_for_viewer(
                    user,
                    &version.content_json,
                )
                .await?;
            }
            let from_doc = tiptap::agent_document(&from_version.content_json);
            let to_doc = tiptap::agent_document(&to_version.content_json);
            let diff = docs_diff::diff_documents(&from_version.title, &from_doc, &to_version.title, &to_doc);
            Ok(json!({
                "from_version": version_summary(&from_version),
                "to_version": version_summary(&to_version),
                "title_changed": diff.title_changed,
                "old_title": diff.old_title,
                "new_title": diff.new_title,
                "blocks": diff.blocks,
                "added_count": diff.added_count,
                "removed_count": diff.removed_count,
                "modified_count": diff.modified_count,
                "unchanged_count": diff.unchanged_count,
            }))
        }
        Call::DocsCreate(input) => {
            let (account, project) = resolve_agent_project(user, who).await?;
            if let Some(pid) = input.project_id {
                laravel::abort_unless(pid as u64 == account.project_id, 403)?;
            }
            let space = if let Some(ref sk) = input.space_key {
                let sp = docs_spaces::resolve_space(account.organization_id, sk)
                    .await?
                    .or_abort(404)?;
                laravel::abort_unless(sp.project_id == Some(account.project_id), 403)?;
                sp
            } else {
                docs_spaces::ensure_project_space(&project, user.id).await?
            };
            user.authorize(PageSpacePolicy::view, &space).await?;
            let parent_id = input.parent_id.map(|id| id as u64);
            laravel::abort_unless(
                docs_permissions::can_create_in_space(user, &space, parent_id).await?,
                403,
            )?;
            if let Some(pid) = parent_id {
                let parent = Page::find(pid).await?.or_abort(422)?;
                laravel::abort_unless(PagePolicy::view(user, &parent).await? == Access::allow(), 422)?;
            }
            ensure_agent_docs_write_admission(user, who, &account, digest, input.agent_run_id).await?;

            let correlation_id = sanitize_correlation(input.correlation_id.as_deref());
            let ctx = build_import_link_context(account.organization_id).await?;
            let parsed = tiptap::markdown_to_doc(&input.content_markdown, &ctx);
            let title = if input.title.trim().is_empty() {
                parsed.inferred_title.unwrap_or_default()
            } else {
                input.title
            };
            let actor_str = ActorType::Agent.as_str();
            let corr_clone = correlation_id.clone();

            let page = provenance::with_provenance(ActorType::Agent, Some(correlation_id.clone()), None, async {
                let created = docs::create_page_in_space(
                    user,
                    NewSpacePage {
                        organization_id: account.organization_id,
                        space: &space,
                        project: Some(&project),
                        parent_id,
                        title,
                        icon_emoji: None,
                        cover_color: None,
                        access: PageAccess::Public,
                        content_type: PageContentType::Page,
                        content_json: Some(parsed.doc),
                        external: None,
                    },
                )
                .await?;
                let pid = created.id as i64;
                db::query!(
                    "UPDATE pages
                     SET last_actor_type = {actor_str}, last_correlation_id = {corr_clone}
                     WHERE id = {pid}"
                )
                .update()
                .await?;
                db::query!(
                    "UPDATE page_versions
                     SET actor_type = {actor_str}, correlation_id = {corr_clone}
                     WHERE page_id = {pid}"
                )
                .update()
                .await?;
                Page::find_or_fail(created.id).await
            })
            .await?;

            docs::page_dto(&page, user, Some(&project)).await
        }
        Call::DocsUpdateSection(input) => {
            let (account, _project) = resolve_agent_project(user, who).await?;
            let page = resolve_scoped_project_page(user, &account, input.page_id).await?;
            user.authorize(PagePolicy::update, &page).await?;
            ensure_agent_docs_write_admission(user, who, &account, digest, input.agent_run_id).await?;

            let correlation_id = sanitize_correlation(input.correlation_id.as_deref());
            let create_if_missing = input.create_if_missing.unwrap_or(false);
            let heading = input.heading.trim().to_owned();
            let blocks = if input.content_markdown.trim().is_empty() {
                Vec::new()
            } else {
                let ctx = build_import_link_context(page.organization_id).await?;
                let parsed = tiptap::markdown_to_doc(&input.content_markdown, &ctx);
                parsed
                    .doc
                    .get("content")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
            };

            let space = page.resolve_space().await?;
            let require_cr = space.as_ref().is_some_and(space_requires_change_requests)
                || page.approval_status == PageApprovalStatus::Approved
                || page.verification_status == PageVerificationStatus::Verified;

            let actor_str = ActorType::Agent.as_str();
            let corr_clone = correlation_id.clone();

            if require_cr {
                let draft_doc =
                    docs_collab::preview_section_patch(&page.content_json, &heading, &blocks, create_if_missing)
                        .map_err(map_section_patch_abort)?;
                let cr_title = format!("Update section: {}", heading.chars().take(200).collect::<String>());
                let cr_desc = Some(format!("Section update proposed for heading '{heading}'"));
                let cr = provenance::with_provenance(ActorType::Agent, Some(correlation_id.clone()), None, async {
                    let created = docs_change_requests::create_change_request(
                        user,
                        &page,
                        cr_title,
                        cr_desc,
                        None,
                        Some(draft_doc),
                        None,
                    )
                    .await?;
                    let cr_id = created.id as i64;
                    db::query!(
                        "UPDATE page_change_requests
                         SET actor_type = {actor_str}, correlation_id = {corr_clone}
                         WHERE id = {cr_id}"
                    )
                    .update()
                    .await?;
                    Ok::<_, laravel::Error>(created)
                })
                .await?;
                let mut detail = docs_change_requests::get_detail(user, &page, &cr).await?;
                detail["actor_type"] = json!(ActorType::Agent);
                detail["correlation_id"] = json!(correlation_id);
                return Ok(json!({
                    "queued_for_approval": true,
                    "mode": "change_request",
                    "change_request": detail,
                }));
            }

            let updated = provenance::with_provenance(ActorType::Agent, Some(correlation_id.clone()), None, async {
                let updated = docs_collab::apply_section_patch(&page, user, &heading, &blocks, create_if_missing)
                    .await?
                    .map_err(map_section_patch_abort)?;
                let pid = updated.id as i64;
                db::query!(
                    "UPDATE pages
                     SET last_actor_type = {actor_str}, last_correlation_id = {corr_clone}
                     WHERE id = {pid}"
                )
                .update()
                .await?;
                db::query!(
                    "UPDATE page_versions
                     SET actor_type = {actor_str}, correlation_id = {corr_clone}
                     WHERE id = (
                         SELECT id FROM page_versions
                         WHERE page_id = {pid}
                         ORDER BY version_number DESC, id DESC
                         LIMIT 1
                     )"
                )
                .update()
                .await?;
                docs::dispatch_page_updated_event(&updated, user.id, vec!["content".to_owned()]).await;
                if let Err(err) = (crate::jobs::IndexPageEmbeddingsJob { page_id: updated.id }).dispatch().await {
                    tracing::warn!(page_id = updated.id, error = %err, "Failed to dispatch IndexPageEmbeddingsJob after MCP section patch");
                }
                Ok::<_, laravel::Error>(updated)
            })
            .await?;

            Ok(json!({
                "queued_for_approval": false,
                "mode": "direct",
                "page": {
                    "id": updated.id,
                    "title": updated.title,
                    "content_version": updated.content_version,
                    "content_json": tiptap::agent_document(&updated.content_json),
                    "updated_at": updated.updated_at,
                    "last_actor_type": ActorType::Agent,
                    "last_correlation_id": correlation_id,
                }
            }))
        }
        Call::DocsComment(input) => {
            let (account, _project) = resolve_agent_project(user, who).await?;
            let page = resolve_scoped_project_page(user, &account, input.page_id).await?;
            user.authorize(PageCommentPolicy::create, &page).await?;
            ensure_agent_docs_write_admission(user, who, &account, digest, input.agent_run_id).await?;

            let correlation_id = sanitize_correlation(input.correlation_id.as_deref());
            let ctx = build_import_link_context(page.organization_id).await?;
            let parsed = tiptap::markdown_to_doc(&input.body_markdown, &ctx);
            let body_json = tiptap::sanitize_doc_for_page(&parsed.doc);
            let body_text = tiptap::extract_text(&body_json);
            laravel::abort_unless(!body_text.trim().is_empty(), 422)?;

            let parent_comment_id = input.parent_comment_id.map(|id| id as u64);
            let mut anchor_id = input.anchor_id.filter(|a| !a.trim().is_empty());
            if let Some(parent_id) = parent_comment_id {
                let parent = PageComment::first_where(PageComment::id.eq(parent_id) & PageComment::page_id.eq(page.id))
                    .await?
                    .or_abort(422)?;
                anchor_id = parent.anchor_id;
            }

            let mut comment =
                provenance::with_provenance(ActorType::Agent, Some(correlation_id.clone()), None, async {
                    create!(PageComment {
                        organization_id: page.organization_id,
                        page_id: page.id,
                        author_id: user.id,
                        parent_comment_id,
                        anchor_id: anchor_id.as_deref(),
                        body_json: body_json.clone(),
                        body_text: &body_text,
                        actor_type: ActorType::Agent,
                        correlation_id: Some(correlation_id.as_str()),
                    })
                    .await
                })
                .await?;

            let mentions = tiptap::extract_mentions(&body_json);
            let (mentioned_user_ids, _) = resolve_mentioned_targets(page.organization_id, &mentions).await?;
            let excerpt: String = body_text.chars().take(180).collect();
            docs_notifications::dispatch_page_mentions(&page, user, &mentioned_user_ids, &excerpt).await?;
            docs_notifications::dispatch_page_commented(&page, user, &excerpt, &mentioned_user_ids).await?;
            if let Err(err) = (PageCommented {
                page_id: page.id,
                comment_id: comment.id,
                organization_id: page.organization_id,
                space_id: page.space_id.unwrap_or(0),
                project_id: Some(account.project_id),
                title: page.title.clone(),
                slug: page.slug.clone(),
                actor_id: user.id,
                actor_type: ActorType::Agent,
                correlation_id: Some(correlation_id.clone()),
                origin_rule_id: None,
                automation_depth: 0,
            })
            .dispatch()
            .await
            {
                tracing::warn!(page_id = page.id, comment_id = comment.id, error = %err, "Failed to dispatch PageCommented event");
            }
            let _ = broadcast::event(PageCommentChanged {
                page_id: page.id,
                comment_id: comment.id,
                actor_id: user.id,
                action: "created".to_owned(),
                anchor_id: comment.anchor_id.clone(),
            })
            .to_others()
            .await;

            comment.load(PageComment::author).await?;
            Ok(comment_dto(&comment, &[], user.id))
        }
        Call::DocsProposeChangeRequest(input) => {
            let (account, _project) = resolve_agent_project(user, who).await?;
            let page = resolve_scoped_project_page(user, &account, input.page_id).await?;
            user.authorize(PageChangeRequestPolicy::create, &page).await?;
            ensure_agent_docs_write_admission(user, who, &account, digest, input.agent_run_id).await?;

            let correlation_id = sanitize_correlation(input.correlation_id.as_deref());
            let draft_doc = if let (Some(heading), Some(section_md)) = (&input.heading, &input.section_markdown) {
                let blocks = if section_md.trim().is_empty() {
                    Vec::new()
                } else {
                    let ctx = build_import_link_context(page.organization_id).await?;
                    tiptap::markdown_to_doc(section_md, &ctx)
                        .doc
                        .get("content")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default()
                };
                Some(
                    docs_collab::preview_section_patch(&page.content_json, heading, &blocks, false)
                        .map_err(map_section_patch_abort)?,
                )
            } else if let Some(content_md) = &input.content_markdown {
                let ctx = build_import_link_context(page.organization_id).await?;
                Some(tiptap::markdown_to_doc(content_md, &ctx).doc)
            } else {
                None
            };

            let actor_str = ActorType::Agent.as_str();
            let corr_clone = correlation_id.clone();
            let cr = provenance::with_provenance(ActorType::Agent, Some(correlation_id.clone()), None, async {
                let created = docs_change_requests::create_change_request(
                    user,
                    &page,
                    input.title,
                    input.description,
                    None,
                    draft_doc,
                    None,
                )
                .await?;
                let cr_id = created.id as i64;
                db::query!(
                    "UPDATE page_change_requests
                     SET actor_type = {actor_str}, correlation_id = {corr_clone}
                     WHERE id = {cr_id}"
                )
                .update()
                .await?;
                Ok::<_, laravel::Error>(created)
            })
            .await?;

            let mut detail = docs_change_requests::get_detail(user, &page, &cr).await?;
            detail["actor_type"] = json!(ActorType::Agent);
            detail["correlation_id"] = json!(correlation_id);
            Ok(detail)
        }
        Call::ProjectWorkflows(project_id) => {
            let (account, project) = resolve_scoped_agent_project(user, who).await?;
            laravel::abort_unless(
                project_id as u64 == account.project_id && project.archived_at.is_none(),
                404,
            )?;
            crate::http::handlers::api_v1::projects::project_workflows_payload(user, &project).await
        }
        Call::ProjectAppTools(project_id) => {
            let (account, project) = resolve_scoped_agent_project(user, who).await?;
            laravel::abort_unless(
                project_id as u64 == account.project_id && project.archived_at.is_none(),
                404,
            )?;
            crate::http::handlers::api_v1::projects::project_app_tools_payload(user, &project).await
        }
        Call::InvokeAppTool(input) => {
            let (account, project) = resolve_scoped_agent_project(user, who).await?;
            laravel::abort_unless(
                input.project_id as u64 == account.project_id && project.archived_at.is_none(),
                404,
            )?;
            Box::pin(compasify_apps::actions::apps::tool_registry::invoke_tool(
                user,
                &project,
                compasify_apps::actions::apps::tool_registry::InvokeToolInput {
                    app_id: input.app_id,
                    tool_name: input.tool_name,
                    arguments: input.arguments.unwrap_or_else(|| json!({})),
                    caller_source: "mcp".to_owned(),
                    dry_run: input.preview.unwrap_or(false),
                    issue_id: input.issue_id.map(|id| id as u64),
                },
            ))
            .await
        }
        Call::ScheduleEvm(project_id) => {
            let (account, project) = resolve_scoped_agent_project(user, who).await?;
            laravel::abort_unless(
                project_id as u64 == account.project_id && project.archived_at.is_none(),
                404,
            )?;
            crate::http::handlers::api_v1::planning::project_schedule_evm_payload(user, &project).await
        }
        Call::IssueDevLinks(raw_key) => {
            let (account, _) = resolve_scoped_agent_project(user, who).await?;
            let trimmed = raw_key.trim();
            let issue = if let Ok(id) = trimmed.parse::<u64>() {
                crate::models::Issue::find(id)
                    .await?
                    .filter(|i| {
                        i.deleted_at.is_none()
                            && i.organization_id == account.organization_id
                            && i.project_id == account.project_id
                    })
                    .or_abort(404)?
            } else {
                let upper = trimmed.to_ascii_uppercase();
                crate::models::Issue::first_where(
                    crate::models::Issue::organization_id.eq(account.organization_id)
                        & crate::models::Issue::project_id.eq(account.project_id)
                        & crate::models::Issue::key.eq(&upper)
                        & crate::models::Issue::deleted_at.is_null(),
                )
                .await?
                .or_abort(404)?
            };
            crate::http::handlers::api_v1::issues::issue_dev_links_payload(user, &issue).await
        }
    }
}

async fn resolve_scoped_agent_project(
    user: &User,
    who: agent_runs::Principal,
) -> laravel::Result<(crate::models::AgentAccount, crate::models::Project)> {
    let account = crate::models::AgentAccount::find(who.account_id)
        .await?
        .filter(|a| a.user_id == user.id && a.revoked_at.is_none())
        .or_abort(403)?;
    let project = crate::models::Project::find(account.project_id)
        .await?
        .filter(|p| p.organization_id == account.organization_id)
        .or_abort(404)?;
    Ok((account, project))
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
        let docs_read =
            Envelope::parse(json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"docs_read"}}))
                .unwrap();
        assert!(!docs_read.writes());
        let write = Envelope::parse(
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"agent_run_command"}}),
        )
        .unwrap();
        assert!(write.writes());
        let docs_write = Envelope::parse(
            json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"docs_update_section"}}),
        )
        .unwrap();
        assert!(docs_write.writes());
    }
}
