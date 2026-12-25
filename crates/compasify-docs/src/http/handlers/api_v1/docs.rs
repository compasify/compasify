use std::collections::{HashMap, HashSet};

use compasify_approvals::resolver::preview_conflict;
use laravel::auth::Access;
use laravel::broadcast;
use laravel::http::{Created, Response};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, Valid, ValidRequest, Validate, invalid};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::events::{PageCommentChanged, PageCommented, PageMetadataUpdated};
use crate::http::guards;
use crate::http::handlers::page_approvals::{
    self, CancelApprovalInput, ChangeApproversInput, DecideApprovalInput, HandOverApprovalInput, StoreApprovalInput,
    VerifyPageInput,
};
use crate::http::handlers::page_exports::{self, ExportQuery};
use crate::http::handlers::page_imports::{self, PreviewDocsImportInput, StoreDocsImportInput};
use crate::http::handlers::page_labels::{self, LabelsQuery};
use crate::http::handlers::page_public_links::{self, StorePublicLinkInput};
use crate::http::handlers::page_spaces::{SpaceIndexQuery, StoreSpaceInput, UpdateSpaceInput};
use crate::http::handlers::pages::{
    self, build_import_link_context, comment_dto, comments_for, version_summary, versions_for, watchers_for,
};
use crate::models::{
    OrganizationMember, Page, PageAccess, PageApprovalStatus, PageComment, PageCommentPolicy, PageCommentReaction,
    PageContentType, PageImportBatch, PageLog, PageLogEntityType, PageMute, PagePolicy, PagePublicLink, PageSpace,
    PageSpacePolicy, PageTemplate, PageTemplatePolicy, PageVerificationStatus, PageVersion, PageVersionReason,
    PageViewSource, PageWatcher, Project, ProjectPolicy, User, space_requires_change_requests,
};
use crate::services::docs::{self, DuplicatePageOptions, NewSpacePage};
use crate::services::docs_spaces::{CreateSpaceParams, UpdateSpaceParams};
use crate::services::page_search::PageSearchService;
use crate::services::{
    docs_analytics, docs_approval_content, docs_cql, docs_diff, docs_governance, docs_markdown, docs_notifications,
    docs_permissions, docs_publishing, docs_spaces, docs_templates, tiptap,
};
use crate::support::provenance::{self, ActorType};
use compasify_core::services::org_context::ensure_user_has_organization;

#[laravel::query]
pub struct ApiDocsIndexQuery {
    #[default]
    pub archived: bool,
    pub space: Option<String>,
}

#[laravel::query]
pub struct ApiDocsSearchQuery {
    #[default]
    pub q: String,
    pub cql: Option<String>,
    pub space: Option<String>,
    pub label: Option<String>,
    pub status: Option<String>,
    pub verified: Option<String>,
    pub access: Option<String>,
    #[serde(rename = "type")]
    pub content_type: Option<String>,
    #[default = 10]
    #[validate(min_value(1), max_value(50))]
    pub limit: usize,
    #[default]
    pub archived: bool,
    pub project_id: Option<u64>,
}

#[laravel::query]
pub struct ApiTemplatesQuery {
    pub space: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStorePageInput {
    #[validate(max_length(500))]
    pub title: Option<String>,
    pub parent_id: Option<u64>,
    pub space_id: Option<u64>,
    #[validate(max_length(32))]
    pub space_key: Option<String>,
    #[validate(max_length(16))]
    pub content_type: Option<String>,
    pub template_id: Option<u64>,
    pub template_inputs: Option<HashMap<String, String>>,
    #[validate(max_length(64))]
    pub icon_emoji: Option<String>,
    #[validate(max_length(32))]
    pub cover_color: Option<String>,
    #[validate(max_length(16))]
    pub access: Option<String>,
    pub content_json: Option<Value>,
    pub content_markdown: Option<String>,
    pub content_html: Option<String>,
    pub content_text: Option<String>,
    pub properties: Option<Value>,
    pub agent_run_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiUpdatePageInput {
    #[validate(max_length(500))]
    pub title: Sometimes<String>,
    #[validate(max_length(64))]
    pub icon_emoji: Sometimes<Option<String>>,
    #[validate(max_length(32))]
    pub cover_color: Sometimes<Option<String>>,
    #[validate(max_length(16))]
    pub access: Sometimes<String>,
    pub content_json: Sometimes<Value>,
    pub content_markdown: Sometimes<String>,
    pub content_html: Sometimes<String>,
    pub content_text: Sometimes<String>,
    pub properties: Sometimes<Value>,
    pub expected_version: Option<i32>,
    pub agent_run_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStorePageCommentInput {
    pub body_json: Option<Value>,
    pub body_markdown: Option<String>,
    pub body_text: Option<String>,
    pub parent_comment_id: Option<u64>,
    #[validate(max_length(120))]
    pub anchor_id: Option<String>,
    #[validate(max_length(1000))]
    pub anchor_quote: Option<String>,
    pub agent_run_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiUpdatePageCommentInput {
    pub body_json: Option<Value>,
    pub body_text: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiConvertPageToIssueInput {
    pub project_id: u64,
    pub issue_type_id: Option<u64>,
    pub priority_id: Option<u64>,
    #[validate(required, max_length(255))]
    pub summary: String,
    pub description_json: Option<Value>,
    pub description: Option<String>,
    pub assignee_id: Option<u64>,
}

pub fn parse_access(raw: &str) -> laravel::Result<PageAccess> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "public" => Ok(PageAccess::Public),
        "private" => Ok(PageAccess::Private),
        _ => invalid!(access => "Access must be public or private."),
    }
}

pub async fn enforce_agent_docs_write(
    user: &User,
    organization_id: u64,
    project_id: Option<u64>,
    body_run_id: Option<u64>,
    request: &Request,
) -> laravel::Result<()> {
    crate::host::current()
        .enforce_agent_docs_write(user, organization_id, project_id, body_run_id, request)
        .await
}

async fn normalize_comment_body(
    organization_id: u64,
    body_json: Option<Value>,
    body_markdown: Option<String>,
    body_text: Option<String>,
) -> laravel::Result<(Value, String)> {
    let provided = [
        body_json.is_some(),
        body_markdown.as_deref().is_some_and(|s| !s.trim().is_empty()),
        body_text.as_deref().is_some_and(|s| !s.trim().is_empty()),
    ]
    .into_iter()
    .filter(|b| *b)
    .count();
    if provided > 1 {
        invalid!(body_json => "Provide only one of body_json, body_markdown, or body_text.");
    }
    match (body_json, body_markdown, body_text) {
        (Some(doc), _, _) => {
            let doc = tiptap::sanitize_doc_for_page(&doc);
            let text = tiptap::extract_text(&doc);
            if text.trim().is_empty() {
                invalid!(body_json => "Comment cannot be empty.");
            }
            Ok((doc, text))
        }
        (None, Some(markdown), _) if !markdown.trim().is_empty() => {
            let ctx = build_import_link_context(organization_id).await?;
            let parsed = tiptap::markdown_to_doc(&markdown, &ctx);
            let doc = tiptap::sanitize_doc_for_page(&parsed.doc);
            let text = tiptap::extract_text(&doc);
            if text.trim().is_empty() {
                invalid!(body_markdown => "Comment cannot be empty.");
            }
            Ok((doc, text))
        }
        (None, _, Some(text)) if !text.trim().is_empty() => {
            let trimmed = text.trim().to_owned();
            Ok((tiptap::plain_text_to_doc(&trimmed), trimmed))
        }
        _ => invalid!(body_json => "Comment cannot be empty."),
    }
}

fn parse_content_type(raw: Option<&str>) -> laravel::Result<PageContentType> {
    match raw.unwrap_or("page").trim() {
        "page" => Ok(PageContentType::Page),
        "blog_post" => Ok(PageContentType::BlogPost),
        _ => invalid!(content_type => "Content type must be page or blog_post."),
    }
}

fn sometimes_opt<T>(val: Sometimes<T>) -> Option<T> {
    match val {
        Sometimes::Present(v) => Some(v),
        Sometimes::Missing => None,
    }
}

pub async fn ensure_api_page_token_scope(page: &Page, request: &Request) -> laravel::Result<()> {
    if let Some(allowed) = guards::token_allowed_project_ids(request) {
        let project_id = page.project_id().await?;
        if project_id.is_none_or(|pid| !allowed.contains(&pid)) {
            return Err(laravel::abort_with(403, "API token is not authorized for this page."));
        }
    }
    Ok(())
}

pub fn redact_guest_email_fields(dto: &mut Value) {
    for key in ["owner", "verified_by"] {
        if let Some(obj) = dto.get_mut(key).and_then(Value::as_object_mut) {
            obj.remove("email");
        }
    }
}

pub async fn build_redacted_page_dto(page: &Page, user: &User, project: Option<&Project>) -> laravel::Result<Value> {
    let mut dto = docs::page_dto(page, user, project).await?;
    let is_guest = PagePolicy::membership(user, page.organization_id)
        .await?
        .is_some_and(|m| m.role.is_guest());
    if is_guest {
        redact_guest_email_fields(&mut dto);
    }
    Ok(dto)
}

pub async fn workspace_index(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<ApiDocsIndexQuery>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    if guards::token_allowed_project_ids(&request).is_some() {
        return Err(laravel::abort_with(
            403,
            "Project-scoped API tokens cannot access workspace-level docs.",
        ));
    }
    let org = ensure_user_has_organization(&mut user).await?;
    let is_guest = PagePolicy::membership(&user, org.id)
        .await?
        .is_some_and(|m| m.role.is_guest());

    let space = if let Some(sp_param) = query.space.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        docs_spaces::resolve_space(org.id, sp_param).await?.or_abort(404)?
    } else if is_guest {
        let visible = docs_spaces::list_visible_spaces(&user, org.id, false).await?;
        match visible.into_iter().next() {
            Some(sp) => sp,
            None => {
                return Err(laravel::abort_with(403, "You do not have access to any docs spaces."));
            }
        }
    } else {
        docs_spaces::ensure_default_workspace_space(org.id, user.id).await?
    };

    user.authorize(PageSpacePolicy::view, &space).await?;
    let project = match space.project_id {
        Some(pid) => Project::find(pid).await?,
        None => None,
    };
    let pages = docs::tree_items_in_space(&user, &space, query.archived).await?;
    Ok(Json(json!({
        "scope": "workspace",
        "space": docs_spaces::space_dto(&space, project.as_ref()),
        "pages": pages,
    })))
}

pub async fn workspace_store(
    Authenticated(mut user): Authenticated<User>,
    request: Request,
) -> laravel::Result<Created<Value>> {
    if user.is_agent() {
        return Err(laravel::abort_with(403, "Agent accounts can only modify project docs."));
    }
    if guards::token_allowed_project_ids(&request).is_some() {
        return Err(laravel::abort_with(
            403,
            "Project-scoped API tokens cannot create workspace-level docs.",
        ));
    }
    let form: ApiStorePageInput = request.validate().await?;
    let org = ensure_user_has_organization(&mut user).await?;

    let space = if let Some(space_id) = form.space_id {
        let Some(sp) =
            PageSpace::first_where(PageSpace::id.eq(space_id) & PageSpace::organization_id.eq(org.id)).await?
        else {
            return Err(laravel::abort(404));
        };
        sp
    } else if let Some(space_key) = form.space_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        docs_spaces::resolve_space(org.id, space_key).await?.or_abort(404)?
    } else {
        docs_spaces::ensure_default_workspace_space(org.id, user.id).await?
    };

    user.authorize(PageSpacePolicy::view, &space).await?;
    if !docs_permissions::can_create_in_space(&user, &space, form.parent_id).await? {
        return Err(laravel::abort_with(
            403,
            "You do not have permission to create pages in this space.",
        ));
    }

    let project = match space.project_id {
        Some(pid) => Project::find(pid).await?,
        None => None,
    };
    let page = create_page_from_api(&user, org.id, &space, project.as_ref(), form).await?;
    let dto = build_redacted_page_dto(&page, &user, project.as_ref()).await?;
    Ok(Created(dto))
}

pub async fn project_index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<ApiDocsIndexQuery>,
) -> laravel::Result<Json<Value>> {
    let space = docs_spaces::ensure_project_space(&project, user.id).await?;
    user.authorize(PageSpacePolicy::view, &space).await?;
    let pages = docs::tree_items_in_space(&user, &space, query.archived).await?;
    Ok(Json(json!({
        "scope": "project",
        "project_id": project.id,
        "space": docs_spaces::space_dto(&space, Some(&project)),
        "pages": pages,
    })))
}

pub async fn project_store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<ApiStorePageInput>,
) -> laravel::Result<Created<Value>> {
    let (form, request) = input.into_parts();
    enforce_agent_docs_write(
        &user,
        project.organization_id,
        Some(project.id),
        form.agent_run_id,
        &request,
    )
    .await?;
    let space = docs_spaces::ensure_project_space(&project, user.id).await?;
    user.authorize(PageSpacePolicy::view, &space).await?;
    if !docs_permissions::can_create_in_space(&user, &space, form.parent_id).await? {
        return Err(laravel::abort_with(
            403,
            "You do not have permission to create docs in this project.",
        ));
    }
    let page = create_page_from_api(&user, project.organization_id, &space, Some(&project), form).await?;
    let dto = build_redacted_page_dto(&page, &user, Some(&project)).await?;
    Ok(Created(dto))
}

async fn create_page_from_api(
    user: &User,
    organization_id: u64,
    space: &PageSpace,
    project: Option<&Project>,
    form: ApiStorePageInput,
) -> laravel::Result<Page> {
    let provided_formats = [
        form.content_json.is_some(),
        form.content_markdown.is_some(),
        form.content_html.is_some(),
        form.content_text.is_some(),
    ]
    .into_iter()
    .filter(|b| *b)
    .count();
    if provided_formats > 1 {
        invalid!(content_json => "Provide only one of content_json, content_markdown, content_html, or content_text.");
    }

    let content_type = parse_content_type(form.content_type.as_deref())?;
    let access = parse_access(form.access.as_deref().unwrap_or("public"))?;
    if let Some(parent_id) = form.parent_id {
        let parent = Page::find(parent_id).await?.or_abort(422)?;
        if PagePolicy::view(user, &parent).await? != Access::allow() {
            invalid!(parent_id => "The selected parent page does not exist.");
        }
    }

    let explicit_properties = match form.properties {
        Some(raw) => match tiptap::sanitize_page_properties(&raw) {
            Ok(val) => Some(val),
            Err(msg) => invalid!(properties => msg),
        },
        None => None,
    };

    let mut title = form.title.filter(|t| !t.trim().is_empty());
    let mut icon_emoji = form.icon_emoji.filter(|s| !s.trim().is_empty());
    let mut cover_color = form.cover_color.filter(|s| !s.trim().is_empty());
    let mut frontmatter_properties: Option<Value> = None;
    let mut content_json = if let Some(doc) = form.content_json {
        Some(doc)
    } else if let Some(markdown) = form.content_markdown {
        let ctx = build_import_link_context(organization_id).await?;
        let parsed = tiptap::markdown_to_doc(&markdown, &ctx);
        if title.is_none() {
            title = parsed.inferred_title;
        }
        let fm_props = parsed.frontmatter.to_properties_value();
        if fm_props.as_object().is_some_and(|m| !m.is_empty()) {
            frontmatter_properties = Some(fm_props);
        }
        Some(parsed.doc)
    } else if let Some(html) = form.content_html {
        let ctx = build_import_link_context(organization_id).await?;
        let parsed = tiptap::html_to_doc(&html, &ctx);
        if title.is_none() {
            title = parsed.inferred_title;
        }
        Some(parsed.doc)
    } else if let Some(text) = form.content_text.filter(|t| !t.trim().is_empty()) {
        Some(tiptap::plain_text_to_doc(&text))
    } else {
        None
    };

    if let Some(template_id) = form.template_id {
        let template = PageTemplate::find(template_id).await?.or_abort(404)?;
        user.authorize(PageTemplatePolicy::view, &template).await?;
        if template.organization_id.is_some_and(|oid| oid != organization_id) {
            return Err(laravel::abort(404));
        }
        let resolver = docs_templates::TemplateVariableResolver::new(user, Some(space), project, form.template_inputs);
        let resolved_tpl_title = resolver.resolve_title(&template.name);
        title = title.map(|t| resolver.resolve_title(&t)).or(Some(resolved_tpl_title));
        icon_emoji = icon_emoji.or(template.icon_emoji.clone());
        cover_color = cover_color.or(template.cover_color.clone());
        content_json = content_json.or_else(|| Some(resolver.resolve_doc(&template.content_json)));
    }

    let mut page = docs::create_page_in_space(
        user,
        NewSpacePage {
            organization_id,
            space,
            project,
            parent_id: form.parent_id,
            title: title.unwrap_or_default(),
            icon_emoji,
            cover_color,
            access,
            content_type,
            content_json,
            external: None,
        },
    )
    .await?;

    if let Some(properties) = explicit_properties.or(frontmatter_properties) {
        update!(page { properties }).await?;
    }

    Ok(page)
}

pub async fn search(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<ApiDocsSearchQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let allowed_projects = guards::token_allowed_project_ids(&request).map(|ids| ids.to_vec());

    let mut hits = if let Some(raw_cql) = query.cql.as_deref() {
        let trimmed = raw_cql.trim();
        if trimmed.is_empty() {
            return Ok((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({
                    "cql_error": {
                        "message": "CQL query cannot be empty.",
                        "position": 0,
                    }
                })),
            )
                .into_response());
        }
        match docs_cql::search(&user, org.id, trimmed, query.limit * 2, query.archived).await {
            Ok(results) => results,
            Err(docs_cql::CqlExecError::Cql(err)) => {
                return Ok((StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "cql_error": err }))).into_response());
            }
            Err(docs_cql::CqlExecError::Framework(err)) => return Err(err),
        }
    } else {
        let structured = docs_cql::StructuredSearchFilter {
            q: Some(query.q.clone()),
            space: query.space,
            label: query.label,
            author: None,
            updated_after: None,
            status: query.status,
            verified: query.verified,
            access: query.access,
            content_type: query.content_type,
        };
        if structured.has_filters() {
            match docs_cql::search_structured(&user, org.id, &structured, query.limit * 2, query.archived).await {
                Ok(results) => results,
                Err(docs_cql::CqlExecError::Cql(err)) => {
                    return Ok((StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "cql_error": err }))).into_response());
                }
                Err(docs_cql::CqlExecError::Framework(err)) => return Err(err),
            }
        } else {
            PageSearchService::search(&user, org.id, &query.q, query.limit * 2, query.archived).await?
        }
    };

    if let Some(allowed) = allowed_projects {
        hits.retain(|hit| hit.project_id.is_some_and(|pid| allowed.contains(&pid)));
    }
    if let Some(pid) = query.project_id {
        hits.retain(|hit| hit.project_id == Some(pid));
    }
    hits.truncate(query.limit);
    Ok(Json(json!({ "pages": hits })).into_response())
}

pub async fn import_preview_workspace(auth: Authenticated<User>, request: Request) -> laravel::Result<Response> {
    page_imports::api_preview_workspace(auth, request).await
}

pub async fn import_preview_project(
    auth: Authenticated<User>,
    project: Project,
    input: ValidRequest<PreviewDocsImportInput>,
) -> laravel::Result<Response> {
    page_imports::api_preview_project(auth, project, input).await
}

pub async fn import_workspace(auth: Authenticated<User>, request: Request) -> laravel::Result<Response> {
    page_imports::api_store_workspace(auth, request).await
}

pub async fn import_project(
    auth: Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreDocsImportInput>,
) -> laravel::Result<Response> {
    page_imports::api_store_project(auth, project, input).await
}

pub async fn import_show(
    Authenticated(user): Authenticated<User>,
    page_import_batch: PageImportBatch,
    request: Request,
) -> laravel::Result<Response> {
    if let Some(allowed) = guards::token_allowed_project_ids(&request)
        && page_import_batch.project_id.is_none_or(|pid| !allowed.contains(&pid))
    {
        return Err(laravel::abort_with(
            403,
            "API token is not authorized for this import batch.",
        ));
    }
    page_imports::api_show(Authenticated(user), page_import_batch).await
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    Params(raw_page): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let (id_str, md_suffix) = match raw_page.strip_suffix(".md") {
        Some(s) => (s, true),
        None => (raw_page.as_str(), false),
    };
    let Ok(page_id) = id_str.parse::<u64>() else {
        return Err(laravel::abort(404));
    };
    let page = Page::find(page_id).await?.or_abort(404)?;
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;
    ensure_api_page_token_scope(&page, &request).await?;
    let wants_md = docs_markdown::wants_markdown(&request, md_suffix);
    let project = page.project().await?;
    if user.is_agent() {
        // A document scope must not expand linked issues or workspace backlinks.
        let project = project.or_abort(404)?;
        user.authorize(ProjectPolicy::browse, &project).await?;
        if wants_md {
            let space = page.resolve_space().await?;
            let md = docs_markdown::render_api_page_markdown(&page, &user, space.as_ref(), false).await?;
            return Ok(docs_markdown::markdown_response(md));
        }
        return Ok(Json(json!({
            "id": page.id, "project_id": project.id, "title": page.title, "content_json": tiptap::agent_document(&page.content_json),
            "content_version": page.content_version, "updated_at": page.updated_at,
        }))
        .into_response());
    }

    let viewer_key = docs_analytics::viewer_key_for_request(Some(&user), &request);
    if let Err(err) = docs_analytics::record_page_view(&page, Some(&user), PageViewSource::Api, &viewer_key).await {
        tracing::warn!("Failed to record API page view for page {}: {err}", page.id);
    }

    let is_guest = PagePolicy::membership(&user, page.organization_id)
        .await?
        .is_some_and(|m| m.role.is_guest());

    if wants_md {
        let space = page.resolve_space().await?;
        let md = docs_markdown::render_api_page_markdown(&page, &user, space.as_ref(), is_guest).await?;
        return Ok(docs_markdown::markdown_response(md));
    }

    let mut dto = docs::page_dto(&page, &user, project.as_ref()).await?;
    if is_guest {
        redact_guest_email_fields(&mut dto);
    }
    dto["issue_previews"] = json!(docs::issue_previews(&user, &page).await?);
    dto["links"] = docs::page_links(&user, &page).await?;
    Ok(Json(dto)
        .into_response()
        .with_header(laravel::http::header::VARY, "Accept"))
}

pub async fn update_page(
    Authenticated(user): Authenticated<User>,
    mut page: Page,
    input: ValidRequest<ApiUpdatePageInput>,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    let (form, request) = input.into_parts();
    enforce_agent_docs_write(
        &user,
        page.organization_id,
        page.project_id().await?,
        form.agent_run_id,
        &request,
    )
    .await?;
    user.authorize(PagePolicy::update, &page).await?;

    let provided_formats = [
        matches!(form.content_json, Sometimes::Present(_)),
        matches!(form.content_markdown, Sometimes::Present(_)),
        matches!(form.content_html, Sometimes::Present(_)),
        matches!(form.content_text, Sometimes::Present(_)),
    ]
    .into_iter()
    .filter(|b| *b)
    .count();
    if provided_formats > 1 {
        invalid!(content_json => "Provide only one of content_json, content_markdown, content_html, or content_text.");
    }

    let mut frontmatter_properties: Option<Value> = None;
    let content_doc = match (
        form.content_json,
        form.content_markdown,
        form.content_html,
        form.content_text,
    ) {
        (Sometimes::Present(doc), _, _, _) => Some(doc),
        (_, Sometimes::Present(markdown), _, _) => {
            let ctx = build_import_link_context(page.organization_id).await?;
            let parsed = tiptap::markdown_to_doc(&markdown, &ctx);
            let fm_props = parsed.frontmatter.to_properties_value();
            if fm_props.as_object().is_some_and(|m| !m.is_empty()) {
                frontmatter_properties = Some(fm_props);
            }
            Some(parsed.doc)
        }
        (_, _, Sometimes::Present(html), _) => {
            let ctx = build_import_link_context(page.organization_id).await?;
            Some(tiptap::html_to_doc(&html, &ctx).doc)
        }
        (_, _, _, Sometimes::Present(text)) => Some(tiptap::plain_text_to_doc(&text)),
        _ => None,
    };

    let explicit_properties = match form.properties {
        Sometimes::Present(raw) => match tiptap::sanitize_page_properties(&raw) {
            Ok(val) => Some(val),
            Err(msg) => invalid!(properties => msg),
        },
        Sometimes::Missing => None,
    };

    let next_access = match form.access {
        Sometimes::Present(access_raw) => {
            user.authorize(PagePolicy::manage_access, &page).await?;
            Some(parse_access(&access_raw)?)
        }
        Sometimes::Missing => None,
    };

    if content_doc.is_some() || user.is_agent() {
        let space = page.resolve_space().await?;
        let protected_governance = page.approval_status == PageApprovalStatus::Approved
            || page.verification_status == PageVerificationStatus::Verified;
        if space.as_ref().is_some_and(space_requires_change_requests) || (user.is_agent() && protected_governance) {
            return Ok((
                StatusCode::CONFLICT,
                Json(crate::services::docs::ContentSaveError::ChangeRequestRequired {
                    change_request_required: true,
                    message: "Direct edits are disabled; use a Change Request.".to_owned(),
                }),
            )
                .into_response());
        }
    }
    if content_doc.is_some() {
        if let Some(expected_version) = form.expected_version
            && expected_version != page.content_version
        {
            let updated_by = match page.updated_by_id {
                Some(uid) => User::find(uid).await?.map(|u| u.name),
                None => None,
            };
            return Ok((
                StatusCode::CONFLICT,
                Json(crate::services::docs::ContentSaveError::Conflict(
                    crate::services::docs::ContentConflict {
                        conflict: true,
                        current_version: page.content_version,
                        current_title: page.title.clone(),
                        current_content_json: page.content_json.clone(),
                        updated_by,
                        updated_at: page.updated_at,
                    },
                )),
            )
                .into_response());
        }
    }

    let prov = provenance::current();
    let actor_type = if user.is_agent() {
        ActorType::Agent
    } else {
        prov.actor_type
    };
    let corr = prov.correlation_id.clone();

    if let Some(doc) = content_doc {
        let expected_version = form.expected_version.unwrap_or(page.content_version);
        let next_title = match form.title {
            Sometimes::Present(t) => Some(t),
            Sometimes::Missing => None,
        };
        match provenance::with_provenance(actor_type, Some(corr.clone()), prov.origin_rule_id, async {
            docs::save_content(&page, &user, next_title, &doc, expected_version).await
        })
        .await?
        {
            Ok(updated) => {
                page = updated;
            }
            Err(conflict) => {
                return Ok((StatusCode::CONFLICT, Json(conflict)).into_response());
            }
        }
    } else if let Sometimes::Present(title) = form.title {
        let prev_title = page.title.clone();
        let title = docs::normalize_title(&title);
        let slug = docs::slugify(&title);
        provenance::with_provenance(actor_type, Some(corr.clone()), prov.origin_rule_id, async {
            update!(page {
                title: &title,
                slug: &slug,
                last_actor_type: actor_type,
                last_correlation_id: Some(corr.as_str()),
                updated_by_id: Some(user.id),
            })
            .await?;
            if prev_title != page.title {
                if user.is_agent() {
                    docs::snapshot(&page, user.id, PageVersionReason::Auto).await?;
                }
                docs::on_page_content_or_title_changed(&mut page, user.id).await?;
                docs::dispatch_page_updated_event(&page, user.id, vec!["title".to_owned()]).await;
            }
            Ok::<_, laravel::Error>(())
        })
        .await?;
    }

    if let Some(access) = next_access {
        update!(page {
            access,
            last_actor_type: actor_type,
            last_correlation_id: Some(corr.as_str()),
            updated_by_id: Some(user.id),
        })
        .await?;
    }

    if let Sometimes::Present(icon) = form.icon_emoji {
        update!(page {
            icon_emoji: icon.filter(|i| !i.trim().is_empty()),
            last_actor_type: actor_type,
            last_correlation_id: Some(corr.as_str()),
            updated_by_id: Some(user.id),
        })
        .await?;
    }

    if let Sometimes::Present(cover) = form.cover_color {
        update!(page {
            cover_color: cover.filter(|c| !c.trim().is_empty()),
            last_actor_type: actor_type,
            last_correlation_id: Some(corr.as_str()),
            updated_by_id: Some(user.id),
        })
        .await?;
    }

    if let Some(mut properties) = explicit_properties.or(frontmatter_properties) {
        docs::keep_page_type_properties(&page, &mut properties);
        let changes_content = docs_approval_content::keeps_content_elsewhere(page.content_type);
        update!(page {
            properties,
            last_actor_type: actor_type,
            last_correlation_id: Some(corr.as_str()),
            updated_by_id: Some(user.id),
        })
        .await?;
        if changes_content {
            docs::on_page_content_or_title_changed(&mut page, user.id).await?;
        }
    }

    let _ = broadcast::event(PageMetadataUpdated {
        page_id: page.id,
        actor_id: user.id,
        change: "api_update".to_owned(),
        is_locked: page.is_locked,
        access: page.access.as_str().to_owned(),
        archived: page.archived_at.is_some(),
        view_props: page.view_props.clone(),
    })
    .to_others()
    .await;

    let project = page.project().await?;
    let dto = build_redacted_page_dto(&page, &user, project.as_ref()).await?;
    Ok(Json(dto).into_response())
}

pub async fn destroy(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::delete, &page).await?;
    let id = page.id;
    docs::soft_delete_by(&page, Some(user.id)).await?;
    Ok(Json(json!({ "deleted": true, "trashed": true, "id": id })))
}

pub async fn versions_index(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;
    Ok(Json(json!({ "versions": versions_for(&page).await? })))
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStoreVersionInput {
    pub version_name: Option<String>,
    pub version_note: Option<String>,
}

fn normalize_version_name(raw: Option<String>) -> laravel::Result<Option<String>> {
    let Some(val) = raw else {
        return Ok(None);
    };
    let trimmed = val.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > 160 {
        invalid!(version_name => "Version name must be 160 characters or fewer.");
    }
    Ok(Some(trimmed.to_owned()))
}

fn normalize_version_note(raw: Option<String>) -> laravel::Result<Option<String>> {
    let Some(val) = raw else {
        return Ok(None);
    };
    let trimmed = val.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > 2000 {
        invalid!(version_note => "Version note must be 2000 characters or fewer.");
    }
    Ok(Some(trimmed.to_owned()))
}

pub async fn versions_store(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::update, &page).await?;

    let (version_name, version_note) = if request.content().is_some_and(|b| !b.trim_ascii().is_empty()) {
        let form: ApiStoreVersionInput = request.validate().await?;
        (
            normalize_version_name(form.version_name)?,
            normalize_version_note(form.version_note)?,
        )
    } else {
        (None, None)
    };

    let published = docs_publishing::publish(page.id, &user, version_name.as_deref(), version_note.as_deref()).await;
    let mut version = match published {
        Ok(version) => version,
        Err(error) => return docs_publishing::approval_required_response(error),
    };
    version.load(PageVersion::author).await?;
    docs::dispatch_page_published_event(&page, user.id, version.version_number).await;
    Ok(Created(json!({ "version": version_summary(&version) })).into_response())
}

pub async fn versions_show(
    Authenticated(user): Authenticated<User>,
    page: Page,
    mut page_version: PageVersion,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() || page_version.page_id != page.id {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;
    docs_approval_content::ensure_version_readable(&user, &page, &page_version).await?;
    page_version.load(PageVersion::author).await?;
    let mut payload = version_summary(&page_version);
    let content =
        crate::http::handlers::page_synced_blocks::redact_synced_blocks_for_viewer(&user, &page_version.content_json)
            .await?;
    payload["content_html"] = if content == page_version.content_json {
        json!(page_version.content_html)
    } else {
        json!(tiptap::to_clean_html(
            "",
            &content,
            true,
            &std::collections::HashMap::new()
        ))
    };
    payload["content_json"] = content;
    Ok(Json(payload))
}

pub async fn versions_restore(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_version: PageVersion,
) -> laravel::Result<Response> {
    if page.is_deleted() || page_version.page_id != page.id {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::update, &page).await?;
    let restored = match docs::restore_version(&page, &page_version, &user).await? {
        Ok(page) => page,
        Err(err) => return Ok((StatusCode::CONFLICT, Json(err)).into_response()),
    };
    Ok(Json(json!({
        "id": restored.id,
        "title": restored.title,
        "content_version": restored.content_version,
        "content_json": restored.content_json,
        "updated_at": restored.updated_at,
        "restored_from": page_version.version_number,
    }))
    .into_response())
}

pub async fn comments_index(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;
    Ok(Json(json!({ "comments": comments_for(&page, &user).await? })))
}

pub async fn comments_store(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<ApiStorePageCommentInput>,
) -> laravel::Result<Created<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    let (form, request) = input.into_parts();
    enforce_agent_docs_write(
        &user,
        page.organization_id,
        page.project_id().await?,
        form.agent_run_id,
        &request,
    )
    .await?;
    user.authorize(PageCommentPolicy::create, &page).await?;
    let (body_json, body_text) =
        normalize_comment_body(page.organization_id, form.body_json, form.body_markdown, form.body_text).await?;

    let mut anchor_id = form.anchor_id.filter(|a| !a.trim().is_empty());
    let mut anchor_quote = form.anchor_quote.filter(|q| !q.trim().is_empty());
    if let Some(parent_id) = form.parent_comment_id {
        let Some(parent) =
            PageComment::first_where(PageComment::id.eq(parent_id) & PageComment::page_id.eq(page.id)).await?
        else {
            invalid!(parent_comment_id => "The selected parent comment does not exist.");
        };
        anchor_id = parent.anchor_id.clone();
        anchor_quote = None;
    }

    let prov = provenance::current();
    let actor_type = if user.is_agent() {
        ActorType::Agent
    } else {
        prov.actor_type
    };
    let mut comment = create!(PageComment {
        organization_id: page.organization_id,
        page_id: page.id,
        author_id: user.id,
        parent_comment_id: form.parent_comment_id,
        anchor_id: anchor_id.as_deref(),
        anchor_quote: anchor_quote.as_deref(),
        body_json: body_json.clone(),
        body_text: &body_text,
        actor_type,
        correlation_id: Some(prov.correlation_id.as_str()),
    })
    .await?;

    let mentions = tiptap::extract_mentions(&body_json);
    let (mentioned_user_ids, _) = crate::host::current()
        .resolve_mentioned_targets(page.organization_id, &mentions)
        .await?;
    let excerpt: String = body_text.chars().take(180).collect();
    docs_notifications::dispatch_page_mentions(&page, &user, &mentioned_user_ids, &excerpt).await?;
    docs_notifications::dispatch_page_commented(&page, &user, &excerpt, &mentioned_user_ids).await?;

    let depth = laravel::context::get::<u8>("automation.depth").unwrap_or(if actor_type == ActorType::Automation {
        1
    } else {
        0
    });
    let project_id = page.project_id().await?;
    if let Err(err) = (PageCommented {
        page_id: page.id,
        comment_id: comment.id,
        organization_id: page.organization_id,
        space_id: page.space_id.unwrap_or(0),
        project_id,
        title: page.title.clone(),
        slug: page.slug.clone(),
        actor_id: user.id,
        actor_type,
        correlation_id: Some(prov.correlation_id),
        origin_rule_id: prov.origin_rule_id,
        automation_depth: depth,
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
    let reactions = PageCommentReaction::query()
        .filter(PageCommentReaction::page_comment_id.eq(comment.id))
        .get()
        .await?;
    Ok(Created(comment_dto(&comment, &reactions, user.id)))
}

pub async fn comments_update(
    Authenticated(user): Authenticated<User>,
    page: Page,
    mut page_comment: PageComment,
    Valid(form): Valid<ApiUpdatePageCommentInput>,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() || page_comment.page_id != page.id {
        return Err(laravel::abort(404));
    }
    user.authorize(PageCommentPolicy::update, &page_comment).await?;
    let prev_body_json = page_comment.body_json.clone();
    let (body_json, body_text) =
        normalize_comment_body(page.organization_id, form.body_json, None, form.body_text).await?;
    update!(page_comment {
        body_json: body_json.clone(),
        body_text: &body_text,
        edited_at: Some(laravel::now()),
    })
    .await?;

    let prev_mentions = tiptap::extract_mentions(&prev_body_json);
    let new_mentions = tiptap::extract_mentions(&body_json);
    let (prev_user_ids, _) = crate::host::current()
        .resolve_mentioned_targets(page.organization_id, &prev_mentions)
        .await?;
    let (new_user_ids, _) = crate::host::current()
        .resolve_mentioned_targets(page.organization_id, &new_mentions)
        .await?;
    let prev_set: HashSet<u64> = prev_user_ids.into_iter().collect();
    let delta_user_ids: Vec<u64> = new_user_ids.into_iter().filter(|uid| !prev_set.contains(uid)).collect();
    if !delta_user_ids.is_empty() {
        let excerpt: String = body_text.chars().take(180).collect();
        docs_notifications::dispatch_page_mentions(&page, &user, &delta_user_ids, &excerpt).await?;
    }

    let _ = broadcast::event(PageCommentChanged {
        page_id: page.id,
        comment_id: page_comment.id,
        actor_id: user.id,
        action: "updated".to_owned(),
        anchor_id: page_comment.anchor_id.clone(),
    })
    .to_others()
    .await;

    page_comment.load(PageComment::author).await?;
    let reactions = PageCommentReaction::query()
        .filter(PageCommentReaction::page_comment_id.eq(page_comment.id))
        .get()
        .await?;
    Ok(Json(comment_dto(&page_comment, &reactions, user.id)))
}

pub async fn comments_destroy(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_comment: PageComment,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() || page_comment.page_id != page.id {
        return Err(laravel::abort(404));
    }
    user.authorize(PageCommentPolicy::delete, &page_comment).await?;
    let id = page_comment.id;
    page_comment.delete().await?;
    Ok(Json(json!({ "deleted": true, "id": id })))
}

pub async fn links_index(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;
    Ok(Json(docs::page_links(&user, &page).await?))
}

pub async fn convert_to_issue(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Valid(form): Valid<ApiConvertPageToIssueInput>,
) -> laravel::Result<Created<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::update, &page).await?;

    let project = Project::find(form.project_id).await?.or_abort(422)?;
    if project.organization_id != page.organization_id {
        invalid!(project_id => "The selected project does not exist.");
    }
    user.authorize(ProjectPolicy::create_issues, &project).await?;

    let summary: String = form.summary.trim().chars().take(255).collect();
    if summary.is_empty() {
        invalid!(summary => "Summary is required.");
    }

    let description_json = match (form.description_json, form.description) {
        (Some(doc), _) => Some(doc),
        (None, Some(text)) if !text.trim().is_empty() => Some(tiptap::plain_text_to_doc(&text)),
        _ => None,
    };

    let issue = crate::host::current()
        .create_issue_from_doc(crate::host::CreateIssueFromDocRequest {
            project,
            reporter: user.clone(),
            issue_type_id: form.issue_type_id,
            priority_id: form.priority_id,
            summary,
            description_json,
            assignee_id: form.assignee_id,
        })
        .await?;

    let already_logged = PageLog::query()
        .filter(PageLog::page_id.eq(page.id) & PageLog::target_issue_id.eq(issue.id))
        .exists()
        .await?;
    if !already_logged {
        create!(PageLog {
            organization_id: page.organization_id,
            page_id: page.id,
            entity_type: PageLogEntityType::Issue,
            entity_identifier: Some(issue.key.as_str()),
            entity_id: Some(issue.id),
            target_issue_id: Some(issue.id),
            created_by_id: Some(user.id),
            created_at: laravel::now(),
        })
        .await?;
    }

    let issue_id = issue.id;
    let key = issue.key.clone();
    let preview = crate::host::current()
        .issue_preview(&user, issue.id)
        .await?
        .unwrap_or_else(|| json!({ "id": issue_id, "key": key, "restricted": true }));
    Ok(Created(json!({
        "issue": preview,
        "issue_id": issue_id,
        "issue_key": key,
    })))
}

#[laravel::query]
pub struct ApiVersionDiffQuery {
    pub from: Option<u64>,
    pub to: Option<u64>,
}

#[derive(Default, Deserialize, Validate)]
pub struct ApiDuplicatePageInput {
    pub include_subpages: Option<bool>,
    pub parent_id: Option<u64>,
    pub title: Option<String>,
}

#[derive(Default, Deserialize, Validate)]
pub struct ApiWatcherStoreInput {
    pub user_id: Option<u64>,
    pub include_subpages: Option<bool>,
}

#[derive(Default, Deserialize, Validate)]
pub struct ApiWatcherDestroyBody {
    pub user_id: Option<u64>,
}

#[laravel::query]
pub struct ApiWatcherDestroyQuery {
    pub user_id: Option<u64>,
}

pub async fn versions_diff(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Query(query): Query<ApiVersionDiffQuery>,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;
    let Some(from_id) = query.from else {
        invalid!(from => "Both 'from' and 'to' version IDs are required.");
    };
    let Some(to_id) = query.to else {
        invalid!(to => "Both 'from' and 'to' version IDs are required.");
    };

    let mut from_version = PageVersion::find(from_id).await?.or_abort(404)?;
    let mut to_version = PageVersion::find(to_id).await?.or_abort(404)?;
    if from_version.page_id != page.id || to_version.page_id != page.id {
        return Err(laravel::abort(404));
    }
    for version in [&from_version, &to_version] {
        docs_approval_content::ensure_version_readable(&user, &page, version).await?;
    }

    from_version.load(PageVersion::author).await?;
    to_version.load(PageVersion::author).await?;

    for version in [&mut from_version, &mut to_version] {
        version.content_json =
            crate::http::handlers::page_synced_blocks::redact_synced_blocks_for_viewer(&user, &version.content_json)
                .await?;
    }
    let (from_doc, to_doc) = if user.is_agent() {
        (
            tiptap::agent_document(&from_version.content_json),
            tiptap::agent_document(&to_version.content_json),
        )
    } else {
        (from_version.content_json.clone(), to_version.content_json.clone())
    };
    let result = docs_diff::diff_documents(&from_version.title, &from_doc, &to_version.title, &to_doc);
    let mut from_summary = version_summary(&from_version);
    let mut to_summary = version_summary(&to_version);
    if user.is_agent() {
        for summary in [&mut from_summary, &mut to_summary] {
            if let Some(author) = summary.get_mut("author").and_then(Value::as_object_mut) {
                author.remove("email");
            }
        }
    }

    Ok(Json(json!({
        "from_version": from_summary,
        "to_version": to_summary,
        "title_changed": result.title_changed,
        "old_title": result.old_title,
        "new_title": result.new_title,
        "blocks": result.blocks,
        "added_count": result.added_count,
        "removed_count": result.removed_count,
        "modified_count": result.modified_count,
        "unchanged_count": result.unchanged_count,
    })))
}

pub async fn duplicate(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Created<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    let body = request.json::<ApiDuplicatePageInput>().unwrap_or_default();
    let duplicated = docs::duplicate_page(
        &user,
        &page,
        DuplicatePageOptions {
            include_subpages: body.include_subpages.unwrap_or(false),
            parent_id: body.parent_id,
            title: body.title,
        },
    )
    .await?;
    let project = duplicated.project().await?;
    Ok(Created(
        build_redacted_page_dto(&duplicated, &user, project.as_ref()).await?,
    ))
}

pub async fn watchers_index(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    page_approvals::reject_guest(
        &user,
        page.organization_id,
        "External guests cannot view page watchers.",
    )
    .await?;
    user.authorize(PagePolicy::view, &page).await?;
    Ok(Json(json!({
        "watchers": watchers_for(&page).await?,
        "watching": PageWatcher::is_watching(page.id, user.id).await?,
        "muted": PageMute::is_muted(user.id, page.id).await?,
    })))
}

pub async fn watchers_store(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    page_approvals::reject_guest(
        &user,
        page.organization_id,
        "External guests cannot manage page watchers.",
    )
    .await?;
    let body = request.json::<ApiWatcherStoreInput>().unwrap_or_default();
    let target_id = body.user_id.unwrap_or(user.id);
    let include_subpages = body.include_subpages.unwrap_or(false);

    if target_id == user.id {
        user.authorize(PagePolicy::view, &page).await?;
    } else {
        user.authorize(PagePolicy::manage_access, &page).await?;
        let in_org = OrganizationMember::query()
            .filter(
                OrganizationMember::organization_id.eq(page.organization_id)
                    & OrganizationMember::user_id.eq(target_id),
            )
            .exists()
            .await?;
        if !in_org {
            invalid!(user_id => "Watcher must be a member of this organization.");
        }
        let Some(target_user) = User::find(target_id).await? else {
            invalid!(user_id => "The selected user does not exist.");
        };
        if PagePolicy::view(&target_user, &page).await? != Access::allow() {
            invalid!(user_id => "The selected user does not have permission to view this page.");
        }
    }

    PageWatcher::watch(page.organization_id, page.id, target_id, include_subpages).await?;

    Ok(Json(json!({
        "watching": true,
        "include_subpages": include_subpages,
        "watchers": watchers_for(&page).await?,
    })))
}

pub async fn watchers_destroy(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Query(query): Query<ApiWatcherDestroyQuery>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    page_approvals::reject_guest(
        &user,
        page.organization_id,
        "External guests cannot manage page watchers.",
    )
    .await?;
    let body_uid = request.json::<ApiWatcherDestroyBody>().ok().and_then(|v| v.user_id);
    let target_id = body_uid.or(query.user_id).unwrap_or(user.id);

    if target_id == user.id {
        user.authorize(PagePolicy::view, &page).await?;
    } else {
        user.authorize(PagePolicy::manage_access, &page).await?;
    }

    PageWatcher::unwatch(page.id, target_id).await?;

    Ok(Json(json!({
        "watching": false,
        "watchers": watchers_for(&page).await?,
    })))
}

pub async fn export(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Query(query): Query<ExportQuery>,
    request: Request,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    ensure_api_page_token_scope(&page, &request).await?;
    page_exports::export(Authenticated(user), page, Query(query), request).await
}

pub async fn spaces_index(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<SpaceIndexQuery>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let allowed_projects = guards::token_allowed_project_ids(&request).map(|ids| ids.to_vec());
    let is_guest = PagePolicy::membership(&user, org.id)
        .await?
        .is_some_and(|m| m.role.is_guest());
    if !is_guest && allowed_projects.is_none() {
        docs_spaces::ensure_default_workspace_space(org.id, user.id).await?;
    }

    let mut spaces = docs_spaces::list_visible_spaces(&user, org.id, query.archived).await?;
    if let Some(allowed) = allowed_projects {
        spaces.retain(|s| s.project_id.is_some_and(|pid| allowed.contains(&pid)));
    }
    let project_ids: Vec<u64> = spaces
        .iter()
        .filter_map(|s| s.project_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let projects: HashMap<u64, Project> = if project_ids.is_empty() {
        HashMap::new()
    } else {
        Project::find_many(project_ids)
            .await?
            .into_iter()
            .map(|p| (p.id, p))
            .collect()
    };

    let dtos: Vec<Value> = spaces
        .iter()
        .map(|s| {
            let proj = s.project_id.and_then(|pid| projects.get(&pid));
            docs_spaces::space_dto(s, proj)
        })
        .collect();

    Ok(Json(json!({ "spaces": dtos })))
}

pub async fn spaces_show(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    user.authorize(PageSpacePolicy::view, &space).await?;
    if let Some(allowed) = guards::token_allowed_project_ids(&request)
        && space.project_id.is_none_or(|pid| !allowed.contains(&pid))
    {
        return Err(laravel::abort_with(403, "API token is not authorized for this space."));
    }
    let project = match space.project_id {
        Some(pid) => Project::find(pid).await?,
        None => None,
    };
    Ok(Json(json!({
        "space": docs_spaces::space_dto(&space, project.as_ref()),
    })))
}

pub async fn spaces_store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreSpaceInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let (form, request) = input.into_parts();
    if guards::token_allowed_project_ids(&request).is_some() {
        return Err(laravel::abort_with(
            403,
            "Project-scoped API tokens cannot create workspace spaces.",
        ));
    }

    let space = docs_spaces::create_space(
        &user,
        &org,
        CreateSpaceParams {
            key: form.key,
            name: form.name,
            description: form.description,
            kind: form.kind,
            icon_emoji: form.icon_emoji,
            cover_color: form.cover_color,
            sidebar_links: form.sidebar_links,
            settings: form.settings,
            create_home_page: form.create_home_page,
        },
        Some(&request),
    )
    .await?;
    Ok(Created(json!({ "space": docs_spaces::space_dto(&space, None) })))
}

pub async fn spaces_update(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
    input: ValidRequest<UpdateSpaceInput>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let mut space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    let (form, request) = input.into_parts();
    if let Some(allowed) = guards::token_allowed_project_ids(&request)
        && space.project_id.is_none_or(|pid| !allowed.contains(&pid))
    {
        return Err(laravel::abort_with(403, "API token is not authorized for this space."));
    }

    let updated = docs_spaces::update_space(
        &user,
        &mut space,
        UpdateSpaceParams {
            name: sometimes_opt(form.name),
            description: sometimes_opt(form.description),
            icon_emoji: sometimes_opt(form.icon_emoji),
            cover_color: sometimes_opt(form.cover_color),
            home_page_id: sometimes_opt(form.home_page_id),
            sidebar_links: sometimes_opt(form.sidebar_links),
            settings: sometimes_opt(form.settings),
        },
        Some(&request),
    )
    .await?;

    let project = match updated.project_id {
        Some(pid) => Project::find(pid).await?,
        None => None,
    };
    Ok(Json(json!({
        "space": docs_spaces::space_dto(&updated, project.as_ref()),
    })))
}

pub async fn spaces_destroy(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let mut space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    if let Some(allowed) = guards::token_allowed_project_ids(&request)
        && space.project_id.is_none_or(|pid| !allowed.contains(&pid))
    {
        return Err(laravel::abort_with(403, "API token is not authorized for this space."));
    }
    docs_spaces::archive_space(&user, &mut space, Some(&request)).await?;
    Ok(Json(json!({ "archived": true, "id": space.id })))
}

pub async fn labels_index(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<LabelsQuery>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let Some(member) = PagePolicy::membership(&user, org.id).await? else {
        return Err(laravel::abort(404));
    };
    if member.role.is_guest() {
        return Err(laravel::abort_with(
            403,
            "External guests cannot access the labels directory.",
        ));
    }

    let scoped_space = if let Some(sp_param) = query.space.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let sp = docs_spaces::resolve_space(org.id, sp_param).await?.or_abort(404)?;
        user.authorize(PageSpacePolicy::view, &sp).await?;
        if let Some(allowed) = guards::token_allowed_project_ids(&request)
            && sp.project_id.is_none_or(|pid| !allowed.contains(&pid))
        {
            return Err(laravel::abort_with(403, "API token is not authorized for this space."));
        }
        Some(sp)
    } else {
        None
    };

    let labels = page_labels::list_labels_with_counts(&user, org.id, scoped_space.as_ref(), query.q.as_deref()).await?;
    Ok(Json(json!({ "labels": labels })))
}

pub async fn templates_index(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<ApiTemplatesQuery>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let Some(member) = PagePolicy::membership(&user, org.id).await? else {
        return Err(laravel::abort(404));
    };
    if member.role.is_guest() {
        return Err(laravel::abort_with(403, "External guests cannot access templates."));
    }
    docs::ensure_system_templates().await?;

    let scoped_space = if let Some(sp_param) = query.space.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let sp = docs_spaces::resolve_space(org.id, sp_param).await?.or_abort(404)?;
        user.authorize(PageSpacePolicy::view, &sp).await?;
        if let Some(allowed) = guards::token_allowed_project_ids(&request)
            && sp.project_id.is_none_or(|pid| !allowed.contains(&pid))
        {
            return Err(laravel::abort_with(403, "API token is not authorized for this space."));
        }
        Some(sp)
    } else {
        None
    };

    let templates = pages::templates_for_scope(
        &user,
        org.id,
        scoped_space.as_ref().map(|s| s.id),
        scoped_space.as_ref().and_then(|s| s.project_id),
    )
    .await?;
    Ok(Json(json!({ "templates": templates })))
}

pub async fn approvals_index(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    page_approvals::reject_guest(
        &user,
        page.organization_id,
        "External guests cannot view page approvals.",
    )
    .await?;
    ensure_api_page_token_scope(&page, &request).await?;
    user.authorize(PagePolicy::view, &page).await?;
    Ok(Json(page_approvals::approvals_payload(&page, &user).await?))
}

pub async fn approvals_store(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<StoreApprovalInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    ensure_api_page_token_scope(&page, &request).await?;
    match page_approvals::store_inner(&user, &page, form, &request).await {
        Ok(payload) => Ok(Created(payload).into_response()),
        Err(error) => preview_conflict(error),
    }
}

pub async fn approvals_decide(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<DecideApprovalInput>,
) -> laravel::Result<Json<Value>> {
    let (form, request) = input.into_parts();
    ensure_api_page_token_scope(&page, &request).await?;
    let payload = page_approvals::decide_inner(&user, &page, form, &request).await?;
    Ok(Json(payload))
}

pub async fn approvals_destroy(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<CancelApprovalInput>,
) -> laravel::Result<Json<Value>> {
    let (form, request) = input.into_parts();
    ensure_api_page_token_scope(&page, &request).await?;
    Ok(Json(page_approvals::destroy_inner(&user, &page, form, &request).await?))
}

pub async fn approvals_update(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<ChangeApproversInput>,
) -> laravel::Result<Json<Value>> {
    let (form, request) = input.into_parts();
    ensure_api_page_token_scope(&page, &request).await?;
    Ok(Json(page_approvals::update_inner(&user, &page, form, &request).await?))
}

pub async fn approvals_hand_over(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<HandOverApprovalInput>,
) -> laravel::Result<Json<Value>> {
    let (form, request) = input.into_parts();
    ensure_api_page_token_scope(&page, &request).await?;
    Ok(Json(
        page_approvals::hand_over_inner(&user, &page, form, &request).await?,
    ))
}

pub async fn verify(
    Authenticated(user): Authenticated<User>,
    mut page: Page,
    input: ValidRequest<VerifyPageInput>,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    page_approvals::reject_guest(&user, page.organization_id, "External guests cannot verify pages.").await?;
    user.authorize(PagePolicy::manage_access, &page).await?;
    let (form, request) = input.into_parts();
    ensure_api_page_token_scope(&page, &request).await?;

    let updated = docs_governance::verify_page(&user, &mut page, form.ttl_days, Some(&request)).await?;
    let project = updated.project().await?;
    Ok(Json(build_redacted_page_dto(&updated, &user, project.as_ref()).await?))
}

pub async fn unverify(
    Authenticated(user): Authenticated<User>,
    mut page: Page,
    request: Request,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    page_approvals::reject_guest(&user, page.organization_id, "External guests cannot unverify pages.").await?;
    user.authorize(PagePolicy::manage_access, &page).await?;
    ensure_api_page_token_scope(&page, &request).await?;

    let updated = docs_governance::unverify_page(&user, &mut page, Some(&request)).await?;
    let project = updated.project().await?;
    Ok(Json(build_redacted_page_dto(&updated, &user, project.as_ref()).await?))
}

pub async fn public_links_index(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    ensure_api_page_token_scope(&page, &request).await?;
    page_public_links::index(Authenticated(user), page).await
}

pub async fn public_links_store(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<StorePublicLinkInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    ensure_api_page_token_scope(&page, &request).await?;
    match page_public_links::store_inner(&user, &page, form, &request).await {
        Ok(payload) => Ok(Created(payload).into_response()),
        Err(error) => docs_publishing::approval_required_response(error),
    }
}

pub async fn public_links_destroy(
    Authenticated(user): Authenticated<User>,
    Params((page_id, link_id)): Params<(u64, u64)>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let page = Page::find(page_id).await?.or_abort(404)?;
    ensure_api_page_token_scope(&page, &request).await?;
    let link = PagePublicLink::find(link_id).await?.or_abort(404)?;
    let payload = page_public_links::revoke_inner(&user, &page, link, &request).await?;
    Ok(Json(payload))
}
