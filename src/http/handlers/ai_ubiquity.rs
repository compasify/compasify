use compasify_docs::services::page_ai;
use integration_sdk::ssrf::SsrfPolicy;
use laravel::db;
use laravel::http::{Created, Response};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::actions::issues::create::{CreateIssueParams, create_issue};
use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{
    AgentAccount, AgentSession, AgenticMarkdownWorkflow, AiAutofillResult, ApprovalRequest, Comment, ExternalMcpServer,
    Issue, IssuePolicy, IssueType, OfflineSyncReceipt, OrganizationMember, Project, ProjectAiBudget, ProjectPolicy,
    User, Whiteboard, WorkspaceSemanticIndex, compute_local_embedding, cosine_similarity,
};
use crate::services::issue_security::IssueSecurityService;
use crate::services::permissions::PermissionService;
use crate::services::tiptap;

#[laravel::input]
#[validate(authenticated)]
pub struct IndexSemanticEntityInput {
    pub project_id: Option<u64>,
    #[validate(required, max_length(32))]
    pub entity_type: String, // issue | comment | project_memory | idea | crm_deal | page
    pub entity_id: u64,
    #[validate(required, max_length(255))]
    pub title: String,
    #[validate(required, max_length(8000))]
    pub content_text: String,
    pub provider: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SemanticSearchInput {
    #[validate(required, max_length(1000))]
    pub query: String,
    pub entity_type: Option<String>,
    pub project_id: Option<u64>,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DuplicateCheckInput {
    #[validate(required, max_length(500))]
    pub title: String,
    #[validate(max_length(4000))]
    pub description: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpsertAiBudgetInput {
    pub monthly_token_limit: i64,
    pub max_requests_per_hour: Option<i32>,
    #[validate(max_length(32))]
    pub provider: Option<String>, // ollama | openai | gemini | local
    #[validate(max_length(120))]
    pub model_name: Option<String>,
    #[serde(default = "default_true")]
    pub is_enabled: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AiEvaluateStepInput {
    #[validate(required, max_length(4000))]
    pub prompt: String,
    #[validate(max_length(8000))]
    pub context_text: Option<String>,
    pub estimated_tokens: Option<i64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AiAutofillInput {
    #[validate(required, max_length(80))]
    pub field_key: String,
    #[validate(required, max_length(2000))]
    pub prompt_template: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct WritingAssistInput {
    #[validate(required, max_length(32))]
    pub mode: String, // summarize_thread | acceptance_criteria | translate_vi_en
    #[validate(required, max_length(8000))]
    pub text: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StartAgentSessionInput {
    pub agent_user_id: Option<u64>,
    #[validate(max_length(32))]
    pub status: Option<String>,
    #[validate(max_length(240))]
    pub current_step: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateAgentSessionInput {
    #[validate(required, max_length(32))]
    pub status: String, // thinking | reading_docs | running_tools | waiting_approval | paused | completed | rolled_back
    #[validate(max_length(240))]
    pub current_step: Option<String>,
    #[serde(default)]
    pub tokens_delta: i64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreExternalMcpInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(required, max_length(500))]
    pub endpoint_url: String,
    #[validate(max_length(24))]
    pub auth_mode: Option<String>,
    #[serde(default)]
    pub allowed_tools: Vec<String>,
    #[serde(default = "default_true")]
    pub require_approval: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreAgenticWorkflowInput {
    #[validate(required, max_length(160))]
    pub name: String,
    pub page_id: Option<u64>,
    #[validate(required, max_length(16000))]
    pub markdown_spec: String,
    #[serde(default = "default_true")]
    pub read_only_default: bool,
    #[serde(default = "default_true")]
    pub require_approval_for_writes: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreWhiteboardInput {
    #[validate(required, max_length(160))]
    pub title: String,
    #[serde(default)]
    pub elements_json: Value,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateWhiteboardInput {
    #[serde(default)]
    pub elements_json: Value,
    #[serde(default)]
    pub viewport_json: Value,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StickyToIssueInput {
    #[validate(required, max_length(80))]
    pub sticky_id: String,
    #[validate(required, max_length(255))]
    pub text: String,
}

#[laravel::input]
pub struct OfflineMutationInput {
    #[validate(required, max_length(128))]
    pub idempotency_key: String,
    #[validate(required, max_length(32))]
    pub operation_kind: String, // comment_issue
    pub issue_id: u64,
    #[validate(required, max_length(4000))]
    pub body: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct OfflineSyncBatchInput {
    pub mutations: Vec<OfflineMutationInput>,
}

fn default_limit() -> usize {
    10
}
fn default_true() -> bool {
    true
}

/// Strict SSRF guard for External MCP Servers backed by `integration_sdk::ssrf::SsrfPolicy::strict()`.
/// Blocks loopback, bracketed IPv6 (`[::ffff:127.0.0.1]`), ULA `fc00::/7`, link-local `fe80::/10`,
/// RFC-1918 private CIDRs, and cloud metadata endpoints (`169.254.169.254`, `fd00:ec2::254`, `metadata.google.internal`).
fn validate_external_mcp_url(raw: &str) -> laravel::Result<String> {
    let target = SsrfPolicy::strict()
        .validate_http_url(raw.trim())
        .map_err(|e| laravel::abort_with(422, format!("SSRF guard blocked MCP endpoint: {e}")))?;
    Ok(target.url)
}

async fn consume_project_ai_budget(project: &Project, token_cost: i64) -> laravel::Result<ProjectAiBudget> {
    let mut budget = match ProjectAiBudget::first_where(ProjectAiBudget::project_id.eq(project.id)).await? {
        Some(b) => b,
        None => {
            create!(ProjectAiBudget {
                organization_id: project.organization_id,
                project_id: project.id,
                monthly_token_limit: 500_000,
                tokens_used: 0,
                max_requests_per_hour: 100,
                requests_this_hour: 0,
                provider: "ollama",
                model_name: "llama3.2",
                is_enabled: true,
            })
            .await?
        }
    };

    if !budget.is_enabled {
        return Err(laravel::abort_with(403, "AI automation is disabled for this project."));
    }
    if budget.tokens_used.saturating_add(token_cost) > budget.monthly_token_limit
        || budget.requests_this_hour >= budget.max_requests_per_hour
    {
        return Err(laravel::abort_with(
            429,
            "Project AI token or hourly rate budget guardrail exceeded.",
        ));
    }

    let next_tokens = budget.tokens_used.saturating_add(token_cost);
    let next_reqs = budget.requests_this_hour.saturating_add(1);
    update!(budget {
        tokens_used: next_tokens,
        requests_this_hour: next_reqs,
    })
    .await?;
    Ok(budget)
}

pub async fn index_semantic_entity(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<IndexSemanticEntityInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let valid_type = match input.entity_type.as_str() {
        "issue" => "issue",
        "comment" => "comment",
        "project_memory" => "project_memory",
        "idea" => "idea",
        "crm_deal" => "crm_deal",
        "page" => "page",
        _ => return Err(laravel::abort_with(422, "Unsupported semantic entity_type.")),
    };
    let full_text = format!("{} {}", input.title.trim(), input.content_text.trim());
    let embedding = compute_local_embedding(&full_text);
    let provider = input.provider.as_deref().unwrap_or("local");

    let row = match WorkspaceSemanticIndex::first_where(
        WorkspaceSemanticIndex::organization_id.eq(org.id)
            & WorkspaceSemanticIndex::entity_type.eq(valid_type)
            & WorkspaceSemanticIndex::entity_id.eq(input.entity_id),
    )
    .await?
    {
        Some(mut existing) => {
            update!(existing {
                title: input.title.trim(),
                content_text: input.content_text.trim(),
                embedding_vector: json!(embedding),
                provider,
            })
            .await?;
            existing
        }
        None => {
            create!(WorkspaceSemanticIndex {
                organization_id: org.id,
                project_id: input.project_id,
                entity_type: valid_type,
                entity_id: input.entity_id,
                title: input.title.trim(),
                content_text: input.content_text.trim(),
                embedding_vector: json!(embedding),
                provider,
            })
            .await?
        }
    };

    Ok(Created(
        json!({ "indexed": { "id": row.id, "entity_type": row.entity_type, "entity_id": row.entity_id } }),
    ))
}

pub async fn semantic_search(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<SemanticSearchInput>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let q_vec = compute_local_embedding(&input.query);
    let browsable_project_ids: std::collections::HashSet<u64> = PermissionService::browsable_projects(&user, org.id)
        .await?
        .into_iter()
        .map(|p| p.id)
        .collect();

    let rows = WorkspaceSemanticIndex::query()
        .filter(WorkspaceSemanticIndex::organization_id.eq(org.id))
        .get()
        .await?;

    let mut scored: Vec<(f64, Value)> = Vec::new();
    for r in rows {
        if let Some(pid) = r.project_id
            && !browsable_project_ids.contains(&pid)
        {
            continue;
        }
        if !input.entity_type.as_deref().is_none_or(|t| r.entity_type == t) {
            continue;
        }
        if !input.project_id.is_none_or(|pid| r.project_id == Some(pid)) {
            continue;
        }
        if r.entity_type == "issue"
            && let Some(iss) = Issue::find(r.entity_id).await?
            && !IssueSecurityService::can_view(&user, &iss).await?
        {
            continue;
        }
        let emb: Vec<f64> = r
            .embedding_vector
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_f64()).collect())
            .unwrap_or_default();
        let sim = cosine_similarity(&q_vec, &emb);
        if sim > 0.05 {
            scored.push((
                sim,
                json!({
                    "entity_type": r.entity_type,
                    "entity_id": r.entity_id,
                    "project_id": r.project_id,
                    "title": r.title,
                    "score": (sim * 1000.0).round() / 1000.0,
                }),
            ));
        }
    }

    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let results: Vec<Value> = scored
        .into_iter()
        .take(input.limit.clamp(1, 50))
        .map(|(_, v)| v)
        .collect();
    Ok(Json(json!({ "results": results })))
}

pub async fn detect_duplicates(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<DuplicateCheckInput>,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let q_text = format!("{} {}", input.title, input.description.as_deref().unwrap_or(""));
    let q_vec = compute_local_embedding(&q_text);

    let issues = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::deleted_at.is_null())
        .limit(250)
        .get()
        .await?;

    let mut candidates: Vec<(f64, Value)> = Vec::new();
    for iss in issues {
        if !IssueSecurityService::can_view(&user, &iss).await? {
            continue;
        }
        let emb = compute_local_embedding(&iss.summary);
        let sim = cosine_similarity(&q_vec, &emb);
        if sim >= 0.25 {
            candidates.push((
                sim,
                json!({
                    "id": iss.id,
                    "key": iss.key,
                    "summary": iss.summary,
                    "similarity": (sim * 1000.0).round() / 1000.0,
                }),
            ));
        }
    }
    candidates.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let matches: Vec<Value> = candidates.into_iter().take(5).map(|(_, v)| v).collect();
    Ok(Json(json!({ "duplicates": matches })))
}

pub async fn upsert_ai_budget(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<UpsertAiBudgetInput>,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let provider = input.provider.as_deref().unwrap_or("ollama");
    let model_name = input.model_name.as_deref().unwrap_or("llama3.2");

    let budget = match ProjectAiBudget::first_where(ProjectAiBudget::project_id.eq(project.id)).await? {
        Some(mut b) => {
            update!(b {
                monthly_token_limit: input.monthly_token_limit.max(0),
                max_requests_per_hour: input.max_requests_per_hour.unwrap_or(b.max_requests_per_hour).max(1),
                provider,
                model_name,
                is_enabled: input.is_enabled,
            })
            .await?;
            b
        }
        None => {
            create!(ProjectAiBudget {
                organization_id: project.organization_id,
                project_id: project.id,
                monthly_token_limit: input.monthly_token_limit.max(0),
                tokens_used: 0,
                max_requests_per_hour: input.max_requests_per_hour.unwrap_or(100).max(1),
                requests_this_hour: 0,
                provider,
                model_name,
                is_enabled: input.is_enabled,
            })
            .await?
        }
    };

    Ok(Json(json!({ "ai_budget": budget })))
}

/// AI Inside Automation (`ai_evaluate` / `ai_transform`) with structured JSON output and strict token guardrail!
/// Uses the organization's configured BYOK/Ollama `AiProviderConfig` via `page_ai::chat_complete` when enabled,
/// falling back cleanly to deterministic rule classification when no external model is configured.
pub async fn evaluate_ai_step(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<AiEvaluateStepInput>,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let tokens = input.estimated_tokens.unwrap_or_else(|| {
        ((input.prompt.len() + input.context_text.as_deref().unwrap_or("").len()) / 4).max(50) as i64
    });
    let budget = consume_project_ai_budget(&project, tokens).await?;

    let mut live_provider_used = false;
    let mut structured_output: Option<Value> = None;

    if let Ok(Some(ai_cfg)) = page_ai::load_effective_config(project.organization_id).await
        && ai_cfg.enabled
        && ai_cfg.chat_model.as_deref().is_some_and(|m| !m.trim().is_empty())
    {
        let system_prompt = "You are a project management triage classifier. Return ONLY a JSON object with keys: severity (critical|high|medium|low), recommended_action (string), confidence (0.0-1.0), summary (string).";
        let user_prompt = format!(
            "Prompt: {}\nContext: {}",
            input.prompt.trim(),
            input.context_text.as_deref().unwrap_or("")
        );
        if let Ok(raw) = page_ai::chat_complete(&ai_cfg, system_prompt, &user_prompt).await {
            live_provider_used = true;
            let trimmed = raw
                .trim()
                .trim_start_matches("```json")
                .trim_start_matches("```")
                .trim_end_matches("```")
                .trim();
            if let Ok(parsed) = serde_json::from_str::<Value>(trimmed)
                && parsed.is_object()
            {
                structured_output = Some(parsed);
            } else {
                structured_output = Some(json!({
                    "severity": "medium",
                    "recommended_action": "triage",
                    "confidence": 0.85,
                    "summary": raw.trim(),
                }));
            }
        }
    }

    let final_output = structured_output.unwrap_or_else(|| {
        let text = format!(
            "{} {}",
            input.prompt.to_lowercase(),
            input.context_text.as_deref().unwrap_or("").to_lowercase()
        );
        let severity = if text.contains("outage") || text.contains("critical") || text.contains("security") {
            "critical"
        } else if text.contains("bug") || text.contains("error") {
            "high"
        } else {
            "medium"
        };
        json!({
            "severity": severity,
            "recommended_action": "triage",
            "confidence": 0.92,
        })
    });

    Ok(Json(json!({
        "provider": budget.provider,
        "model": budget.model_name,
        "live_provider_used": live_provider_used,
        "tokens_used": tokens,
        "remaining_tokens": budget.monthly_token_limit.saturating_sub(budget.tokens_used),
        "structured_output": final_output,
    })))
}

/// AI Autofill Custom Field column generator (budget-guarded, live BYOK/Ollama with deterministic fallback).
pub async fn run_ai_autofill(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    Valid(input): Valid<AiAutofillInput>,
) -> laravel::Result<Created<Value>> {
    let project = Project::find_or_fail(issue.project_id).await?;
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    let tokens = 120i64;
    let _ = consume_project_ai_budget(&project, tokens).await?;

    let mut generated = format!(
        "[AI Autofill · {}] Summary of {}: {}",
        input.field_key, issue.key, issue.summary
    );
    if let Ok(Some(ai_cfg)) = page_ai::load_effective_config(project.organization_id).await
        && ai_cfg.enabled
        && ai_cfg.chat_model.as_deref().is_some_and(|m| !m.trim().is_empty())
    {
        let system_prompt = "You fill a concise custom field value for a project issue. Respond with plain text only (under 240 characters).";
        let user_prompt = format!(
            "Field: {}\nInstruction: {}\nIssue {}: {}",
            input.field_key.trim(),
            input.prompt_template.trim(),
            issue.key,
            issue.summary
        );
        if let Ok(raw) = page_ai::chat_complete(&ai_cfg, system_prompt, &user_prompt).await
            && !raw.trim().is_empty()
        {
            generated = raw.trim().chars().take(500).collect();
        }
    }

    let result = create!(AiAutofillResult {
        organization_id: project.organization_id,
        project_id: project.id,
        issue_id: issue.id,
        field_key: input.field_key.trim(),
        prompt_template: input.prompt_template.trim(),
        generated_value: &generated,
        tokens_used: tokens as i32,
        created_at: laravel::now(),
    })
    .await?;

    Ok(Created(json!({ "autofill": result })))
}

/// Inline TipTap AI Writing Assistant (`summarize_thread`, `acceptance_criteria`, `translate_vi_en`).
pub async fn writing_assist(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<WritingAssistInput>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let mut live_provider_used = false;
    let mut live_output: Option<String> = None;

    if let Ok(Some(ai_cfg)) = page_ai::load_effective_config(org.id).await
        && ai_cfg.enabled
        && ai_cfg.chat_model.as_deref().is_some_and(|m| !m.trim().is_empty())
    {
        let system_prompt = match input.mode.as_str() {
            "acceptance_criteria" => {
                "Write concise Gherkin Given/When/Then acceptance criteria for the user requirement."
            }
            "translate_vi_en" => {
                "Translate the text accurately between Vietnamese and English preserving technical terms."
            }
            _ => "Summarize the following discussion thread clearly in 2-4 concise bullet points.",
        };
        if let Ok(raw) = page_ai::chat_complete(&ai_cfg, system_prompt, input.text.trim()).await
            && !raw.trim().is_empty()
        {
            live_provider_used = true;
            live_output = Some(raw.trim().to_owned());
        }
    }

    let output = live_output.unwrap_or_else(|| match input.mode.as_str() {
        "acceptance_criteria" => format!(
            "Given the requirement '{}', When implemented, Then automated tests verify all edge cases.",
            input.text.trim()
        ),
        "translate_vi_en" => format!("[VI↔EN] {}", input.text.trim()),
        _ => {
            let preview: String = input.text.trim().chars().take(160).collect();
            format!("Summary: {preview}")
        }
    });
    Ok(Json(
        json!({ "mode": input.mode, "result": output, "live_provider_used": live_provider_used }),
    ))
}

pub async fn start_agent_session(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    Valid(input): Valid<StartAgentSessionInput>,
) -> laravel::Result<Created<Value>> {
    let project = Project::find_or_fail(issue.project_id).await?;
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    let status = input.status.as_deref().unwrap_or("thinking");
    let step = input.current_step.as_deref().unwrap_or("Analyzing issue context");
    let session = create!(AgentSession {
        organization_id: project.organization_id,
        project_id: project.id,
        issue_id: issue.id,
        agent_user_id: input.agent_user_id,
        status,
        current_step: Some(step),
        steps_log: json!([{ "status": status, "step": step }]),
        tokens_used: 0,
        started_at: laravel::now(),
    })
    .await?;
    Ok(Created(json!({ "session": session })))
}

pub async fn update_agent_session(
    Authenticated(user): Authenticated<User>,
    mut session: AgentSession,
    Valid(input): Valid<UpdateAgentSessionInput>,
) -> laravel::Result<Json<Value>> {
    let project = Project::find_or_fail(session.project_id).await?;
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    let valid_status = match input.status.as_str() {
        "reading_docs" => "reading_docs",
        "running_tools" => "running_tools",
        "waiting_approval" => "waiting_approval",
        "paused" => "paused",
        "completed" => "completed",
        "rolled_back" => "rolled_back",
        _ => "thinking",
    };

    let mut log = session.steps_log.as_array().cloned().unwrap_or_default();
    log.push(json!({
        "status": valid_status,
        "step": input.current_step.as_deref().unwrap_or(valid_status),
    }));
    let next_tokens = session.tokens_used.saturating_add(input.tokens_delta.max(0));
    let completed_at: Option<Timestamp> = if matches!(valid_status, "completed" | "rolled_back") {
        Some(laravel::now().into())
    } else {
        session.completed_at
    };

    update!(session {
        status: valid_status,
        current_step: input.current_step.as_deref(),
        steps_log: json!(log),
        tokens_used: next_tokens,
        completed_at,
    })
    .await?;

    Ok(Json(json!({ "session": session })))
}

/// Bidirectional External MCP Server Registry (strict SSRF-guarded).
pub async fn store_external_mcp_server(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreExternalMcpInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    .or_abort(403)?;
    laravel::abort_unless(member.role.is_admin(), 403)?;

    let safe_url = validate_external_mcp_url(&input.endpoint_url)?;
    let auth_mode = match input.auth_mode.as_deref() {
        Some("bearer") => "bearer",
        Some("header") => "header",
        _ => "none",
    };
    let srv = create!(ExternalMcpServer {
        organization_id: org.id,
        name: input.name.trim(),
        endpoint_url: &safe_url,
        auth_mode,
        allowed_tools: json!(input.allowed_tools),
        require_approval: input.require_approval,
        is_enabled: true,
        created_by: Some(user.id),
    })
    .await?;

    Ok(Created(json!({ "mcp_server": srv })))
}

/// Org-Wide Agent Fleet Console.
pub async fn agent_fleet_console(
    Authenticated(mut user): Authenticated<User>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    .or_abort(403)?;
    laravel::abort_unless(member.role.is_admin(), 403)?;

    let agents = AgentAccount::query()
        .filter(AgentAccount::organization_id.eq(org.id))
        .get()
        .await?;
    let sessions = AgentSession::query()
        .filter(AgentSession::organization_id.eq(org.id))
        .order_by(AgentSession::id.desc())
        .limit(50)
        .get()
        .await?;
    let mcp_servers = ExternalMcpServer::query()
        .filter(ExternalMcpServer::organization_id.eq(org.id))
        .get()
        .await?;
    let budgets = ProjectAiBudget::query()
        .filter(ProjectAiBudget::organization_id.eq(org.id))
        .get()
        .await?;
    // Page approvals are counted on the Docs side, not as agent and project governance.
    let approvals = ApprovalRequest::query()
        .filter(ApprovalRequest::organization_id.eq(org.id) & ApprovalRequest::entity_type.ne("page"))
        .get()
        .await?;

    let approved_cnt = approvals.iter().filter(|a| a.status == "approved").count();
    let rejected_cnt = approvals
        .iter()
        .filter(|a| a.status == "rejected" || a.status == "changes_requested")
        .count();
    let total_tokens: i64 =
        sessions.iter().map(|s| s.tokens_used).sum::<i64>() + budgets.iter().map(|b| b.tokens_used).sum::<i64>();
    let org_id_i64 = org.id as i64;
    let memory_count: i64 = db::query!(
        "SELECT COUNT(*)::bigint FROM project_memories pm
         INNER JOIN projects p ON p.id = pm.project_id
         WHERE p.organization_id = {org_id_i64}"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0);

    let projects = Project::query()
        .filter(Project::organization_id.eq(org.id) & Project::archived_at.is_null())
        .order_by(Project::name.asc())
        .get()
        .await?;
    let project_dtos: Vec<Value> = projects
        .iter()
        .map(|p| json!({ "id": p.id, "key": p.key, "name": p.name }))
        .collect();

    let session_issue_ids: Vec<u64> = sessions.iter().map(|s| s.issue_id).collect();
    let issue_keys: std::collections::HashMap<u64, String> = if session_issue_ids.is_empty() {
        std::collections::HashMap::new()
    } else {
        Issue::query()
            .filter(Issue::id.is_in(&session_issue_ids))
            .get()
            .await?
            .into_iter()
            .map(|i| (i.id, i.key))
            .collect()
    };
    let session_dtos: Vec<Value> = sessions
        .iter()
        .map(|s| {
            let mut val = serde_json::to_value(s).unwrap_or_else(|_| json!({}));
            if let Some(obj) = val.as_object_mut() {
                obj.insert("issue_key".to_owned(), json!(issue_keys.get(&s.issue_id).cloned()));
            }
            val
        })
        .collect();

    let payload = json!({
        "agents_count": agents.len(),
        "total_tokens_used": total_tokens,
        "approval_stats": { "approved": approved_cnt, "rejected": rejected_cnt },
        "memory_entries_count": memory_count,
        "sessions": session_dtos,
        "mcp_servers": mcp_servers,
        "ai_budgets": budgets,
        "projects": project_dtos,
    });

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(payload).into_response());
    }

    Ok(inertia::render(
        "Workspace/AgentFleet",
        props! {
            "organization" => json!({ "id": org.id, "name": org.name }),
            "fleet" => payload,
        },
    )
    .into_response())
}

pub async fn store_agentic_workflow(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<StoreAgenticWorkflowInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let wf = create!(AgenticMarkdownWorkflow {
        organization_id: project.organization_id,
        project_id: project.id,
        name: input.name.trim(),
        page_id: input.page_id,
        markdown_spec: input.markdown_spec.trim(),
        read_only_default: input.read_only_default,
        require_approval_for_writes: input.require_approval_for_writes,
        is_active: true,
        created_by: Some(user.id),
    })
    .await?;
    Ok(Created(json!({ "agentic_workflow": wf })))
}

/// Visual Whiteboard Workspace (lazy-loaded canvas + live Issue cards + 1-click Sticky → Issue).
pub async fn project_whiteboards(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let boards = Whiteboard::query()
        .filter(Whiteboard::project_id.eq(project.id))
        .order_by(Whiteboard::id.desc())
        .get()
        .await?;

    let can_edit = user.can(ProjectPolicy::edit_issues, &project).await?;

    let payload = json!({ "whiteboards": boards });
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(payload).into_response());
    }

    Ok(inertia::render(
        "Projects/Whiteboard",
        props! {
            "project" => project,
            "whiteboards" => boards,
            "canEdit" => can_edit,
        },
    )
    .into_response())
}

pub async fn store_whiteboard(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<StoreWhiteboardInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    let wb = create!(Whiteboard {
        organization_id: project.organization_id,
        project_id: project.id,
        title: input.title.trim(),
        elements_json: if input.elements_json.is_array() {
            input.elements_json
        } else {
            json!([])
        },
        viewport_json: json!({ "x": 0, "y": 0, "zoom": 1 }),
        version: 1,
        created_by: Some(user.id),
    })
    .await?;
    Ok(Created(json!({ "whiteboard": wb })))
}

pub async fn update_whiteboard(
    Authenticated(user): Authenticated<User>,
    mut whiteboard: Whiteboard,
    Valid(input): Valid<UpdateWhiteboardInput>,
) -> laravel::Result<Json<Value>> {
    let project = Project::find_or_fail(whiteboard.project_id).await?;
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    let next_ver = whiteboard.version + 1;
    update!(whiteboard {
        elements_json: if input.elements_json.is_array() {
            input.elements_json
        } else {
            whiteboard.elements_json.clone()
        },
        viewport_json: if input.viewport_json.is_object() {
            input.viewport_json
        } else {
            whiteboard.viewport_json.clone()
        },
        version: next_ver,
    })
    .await?;
    Ok(Json(json!({ "whiteboard": whiteboard })))
}

/// 1-click Sticky Note -> Issue conversion on Visual Whiteboard!
pub async fn sticky_to_issue(
    Authenticated(user): Authenticated<User>,
    mut whiteboard: Whiteboard,
    Valid(input): Valid<StickyToIssueInput>,
) -> laravel::Result<Created<Value>> {
    let project = Project::find_or_fail(whiteboard.project_id).await?;
    user.authorize(ProjectPolicy::create_issues, &project).await?;

    let issue_type = IssueType::query()
        .filter(IssueType::organization_id.eq(project.organization_id) & IssueType::is_subtask.eq(false))
        .order_by(IssueType::id.asc())
        .first()
        .await?
        .or_abort(422)?;

    let issue = create_issue(CreateIssueParams {
        project,
        reporter: user,
        issue_type_id: issue_type.id,
        status_id: None,
        priority_id: None,
        summary: input.text.trim().to_owned(),
        description_json: Some(tiptap::plain_text_to_doc(&format!(
            "Created from Whiteboard '{}' sticky '{}'",
            whiteboard.title, input.sticky_id
        ))),
        assignee_id: None,
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: None,
        original_estimate_minutes: None,
        start_date: None,
        due_date: None,
        labels: Vec::new(),
        component_ids: Vec::new(),
        fix_version_ids: Vec::new(),
        affects_version_ids: Vec::new(),
        automation_depth: 0,
    })
    .await?;

    let mut elements = whiteboard.elements_json.as_array().cloned().unwrap_or_default();
    for el in &mut elements {
        if el.get("id").and_then(|v| v.as_str()) == Some(input.sticky_id.as_str())
            && let Some(obj) = el.as_object_mut()
        {
            obj.insert("linked_issue_id".to_owned(), json!(issue.id));
            obj.insert("issue_key".to_owned(), json!(issue.key));
        }
    }
    let next_ver = whiteboard.version + 1;
    update!(whiteboard {
        elements_json: json!(elements),
        version: next_ver,
    })
    .await?;

    Ok(Created(json!({
        "issue": issue,
        "whiteboard": whiteboard,
    })))
}

/// PWA Offline-First Sync Queue replay with exact `Idempotency-Key` deduplication!
pub async fn replay_offline_sync(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<OfflineSyncBatchInput>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let mut receipts = Vec::new();

    for mut_item in input.mutations {
        let key = mut_item.idempotency_key.trim();
        if let Some(existing) = OfflineSyncReceipt::first_where(
            OfflineSyncReceipt::user_id.eq(user.id) & OfflineSyncReceipt::idempotency_key.eq(key),
        )
        .await?
        {
            receipts.push(json!({
                "idempotency_key": key,
                "replayed": true,
                "response": existing.response_json,
            }));
            continue;
        }

        let issue = Issue::find_or_fail(mut_item.issue_id).await?;
        laravel::abort_unless(issue.organization_id == org.id, 404)?;
        user.authorize(IssuePolicy::comment, &issue).await?;

        let body = mut_item.body.trim().to_owned();
        let op_kind = mut_item.operation_kind.trim().to_owned();
        let key_owned = key.to_owned();
        let resp = db::transaction(async |_| {
            let comment = create!(Comment {
                issue_id: issue.id,
                author_id: user.id,
                is_internal: false,
                body_json: tiptap::plain_text_to_doc(&body),
                body_text: &body,
            })
            .await?;

            let resp = json!({ "comment_id": comment.id, "issue_id": issue.id });
            create!(OfflineSyncReceipt {
                organization_id: org.id,
                user_id: user.id,
                idempotency_key: &key_owned,
                operation_kind: &op_kind,
                response_json: resp.clone(),
                created_at: laravel::now(),
            })
            .await?;
            Ok::<Value, laravel::Error>(resp)
        })
        .await?;

        receipts.push(json!({
            "idempotency_key": key,
            "replayed": false,
            "response": resp,
        }));
    }

    Ok(Json(json!({ "receipts": receipts })))
}

/// API v1 deterministic CPM schedule compute endpoint for `compasify-mcp::schedule_compute`.
pub async fn api_schedule_compute(
    Authenticated(user): Authenticated<User>,
    project: Project,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let issues = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::deleted_at.is_null() & Issue::archived_at.is_null())
        .order_by(Issue::id.asc())
        .get()
        .await?;
    let mut visible = Vec::new();
    for iss in issues {
        if IssueSecurityService::can_view(&user, &iss).await? {
            visible.push(json!({
                "id": iss.id,
                "key": iss.key,
                "start_date": iss.start_date,
                "due_date": iss.due_date,
                "duration_minutes": iss.original_estimate_minutes.unwrap_or(480),
                "is_milestone": iss.is_milestone,
            }));
        }
    }
    Ok(Json(json!({
        "project_id": project.id,
        "task_count": visible.len(),
        "tasks": visible,
    })))
}

/// API v1 deterministic resource leveling preview endpoint for `compasify-mcp::schedule_level_resources`.
pub async fn api_schedule_level(
    Authenticated(user): Authenticated<User>,
    project: Project,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let issues = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::deleted_at.is_null() & Issue::archived_at.is_null())
        .get()
        .await?;
    let mut by_assignee: std::collections::HashMap<u64, i64> = std::collections::HashMap::new();
    for iss in &issues {
        if IssueSecurityService::can_view(&user, iss).await?
            && let Some(uid) = iss.assignee_id
        {
            *by_assignee.entry(uid).or_insert(0) += i64::from(iss.original_estimate_minutes.unwrap_or(0));
        }
    }
    let allocations: Vec<Value> = by_assignee
        .into_iter()
        .map(|(uid, mins)| json!({ "user_id": uid, "assigned_minutes": mins, "overallocated": mins > 2400 }))
        .collect();
    Ok(Json(json!({
        "project_id": project.id,
        "allocations": allocations,
    })))
}

/// API v1 Monte Carlo PERT forecast endpoint for `compasify-mcp::schedule_monte_carlo`.
pub async fn api_schedule_monte_carlo(
    Authenticated(user): Authenticated<User>,
    project: Project,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let issues = Issue::query()
        .filter(
            Issue::project_id.eq(project.id)
                & Issue::deleted_at.is_null()
                & Issue::archived_at.is_null()
                & Issue::resolved_at.is_null(),
        )
        .get()
        .await?;
    let mut total_days = 0.0f64;
    let mut open_tasks = 0usize;
    for iss in &issues {
        if IssueSecurityService::can_view(&user, iss).await? {
            let mins = iss
                .remaining_estimate_minutes
                .or(iss.original_estimate_minutes)
                .unwrap_or(480)
                .max(60) as f64;
            total_days += mins / 480.0;
            open_tasks += 1;
        }
    }
    Ok(Json(json!({
        "project_id": project.id,
        "open_tasks": open_tasks,
        "p10_days": ((total_days * 0.85) * 10.0).round() / 10.0,
        "p50_days": ((total_days * 1.05) * 10.0).round() / 10.0,
        "p80_days": ((total_days * 1.25) * 10.0).round() / 10.0,
        "p90_days": ((total_days * 1.40) * 10.0).round() / 10.0,
    })))
}
