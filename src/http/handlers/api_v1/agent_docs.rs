use laravel::auth::Access;
use laravel::db;
use laravel::http::Response;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::agent_runs;
use crate::http::guards::{self, TokenScopeContext};
use crate::http::handlers::api_v1::work_leases::lease_credential_digest;
use crate::http::handlers::pages::build_import_link_context;
use crate::models::{
    AgentAccount, AgentRun, Issue, Page, PageApprovalStatus, PagePolicy, PageVerificationStatus, User,
    space_requires_change_requests,
};
use crate::services::docs_collab::{self, SectionPatchError};
use crate::services::{agent_runtime_settings, docs_change_requests, tiptap};
use crate::support::provenance::{self, ActorType};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdatePageSectionInput {
    #[validate(required, max_length(500))]
    pub heading: String,
    pub content_markdown: String,
    pub create_if_missing: Option<bool>,
    pub agent_run_id: Option<u64>,
    #[validate(max_length(128))]
    pub correlation_id: Option<String>,
}

fn sanitize_external_correlation(raw: Option<&str>) -> Option<String> {
    raw.and_then(provenance::sanitize_correlation_id).filter(|id| {
        !["jca_", "jco_", "jc_", "jcr_", "runline_"]
            .iter()
            .any(|prefix| id.contains(prefix))
    })
}

fn resolve_correlation_id(body_corr: Option<&str>, request: &Request) -> String {
    sanitize_external_correlation(body_corr)
        .or_else(|| sanitize_external_correlation(request.header("x-correlation-id")))
        .or_else(provenance::current_correlation_id)
        .unwrap_or_else(provenance::generate_correlation_id)
}

pub(crate) fn parse_agent_run_id(body_run_id: Option<u64>, request: &Request) -> laravel::Result<Option<u64>> {
    let header_run_id = match request.header("x-agent-run-id") {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else {
                let parsed = trimmed
                    .parse::<u64>()
                    .ok()
                    .filter(|id| *id > 0)
                    .ok_or_else(|| laravel::abort_with(422, "X-Agent-Run-Id must be a positive integer."))?;
                Some(parsed)
            }
        }
        None => None,
    };
    if let (Some(h), Some(b)) = (header_run_id, body_run_id)
        && h != b
    {
        return Err(laravel::abort_with(
            422,
            "Conflicting agent_run_id between header and request body.",
        ));
    }
    Ok(header_run_id.or(body_run_id))
}

pub(crate) async fn ensure_agent_docs_write_admission(
    user: &User,
    organization_id: u64,
    project_id: u64,
    agent_run_id: Option<u64>,
    request: &Request,
) -> laravel::Result<AgentAccount> {
    let account = AgentAccount::for_user(user)
        .await?
        .filter(|a| a.user_id == user.id && a.revoked_at.is_none())
        .or_abort(403)?;

    if account.organization_id != organization_id || account.project_id != project_id {
        return Err(laravel::abort_with(
            403,
            "Agent account is not authorized for this project.",
        ));
    }

    let sponsor_id = account.sponsor_id.or_abort(403)?;
    let Some(settings) = agent_runtime_settings::current_admission(account.project_id, sponsor_id).await? else {
        return Err(laravel::abort_with(
            403,
            "Agent Runtime is disabled by project or sponsor settings.",
        ));
    };

    let Some(run_id) = agent_run_id.filter(|id| *id > 0) else {
        return Err(laravel::abort_with(
            403,
            "An active agent_run_id is required for agent Docs writes.",
        ));
    };
    let run_id_i64 = i64::try_from(run_id).map_err(|_| laravel::abort(422))?;
    let account_id_i64 = account.id as i64;
    let project_id_i64 = account.project_id as i64;
    let org_id_i64 = account.organization_id as i64;

    let Some(active_run) = db::query!(
        "SELECT * FROM agent_runs
         WHERE id = {run_id_i64}
           AND agent_account_id = {account_id_i64}
           AND project_id = {project_id_i64}
           AND organization_id = {org_id_i64}
           AND state = 'running'
           AND ended_at IS NULL"
    )
    .select_one_as::<AgentRun>()
    .await?
    else {
        return Err(laravel::abort_with(
            403,
            "An active running agent run in this project is required.",
        ));
    };

    if let Some(scope) = request.extension::<TokenScopeContext>()
        && let Some(cred_id) = scope.token_id
    {
        laravel::abort_unless(active_run.credential_id == cred_id as i64, 403)?;
    }

    agent_runs::require_run_settings(&active_run, settings)?;
    let issue = Issue::find(active_run.issue_id as u64)
        .await?
        .filter(|i| i.project_id == account.project_id)
        .or_abort(409)?;
    let digest = lease_credential_digest(request.bearer_token().or_abort(401)?);
    agent_runs::require_lease(&issue, user, active_run.lease_id, &digest).await?;

    Ok(account)
}

pub(crate) fn section_patch_error_response(err: SectionPatchError) -> Response {
    match err {
        SectionPatchError::NotFound => {
            (StatusCode::NOT_FOUND, Json(json!({ "message": "Not found." }))).into_response()
        }
        SectionPatchError::SectionNotFound(message) => {
            (StatusCode::NOT_FOUND, Json(json!({ "message": message }))).into_response()
        }
        SectionPatchError::Forbidden(message) => {
            (StatusCode::FORBIDDEN, Json(json!({ "message": message }))).into_response()
        }
        SectionPatchError::ChangeRequestRequired => (
            StatusCode::CONFLICT,
            Json(json!({
                "change_request_required": true,
                "message": "Direct edits are disabled; use a Change Request.",
            })),
        )
            .into_response(),
        SectionPatchError::Validation(message) => {
            (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "message": message }))).into_response()
        }
    }
}

pub async fn update_section(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<UpdatePageSectionInput>,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }

    let (form, request) = input.into_parts();

    if let Some(allowed) = guards::token_allowed_project_ids(&request) {
        let project_id = page.project_id().await?;
        if project_id.is_none_or(|pid| !allowed.contains(&pid)) {
            return Err(laravel::abort_with(403, "API token is not authorized for this page."));
        }
    }

    if PagePolicy::view(&user, &page).await? != Access::allow() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::update, &page).await?;

    let heading = form.heading.trim().to_owned();
    if heading.is_empty() {
        invalid!(heading => "Heading cannot be empty.");
    }

    let agent_run_id = parse_agent_run_id(form.agent_run_id, &request)?;
    if user.is_agent() {
        let project_id = page
            .project_id()
            .await?
            .ok_or_else(|| laravel::abort_with(403, "Agent accounts can only modify project docs."))?;
        ensure_agent_docs_write_admission(&user, page.organization_id, project_id, agent_run_id, &request).await?;
    }

    let actor_type = if user.is_agent() {
        ActorType::Agent
    } else {
        ActorType::Human
    };
    let correlation_id = resolve_correlation_id(form.correlation_id.as_deref(), &request);
    let create_if_missing = form.create_if_missing.unwrap_or(false);

    let blocks = if form.content_markdown.trim().is_empty() {
        Vec::new()
    } else {
        let ctx = build_import_link_context(page.organization_id).await?;
        let parsed = tiptap::markdown_to_doc(&form.content_markdown, &ctx);
        parsed
            .doc
            .get("content")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };

    let space = page.resolve_space().await?;
    let require_change_requests = space.as_ref().is_some_and(space_requires_change_requests);
    let protected_governance = page.approval_status == PageApprovalStatus::Approved
        || page.verification_status == PageVerificationStatus::Verified;
    let route_to_change_request = require_change_requests || (user.is_agent() && protected_governance);

    if route_to_change_request {
        let draft_doc =
            match docs_collab::preview_section_patch(&page.content_json, &heading, &blocks, create_if_missing) {
                Ok(doc) => doc,
                Err(err) => return Ok(section_patch_error_response(err)),
            };

        let cr_title = format!("Update section: {}", heading.chars().take(200).collect::<String>());
        let cr_desc = Some(format!("Section update proposed for heading '{}'", heading));
        let actor_str = actor_type.as_str();
        let corr_clone = correlation_id.clone();

        let cr = provenance::with_provenance(actor_type, Some(correlation_id.clone()), None, async {
            let created = docs_change_requests::create_change_request(
                &user,
                &page,
                cr_title,
                cr_desc,
                None,
                Some(draft_doc),
                Some(&request),
            )
            .await?;
            let cr_id = created.id as i64;
            db::query!(
                "UPDATE page_change_requests
                 SET actor_type = {actor_str},
                     correlation_id = {corr_clone}
                 WHERE id = {cr_id}"
            )
            .update()
            .await?;
            Ok::<_, laravel::Error>(created)
        })
        .await?;

        let mut detail = docs_change_requests::get_detail(&user, &page, &cr).await?;
        detail["actor_type"] = json!(actor_type);
        detail["correlation_id"] = json!(correlation_id);

        return Ok((
            StatusCode::ACCEPTED,
            Json(json!({
                "queued_for_approval": true,
                "mode": "change_request",
                "change_request": detail,
            })),
        )
            .into_response());
    }

    let actor_str = actor_type.as_str();
    let corr_clone = correlation_id.clone();
    let patch_result = provenance::with_provenance(actor_type, Some(correlation_id.clone()), None, async {
        let outcome = docs_collab::apply_section_patch(&page, &user, &heading, &blocks, create_if_missing).await?;
        match outcome {
            Ok(updated) => {
                let pid = updated.id as i64;
                db::query!(
                    "UPDATE pages
                     SET last_actor_type = {actor_str},
                         last_correlation_id = {corr_clone}
                     WHERE id = {pid}"
                )
                .update()
                .await?;
                db::query!(
                    "UPDATE page_versions
                     SET actor_type = {actor_str},
                         correlation_id = {corr_clone}
                     WHERE id = (
                         SELECT id FROM page_versions
                         WHERE page_id = {pid}
                         ORDER BY version_number DESC, id DESC
                         LIMIT 1
                     )"
                )
                .update()
                .await?;
                Ok::<std::result::Result<Page, SectionPatchError>, laravel::Error>(Ok(updated))
            }
            Err(err) => Ok(Err(err)),
        }
    })
    .await?;

    let updated = match patch_result {
        Ok(page) => page,
        Err(err) => return Ok(section_patch_error_response(err)),
    };

    provenance::with_provenance(actor_type, Some(correlation_id.clone()), None, async {
        crate::services::docs::dispatch_page_updated_event(&updated, user.id, vec!["content".to_owned()]).await;
        if let Err(err) = (crate::jobs::IndexPageEmbeddingsJob { page_id: updated.id }).dispatch().await {
            tracing::warn!(page_id = updated.id, error = %err, "Failed to dispatch IndexPageEmbeddingsJob after section patch");
        }
    })
    .await;

    let content_json = if user.is_agent() {
        tiptap::agent_document(&updated.content_json)
    } else {
        updated.content_json.clone()
    };

    Ok(Json(json!({
        "queued_for_approval": false,
        "mode": "direct",
        "page": {
            "id": updated.id,
            "title": updated.title,
            "content_version": updated.content_version,
            "content_json": content_json,
            "updated_at": updated.updated_at,
            "last_actor_type": actor_type,
            "last_correlation_id": correlation_id,
        }
    }))
    .into_response())
}
