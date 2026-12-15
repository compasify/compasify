use std::collections::HashMap;

use laravel::auth::Access;
use laravel::broadcast;
use laravel::db;
use laravel::http::{Created, Response};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::events::PageMetadataUpdated;
use crate::models::{
    ConfluenceImportBatch, ImportedDocDraft, Issue, IssueKeyRedirect, OrganizationMember, Page, PageAccess, PageAsset,
    PageComment, PageCommentPolicy, PageCommentReaction, PageFavorite, PageLabel, PageLabelAssignment, PageMute,
    PagePolicy, PageScope, PageShare, PageShareRole, PageShareSubjectType, PageTemplate, PageTemplatePolicy,
    PageVersion, PageWatcher, Project, ProjectPolicy, ProjectRole, User,
};
use crate::services::docs::{self, MoveTarget, NewPage};
use crate::services::page_redirects;
use crate::services::page_search::PageSearchService;
use crate::services::tiptap::{self, ImportLinkContext};

pub(crate) fn wants_json(request: &Request) -> bool {
    request.wants_json() && request.header("x-inertia").is_none()
}

#[laravel::query]
pub struct DocsIndexQuery {
    #[default]
    pub archived: bool,
}

#[laravel::query]
pub struct PageSearchQuery {
    #[default]
    pub q: String,
    pub limit: Option<usize>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StorePageInput {
    #[validate(max_length(500))]
    pub title: Option<String>,
    pub parent_id: Option<u64>,
    pub template_id: Option<u64>,
    #[validate(max_length(64))]
    pub icon_emoji: Option<String>,
    #[validate(max_length(32))]
    pub cover_color: Option<String>,
    #[validate(max_length(16))]
    pub access: Option<String>,
    pub content_json: Option<Value>,
    pub content_markdown: Option<String>,
    pub content_html: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdatePageMetaInput {
    #[validate(max_length(500))]
    pub title: Sometimes<String>,
    #[validate(max_length(64))]
    pub icon_emoji: Sometimes<Option<String>>,
    pub logo_props: Sometimes<Value>,
    #[validate(max_length(32))]
    pub cover_color: Sometimes<Option<String>>,
    pub view_props: Sometimes<Value>,
    pub properties: Sometimes<Value>,
    pub label_ids: Sometimes<Vec<u64>>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SaveContentInput {
    #[validate(max_length(500))]
    pub title: Option<String>,
    pub content_json: Value,
    pub expected_version: i32,
}

#[laravel::input]
#[validate(authenticated)]
pub struct MovePageInput {
    pub parent_id: Option<u64>,
    pub before_page_id: Option<u64>,
    pub after_page_id: Option<u64>,
    pub project_id: Option<u64>,
    #[validate(max_length(16))]
    pub scope: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct RedirectPageInput {
    pub target_page_id: u64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateAccessInput {
    #[validate(required, max_length(16))]
    pub access: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreShareInput {
    #[validate(required, max_length(24))]
    pub subject_type: String,
    pub subject_id: u64,
    #[validate(max_length(16))]
    pub role: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AttachLabelInput {
    pub page_label_id: Option<u64>,
    #[validate(max_length(80))]
    pub name: Option<String>,
    #[validate(max_length(24))]
    pub color: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SaveAsTemplateInput {
    #[validate(max_length(160))]
    pub name: Option<String>,
    #[validate(max_length(500))]
    pub description: Option<String>,
    #[validate(max_length(64))]
    pub category: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PromoteDraftInput {
    pub force_new: Option<bool>,
}

pub async fn workspace_index(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<DocsIndexQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(PagePolicy::create_in_org, &org).await?;
    docs::ensure_system_templates().await?;

    let tree = docs::tree_items(&user, org.id, None, query.archived).await?;
    let payload = json!({
        "space": { "scope": "workspace", "project": null },
        "tree": tree,
        "recent": recent_from_tree(&tree),
        "templates": templates_for(&user, org.id).await?,
        "canCreate": true,
    });
    render_index(payload, &request)
}

pub async fn project_index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<DocsIndexQuery>,
    request: Request,
) -> laravel::Result<Response> {
    if !user.can(ProjectPolicy::browse, &project).await? {
        return Err(laravel::abort(404));
    }
    docs::ensure_system_templates().await?;

    let tree = docs::tree_items(&user, project.organization_id, Some(&project), query.archived).await?;
    let can_create = user.can(PagePolicy::create_in_project, &project).await?;
    let payload = json!({
        "space": { "scope": "project", "project": project_summary(&project) },
        "project": project,
        "tree": tree,
        "recent": recent_from_tree(&tree),
        "templates": templates_for(&user, project.organization_id).await?,
        "canCreate": can_create,
    });
    render_index(payload, &request)
}

fn render_index(payload: Value, request: &Request) -> laravel::Result<Response> {
    if wants_json(request) {
        return Ok(Json(payload).into_response());
    }
    Ok(inertia::render("Docs/Index", props! { "docs" => payload }).into_response())
}

fn recent_from_tree(tree: &[Value]) -> Vec<Value> {
    let mut recent: Vec<Value> = tree.iter().filter(|p| p["archived_at"].is_null()).cloned().collect();
    recent.sort_by(|a, b| b["updated_at"].as_str().cmp(&a["updated_at"].as_str()));
    recent.truncate(8);
    recent
}

pub async fn templates_index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    docs::ensure_system_templates().await?;
    Ok(Json(json!({ "templates": templates_for(&user, org.id).await? })))
}

async fn templates_for(user: &User, organization_id: u64) -> laravel::Result<Vec<Value>> {
    let templates = PageTemplate::query()
        .filter(PageTemplate::organization_id.is_null() | PageTemplate::organization_id.eq(organization_id))
        .order_by(PageTemplate::is_system.desc())
        .order_by(PageTemplate::name.asc())
        .get()
        .await?;
    let can_delete_any = PagePolicy::is_org_admin(user, organization_id).await?;
    Ok(templates
        .into_iter()
        .map(|t| {
            let can_delete = !t.is_system && (can_delete_any || t.created_by_id == Some(user.id));
            json!({
                "id": t.id,
                "slug": t.slug,
                "name": t.name,
                "description": t.description,
                "category": t.category,
                "icon_emoji": t.icon_emoji,
                "cover_color": t.cover_color,
                "content_json": t.content_json,
                "is_system": t.is_system,
                "can_delete": can_delete,
            })
        })
        .collect())
}

pub async fn store_workspace(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StorePageInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(PagePolicy::create_in_org, &org).await?;
    let (form, request) = input.into_parts();
    let page = create_from_input(&user, org.id, None, form).await?;
    created_response(&page, None, &request)
}

pub async fn store_project(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StorePageInput>,
) -> laravel::Result<Response> {
    user.authorize(PagePolicy::create_in_project, &project).await?;
    let (form, request) = input.into_parts();
    let page = create_from_input(&user, project.organization_id, Some(&project), form).await?;
    created_response(&page, Some(project.id), &request)
}

pub(crate) async fn build_import_link_context(organization_id: u64) -> laravel::Result<ImportLinkContext> {
    let mut known_issue_keys = HashMap::new();
    for issue in Issue::query()
        .filter(Issue::organization_id.eq(organization_id))
        .get()
        .await?
    {
        known_issue_keys.insert(issue.key.to_ascii_uppercase(), issue.id);
    }
    for redirect in IssueKeyRedirect::query()
        .filter(IssueKeyRedirect::organization_id.eq(organization_id))
        .get()
        .await?
    {
        known_issue_keys
            .entry(redirect.old_key.to_ascii_uppercase())
            .or_insert(redirect.issue_id);
    }
    Ok(ImportLinkContext { known_issue_keys })
}

pub async fn search_pages(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<PageSearchQuery>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let limit = query.limit.unwrap_or(10).clamp(1, 50);
    let pages = PageSearchService::search(&user, org.id, &query.q, limit, false).await?;
    Ok(Json(json!({ "pages": pages })))
}

async fn create_from_input(
    user: &User,
    organization_id: u64,
    project: Option<&Project>,
    form: StorePageInput,
) -> laravel::Result<Page> {
    let provided_formats = [
        form.content_json.is_some(),
        form.content_markdown.is_some(),
        form.content_html.is_some(),
    ]
    .into_iter()
    .filter(|b| *b)
    .count();
    if provided_formats > 1 {
        invalid!(content_json => "Provide only one of content_json, content_markdown, or content_html.");
    }

    let access = parse_access(form.access.as_deref().unwrap_or("public"))?;
    let mut title = form.title.filter(|t| !t.trim().is_empty());
    let mut icon_emoji = form.icon_emoji.filter(|i| !i.trim().is_empty());
    let mut cover_color = form.cover_color.filter(|c| !c.trim().is_empty());
    let mut content_json = form.content_json;

    if let Some(markdown) = form.content_markdown {
        let ctx = build_import_link_context(organization_id).await?;
        let parsed = tiptap::markdown_to_doc(&markdown, &ctx);
        if title.is_none() {
            title = parsed.inferred_title;
        }
        content_json = Some(parsed.doc);
    } else if let Some(html) = form.content_html {
        let ctx = build_import_link_context(organization_id).await?;
        let parsed = tiptap::html_to_doc(&html, &ctx);
        if title.is_none() {
            title = parsed.inferred_title;
        }
        content_json = Some(parsed.doc);
    }

    if let Some(template_id) = form.template_id {
        let template = PageTemplate::find(template_id).await?.or_abort(404)?;
        user.authorize(PageTemplatePolicy::view, &template).await?;
        if template.organization_id.is_some_and(|oid| oid != organization_id) {
            return Err(laravel::abort(404));
        }
        title = title.or(Some(template.name.clone()));
        icon_emoji = icon_emoji.or(template.icon_emoji.clone());
        cover_color = cover_color.or(template.cover_color.clone());
        content_json = content_json.or(Some(template.content_json.clone()));
    }

    if let Some(parent_id) = form.parent_id {
        let parent = Page::find(parent_id).await?.or_abort(422)?;
        if PagePolicy::view(user, &parent).await? != Access::allow() {
            invalid!(parent_id => "The selected parent page does not exist.");
        }
    }

    docs::create_page(
        user,
        NewPage {
            organization_id,
            project,
            parent_id: form.parent_id,
            title: title.unwrap_or_default(),
            icon_emoji,
            cover_color,
            access,
            content_json,
            external: None,
        },
    )
    .await
}

fn created_response(page: &Page, project_id: Option<u64>, request: &Request) -> laravel::Result<Response> {
    let url = page.url_for(project_id);
    if wants_json(request) {
        return Ok(Created(json!({
            "id": page.id,
            "title": page.title,
            "scope": page.scope,
            "access": page.access,
            "parent_id": page.parent_id,
            "project_id": project_id,
            "content_version": page.content_version,
            "url": url,
        }))
        .into_response());
    }
    Ok(Redirect::to(url).into_response())
}

pub async fn show(Authenticated(user): Authenticated<User>, page: Page, request: Request) -> laravel::Result<Response> {
    if let Some((target, final_project_id)) = page_redirects::resolve_final_target(page.id, None).await? {
        if target.is_deleted()
            || target.organization_id != page.organization_id
            || PagePolicy::view(&user, &target).await? != Access::allow()
        {
            return Err(laravel::abort(404));
        }
        return Ok(Redirect::to(target.url_for(final_project_id)).into_response());
    }
    if page.is_deleted() || page.moved_to_page_id.is_some() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;

    let project = page.project().await?;
    if project.is_some() && !wants_json(&request) {
        return Ok(Redirect::to(page.url_for(project.as_ref().map(|p| p.id))).into_response());
    }
    render_show(&user, page, project, &request).await
}

pub async fn project_show(
    Authenticated(user): Authenticated<User>,
    project: Project,
    page: Page,
    request: Request,
) -> laravel::Result<Response> {
    if page.organization_id != project.organization_id {
        return Err(laravel::abort(404));
    }
    if let Some((target, final_project_id)) = page_redirects::resolve_final_target(page.id, Some(project.id)).await? {
        if target.is_deleted()
            || target.organization_id != project.organization_id
            || PagePolicy::view(&user, &target).await? != Access::allow()
        {
            return Err(laravel::abort(404));
        }
        if target.id != page.id || final_project_id != Some(project.id) {
            return Ok(Redirect::to(target.url_for(final_project_id)).into_response());
        }
    }
    if page.is_deleted() || page.moved_to_page_id.is_some() {
        return Err(laravel::abort(404));
    }
    let current_project_id = page.project_id().await?;
    if current_project_id != Some(project.id) {
        if PagePolicy::view(&user, &page).await? != Access::allow() {
            return Err(laravel::abort(404));
        }
        return Ok(Redirect::to(page.url_for(current_project_id)).into_response());
    }
    user.authorize(PagePolicy::view, &page).await?;
    render_show(&user, page, Some(project), &request).await
}

async fn render_show(
    user: &User,
    page: Page,
    project: Option<Project>,
    request: &Request,
) -> laravel::Result<Response> {
    let mut page_dto = docs::page_dto(&page, user, project.as_ref()).await?;
    if page_dto.get("properties").is_none() {
        page_dto["properties"] = page.properties.clone();
    }
    let issue_previews = docs::issue_previews(user, &page).await?;
    let watchers = watchers_for(&page).await?;
    let muted = PageMute::is_muted(user.id, page.id).await?;

    if wants_json(request) {
        let mut payload = page_dto;
        payload["issuePreviews"] = json!(issue_previews);
        payload["links"] = docs::page_links(user, &page).await?;
        payload["watchers"] = json!(watchers);
        payload["muted"] = json!(muted);
        return Ok(Json(payload).into_response());
    }

    let tree = docs::tree_items(user, page.organization_id, project.as_ref(), false).await?;
    let can_edit = user.can(PagePolicy::update, &page).await?;
    let can_manage = user.can(PagePolicy::manage_access, &page).await?;
    let can_comment = user.can(PageCommentPolicy::create, &page).await?;
    let can_create = match project.as_ref() {
        Some(p) => user.can(PagePolicy::create_in_project, p).await?,
        None => true,
    };
    let can_save_template = user.can(PageTemplatePolicy::create_from_page, &page).await?;

    let payload = json!({
        "page": page_dto,
        "space": {
            "scope": page.scope,
            "project": project.as_ref().map(project_summary),
        },
        "project": project,
        "tree": tree,
        "issuePreviews": issue_previews,
        "links": docs::page_links(user, &page).await?,
        "contributors": docs::contributors(&page).await?,
        "stats": tiptap::doc_stats(&page.content_json),
        "headings": tiptap::extract_headings(&page.content_json),
        "assets": assets_for(&page).await?,
        "versions": versions_for(&page).await?,
        "comments": comments_for(&page, user).await?,
        "shares": shares_for(&page).await?,
        "watchers": watchers,
        "muted": muted,
        "properties": page.properties,
        "orgLabels": PageLabel::query()
            .filter(PageLabel::organization_id.eq(page.organization_id))
            .order_by(PageLabel::name.asc())
            .get()
            .await?,
        "projectRoles": if page.scope == PageScope::Project {
            json!(ProjectRole::query()
                .filter(ProjectRole::organization_id.eq(page.organization_id))
                .order_by(ProjectRole::name.asc())
                .get()
                .await?)
        } else {
            json!([])
        },
        "templates": templates_for(user, page.organization_id).await?,
        "permissions": {
            "canEdit": can_edit,
            "canManage": can_manage,
            "canComment": can_comment,
            "canCreate": can_create,
            "canSaveTemplate": can_save_template,
        },
    });

    Ok(inertia::render("Docs/Show", props! { "docs" => payload }).into_response())
}

fn project_summary(project: &Project) -> Value {
    json!({
        "id": project.id,
        "key": project.key,
        "name": project.name,
        "avatar_color": project.avatar_color,
        "avatar_url": project.avatar_url(),
    })
}

pub(crate) async fn assets_for(page: &Page) -> laravel::Result<Vec<Value>> {
    Ok(PageAsset::query()
        .filter(PageAsset::page_id.eq(page.id))
        .order_by(PageAsset::created_at.desc())
        .get()
        .await?
        .into_iter()
        .map(|a| asset_dto(&a))
        .collect())
}

pub(crate) fn asset_dto(asset: &PageAsset) -> Value {
    json!({
        "id": asset.id,
        "page_id": asset.page_id,
        "filename": asset.filename,
        "mime_type": asset.mime_type,
        "size_bytes": asset.size_bytes,
        "kind": asset.kind,
        "url": asset.url(),
        "download_url": format!("{}?download=1", asset.url()),
        "created_at": asset.created_at,
    })
}

pub(crate) async fn versions_for(page: &Page) -> laravel::Result<Vec<Value>> {
    let versions = PageVersion::query()
        .filter(PageVersion::page_id.eq(page.id))
        .with(PageVersion::author)
        .order_by(PageVersion::version_number.desc())
        .limit(100)
        .get()
        .await?;
    Ok(versions.iter().map(version_summary).collect())
}

pub(crate) fn version_summary(version: &PageVersion) -> Value {
    json!({
        "id": version.id,
        "version_number": version.version_number,
        "title": version.title,
        "snapshot_reason": version.snapshot_reason,
        "version_name": version.version_name,
        "version_note": version.version_note,
        "created_at": version.created_at,
        "author": version.author.to_summary(),
    })
}

pub(crate) async fn watchers_for(page: &Page) -> laravel::Result<Vec<Value>> {
    let watchers = PageWatcher::query()
        .filter(PageWatcher::page_id.eq(page.id))
        .with(PageWatcher::user)
        .order_by(PageWatcher::created_at.asc())
        .get()
        .await?;
    Ok(watchers
        .into_iter()
        .map(|w| {
            json!({
                "id": w.id,
                "page_id": w.page_id,
                "user_id": w.user_id,
                "include_subpages": w.include_subpages,
                "user": w.user.to_summary(),
                "created_at": w.created_at,
            })
        })
        .collect())
}

pub(crate) async fn comments_for(page: &Page, viewer: &User) -> laravel::Result<Vec<Value>> {
    let comments = PageComment::query()
        .filter(PageComment::page_id.eq(page.id))
        .with(PageComment::author)
        .order_by(PageComment::created_at.asc())
        .get()
        .await?;
    let ids: Vec<u64> = comments.iter().map(|c| c.id).collect();
    let reactions = if ids.is_empty() {
        Vec::new()
    } else {
        PageCommentReaction::query()
            .filter(PageCommentReaction::page_comment_id.is_in(&ids))
            .get()
            .await?
    };
    Ok(comments.iter().map(|c| comment_dto(c, &reactions, viewer.id)).collect())
}

pub(crate) fn comment_dto(comment: &PageComment, reactions: &[PageCommentReaction], viewer_id: u64) -> Value {
    let mut grouped: Vec<(String, usize, bool)> = Vec::new();
    for reaction in reactions.iter().filter(|r| r.page_comment_id == comment.id) {
        match grouped.iter_mut().find(|(emoji, _, _)| *emoji == reaction.emoji) {
            Some(entry) => {
                entry.1 += 1;
                entry.2 |= reaction.user_id == viewer_id;
            }
            None => grouped.push((reaction.emoji.clone(), 1, reaction.user_id == viewer_id)),
        }
    }
    json!({
        "id": comment.id,
        "page_id": comment.page_id,
        "parent_comment_id": comment.parent_comment_id,
        "anchor_id": comment.anchor_id,
        "anchor_quote": comment.anchor_quote,
        "body_json": comment.body_json,
        "body_text": comment.body_text,
        "resolved_at": comment.resolved_at,
        "resolved_by_id": comment.resolved_by_id,
        "edited_at": comment.edited_at,
        "created_at": comment.created_at,
        "author": comment.author.to_summary(),
        "reactions": grouped
            .into_iter()
            .map(|(emoji, count, reacted)| json!({ "emoji": emoji, "count": count, "reacted": reacted }))
            .collect::<Vec<_>>(),
    })
}

async fn shares_for(page: &Page) -> laravel::Result<Vec<Value>> {
    let shares = PageShare::query()
        .filter(PageShare::page_id.eq(page.id))
        .order_by(PageShare::id.asc())
        .get()
        .await?;
    let mut out = Vec::with_capacity(shares.len());
    for share in shares {
        let label = match share.subject_type {
            PageShareSubjectType::User => User::find(share.subject_id).await?.map(|u| u.name),
            PageShareSubjectType::ProjectRole => ProjectRole::find(share.subject_id).await?.map(|r| r.name),
        };
        out.push(json!({
            "id": share.id,
            "subject_type": share.subject_type,
            "subject_id": share.subject_id,
            "role": share.role,
            "label": label,
        }));
    }
    Ok(out)
}

pub async fn update_meta(
    Authenticated(user): Authenticated<User>,
    mut page: Page,
    input: ValidRequest<UpdatePageMetaInput>,
) -> laravel::Result<Response> {
    user.authorize(PagePolicy::update, &page).await?;
    let (form, request) = input.into_parts();

    if let Sometimes::Present(title) = &form.title {
        let title = docs::normalize_title(title);
        let slug = docs::slugify(&title);
        update!(page {
            title: &title,
            slug: &slug
        })
        .await?;
    }
    if let Sometimes::Present(icon) = form.icon_emoji {
        update!(page {
            icon_emoji: icon.filter(|i| !i.trim().is_empty())
        })
        .await?;
    }
    if let Sometimes::Present(logo_props) = form.logo_props {
        if !logo_props.is_object() {
            invalid!(logo_props => "Logo properties must be an object.");
        }
        update!(page { logo_props }).await?;
    }
    if let Sometimes::Present(cover) = form.cover_color {
        update!(page {
            cover_color: cover.filter(|c| !c.trim().is_empty())
        })
        .await?;
    }
    if let Sometimes::Present(view_props) = form.view_props {
        let mut merged = page.view_props.clone();
        let Some(incoming) = view_props.as_object() else {
            invalid!(view_props => "View properties must be an object.");
        };
        if !merged.is_object() {
            merged = json!({});
        }
        for (key, value) in incoming {
            if matches!(key.as_str(), "full_width" | "show_cover" | "show_outline") && value.is_boolean() {
                merged[key] = value.clone();
            }
        }
        update!(page { view_props: merged }).await?;
    }
    if let Sometimes::Present(properties) = form.properties {
        let sanitized = match tiptap::sanitize_page_properties(&properties) {
            Ok(val) => val,
            Err(msg) => invalid!(properties => msg),
        };
        update!(page { properties: sanitized }).await?;
    }
    if let Sometimes::Present(label_ids) = form.label_ids {
        sync_labels(&page, &label_ids).await?;
    }

    broadcast_metadata(&page, &user, "meta").await;
    let project = page.project().await?;
    respond_page(&page, &user, project.as_ref(), &request).await
}

async fn sync_labels(page: &Page, label_ids: &[u64]) -> laravel::Result<()> {
    let valid: Vec<u64> = if label_ids.is_empty() {
        Vec::new()
    } else {
        PageLabel::query()
            .filter(PageLabel::id.is_in(label_ids) & PageLabel::organization_id.eq(page.organization_id))
            .pluck(PageLabel::id)
            .await?
    };
    if valid.len() != label_ids.iter().collect::<std::collections::HashSet<_>>().len() {
        invalid!(label_ids => "One or more labels do not belong to this organization.");
    }
    let pid = page.id as i64;
    db::transaction(async |_| {
        db::query!("DELETE FROM page_label_assignments WHERE page_id = {pid}")
            .delete()
            .await?;
        for label_id in &valid {
            create!(PageLabelAssignment {
                organization_id: page.organization_id,
                page_id: page.id,
                page_label_id: *label_id,
                created_at: laravel::now(),
            })
            .await?;
        }
        Ok(())
    })
    .await
}

async fn respond_page(
    page: &Page,
    user: &User,
    project: Option<&Project>,
    request: &Request,
) -> laravel::Result<Response> {
    if wants_json(request) {
        return Ok(Json(docs::page_dto(page, user, project).await?).into_response());
    }
    Ok(Redirect::back().into_response())
}

pub(crate) async fn broadcast_metadata(page: &Page, user: &User, change: &str) {
    let _ = broadcast::event(PageMetadataUpdated {
        page_id: page.id,
        actor_id: user.id,
        change: change.to_owned(),
        is_locked: page.is_locked,
        access: page.access.as_str().to_owned(),
        archived: page.is_archived(),
        view_props: page.view_props.clone(),
    })
    .to_others()
    .await;
}

pub async fn save_content(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Valid(input): Valid<SaveContentInput>,
) -> laravel::Result<Response> {
    user.authorize(PagePolicy::update, &page).await?;
    if input.content_json.get("type").and_then(Value::as_str) != Some("doc") {
        invalid!(content_json => "Content must be a TipTap document.");
    }

    match docs::save_content(&page, &user, input.title, &input.content_json, input.expected_version).await? {
        Ok(saved) => {
            let links = docs::page_links(&user, &saved).await.unwrap_or_else(|err| {
                tracing::warn!(page_id = saved.id, error = %err, "Could not load links for saved page");
                Value::Null
            });
            Ok(Json(json!({
                "conflict": false,
                "id": saved.id,
                "title": saved.title,
                "content_version": saved.content_version,
                "content_json": saved.content_json,
                "updated_at": saved.updated_at,
                "stats": tiptap::doc_stats(&saved.content_json),
                "headings": tiptap::extract_headings(&saved.content_json),
                "links": links,
            }))
            .into_response())
        }
        Err(conflict) => Ok((StatusCode::CONFLICT, Json(conflict)).into_response()),
    }
}

pub async fn lock(Authenticated(user): Authenticated<User>, page: Page, request: Request) -> laravel::Result<Response> {
    set_locked(user, page, true, &request).await
}

pub async fn unlock(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Response> {
    set_locked(user, page, false, &request).await
}

async fn set_locked(user: User, mut page: Page, locked: bool, request: &Request) -> laravel::Result<Response> {
    user.authorize(PagePolicy::lock, &page).await?;
    update!(page { is_locked: locked }).await?;
    broadcast_metadata(&page, &user, if locked { "locked" } else { "unlocked" }).await;
    let project = page.project().await?;
    respond_page(&page, &user, project.as_ref(), request).await
}

pub async fn archive(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Response> {
    set_archived(user, page, true, &request).await
}

pub async fn restore(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Response> {
    set_archived(user, page, false, &request).await
}

async fn set_archived(user: User, page: Page, archived: bool, request: &Request) -> laravel::Result<Response> {
    user.authorize(PagePolicy::archive, &page).await?;
    docs::set_archived(&page, archived).await?;
    let page = Page::find_or_fail(page.id).await?;
    broadcast_metadata(&page, &user, if archived { "archived" } else { "restored" }).await;
    let project = page.project().await?;
    respond_page(&page, &user, project.as_ref(), request).await
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(PagePolicy::delete, &page).await?;
    let project_id = page.project_id().await?;
    docs::soft_delete_by(&page, Some(user.id)).await?;
    broadcast_metadata(&page, &user, "deleted").await;

    if wants_json(&request) {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    let index = match project_id {
        Some(pid) => format!("/projects/{pid}/docs"),
        None => "/docs".to_owned(),
    };
    Ok(Redirect::to(index).into_response())
}

pub async fn favorite(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(PagePolicy::view, &page).await?;
    let pid = page.id as i64;
    let uid = user.id as i64;
    let oid = page.organization_id as i64;
    let now = laravel::now();
    db::query!(
        "INSERT INTO page_favorites (organization_id, page_id, user_id, created_at)
         VALUES ({oid}, {pid}, {uid}, {now})
         ON CONFLICT (page_id, user_id) DO NOTHING"
    )
    .insert()
    .await?;
    favorite_response(true, &request)
}

pub async fn unfavorite(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(PagePolicy::view, &page).await?;
    if let Some(favorite) =
        PageFavorite::first_where(PageFavorite::page_id.eq(page.id) & PageFavorite::user_id.eq(user.id)).await?
    {
        favorite.delete().await?;
    }
    favorite_response(false, &request)
}

fn favorite_response(is_favorite: bool, request: &Request) -> laravel::Result<Response> {
    if wants_json(request) {
        return Ok(Json(json!({ "is_favorite": is_favorite })).into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn move_page(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<MovePageInput>,
) -> laravel::Result<Response> {
    user.authorize(PagePolicy::move_page, &page).await?;
    let (form, request) = input.into_parts();

    let current_project_id = page.project_id().await?;
    let (scope, target_project) = match (form.scope.as_deref(), form.project_id) {
        (Some("workspace"), _) => (PageScope::Workspace, None),
        (Some("project") | None, Some(project_id)) => {
            let project = Project::find(project_id).await?.or_abort(404)?;
            if project.organization_id != page.organization_id {
                return Err(laravel::abort(404));
            }
            (PageScope::Project, Some(project))
        }
        (Some("project"), None) => invalid!(project_id => "Choose a target project."),
        (None, None) => match current_project_id {
            Some(pid) => (PageScope::Project, Some(Project::find_or_fail(pid).await?)),
            None => (PageScope::Workspace, None),
        },
        (Some(_), _) => invalid!(scope => "Scope must be project or workspace."),
    };

    let target_project_id = target_project.as_ref().map(|p| p.id);
    if target_project_id != current_project_id || scope != page.scope {
        match target_project.as_ref() {
            Some(project) => user.authorize(PagePolicy::create_in_project, project).await?,
            None => {
                let org = crate::models::Organization::find_or_fail(page.organization_id).await?;
                user.authorize(PagePolicy::create_in_org, &org).await?
            }
        }
    }

    if let Some(parent_id) = form.parent_id
        && let Some(parent) = Page::find(parent_id).await?
        && PagePolicy::view(&user, &parent).await? != Access::allow()
    {
        invalid!(parent_id => "The selected parent page does not exist.");
    }

    let moved = docs::move_page_with_actor(
        &page,
        MoveTarget {
            scope,
            project_id: target_project_id,
            parent_id: form.parent_id,
            before_page_id: form.before_page_id,
            after_page_id: form.after_page_id,
        },
        Some(user.id),
    )
    .await?;
    broadcast_metadata(&moved, &user, "moved").await;

    if wants_json(&request) {
        return Ok(Json(json!({
            "id": moved.id,
            "parent_id": moved.parent_id,
            "scope": moved.scope,
            "project_id": target_project_id,
            "sort_order": moved.sort_order,
            "url": moved.url_for(target_project_id),
        }))
        .into_response());
    }
    Ok(Redirect::to(moved.url_for(target_project_id)).into_response())
}

pub async fn redirect_page(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<RedirectPageInput>,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::move_page, &page).await?;
    let (form, request) = input.into_parts();

    let Some(target) = Page::find(form.target_page_id).await? else {
        return Err(laravel::abort(404));
    };
    if target.organization_id != page.organization_id
        || target.is_deleted()
        || PagePolicy::view(&user, &target).await? != Access::allow()
    {
        return Err(laravel::abort(404));
    }

    let updated = docs::redirect_page(&page, &target, user.id).await?;
    broadcast_metadata(&updated, &user, "moved").await;
    let target_project_id = target.project_id().await?;
    let target_url = target.url_for(target_project_id);

    if wants_json(&request) {
        return Ok(Json(json!({
            "id": updated.id,
            "moved_to_page_id": updated.moved_to_page_id,
            "moved_to_project_id": updated.moved_to_project_id,
            "url": target_url,
        }))
        .into_response());
    }
    Ok(Redirect::to(target_url).into_response())
}

fn parse_access(raw: &str) -> laravel::Result<PageAccess> {
    match raw {
        "public" => Ok(PageAccess::Public),
        "private" => Ok(PageAccess::Private),
        _ => invalid!(access => "Access must be public or private."),
    }
}

pub async fn update_access(
    Authenticated(user): Authenticated<User>,
    mut page: Page,
    input: ValidRequest<UpdateAccessInput>,
) -> laravel::Result<Response> {
    user.authorize(PagePolicy::manage_access, &page).await?;
    let (form, request) = input.into_parts();
    let access = parse_access(&form.access)?;
    update!(page { access }).await?;
    broadcast_metadata(&page, &user, "access").await;
    let project = page.project().await?;
    respond_page(&page, &user, project.as_ref(), &request).await
}

pub async fn store_share(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<StoreShareInput>,
) -> laravel::Result<Response> {
    user.authorize(PagePolicy::manage_access, &page).await?;
    let (form, request) = input.into_parts();

    let role = match form.role.as_deref().unwrap_or("viewer") {
        "viewer" => PageShareRole::Viewer,
        "editor" => PageShareRole::Editor,
        _ => invalid!(role => "Role must be viewer or editor."),
    };
    let subject_type = match form.subject_type.as_str() {
        "user" => {
            let is_member = OrganizationMember::query()
                .filter(
                    OrganizationMember::organization_id.eq(page.organization_id)
                        & OrganizationMember::user_id.eq(form.subject_id),
                )
                .exists()
                .await?;
            if !is_member {
                invalid!(subject_id => "The selected user is not a member of this organization.");
            }
            PageShareSubjectType::User
        }
        "project_role" => {
            if page.scope == PageScope::Workspace {
                invalid!(subject_type => "Project roles can only be granted on project docs.");
            }
            let role_exists = ProjectRole::query()
                .filter(ProjectRole::id.eq(form.subject_id) & ProjectRole::organization_id.eq(page.organization_id))
                .exists()
                .await?;
            if !role_exists {
                invalid!(subject_id => "The selected project role does not exist.");
            }
            PageShareSubjectType::ProjectRole
        }
        _ => invalid!(subject_type => "Subject type must be user or project_role."),
    };

    match PageShare::first_where(
        PageShare::page_id.eq(page.id)
            & PageShare::subject_type.eq(subject_type)
            & PageShare::subject_id.eq(form.subject_id),
    )
    .await?
    {
        Some(mut share) => {
            update!(share { role }).await?;
        }
        None => {
            create!(PageShare {
                organization_id: page.organization_id,
                page_id: page.id,
                subject_type,
                subject_id: form.subject_id,
                role,
                created_by_id: user.id,
            })
            .await?;
        }
    }

    shares_response(&page, &request).await
}

pub async fn destroy_share(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_share: PageShare,
    request: Request,
) -> laravel::Result<Response> {
    if page_share.page_id != page.id {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::manage_access, &page).await?;
    page_share.delete().await?;
    shares_response(&page, &request).await
}

async fn shares_response(page: &Page, request: &Request) -> laravel::Result<Response> {
    if wants_json(request) {
        return Ok(Json(json!({ "shares": shares_for(page).await? })).into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn attach_label(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<AttachLabelInput>,
) -> laravel::Result<Response> {
    user.authorize(PagePolicy::update, &page).await?;
    let (form, request) = input.into_parts();

    let label = match (form.page_label_id, form.name.as_deref().map(str::trim)) {
        (Some(label_id), _) => {
            PageLabel::first_where(PageLabel::id.eq(label_id) & PageLabel::organization_id.eq(page.organization_id))
                .await?
        }
        (None, Some(name)) if !name.is_empty() => {
            match PageLabel::first_where(PageLabel::organization_id.eq(page.organization_id) & PageLabel::name.eq(name))
                .await?
            {
                Some(existing) => Some(existing),
                None => Some(
                    create!(PageLabel {
                        organization_id: page.organization_id,
                        name,
                        color: form.color.as_deref().unwrap_or("#0C66E4"),
                    })
                    .await?,
                ),
            }
        }
        _ => None,
    };
    let Some(label) = label else {
        invalid!(page_label_id => "The selected label does not belong to this organization.");
    };

    let pid = page.id as i64;
    let lid = label.id as i64;
    let oid = page.organization_id as i64;
    let now = laravel::now();
    db::query!(
        "INSERT INTO page_label_assignments (organization_id, page_id, page_label_id, created_at)
         VALUES ({oid}, {pid}, {lid}, {now})
         ON CONFLICT (page_id, page_label_id) DO NOTHING"
    )
    .insert()
    .await?;

    let project = page.project().await?;
    respond_page(&page, &user, project.as_ref(), &request).await
}

pub async fn detach_label(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_label: PageLabel,
    request: Request,
) -> laravel::Result<Response> {
    if page_label.organization_id != page.organization_id {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::update, &page).await?;
    if let Some(assignment) = PageLabelAssignment::first_where(
        PageLabelAssignment::page_id.eq(page.id) & PageLabelAssignment::page_label_id.eq(page_label.id),
    )
    .await?
    {
        assignment.delete().await?;
    }
    let project = page.project().await?;
    respond_page(&page, &user, project.as_ref(), &request).await
}

pub async fn save_as_template(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<SaveAsTemplateInput>,
) -> laravel::Result<Response> {
    user.authorize(PageTemplatePolicy::create_from_page, &page).await?;
    let (form, request) = input.into_parts();

    let name = form
        .name
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| page.title.clone());
    let slug = format!("{}-{}", docs::slugify(&name), laravel::str::random(6).to_lowercase());
    let template = create!(PageTemplate {
        organization_id: Some(page.organization_id),
        slug: &slug,
        name: &name,
        description: form.description.as_deref(),
        category: form.category.as_deref().unwrap_or("custom"),
        icon_emoji: page.icon_emoji.as_deref(),
        cover_color: page.cover_color.as_deref(),
        content_json: tiptap::sanitize_doc_for_page(&page.content_json),
        is_system: false,
        created_by_id: Some(user.id),
    })
    .await?;

    if wants_json(&request) {
        return Ok(Created(template).into_response());
    }
    inertia::flash("toast", format!("Saved \"{}\" as a template.", template.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy_template(
    Authenticated(user): Authenticated<User>,
    page_template: PageTemplate,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(PageTemplatePolicy::view, &page_template).await?;
    user.authorize(PageTemplatePolicy::delete, &page_template).await?;
    page_template.delete().await?;
    if wants_json(&request) {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn promote_confluence_draft(
    Authenticated(user): Authenticated<User>,
    project: Project,
    imported_doc_draft: ImportedDocDraft,
    input: ValidRequest<PromoteDraftInput>,
) -> laravel::Result<Response> {
    if imported_doc_draft.project_id != project.id {
        return Err(laravel::abort(404));
    }
    authorize_promotion(&user, &project).await?;
    let (form, request) = input.into_parts();

    let (page, created) =
        docs::promote_confluence_draft(&user, &project, &imported_doc_draft, form.force_new.unwrap_or(false)).await?;
    let url = page.url_for(Some(project.id));
    if wants_json(&request) {
        let body = json!({ "page": { "id": page.id, "title": page.title, "url": url }, "created": created });
        return Ok(if created {
            Created(body).into_response()
        } else {
            Json(body).into_response()
        });
    }
    Ok(Redirect::to(url).into_response())
}

pub async fn promote_confluence_batch(
    Authenticated(user): Authenticated<User>,
    project: Project,
    confluence_import_batch: ConfluenceImportBatch,
    request: Request,
) -> laravel::Result<Response> {
    if confluence_import_batch.project_id != project.id {
        return Err(laravel::abort(404));
    }
    authorize_promotion(&user, &project).await?;

    let drafts = ImportedDocDraft::query()
        .filter(ImportedDocDraft::batch_id.eq(confluence_import_batch.id))
        .order_by(ImportedDocDraft::id.asc())
        .get()
        .await?;
    let pages = docs::promote_confluence_batch(&user, &project, &drafts).await?;
    let payload: Vec<Value> = pages
        .iter()
        .map(|p| json!({ "id": p.id, "title": p.title, "parent_id": p.parent_id, "url": p.url_for(Some(project.id)) }))
        .collect();

    if wants_json(&request) {
        return Ok(Created(json!({ "pages": payload })).into_response());
    }
    inertia::flash("toast", format!("Promoted {} page(s) to Native Docs.", pages.len()))?;
    Ok(Redirect::to(format!("/projects/{}/docs", project.id)).into_response())
}

async fn authorize_promotion(user: &User, project: &Project) -> laravel::Result<()> {
    if user.can(ProjectPolicy::administer, project).await? {
        return Ok(());
    }
    user.authorize(PagePolicy::create_in_project, project).await
}
