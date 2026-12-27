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

use crate::events::PageMetadataUpdated;
use crate::http::handlers::{page_approvals, page_databases, page_public_links};
use crate::models::{
    DocsPermission, Group, OrganizationMember, Page, PageAccess, PageAsset, PageChangeRequest, PageChangeRequestStatus,
    PageComment, PageCommentReaction, PageContentType, PageFavorite, PageLabel, PageLabelAssignment, PageMute,
    PagePolicy, PageScope, PageShare, PageShareRole, PageShareSubjectType, PageSpace, PageSpacePolicy, PageTemplate,
    PageTemplatePolicy, PageVersion, PageViewSource, PageWatcher, Project, ProjectRole, User,
    space_requires_change_requests,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::docs::{self, MoveSpaceTarget, NewSpacePage};
use crate::services::page_redirects;
use crate::services::page_search::PageSearchService;
use crate::services::tiptap::{self, ImportLinkContext};
use crate::services::{
    docs_analytics, docs_cql, docs_home, docs_permissions, docs_publishing, docs_spaces, docs_template_locale,
    docs_templates,
};
use compasify_core::services::org_context::ensure_user_has_organization;

pub fn wants_json(request: &Request) -> bool {
    request.wants_json() && request.header("x-inertia").is_none()
}

#[laravel::query]
pub struct DocsIndexQuery {
    #[default]
    pub archived: bool,
    /// Project key or ID, or `GENERAL`.
    pub project: Option<String>,
}

#[laravel::query]
pub struct PageSearchQuery {
    #[default]
    pub q: String,
    pub cql: Option<String>,
    /// Project key or ID, or `GENERAL`.
    pub project: Option<String>,
    pub label: Option<String>,
    pub author: Option<String>,
    pub updated_after: Option<String>,
    pub status: Option<String>,
    pub verified: Option<String>,
    pub access: Option<String>,
    #[serde(rename = "type")]
    pub content_type: Option<String>,
    #[default]
    pub archived: bool,
    pub limit: Option<usize>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StorePageInput {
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
    #[validate(max_length(2000))]
    pub external_url: Option<String>,
    pub set_as_space_home: Option<bool>,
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
    pub space_id: Option<u64>,
    #[serde(alias = "project_key")]
    #[validate(max_length(64))]
    pub space_key: Option<String>,
    #[validate(max_length(16))]
    pub scope: Option<String>,
    /// Accepts that public links go along out of a project that requires approval. Without it such a
    /// move answers 409 with `confirm_public_links: true`.
    #[serde(default)]
    pub confirm_public_links: bool,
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
    pub space_id: Option<u64>,
    pub project_id: Option<u64>,
}

pub async fn workspace_index(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<DocsIndexQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let member = PagePolicy::membership(&user, org.id).await?;
    let is_guest = member.as_ref().is_some_and(|m| m.role.is_guest());
    let space = if let Some(ref key_or_id) = query.project {
        docs_spaces::resolve_space(org.id, key_or_id).await?.or_abort(404)?
    } else if is_guest {
        docs_spaces::list_visible_spaces(&user, org.id, false)
            .await?
            .into_iter()
            .next()
            .or_abort(404)?
    } else {
        docs_spaces::ensure_default_workspace_space(org.id, user.id).await?
    };
    user.authorize(PageSpacePolicy::view, &space).await?;
    docs::ensure_system_templates().await?;

    let space_project = match space.project_id {
        Some(pid) => Project::find(pid).await?,
        None => None,
    };
    let payload = build_space_index_payload(&user, org.id, &space, space_project.as_ref(), query.archived).await?;
    render_index(payload, &request)
}

pub async fn project_index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<DocsIndexQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let space = docs_spaces::ensure_project_space(&project, user.id).await?;
    user.authorize(PageSpacePolicy::view, &space).await?;
    docs::ensure_system_templates().await?;

    let payload =
        build_space_index_payload(&user, project.organization_id, &space, Some(&project), query.archived).await?;
    render_index(payload, &request)
}

pub async fn build_space_index_payload(
    user: &User,
    organization_id: u64,
    space: &PageSpace,
    project: Option<&Project>,
    archived: bool,
) -> laravel::Result<Value> {
    let is_guest = PagePolicy::membership(user, organization_id)
        .await?
        .is_some_and(|m| m.role.is_guest());

    let tree = docs::tree_items_in_space(user, space, archived).await?;
    let blog_posts = docs_spaces::space_blog_posts(user, space, 25).await?;
    let home_page = if let Some(home_id) = space.home_page_id
        && let Some(home) = Page::find(home_id).await?
        && !home.is_deleted()
        && PagePolicy::view(user, &home).await? == Access::allow()
    {
        let mut dto = docs::page_dto(&home, user, project).await?;
        if is_guest {
            redact_guest_user_fields(&mut dto);
        }
        Some(dto)
    } else {
        None
    };

    let visible_spaces = docs_spaces::list_visible_spaces(user, organization_id, false).await?;
    let spaces_dto = docs_spaces::space_dtos(&visible_spaces).await?;

    let can_create = docs_permissions::can_create_in_space(user, space, None).await?;
    let can_admin_space = PageSpacePolicy::has_permission(user, space, DocsPermission::AdminSpace).await?;
    let space_permissions = docs_spaces::viewer_space_permissions(user, space).await?;
    let templates = if is_guest {
        Vec::new()
    } else {
        templates_for_scope(user, organization_id, Some(space.id), space.project_id).await?
    };

    let mut payload = json!({
        "space": docs_spaces::space_dto(space, project),
        "spaces": spaces_dto,
        "tree": tree,
        "recent": recent_from_tree(&tree),
        "mine": docs_home::personal_lists(user, organization_id).await?,
        "blogPosts": blog_posts,
        "homePage": home_page,
        "templates": templates,
        "canCreate": can_create,
        "canAdminSpace": can_admin_space,
        "spacePermissions": space_permissions,
        "aiEnabled": crate::services::page_ai::is_ai_enabled_for_org(organization_id).await.unwrap_or(false),
    });
    if let Some(proj) = project {
        payload["project"] = json!(proj);
    }
    Ok(payload)
}

pub fn render_index(payload: Value, request: &Request) -> laravel::Result<Response> {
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

pub async fn templates_for(user: &User, organization_id: u64) -> laravel::Result<Vec<Value>> {
    templates_for_scope(user, organization_id, None, None).await
}

pub async fn templates_for_scope(
    user: &User,
    organization_id: u64,
    space_id: Option<u64>,
    project_id: Option<u64>,
) -> laravel::Result<Vec<Value>> {
    let templates = PageTemplate::query()
        .filter(PageTemplate::organization_id.is_null() | PageTemplate::organization_id.eq(organization_id))
        .order_by(PageTemplate::is_system.desc())
        .order_by(PageTemplate::name.asc())
        .get()
        .await?;
    let can_delete_any = PagePolicy::is_org_admin(user, organization_id).await?;
    Ok(templates
        .into_iter()
        .filter(|t| {
            let matches_space = match (space_id, t.space_id) {
                (_, None) | (None, _) => true,
                (Some(sid), Some(tsid)) => sid == tsid,
            };
            let matches_project = match (project_id, t.project_id) {
                (_, None) | (None, _) => true,
                (Some(pid), Some(tpid)) => pid == tpid,
            };
            matches_space && matches_project
        })
        .map(|t| docs_template_locale::localize(t, &user.locale))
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
                "space_id": t.space_id,
                "project_id": t.project_id,
                "variables_schema": t.variables_schema,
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
    let (form, request) = input.into_parts();

    let space = if let Some(sid) = form.space_id {
        let sp = PageSpace::find(sid).await?.or_abort(404)?;
        if sp.organization_id != org.id || sp.is_archived() {
            return Err(laravel::abort(404));
        }
        sp
    } else if let Some(ref key) = form.space_key {
        let sp = docs_spaces::resolve_space(org.id, key).await?.or_abort(404)?;
        if sp.is_archived() {
            return Err(laravel::abort(404));
        }
        sp
    } else {
        docs_spaces::ensure_default_workspace_space(org.id, user.id).await?
    };

    user.authorize(PageSpacePolicy::view, &space).await?;
    if !docs_permissions::can_create_in_space(&user, &space, form.parent_id).await? {
        return Err(laravel::abort_with(
            403,
            "You do not have permission to create pages here.",
        ));
    }

    let project = match space.project_id {
        Some(pid) => Project::find(pid).await?,
        None => None,
    };
    let page = create_from_input(&user, org.id, &space, project.as_ref(), form).await?;
    created_response(&page, project.as_ref().map(|p| p.id), &request)
}

pub async fn store_project(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StorePageInput>,
) -> laravel::Result<Response> {
    let space = docs_spaces::ensure_project_space(&project, user.id).await?;
    user.authorize(PageSpacePolicy::view, &space).await?;
    let (form, request) = input.into_parts();
    if !docs_permissions::can_create_in_space(&user, &space, form.parent_id).await? {
        return Err(laravel::abort_with(
            403,
            "You do not have permission to create docs in this project.",
        ));
    }
    let page = create_from_input(&user, project.organization_id, &space, Some(&project), form).await?;
    created_response(&page, Some(project.id), &request)
}

pub async fn build_import_link_context(organization_id: u64) -> laravel::Result<ImportLinkContext> {
    let known_issue_keys = crate::host::current().list_org_issue_keys(organization_id).await?;
    Ok(ImportLinkContext { known_issue_keys })
}

pub async fn search_pages(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<PageSearchQuery>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let limit = query.limit.unwrap_or(20).clamp(1, 50);

    if let Some(raw_cql) = query.cql.as_deref() {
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
        match docs_cql::search(&user, org.id, trimmed, limit, query.archived).await {
            Ok(pages) => {
                return Ok(Json(json!({
                    "pages": pages,
                    "items": pages,
                    "total": pages.len(),
                }))
                .into_response());
            }
            Err(docs_cql::CqlExecError::Cql(err)) => {
                return Ok((StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "cql_error": err }))).into_response());
            }
            Err(docs_cql::CqlExecError::Framework(err)) => return Err(err),
        }
    }

    let structured = docs_cql::StructuredSearchFilter {
        q: Some(query.q.clone()),
        space: query.project,
        label: query.label,
        author: query.author,
        updated_after: query.updated_after,
        status: query.status,
        verified: query.verified,
        access: query.access,
        content_type: query.content_type,
    };

    if structured.has_filters() {
        match docs_cql::search_structured(&user, org.id, &structured, limit, query.archived).await {
            Ok(pages) => {
                return Ok(Json(json!({
                    "pages": pages,
                    "items": pages,
                    "total": pages.len(),
                }))
                .into_response());
            }
            Err(docs_cql::CqlExecError::Cql(err)) => {
                return Ok((StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "cql_error": err }))).into_response());
            }
            Err(docs_cql::CqlExecError::Framework(err)) => return Err(err),
        }
    }

    let pages = PageSearchService::search(&user, org.id, &query.q, limit, query.archived).await?;
    Ok(Json(json!({
        "pages": pages,
        "items": pages,
        "total": pages.len(),
    }))
    .into_response())
}

async fn create_from_input(
    user: &User,
    organization_id: u64,
    space: &PageSpace,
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

    let content_type = match form.content_type.as_deref().unwrap_or("page").trim() {
        "page" => PageContentType::Page,
        "blog_post" => PageContentType::BlogPost,
        "folder" => PageContentType::Folder,
        "database" => PageContentType::Database,
        "smart_link" => PageContentType::SmartLink,
        "whiteboard" => PageContentType::Whiteboard,
        "spreadsheet" => PageContentType::Spreadsheet,
        "design" => PageContentType::Design,
        "presentation" => PageContentType::Presentation,
        "interface" => PageContentType::Interface,
        _ => {
            invalid!(content_type => "Content type must be page, blog_post, folder, database, smart_link, whiteboard, spreadsheet, design, presentation, or interface.")
        }
    };
    let clean_external_url = if content_type == PageContentType::SmartLink {
        let raw = form.external_url.as_deref().unwrap_or("").trim();
        let lower = raw.to_ascii_lowercase();
        if raw.is_empty() || !(lower.starts_with("http://") || lower.starts_with("https://")) {
            invalid!(external_url => "A valid http(s) URL is required for a Smart Link.");
        }
        Some(raw.to_owned())
    } else {
        None
    };
    let access = parse_access(form.access.as_deref().unwrap_or("public"))?;
    let mut title = form.title.filter(|t| !t.trim().is_empty());
    if title.is_none() {
        title = match content_type {
            PageContentType::Folder => Some("Untitled folder".to_owned()),
            PageContentType::Database => Some("Untitled database".to_owned()),
            PageContentType::Whiteboard => Some("Untitled whiteboard".to_owned()),
            PageContentType::Spreadsheet => Some("Untitled spreadsheet".to_owned()),
            PageContentType::Design => Some("Untitled design".to_owned()),
            PageContentType::Presentation => Some("Untitled presentation".to_owned()),
            PageContentType::Interface => Some("Untitled design".to_owned()),
            PageContentType::SmartLink => Some(
                clean_external_url
                    .as_deref()
                    .map(default_title_from_url)
                    .unwrap_or_else(|| "Untitled link".to_owned()),
            ),
            _ => None,
        };
    }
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
        let template = docs_template_locale::localize(template, &user.locale);
        let resolver = docs_templates::TemplateVariableResolver::new(user, Some(space), project, form.template_inputs);
        let resolved_template_title = resolver.resolve_title(&template.name);
        title = title
            .map(|t| resolver.resolve_title(&t))
            .or(Some(resolved_template_title));
        icon_emoji = icon_emoji.or(template.icon_emoji.clone());
        cover_color = cover_color.or(template.cover_color.clone());
        content_json = content_json.or_else(|| Some(resolver.resolve_doc(&template.content_json)));
    }

    if let Some(parent_id) = form.parent_id {
        let parent = Page::find(parent_id).await?.or_abort(422)?;
        if PagePolicy::view(user, &parent).await? != Access::allow() {
            invalid!(parent_id => "The selected parent page does not exist.");
        }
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

    if let Some(ref ext_url) = clean_external_url {
        let mut props = page.properties.clone();
        if !props.is_object() {
            props = json!({});
        }
        if let Some(obj) = props.as_object_mut() {
            obj.insert("external_url".to_owned(), json!(ext_url));
        }
        update!(page { properties: props }).await?;
    } else if content_type == PageContentType::Database {
        let db_row =
            page_databases::create_default_database_for_page(organization_id, space.id, page.id, &page.title, user.id)
                .await?;
        let mut props = page.properties.clone();
        if !props.is_object() {
            props = json!({});
        }
        if let Some(obj) = props.as_object_mut() {
            obj.insert("database_id".to_owned(), json!(db_row.id));
        }
        update!(page { properties: props }).await?;
    }

    if form.set_as_space_home == Some(true) && content_type == PageContentType::Page {
        let can_admin = PageSpacePolicy::has_permission(user, space, DocsPermission::AdminSpace).await?;
        if (can_admin || space.home_page_id.is_none())
            && let Some(mut mutable_space) = PageSpace::find(space.id).await?
        {
            update!(mutable_space {
                home_page_id: Some(page.id),
            })
            .await?;
        }
    }

    Ok(page)
}

fn default_title_from_url(url: &str) -> String {
    let without_scheme = url
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(url)
        .trim_end_matches('/');
    let host_and_path = without_scheme.split(['?', '#']).next().unwrap_or(without_scheme);
    let label = host_and_path.chars().take(80).collect::<String>();
    if label.is_empty() {
        "Untitled link".to_owned()
    } else {
        label
    }
}

fn created_response(page: &Page, project_id: Option<u64>, request: &Request) -> laravel::Result<Response> {
    let url = page.url_for(project_id);
    if wants_json(request) {
        return Ok(Created(json!({
            "id": page.id,
            "title": page.title,
            "scope": page.scope,
            "space_id": page.space_id,
            "content_type": page.content_type,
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
    let is_guest = PagePolicy::membership(&user, page.organization_id)
        .await?
        .is_some_and(|m| m.role.is_guest());
    if let Some((target, final_project_id)) = page_redirects::resolve_final_target(page.id, None).await? {
        if target.is_deleted()
            || target.organization_id != page.organization_id
            || PagePolicy::view(&user, &target).await? != Access::allow()
        {
            return Err(laravel::abort(404));
        }
        let target_url = target.url_for(final_project_id.filter(|_| !is_guest));
        return Ok(Redirect::to(target_url).into_response());
    }
    if page.is_deleted() || page.moved_to_page_id.is_some() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;

    let project = page.project().await?;
    let address = page.url_for(project.as_ref().map(|p| p.id).filter(|_| !is_guest));
    if let Some(redirect) = to_address(&address, &request) {
        return Ok(redirect);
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
    if let Some(redirect) = to_address(&page.url_for(Some(project.id)), &request) {
        return Ok(redirect);
    }
    render_show(&user, page, Some(project), &request).await
}

/// Docs and designs open at their own address, in their project when they have one.
fn to_address(address: &str, request: &Request) -> Option<Response> {
    if wants_json(request) || request.path() == address {
        return None;
    }
    let query = request.uri().query().map_or(String::new(), |query| format!("?{query}"));
    Some(Redirect::to(format!("{address}{query}")).into_response())
}

fn redact_guest_user_summary(entry: &mut Value) {
    if let Some(obj) = entry.as_object_mut() {
        obj.insert("email".to_owned(), Value::Null);
    }
}

fn redact_guest_user_fields(page_dto: &mut Value) {
    if let Some(owner) = page_dto.get_mut("owner") {
        redact_guest_user_summary(owner);
    }
    if let Some(verified_by) = page_dto.get_mut("verified_by") {
        redact_guest_user_summary(verified_by);
    }
}

async fn render_show(
    user: &User,
    page: Page,
    project: Option<Project>,
    request: &Request,
) -> laravel::Result<Response> {
    let is_guest = PagePolicy::membership(user, page.organization_id)
        .await?
        .is_some_and(|m| m.role.is_guest());
    let space = match page.resolve_space().await? {
        Some(sp) => sp,
        None => match project.as_ref() {
            Some(p) => docs_spaces::ensure_project_space(p, user.id).await?,
            None => docs_spaces::ensure_default_workspace_space(page.organization_id, user.id).await?,
        },
    };
    let access = docs_permissions::effective_access_summary(user, &page).await?;

    let mut page_dto = docs::page_dto(&page, user, project.as_ref()).await?;
    if page_dto.get("properties").is_none() {
        page_dto["properties"] = page.properties.clone();
    }
    page_dto["has_restricted_ancestor"] = json!(access.ancestor_restricted);
    page_dto["restricted_ancestor"] = json!(access.restricted_ancestor);
    if is_guest {
        redact_guest_user_fields(&mut page_dto);
    }

    let viewer_key = docs_analytics::viewer_key_for_request(Some(user), request);
    if let Err(err) = docs_analytics::record_page_view(&page, Some(user), PageViewSource::Web, &viewer_key).await {
        tracing::warn!("Failed to record web page view for page {}: {err}", page.id);
    }

    let issue_previews = docs::issue_previews(user, &page).await?;
    let watchers = if is_guest {
        Vec::new()
    } else {
        watchers_for(&page).await?
    };
    let muted = PageMute::is_muted(user.id, page.id).await?;

    if wants_json(request) {
        let mut payload = page_dto;
        payload["issuePreviews"] = json!(issue_previews);
        payload["links"] = docs::page_links(user, &page).await?;
        payload["watchers"] = json!(watchers);
        payload["muted"] = json!(muted);
        return Ok(Json(payload).into_response());
    }

    let tree = if page.content_type.is_in_design_library() {
        Vec::new()
    } else {
        docs::tree_items_in_space(user, &space, false).await?
    };
    let can_edit = access.editable && !page.is_locked && !page.is_archived();
    let can_manage = access.restrictable;
    let can_comment = access.commentable && !page.is_archived();
    let can_create = docs_permissions::can_create_in_space(user, &space, None).await?;
    let can_save_template = user.can(PageTemplatePolicy::create_from_page, &page).await?;

    let mut contributors = docs::contributors(&page).await?;
    if is_guest {
        for c in &mut contributors {
            redact_guest_user_summary(c);
        }
    }

    let (shares, org_labels, project_roles, groups, templates) = if is_guest {
        (Vec::new(), Vec::new(), json!([]), json!([]), Vec::new())
    } else {
        let shares = shares_for(&page).await?;
        let org_labels = PageLabel::query()
            .filter(PageLabel::organization_id.eq(page.organization_id))
            .order_by(PageLabel::name.asc())
            .get()
            .await?;
        let project_roles = if page.scope == PageScope::Project {
            json!(
                ProjectRole::query()
                    .filter(ProjectRole::organization_id.eq(page.organization_id))
                    .order_by(ProjectRole::name.asc())
                    .get()
                    .await?
            )
        } else {
            json!([])
        };
        let groups = Group::query()
            .filter(Group::organization_id.eq(page.organization_id))
            .order_by(Group::name.asc())
            .get()
            .await?
            .into_iter()
            .map(|g| json!({ "id": g.id, "name": g.name, "slug": g.slug }))
            .collect::<Vec<_>>();
        let templates = templates_for_scope(user, page.organization_id, Some(space.id), space.project_id).await?;
        (shares, org_labels, project_roles, json!(groups), templates)
    };

    let approval = if is_guest {
        None
    } else {
        page_approvals::latest_approval_dto(&page, user).await?
    };
    let public_links = if !is_guest && access.restrictable {
        page_public_links::list_for_page_dtos(page.id).await?
    } else {
        Vec::new()
    };
    let can_approve = !is_guest && (can_edit || access.restrictable || access.can_admin_space);
    let can_verify = !is_guest && access.restrictable;
    let require_change_requests = space_requires_change_requests(&space);
    let can_suggest =
        !page.is_locked && !page.is_archived() && !require_change_requests && (access.editable || access.commentable);
    let can_approve_change_requests =
        !is_guest && (access.restrictable || access.can_admin_space || page.owned_by_id == user.id);
    let change_request_count = PageChangeRequest::query()
        .filter(
            PageChangeRequest::page_id.eq(page.id)
                & PageChangeRequest::status.is_in(&[PageChangeRequestStatus::Open, PageChangeRequestStatus::Approved]),
        )
        .count()
        .await?;

    let visible_spaces = docs_spaces::list_visible_spaces(user, page.organization_id, false).await?;
    let spaces_dto = docs_spaces::space_dtos(&visible_spaces).await?;

    let mut payload = json!({
        "page": page_dto,
        "space": docs_spaces::space_dto(&space, project.as_ref()),
        "spaces": spaces_dto,
        "project": project,
        "tree": tree,
        "issuePreviews": issue_previews,
        "links": docs::page_links(user, &page).await?,
        "contributors": contributors,
        "stats": tiptap::doc_stats(&page_dto["content_json"]),
        "headings": tiptap::extract_headings(&page_dto["content_json"]),
        "assets": assets_for(&page).await?,
        "versions": versions_for(&page).await?,
        "comments": comments_for(&page, user).await?,
        "shares": shares,
        "watchers": watchers,
        "muted": muted,
        "properties": page.properties,
        "orgLabels": org_labels,
        "projectRoles": project_roles,
        "groups": groups,
        "templates": templates,
        "approval": approval,
        "publicLinks": public_links,
        "restrictedAncestor": access.restricted_ancestor,
        "requireChangeRequests": require_change_requests,
        "changeRequestCount": change_request_count,
        "aiEnabled": crate::services::page_ai::is_ai_enabled_for_org(page.organization_id).await.unwrap_or(false),
        "permissions": {
            "canEdit": can_edit,
            "canManage": can_manage,
            "canComment": can_comment,
            "canCreate": can_create,
            "canSaveTemplate": can_save_template,
            "canExport": access.exportable,
            "canDelete": access.deletable,
            "canRestrict": access.restrictable,
            "canAdminSpace": access.can_admin_space,
            "canApprove": can_approve,
            "canVerify": can_verify,
            "canSuggest": can_suggest,
            "canApproveChangeRequests": can_approve_change_requests,
        },
    });
    payload["publishing"] = json!(docs_publishing::publishing_dto(&page, &space).await?);

    Ok(inertia::render("Docs/Show", props! { "docs" => payload }).into_response())
}

pub async fn assets_for(page: &Page) -> laravel::Result<Vec<Value>> {
    Ok(PageAsset::query()
        .filter(PageAsset::page_id.eq(page.id))
        .order_by(PageAsset::created_at.desc())
        .get()
        .await?
        .into_iter()
        .map(|a| asset_dto(&a))
        .collect())
}

pub fn asset_dto(asset: &PageAsset) -> Value {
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

pub async fn versions_for(page: &Page) -> laravel::Result<Vec<Value>> {
    let versions = PageVersion::query()
        .filter(PageVersion::page_id.eq(page.id))
        .with(PageVersion::author)
        .order_by(PageVersion::version_number.desc())
        .limit(100)
        .get()
        .await?;
    Ok(versions.iter().map(version_summary).collect())
}

pub fn version_summary(version: &PageVersion) -> Value {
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

pub async fn watchers_for(page: &Page) -> laravel::Result<Vec<Value>> {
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

pub async fn comments_for(page: &Page, viewer: &User) -> laravel::Result<Vec<Value>> {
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

pub fn comment_dto(comment: &PageComment, reactions: &[PageCommentReaction], viewer_id: u64) -> Value {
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
            PageShareSubjectType::Group => Group::find(share.subject_id).await?.map(|g| g.name),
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
        let prev_title = page.title.clone();
        let title = docs::normalize_title(title);
        let slug = docs::slugify(&title);
        update!(page {
            title: &title,
            slug: &slug
        })
        .await?;
        if page.title != prev_title {
            docs::on_page_content_or_title_changed(&mut page, user.id).await?;
            docs::dispatch_page_updated_event(&page, user.id, vec!["title".to_owned()]).await;
        }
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
            match key.as_str() {
                "full_width" | "show_cover" | "show_outline" | "compact_density" if value.is_boolean() => {
                    merged[key] = value.clone();
                }
                "page_width" => {
                    if let Some(mode) = value.as_str()
                        && matches!(mode, "narrow" | "wide" | "max")
                    {
                        merged[key] = json!(mode);
                    }
                }
                "title_align" => {
                    if let Some(align) = value.as_str()
                        && matches!(align, "left" | "center")
                    {
                        merged[key] = json!(align);
                    }
                }
                "cover_width" => {
                    if let Some(mode) = value.as_str()
                        && matches!(mode, "full" | "fixed")
                    {
                        merged[key] = json!(mode);
                    }
                }
                "cover_position" => {
                    if let Some(pos) = value.as_f64() {
                        merged[key] = json!(pos.round().clamp(0.0, 100.0) as i64);
                    }
                }
                "cover_image_url" => {
                    if value.is_null() {
                        merged[key] = Value::Null;
                    } else if let Some(raw) = value.as_str() {
                        let url = raw.trim();
                        if url.chars().count() <= 512 && (url.starts_with('/') || url.starts_with("https://")) {
                            merged[key] = json!(url);
                        }
                    }
                }
                "banner_status" => {
                    if value.is_null() {
                        merged[key] = Value::Null;
                    } else if let Some(obj) = value.as_object() {
                        let label = obj
                            .get("label")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(|s| s.chars().take(64).collect::<String>());
                        let color = obj
                            .get("color")
                            .and_then(Value::as_str)
                            .filter(|c| matches!(*c, "neutral" | "yellow" | "blue" | "green" | "purple" | "red"))
                            .unwrap_or("neutral");
                        if let Some(clean_label) = label {
                            merged[key] = json!({ "label": clean_label, "color": color });
                        }
                    }
                }
                _ => {}
            }
        }
        update!(page { view_props: merged }).await?;
    }
    if let Sometimes::Present(properties) = form.properties {
        let sanitized = match tiptap::sanitize_page_properties(&properties) {
            Ok(val) => val,
            Err(msg) => invalid!(properties => msg),
        };
        let mut next_url = None;
        if page.content_type == PageContentType::SmartLink
            && let Some(url) = properties.get("external_url").and_then(Value::as_str).map(str::trim)
        {
            let lower = url.to_ascii_lowercase();
            if !lower.starts_with("http://") && !lower.starts_with("https://") {
                invalid!(properties => "A valid http(s) URL is required for a Smart Link.");
            }
            next_url = Some(json!(url));
        }
        let link_changed = next_url.is_some() && page.properties.get("external_url") != next_url.as_ref();
        // Read again under a lock: a whiteboard saves itself while someone edits the other properties.
        page = db::transaction(async |_| {
            let mut current = Page::query()
                .filter(Page::id.eq(page.id))
                .lock_for_update()
                .first()
                .await?
                .or_abort(404)?;
            let mut next = sanitized.clone();
            docs::keep_page_type_properties(&current, &mut next);
            if let Some(url) = &next_url {
                next["external_url"] = url.clone();
            }
            update!(current { properties: next }).await?;
            Ok(current)
        })
        .await?;
        if link_changed {
            docs::on_page_content_or_title_changed(&mut page, user.id).await?;
        }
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

pub async fn broadcast_metadata(page: &Page, user: &User, change: &str) {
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
            let hydrated =
                crate::http::handlers::page_synced_blocks::hydrate_synced_blocks_for_viewer(&user, &saved.content_json)
                    .await?;
            let links = docs::page_links(&user, &saved).await.unwrap_or_else(|err| {
                tracing::warn!(page_id = saved.id, error = %err, "Could not load links for saved page");
                Value::Null
            });
            Ok(Json(json!({
                "conflict": false,
                "id": saved.id,
                "title": saved.title,
                "content_version": saved.content_version,
                "content_json": hydrated,
                "updated_at": saved.updated_at,
                "edited_after_approval": saved.edited_after_approval,
                "approval_status": saved.approval_status,
                "stats": tiptap::doc_stats(&hydrated),
                "headings": tiptap::extract_headings(&hydrated),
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
    let current_space = match page.resolve_space().await? {
        Some(sp) => sp,
        None => match current_project_id {
            Some(pid) => {
                let p = Project::find_or_fail(pid).await?;
                docs_spaces::ensure_project_space(&p, user.id).await?
            }
            None => docs_spaces::ensure_default_workspace_space(page.organization_id, user.id).await?,
        },
    };

    let (target_space, scope, target_project) = if let Some(sid) = form.space_id {
        let sp = PageSpace::find(sid).await?.or_abort(404)?;
        if sp.organization_id != page.organization_id || sp.is_archived() {
            return Err(laravel::abort(404));
        }
        match sp.project_id {
            Some(pid) => {
                let proj = Project::find_or_fail(pid).await?;
                (sp, PageScope::Project, Some(proj))
            }
            None => (sp, PageScope::Workspace, None),
        }
    } else if let Some(ref key) = form.space_key {
        let sp = docs_spaces::resolve_space(page.organization_id, key)
            .await?
            .or_abort(404)?;
        if sp.is_archived() {
            return Err(laravel::abort(404));
        }
        match sp.project_id {
            Some(pid) => {
                let proj = Project::find_or_fail(pid).await?;
                (sp, PageScope::Project, Some(proj))
            }
            None => (sp, PageScope::Workspace, None),
        }
    } else {
        match (form.scope.as_deref(), form.project_id) {
            (Some("workspace"), _) => {
                let sp = if current_space.project_id.is_none() {
                    current_space.clone()
                } else {
                    docs_spaces::ensure_default_workspace_space(page.organization_id, user.id).await?
                };
                (sp, PageScope::Workspace, None)
            }
            (Some("project") | None, Some(project_id)) => {
                let project = Project::find(project_id).await?.or_abort(404)?;
                if project.organization_id != page.organization_id {
                    return Err(laravel::abort(404));
                }
                let sp = docs_spaces::ensure_project_space(&project, user.id).await?;
                (sp, PageScope::Project, Some(project))
            }
            (Some("project"), None) => invalid!(project_id => "Choose a target project."),
            (None, None) => match current_project_id {
                Some(pid) => (
                    current_space.clone(),
                    PageScope::Project,
                    Some(Project::find_or_fail(pid).await?),
                ),
                None => (current_space.clone(), PageScope::Workspace, None),
            },
            (Some(_), _) => invalid!(scope => "Scope must be project or workspace."),
        }
    };

    if let Some(parent_id) = form.parent_id {
        let Some(parent) = Page::find(parent_id).await? else {
            invalid!(parent_id => "The selected parent page does not exist.");
        };
        if parent.is_deleted()
            || parent.organization_id != page.organization_id
            || PagePolicy::view(&user, &parent).await? != Access::allow()
        {
            invalid!(parent_id => "The selected parent page does not exist.");
        }
    }

    let target_project_id = target_project.as_ref().map(|p| p.id);
    user.authorize(PageSpacePolicy::view, &target_space).await?;
    if !docs_permissions::can_create_in_space(&user, &target_space, form.parent_id).await? {
        return Err(laravel::abort_with(
            403,
            "You do not have permission to move pages here.",
        ));
    }

    let moved = docs::move_page_to_space(
        &page,
        MoveSpaceTarget {
            space_id: target_space.id,
            scope,
            project_id: target_project_id,
            parent_id: form.parent_id,
            before_page_id: form.before_page_id,
            after_page_id: form.after_page_id,
            confirm_public_links: form.confirm_public_links,
        },
        Some(user.id),
    )
    .await;
    let moved = match moved {
        Ok(moved) => moved,
        Err(error) => return docs_publishing::move_confirmation_response(error),
    };
    broadcast_metadata(&moved, &user, "moved").await;

    if wants_json(&request) {
        return Ok(Json(json!({
            "id": moved.id,
            "parent_id": moved.parent_id,
            "space_id": moved.space_id,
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
    let prev_access = page.access;
    let access = parse_access(&form.access)?;
    update!(page { access }).await?;
    AuditLogger::record_from_request(
        &request,
        page.organization_id,
        user.id,
        "docs",
        "page.access_updated",
        Some("page"),
        Some(page.id),
        format!("Updated page '{}' access to {}", page.title, access.as_str()),
        json!({ "from": prev_access, "to": access }),
    )
    .await?;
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
        "group" => {
            let group_exists = Group::query()
                .filter(Group::id.eq(form.subject_id) & Group::organization_id.eq(page.organization_id))
                .exists()
                .await?;
            if !group_exists {
                invalid!(subject_id => "The selected group does not exist.");
            }
            PageShareSubjectType::Group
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
        _ => invalid!(subject_type => "Subject type must be user, group, or project_role."),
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

    AuditLogger::record_from_request(
        &request,
        page.organization_id,
        user.id,
        "docs",
        "page.share_updated",
        Some("page"),
        Some(page.id),
        format!(
            "Shared page '{}' with {:?} {}",
            page.title, subject_type, form.subject_id
        ),
        json!({ "subject_type": subject_type, "subject_id": form.subject_id, "role": role }),
    )
    .await?;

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
    let subject_type = page_share.subject_type;
    let subject_id = page_share.subject_id;
    page_share.delete().await?;
    AuditLogger::record_from_request(
        &request,
        page.organization_id,
        user.id,
        "docs",
        "page.share_removed",
        Some("page"),
        Some(page.id),
        format!("Removed share from page '{}'", page.title),
        json!({ "subject_type": subject_type, "subject_id": subject_id }),
    )
    .await?;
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

    if let Some(space_id) = form.space_id {
        let Some(sp) =
            PageSpace::first_where(PageSpace::id.eq(space_id) & PageSpace::organization_id.eq(page.organization_id))
                .await?
        else {
            invalid!(space_id => "The selected space does not belong to this organization.");
        };
        let _ = sp;
    }
    if let Some(project_id) = form.project_id {
        let Some(_proj) =
            Project::first_where(Project::id.eq(project_id) & Project::organization_id.eq(page.organization_id))
                .await?
        else {
            invalid!(project_id => "The selected project does not belong to this organization.");
        };
    }

    let name = form
        .name
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| page.title.clone());
    let slug = format!("{}-{}", docs::slugify(&name), laravel::str::random(6).to_lowercase());
    let sanitized_doc = tiptap::sanitize_doc_for_page(&page.content_json);
    let variables_schema = serde_json::to_value(docs_templates::extract_template_variables(&sanitized_doc, &name))
        .unwrap_or_else(|_| json!([]));
    let template = create!(PageTemplate {
        organization_id: Some(page.organization_id),
        space_id: form.space_id,
        project_id: form.project_id,
        slug: &slug,
        name: &name,
        description: form.description.as_deref(),
        category: form.category.as_deref().unwrap_or("custom"),
        icon_emoji: page.icon_emoji.as_deref(),
        cover_color: page.cover_color.as_deref(),
        content_json: sanitized_doc,
        variables_schema: variables_schema,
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
