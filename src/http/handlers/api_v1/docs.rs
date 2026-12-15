use laravel::auth::Access;
use laravel::broadcast;
use laravel::db;
use laravel::http::Created;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, Valid, ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::issues::create::{CreateIssueParams, create_user_issue, resolve_mentioned_targets};
use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::events::{PageCommentChanged, PageMetadataUpdated};
use crate::http::guards;
use crate::http::handlers::page_imports::{self, PreviewDocsImportInput, StoreDocsImportInput};
use crate::http::handlers::pages::{
    build_import_link_context, comment_dto, comments_for, version_summary, versions_for,
};
use crate::models::{
    IssueType, Page, PageAccess, PageComment, PageCommentPolicy, PageCommentReaction, PageImportBatch, PageLog,
    PageLogEntityType, PagePolicy, PageVersion, PageVersionReason, Project, ProjectPolicy, User,
};
use crate::services::page_search::PageSearchService;
use crate::services::{docs, tiptap};

#[laravel::query]
pub struct ApiDocsIndexQuery {
    #[default]
    pub archived: bool,
}

#[laravel::query]
pub struct ApiDocsSearchQuery {
    #[default]
    pub q: String,
    #[default = 10]
    #[validate(min_value(1), max_value(50))]
    pub limit: usize,
    #[default]
    pub archived: bool,
    pub project_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStorePageInput {
    #[validate(max_length(500))]
    pub title: Option<String>,
    pub parent_id: Option<u64>,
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
    pub expected_version: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStorePageCommentInput {
    pub body_json: Option<Value>,
    pub body_text: Option<String>,
    pub parent_comment_id: Option<u64>,
    #[validate(max_length(120))]
    pub anchor_id: Option<String>,
    #[validate(max_length(1000))]
    pub anchor_quote: Option<String>,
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

fn parse_access(raw: &str) -> laravel::Result<PageAccess> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "public" => Ok(PageAccess::Public),
        "private" => Ok(PageAccess::Private),
        _ => invalid!(access => "Access must be public or private."),
    }
}

fn normalize_comment_body(body_json: Option<Value>, body_text: Option<String>) -> laravel::Result<(Value, String)> {
    match (body_json, body_text) {
        (Some(doc), _) => {
            let doc = tiptap::sanitize_doc_for_page(&doc);
            let text = tiptap::extract_text(&doc);
            if text.trim().is_empty() {
                invalid!(body_json => "Comment cannot be empty.");
            }
            Ok((doc, text))
        }
        (None, Some(text)) if !text.trim().is_empty() => {
            let trimmed = text.trim().to_owned();
            Ok((tiptap::plain_text_to_doc(&trimmed), trimmed))
        }
        _ => invalid!(body_json => "Comment cannot be empty."),
    }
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
    user.authorize(PagePolicy::create_in_org, &org).await?;
    let pages = docs::tree_items(&user, org.id, None, query.archived).await?;
    Ok(Json(json!({ "scope": "workspace", "pages": pages })))
}

pub async fn workspace_store(
    Authenticated(mut user): Authenticated<User>,
    request: Request,
) -> laravel::Result<Created<Value>> {
    if guards::token_allowed_project_ids(&request).is_some() {
        return Err(laravel::abort_with(
            403,
            "Project-scoped API tokens cannot create workspace-level docs.",
        ));
    }
    let form: ApiStorePageInput = request.validate().await?;
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(PagePolicy::create_in_org, &org).await?;
    let page = create_page_from_api(&user, org.id, None, form).await?;
    let dto = docs::page_dto(&page, &user, None).await?;
    Ok(Created(dto))
}

pub async fn project_index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<ApiDocsIndexQuery>,
) -> laravel::Result<Json<Value>> {
    if !user.can(ProjectPolicy::browse, &project).await? {
        return Err(laravel::abort(404));
    }
    let pages = docs::tree_items(&user, project.organization_id, Some(&project), query.archived).await?;
    Ok(Json(json!({
        "scope": "project",
        "project_id": project.id,
        "pages": pages,
    })))
}

pub async fn project_store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(form): Valid<ApiStorePageInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(PagePolicy::create_in_project, &project).await?;
    let page = create_page_from_api(&user, project.organization_id, Some(&project), form).await?;
    let dto = docs::page_dto(&page, &user, Some(&project)).await?;
    Ok(Created(dto))
}

async fn create_page_from_api(
    user: &User,
    organization_id: u64,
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

    let access = parse_access(form.access.as_deref().unwrap_or("public"))?;
    if let Some(parent_id) = form.parent_id {
        let parent = Page::find(parent_id).await?.or_abort(422)?;
        if PagePolicy::view(user, &parent).await? != Access::allow() {
            invalid!(parent_id => "The selected parent page does not exist.");
        }
    }

    let mut title = form.title.filter(|t| !t.trim().is_empty());
    let content_json = if let Some(doc) = form.content_json {
        Some(doc)
    } else if let Some(markdown) = form.content_markdown {
        let ctx = build_import_link_context(organization_id).await?;
        let parsed = tiptap::markdown_to_doc(&markdown, &ctx);
        if title.is_none() {
            title = parsed.inferred_title;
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

    docs::create_page(
        user,
        docs::NewPage {
            organization_id,
            project,
            parent_id: form.parent_id,
            title: title.unwrap_or_default(),
            icon_emoji: form.icon_emoji.filter(|s| !s.trim().is_empty()),
            cover_color: form.cover_color.filter(|s| !s.trim().is_empty()),
            access,
            content_json,
            external: None,
        },
    )
    .await
}

pub async fn search(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<ApiDocsSearchQuery>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let allowed_projects = guards::token_allowed_project_ids(&request).map(|ids| ids.to_vec());
    let mut hits = PageSearchService::search(&user, org.id, &query.q, query.limit * 2, query.archived).await?;
    if let Some(allowed) = allowed_projects {
        hits.retain(|hit| hit.project_id.is_some_and(|pid| allowed.contains(&pid)));
    }
    if let Some(pid) = query.project_id {
        hits.retain(|hit| hit.project_id == Some(pid));
    }
    hits.truncate(query.limit);
    Ok(Json(json!({ "pages": hits })))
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

pub async fn show(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;
    let project = page.project().await?;
    if user.is_agent() {
        // A document scope must not expand linked issues or workspace backlinks.
        let project = project.or_abort(404)?;
        user.authorize(ProjectPolicy::browse, &project).await?;
        return Ok(Json(json!({
            "id": page.id, "project_id": project.id, "title": page.title, "content_json": tiptap::agent_document(&page.content_json),
            "content_version": page.content_version, "updated_at": page.updated_at,
        })));
    }
    let mut dto = docs::page_dto(&page, &user, project.as_ref()).await?;
    dto["issue_previews"] = json!(docs::issue_previews(&user, &page).await?);
    dto["links"] = docs::page_links(&user, &page).await?;
    Ok(Json(dto))
}

pub async fn update_page(
    Authenticated(user): Authenticated<User>,
    mut page: Page,
    Valid(form): Valid<ApiUpdatePageInput>,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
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

    let content_doc = match (
        form.content_json,
        form.content_markdown,
        form.content_html,
        form.content_text,
    ) {
        (Sometimes::Present(doc), _, _, _) => Some(doc),
        (_, Sometimes::Present(markdown), _, _) => {
            let ctx = build_import_link_context(page.organization_id).await?;
            Some(tiptap::markdown_to_doc(&markdown, &ctx).doc)
        }
        (_, _, Sometimes::Present(html), _) => {
            let ctx = build_import_link_context(page.organization_id).await?;
            Some(tiptap::html_to_doc(&html, &ctx).doc)
        }
        (_, _, _, Sometimes::Present(text)) => Some(tiptap::plain_text_to_doc(&text)),
        _ => None,
    };

    if let Sometimes::Present(access_raw) = form.access {
        user.authorize(PagePolicy::manage_access, &page).await?;
        let access = parse_access(&access_raw)?;
        update!(page { access }).await?;
    }

    if let Sometimes::Present(icon) = form.icon_emoji {
        update!(page {
            icon_emoji: icon.filter(|i| !i.trim().is_empty())
        })
        .await?;
    }

    if let Sometimes::Present(cover) = form.cover_color {
        update!(page {
            cover_color: cover.filter(|c| !c.trim().is_empty())
        })
        .await?;
    }

    if let Some(doc) = content_doc {
        let expected_version = form.expected_version.unwrap_or(page.content_version);
        let next_title = match form.title {
            Sometimes::Present(t) => Some(t),
            Sometimes::Missing => None,
        };
        match docs::save_content(&page, &user, next_title, &doc, expected_version).await? {
            Ok(updated) => {
                page = updated;
            }
            Err(conflict) => {
                return Ok((StatusCode::CONFLICT, Json(conflict)).into_response());
            }
        }
    } else if let Sometimes::Present(title) = form.title {
        let title = docs::normalize_title(&title);
        let slug = docs::slugify(&title);
        update!(page {
            title: &title,
            slug: &slug,
            updated_by_id: Some(user.id),
        })
        .await?;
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
    let dto = docs::page_dto(&page, &user, project.as_ref()).await?;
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

pub async fn versions_store(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Created<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::update, &page).await?;
    let page_id = page.id;
    let mut version = db::transaction(async |_| {
        let current = Page::find_or_fail(page_id).await?;
        docs::snapshot(&current, user.id, PageVersionReason::Manual).await
    })
    .await?;
    version.load(PageVersion::author).await?;
    Ok(Created(json!({ "version": version_summary(&version) })))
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
    page_version.load(PageVersion::author).await?;
    let mut payload = version_summary(&page_version);
    payload["content_json"] = page_version.content_json.clone();
    payload["content_html"] = json!(page_version.content_html);
    Ok(Json(payload))
}

pub async fn versions_restore(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_version: PageVersion,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() || page_version.page_id != page.id {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::update, &page).await?;
    let restored = docs::restore_version(&page, &page_version, &user).await?;
    Ok(Json(json!({
        "id": restored.id,
        "title": restored.title,
        "content_version": restored.content_version,
        "content_json": restored.content_json,
        "updated_at": restored.updated_at,
        "restored_from": page_version.version_number,
    })))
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
    Valid(form): Valid<ApiStorePageCommentInput>,
) -> laravel::Result<Created<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PageCommentPolicy::create, &page).await?;
    let (body_json, body_text) = normalize_comment_body(form.body_json, form.body_text)?;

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

    let mut comment = create!(PageComment {
        organization_id: page.organization_id,
        page_id: page.id,
        author_id: user.id,
        parent_comment_id: form.parent_comment_id,
        anchor_id: anchor_id.as_deref(),
        anchor_quote: anchor_quote.as_deref(),
        body_json: body_json.clone(),
        body_text: &body_text,
    })
    .await?;

    let mentions = tiptap::extract_mentions(&body_json);
    let (mentioned_user_ids, _) = resolve_mentioned_targets(page.organization_id, &mentions).await?;
    let excerpt: String = body_text.chars().take(180).collect();
    docs::notify_mentions(&page, &user, &mentioned_user_ids, &excerpt).await?;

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
    let (body_json, body_text) = normalize_comment_body(form.body_json, form.body_text)?;
    update!(page_comment {
        body_json,
        body_text: &body_text,
        edited_at: Some(laravel::now()),
    })
    .await?;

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

    let issue_type_id = match form.issue_type_id {
        Some(id) => id,
        None => {
            IssueType::default_for_project(&project, "task")
                .await?
                .or_abort(422)?
                .id
        }
    };

    let description_json = match (form.description_json, form.description) {
        (Some(doc), _) => Some(doc),
        (None, Some(text)) if !text.trim().is_empty() => Some(tiptap::plain_text_to_doc(&text)),
        _ => None,
    };

    let issue = create_user_issue(CreateIssueParams {
        project,
        reporter: user.clone(),
        issue_type_id,
        status_id: None,
        priority_id: form.priority_id,
        summary,
        description_json,
        assignee_id: form.assignee_id,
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
    let preview = docs::issue_preview(&user, issue)
        .await?
        .unwrap_or_else(|| json!({ "id": issue_id, "key": key, "restricted": true }));
    Ok(Created(json!({
        "issue": preview,
        "issue_id": issue_id,
        "issue_key": key,
    })))
}
