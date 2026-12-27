use laravel::http::{Created, Response};
use laravel::prelude::*;
use laravel::validation::Sometimes;
use serde_json::json;

use crate::http::guards;
use crate::models::{
    AiConfigScope, OrganizationPolicy, Page, PagePolicy, PageSpace, PageSpacePolicy, PageVersion, Project,
    ProjectPolicy, User,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::docs_approval_content;
use crate::services::page_ai::{self, PageAiError, UpsertAiConfigInput};
use compasify_core::services::org_context::ensure_user_has_organization;

#[laravel::input]
#[validate(authenticated)]
pub struct RewriteAiInput {
    #[validate(required, max_length(16000))]
    pub text: String,
    #[validate(required, max_length(32))]
    pub action: String,
    #[validate(max_length(32))]
    pub tone: Option<String>,
    #[validate(max_length(32))]
    pub language: Option<String>,
    #[validate(max_length(500))]
    pub context_title: Option<String>,
    /// What has changed since the text was written, for the `reflect_changes` action.
    #[validate(max_length(4000))]
    pub changes: Option<String>,
    pub space_id: Option<u64>,
    pub project_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AskAiInput {
    #[validate(required, max_length(2000))]
    pub query: String,
    pub space_id: Option<u64>,
    pub project_id: Option<u64>,
    pub include_archived: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SummarizeDiffInput {
    pub from_version: u64,
    pub to_version: u64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ContextPackInput {
    pub project_id: Option<u64>,
    #[validate(max_length(32))]
    pub category: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct KbDeflectionInput {
    #[validate(required, max_length(500))]
    pub title: String,
    #[validate(max_length(4000))]
    pub description: Option<String>,
    pub space_id: Option<u64>,
    pub project_id: Option<u64>,
    pub limit: Option<usize>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateAiProviderConfigInput {
    pub enabled: Sometimes<bool>,
    #[validate(max_length(32))]
    pub provider: Sometimes<String>,
    #[validate(max_length(500))]
    pub base_url: Sometimes<Option<String>>,
    #[validate(max_length(128))]
    pub chat_model: Sometimes<Option<String>>,
    #[validate(max_length(128))]
    pub embedding_model: Sometimes<Option<String>>,
    #[validate(max_length(500))]
    pub api_key: Sometimes<Option<String>>,
    pub clear_api_key: Sometimes<bool>,
    pub allow_local_endpoint: Sometimes<bool>,
    pub ssrf_allowlist: Sometimes<Vec<String>>,
}

fn sometimes_to_option<T>(val: Sometimes<T>) -> Option<T> {
    match val {
        Sometimes::Present(v) => Some(v),
        Sometimes::Missing => None,
    }
}

pub fn map_ai_error(err: PageAiError) -> laravel::Result<Response> {
    match err {
        PageAiError::Disabled(msg) => {
            Ok((StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "message": msg }))).into_response())
        }
        PageAiError::NotFound => Err(laravel::abort(404)),
        PageAiError::Forbidden(msg) => Err(laravel::abort_with(403, msg)),
        PageAiError::Validation(field, msg) => Ok((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({
                "message": msg,
                "errors": { (field): [msg] },
            })),
        )
            .into_response()),
        PageAiError::Provider(msg) => Ok((StatusCode::BAD_GATEWAY, Json(json!({ "message": msg }))).into_response()),
        PageAiError::Framework(e) => Err(e),
    }
}

async fn ensure_api_page_token_scope(page: &Page, request: &Request) -> laravel::Result<()> {
    if let Some(allowed) = guards::token_allowed_project_ids(request) {
        let project_id = page.project_id().await?;
        if project_id.is_none_or(|pid| !allowed.contains(&pid)) {
            return Err(laravel::abort_with(403, "API token is not authorized for this page."));
        }
    }
    Ok(())
}

async fn resolve_scoped_org(
    user: &mut User,
    space_id: Option<u64>,
    project_id: Option<u64>,
    request: &Request,
) -> laravel::Result<u64> {
    let allowed_projects = guards::token_allowed_project_ids(request);

    if let Some(pid) = project_id {
        if allowed_projects.is_some_and(|allowed| !allowed.contains(&pid)) {
            return Err(laravel::abort_with(
                403,
                "API token is not authorized for this project.",
            ));
        }
        let project = Project::find(pid).await?.or_abort(404)?;
        user.authorize(ProjectPolicy::browse, &project).await?;
        return Ok(project.organization_id);
    }

    if let Some(sid) = space_id {
        let space = PageSpace::find(sid).await?.or_abort(404)?;
        user.authorize(PageSpacePolicy::view, &space).await?;
        if let Some(allowed) = allowed_projects
            && space.project_id.is_none_or(|pid| !allowed.contains(&pid))
        {
            return Err(laravel::abort_with(
                403,
                "API token is not authorized for this project.",
            ));
        }
        return Ok(space.organization_id);
    }

    let org = ensure_user_has_organization(user).await?;
    Ok(org.id)
}

pub async fn rewrite(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let form: RewriteAiInput = request.validate().await?;
    let org_id = resolve_scoped_org(&mut user, form.space_id, form.project_id, &request).await?;

    match page_ai::rewrite_text(
        org_id,
        &form.text,
        form.action.trim(),
        form.tone.as_deref().map(str::trim),
        form.language.as_deref().map(str::trim),
        form.context_title.as_deref(),
        form.changes.as_deref(),
    )
    .await
    {
        Ok(res) => Ok(Json(res)
            .into_response()
            .with_header("cache-control", "private, no-store")),
        Err(err) => map_ai_error(err),
    }
}

pub async fn ask(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let form: AskAiInput = request.validate().await?;
    let org_id = resolve_scoped_org(&mut user, form.space_id, form.project_id, &request).await?;
    let allowed_projects = guards::token_allowed_project_ids(&request);

    match page_ai::ask_ai(
        &user,
        org_id,
        &form.query,
        form.space_id,
        form.project_id,
        form.include_archived.unwrap_or(false),
        allowed_projects,
    )
    .await
    {
        Ok(res) => Ok(Json(res)
            .into_response()
            .with_header("cache-control", "private, no-store")),
        Err(err) => map_ai_error(err),
    }
}

pub async fn summarize(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Response> {
    if page.is_deleted() || page.moved_to_page_id.is_some() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;
    ensure_api_page_token_scope(&page, &request).await?;

    match page_ai::summarize_page(&page).await {
        Ok(res) => Ok(Json(res)
            .into_response()
            .with_header("cache-control", "private, no-store")),
        Err(err) => map_ai_error(err),
    }
}

pub async fn summarize_diff(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Response> {
    if page.is_deleted() || page.moved_to_page_id.is_some() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;
    ensure_api_page_token_scope(&page, &request).await?;
    let form: SummarizeDiffInput = request.validate().await?;
    for version_id in [form.from_version, form.to_version] {
        if let Some(version) = PageVersion::find(version_id)
            .await?
            .filter(|version| version.page_id == page.id)
        {
            docs_approval_content::ensure_version_readable(&user, &page, &version).await?;
        }
    }

    match page_ai::summarize_diff(&page, form.from_version, form.to_version).await {
        Ok(res) => Ok(Json(res)
            .into_response()
            .with_header("cache-control", "private, no-store")),
        Err(err) => map_ai_error(err),
    }
}

pub async fn context_pack(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Response> {
    if page.is_deleted() || page.moved_to_page_id.is_some() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;
    ensure_api_page_token_scope(&page, &request).await?;
    let form: ContextPackInput = request.validate().await?;

    if let Some(pid) = form.project_id
        && guards::token_allowed_project_ids(&request).is_some_and(|allowed| !allowed.contains(&pid))
    {
        return Err(laravel::abort_with(
            403,
            "API token is not authorized for this project.",
        ));
    }

    match page_ai::create_context_pack(&user, &page, form.project_id, form.category.as_deref()).await {
        Ok(res) => Ok(Created(res)
            .into_response()
            .with_header("cache-control", "private, no-store")),
        Err(err) => map_ai_error(err),
    }
}

pub async fn kb_deflection(
    Authenticated(mut user): Authenticated<User>,
    request: Request,
) -> laravel::Result<Response> {
    let form: KbDeflectionInput = request.validate().await?;
    let org_id = resolve_scoped_org(&mut user, form.space_id, form.project_id, &request).await?;
    let allowed_projects = guards::token_allowed_project_ids(&request);

    match page_ai::suggest_kb_deflection(
        &user,
        org_id,
        &form.title,
        form.description.as_deref(),
        form.space_id,
        form.project_id,
        allowed_projects,
        form.limit.unwrap_or(5),
    )
    .await
    {
        Ok(hits) => Ok(Json(json!({ "suggestions": hits }))
            .into_response()
            .with_header("cache-control", "private, no-store")),
        Err(err) => map_ai_error(err),
    }
}

fn to_upsert_input(form: UpdateAiProviderConfigInput) -> UpsertAiConfigInput {
    UpsertAiConfigInput {
        enabled: sometimes_to_option(form.enabled),
        provider: sometimes_to_option(form.provider),
        base_url: sometimes_to_option(form.base_url),
        chat_model: sometimes_to_option(form.chat_model),
        embedding_model: sometimes_to_option(form.embedding_model),
        api_key: sometimes_to_option(form.api_key),
        clear_api_key: matches!(form.clear_api_key, Sometimes::Present(true)),
        allow_local_endpoint: sometimes_to_option(form.allow_local_endpoint),
        ssrf_allowlist: sometimes_to_option(form.ssrf_allowlist),
    }
}

pub async fn org_show(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let summary = page_ai::get_config_summary(AiConfigScope::Organization, Some(org.id)).await?;
    Ok(Json(json!({ "aiConfig": summary }))
        .into_response()
        .with_header("cache-control", "private, no-store"))
}

pub async fn org_update(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let form: UpdateAiProviderConfigInput = request.validate().await?;
    let summary =
        page_ai::upsert_config(&user, AiConfigScope::Organization, Some(org.id), to_upsert_input(form)).await?;

    AuditLogger::record_from_request(
        &request,
        org.id,
        user.id,
        "settings",
        "ai_config.updated",
        Some("organization"),
        Some(org.id),
        "Updated organization AI provider settings",
        json!({
            "enabled": summary.enabled,
            "provider": summary.provider,
            "chat_model": summary.chat_model,
            "embedding_model": summary.embedding_model,
            "allow_local_endpoint": summary.allow_local_endpoint,
        }),
    )
    .await?;

    Ok(Json(json!({ "aiConfig": summary }))
        .into_response()
        .with_header("cache-control", "private, no-store"))
}

async fn parse_optional_probe_input(request: &Request) -> laravel::Result<Option<UpsertAiConfigInput>> {
    if request.content().is_none_or(|b| b.trim_ascii().is_empty()) {
        return Ok(None);
    }
    let form: UpdateAiProviderConfigInput = request.validate().await?;
    let input = to_upsert_input(form);
    Ok(input.has_probe_field().then_some(input))
}

async fn run_test_response(
    scope: AiConfigScope,
    organization_id: Option<u64>,
    request: &Request,
    missing_message: &str,
) -> laravel::Result<Response> {
    let draft = parse_optional_probe_input(request).await?;
    let Some(result) = page_ai::test_connection_for_scope(scope, organization_id, draft).await? else {
        return Ok((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "ok": false, "message": missing_message })),
        )
            .into_response());
    };
    Ok(Json(result)
        .into_response()
        .with_header("cache-control", "private, no-store"))
}

async fn run_models_response(
    scope: AiConfigScope,
    organization_id: Option<u64>,
    request: &Request,
    missing_message: &str,
) -> laravel::Result<Response> {
    let draft = parse_optional_probe_input(request).await?;
    match page_ai::list_models_for_scope(scope, organization_id, draft).await {
        Ok(Some(models)) => Ok(Json(json!({ "models": models }))
            .into_response()
            .with_header("cache-control", "private, no-store")),
        Ok(None) => Ok((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "message": missing_message })),
        )
            .into_response()),
        Err(err) => map_ai_error(err),
    }
}

pub async fn org_test(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    run_test_response(
        AiConfigScope::Organization,
        Some(org.id),
        &request,
        "Save an AI provider configuration before testing.",
    )
    .await
}

pub async fn org_models(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    run_models_response(
        AiConfigScope::Organization,
        Some(org.id),
        &request,
        "Configure an AI provider before fetching models.",
    )
    .await
}

pub async fn system_show(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    laravel::abort_unless(user.is_super_admin, 403)?;
    let summary = page_ai::get_config_summary(AiConfigScope::System, None).await?;
    Ok(Json(json!({ "aiConfig": summary }))
        .into_response()
        .with_header("cache-control", "private, no-store"))
}

pub async fn system_update(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    laravel::abort_unless(user.is_super_admin, 403)?;
    let form: UpdateAiProviderConfigInput = request.validate().await?;
    let summary = page_ai::upsert_config(&user, AiConfigScope::System, None, to_upsert_input(form)).await?;
    Ok(Json(json!({ "aiConfig": summary }))
        .into_response()
        .with_header("cache-control", "private, no-store"))
}

pub async fn system_test(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    laravel::abort_unless(user.is_super_admin, 403)?;
    run_test_response(
        AiConfigScope::System,
        None,
        &request,
        "Save a system AI provider configuration before testing.",
    )
    .await
}

pub async fn system_models(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    laravel::abort_unless(user.is_super_admin, 403)?;
    run_models_response(
        AiConfigScope::System,
        None,
        &request,
        "Configure a system AI provider before fetching models.",
    )
    .await
}
