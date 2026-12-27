use laravel::auth::Access;
use laravel::db;
use laravel::http::{Created, Response};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::{Value, json};

use crate::http::guards;
use crate::http::handlers::api_v1::docs::{
    ApiDocsIndexQuery, build_redacted_page_dto, enforce_agent_docs_write, ensure_api_page_token_scope, parse_access,
};
use crate::http::handlers::page_approvals;
use crate::http::handlers::page_assets::{PageAssetQuery, StorePageAssetInput};
use crate::http::handlers::page_change_requests::MergeChangeRequestInput;
use crate::http::handlers::pages::{
    AttachLabelInput, MovePageInput, SaveAsTemplateInput, StoreShareInput, UpdateAccessInput, asset_dto, assets_for,
    broadcast_metadata, build_import_link_context,
};
use crate::models::{
    Group, OrganizationMember, Page, PageAsset, PageAssetKind, PageChangeRequest, PageChangeRequestPolicy, PageLabel,
    PageLabelAssignment, PagePolicy, PageScope, PageShare, PageShareRole, PageShareSubjectType, PageSpace,
    PageSpacePolicy, PageTemplate, PageTemplatePolicy, Project, ProjectPolicy, ProjectRole, User,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::docs::{self, MoveSpaceTarget};
use crate::services::docs_change_requests::{self, MergeOutcome};
use crate::services::docs_collab::{self, SectionPatchError};
use crate::services::file_storage::{self, UploadPolicy};
use crate::services::{docs_permissions, docs_publishing, docs_spaces, docs_templates, tiptap};
use crate::support::provenance::{self, ActorType};
use compasify_core::services::org_context::ensure_user_has_organization;

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStoreTemplateInput {
    #[validate(required, max_length(200))]
    pub name: String,
    #[validate(max_length(500))]
    pub description: Option<String>,
    #[validate(max_length(64))]
    pub category: Option<String>,
    pub space_id: Option<u64>,
    pub project_id: Option<u64>,
    #[validate(max_length(64))]
    pub icon_emoji: Option<String>,
    #[validate(max_length(32))]
    pub cover_color: Option<String>,
    pub content_json: Option<Value>,
    pub content_markdown: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStoreChangeRequestInput {
    #[validate(required, max_length(240))]
    pub title: String,
    #[validate(max_length(5000))]
    pub description: Option<String>,
    #[validate(max_length(500))]
    pub draft_title: Option<String>,
    pub draft_content_json: Option<Value>,
    pub draft_content_markdown: Option<String>,
    pub content_markdown: Option<String>,
    #[validate(max_length(500))]
    pub heading: Option<String>,
    pub section_markdown: Option<String>,
    pub agent_run_id: Option<u64>,
}

async fn shares_for_page(page: &Page) -> laravel::Result<Vec<Value>> {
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

async fn labels_for_page(page: &Page) -> laravel::Result<Vec<PageLabel>> {
    let label_ids: Vec<u64> = PageLabelAssignment::query()
        .filter(PageLabelAssignment::page_id.eq(page.id))
        .pluck(PageLabelAssignment::page_label_id)
        .await?;
    if label_ids.is_empty() {
        return Ok(Vec::new());
    }
    PageLabel::query()
        .filter(PageLabel::id.is_in(&label_ids))
        .order_by(PageLabel::name.asc())
        .get()
        .await
}

async fn template_dto(template: &PageTemplate, user: &User) -> laravel::Result<Value> {
    let can_delete = match template.organization_id {
        Some(org_id) if !template.is_system => {
            template.created_by_id == Some(user.id) || PagePolicy::is_org_admin(user, org_id).await?
        }
        _ => false,
    };
    let mut val = serde_json::to_value(template).unwrap_or_else(|_| json!({}));
    if let Some(obj) = val.as_object_mut() {
        obj.insert("can_delete".to_owned(), Value::Bool(can_delete));
    }
    Ok(val)
}

pub async fn space_tree(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
    Query(query): Query<ApiDocsIndexQuery>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    user.authorize(PageSpacePolicy::view, &space).await?;
    if let Some(allowed) = guards::token_allowed_project_ids(&request)
        && space.project_id.is_none_or(|pid| !allowed.contains(&pid))
    {
        return Err(laravel::abort_with(
            403,
            "API token is not authorized for this project.",
        ));
    }
    let project = match space.project_id {
        Some(pid) => Project::find(pid).await?,
        None => None,
    };
    let pages = docs::tree_items_in_space(&user, &space, query.archived).await?;
    let scope = if space.project_id.is_some() {
        "project"
    } else {
        "workspace"
    };
    Ok(Json(json!({
        "scope": scope,
        "project": docs_spaces::space_dto(&space, project.as_ref()),
        "pages": pages,
        "tree": pages,
    })))
}

pub async fn project_tree(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<ApiDocsIndexQuery>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    if let Some(allowed) = guards::token_allowed_project_ids(&request)
        && !allowed.contains(&project.id)
    {
        return Err(laravel::abort_with(
            403,
            "API token is not authorized for this project.",
        ));
    }
    let space = docs_spaces::ensure_project_space(&project, user.id).await?;
    user.authorize(PageSpacePolicy::view, &space).await?;
    let pages = docs::tree_items_in_space(&user, &space, query.archived).await?;
    Ok(Json(json!({
        "scope": "project",
        "project_id": project.id,
        "project": docs_spaces::space_dto(&space, Some(&project)),
        "pages": pages,
        "tree": pages,
    })))
}

pub async fn move_page(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<MovePageInput>,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    let (form, request) = input.into_parts();
    ensure_api_page_token_scope(&page, &request).await?;
    user.authorize(PagePolicy::move_page, &page).await?;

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

    let target_project_id = target_project.as_ref().map(|p| p.id);
    if let Some(allowed) = guards::token_allowed_project_ids(&request)
        && target_project_id.is_none_or(|pid| !allowed.contains(&pid))
    {
        return Err(laravel::abort_with(
            403,
            "API token is not authorized for the target project.",
        ));
    }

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

    Ok(Json(json!({
        "id": moved.id,
        "parent_id": moved.parent_id,
        "space_id": moved.space_id,
        "scope": moved.scope,
        "project_id": target_project_id,
        "sort_order": moved.sort_order,
        "url": moved.url_for(target_project_id),
    }))
    .into_response())
}

pub async fn lock(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Json<Value>> {
    set_locked(&user, page, true, &request).await
}

pub async fn unlock(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Json<Value>> {
    set_locked(&user, page, false, &request).await
}

async fn set_locked(user: &User, mut page: Page, locked: bool, request: &Request) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    ensure_api_page_token_scope(&page, request).await?;
    user.authorize(PagePolicy::lock, &page).await?;
    update!(page { is_locked: locked }).await?;
    broadcast_metadata(&page, user, if locked { "locked" } else { "unlocked" }).await;
    let project = page.project().await?;
    Ok(Json(build_redacted_page_dto(&page, user, project.as_ref()).await?))
}

pub async fn archive(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Json<Value>> {
    set_archived(&user, page, true, &request).await
}

pub async fn restore(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Json<Value>> {
    set_archived(&user, page, false, &request).await
}

async fn set_archived(user: &User, page: Page, archived: bool, request: &Request) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    ensure_api_page_token_scope(&page, request).await?;
    user.authorize(PagePolicy::archive, &page).await?;
    docs::set_archived(&page, archived).await?;
    let refreshed = Page::find_or_fail(page.id).await?;
    broadcast_metadata(&refreshed, user, if archived { "archived" } else { "restored" }).await;
    let project = refreshed.project().await?;
    Ok(Json(build_redacted_page_dto(&refreshed, user, project.as_ref()).await?))
}

pub async fn shares_index(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    page_approvals::reject_guest(&user, page.organization_id, "External guests cannot view page shares.").await?;
    ensure_api_page_token_scope(&page, &request).await?;
    user.authorize(PagePolicy::view, &page).await?;
    Ok(Json(json!({
        "access": page.access,
        "shares": shares_for_page(&page).await?,
    })))
}

pub async fn shares_store(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<StoreShareInput>,
) -> laravel::Result<Created<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    let (form, request) = input.into_parts();
    ensure_api_page_token_scope(&page, &request).await?;
    user.authorize(PagePolicy::manage_access, &page).await?;

    let role = match form
        .role
        .as_deref()
        .unwrap_or("viewer")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "viewer" => PageShareRole::Viewer,
        "editor" => PageShareRole::Editor,
        _ => invalid!(role => "Role must be viewer or editor."),
    };
    let subject_type = match form.subject_type.trim().to_ascii_lowercase().as_str() {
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

    Ok(Created(json!({ "shares": shares_for_page(&page).await? })))
}

pub async fn update_access(
    Authenticated(user): Authenticated<User>,
    mut page: Page,
    input: ValidRequest<UpdateAccessInput>,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    let (form, request) = input.into_parts();
    ensure_api_page_token_scope(&page, &request).await?;
    user.authorize(PagePolicy::manage_access, &page).await?;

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
    Ok(Json(build_redacted_page_dto(&page, &user, project.as_ref()).await?))
}

pub async fn shares_destroy(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_share: PageShare,
    request: Request,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() || page_share.page_id != page.id {
        return Err(laravel::abort(404));
    }
    ensure_api_page_token_scope(&page, &request).await?;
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

    Ok(Json(json!({ "shares": shares_for_page(&page).await? })))
}

pub async fn labels_index(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    ensure_api_page_token_scope(&page, &request).await?;
    user.authorize(PagePolicy::view, &page).await?;
    Ok(Json(json!({ "labels": labels_for_page(&page).await? })))
}

pub async fn labels_store(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<AttachLabelInput>,
) -> laravel::Result<Created<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    let (form, request) = input.into_parts();
    ensure_api_page_token_scope(&page, &request).await?;
    user.authorize(PagePolicy::update, &page).await?;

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
                        color: form
                            .color
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .unwrap_or("#0C66E4"),
                    })
                    .await?,
                ),
            }
        }
        _ => None,
    };
    let Some(label) = label else {
        invalid!(page_label_id => "Provide a valid page_label_id or label name belonging to this organization.");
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

    Ok(Created(json!({ "labels": labels_for_page(&page).await? })))
}

pub async fn labels_destroy(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_label: PageLabel,
    request: Request,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() || page_label.organization_id != page.organization_id {
        return Err(laravel::abort(404));
    }
    ensure_api_page_token_scope(&page, &request).await?;
    user.authorize(PagePolicy::update, &page).await?;

    if let Some(assignment) = PageLabelAssignment::first_where(
        PageLabelAssignment::page_id.eq(page.id) & PageLabelAssignment::page_label_id.eq(page_label.id),
    )
    .await?
    {
        assignment.delete().await?;
    }

    Ok(Json(json!({ "labels": labels_for_page(&page).await? })))
}

pub async fn assets_index(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    ensure_api_page_token_scope(&page, &request).await?;
    user.authorize(PagePolicy::view, &page).await?;
    Ok(Json(json!({ "assets": assets_for(&page).await? })))
}

pub async fn assets_store(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<StorePageAssetInput>,
) -> laravel::Result<Created<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    let (form, request) = input.into_parts();
    ensure_api_page_token_scope(&page, &request).await?;
    user.authorize(PagePolicy::update, &page).await?;

    let filename = form.file.client_name().to_owned();
    let bytes = form.file.bytes().await?;
    let dir = format!("pages/{}", page.id);
    let asset = db::transaction(async |_| {
        crate::host::current().guard_page_snapshot_fence(&page).await?;
        let stored = match file_storage::store_validated_bytes(
            page.organization_id,
            &dir,
            None,
            &filename,
            &bytes,
            UploadPolicy::PageAsset,
        )
        .await?
        {
            Ok(stored) => stored,
            Err(rejection) => invalid!(file => rejection.message),
        };

        create!(PageAsset {
            organization_id: page.organization_id,
            page_id: page.id,
            uploader_id: user.id,
            filename: &filename,
            storage_disk: &stored.storage_disk,
            storage_path: &stored.storage_path,
            mime_type: &stored.mime_type,
            size_bytes: stored.size_bytes,
            kind: PageAssetKind::from_mime(&stored.mime_type),
            created_at: laravel::now(),
        })
        .await
    })
    .await?;

    if let Err(err) = (crate::jobs::ExtractPageAssetTextJob {
        page_asset_id: asset.id,
    })
    .dispatch()
    .await
    {
        tracing::warn!(page_asset_id = asset.id, error = %err, "Failed to dispatch asset text extraction job");
    }

    Ok(Created(asset_dto(&asset)))
}

pub async fn assets_show(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_asset: PageAsset,
    Query(query): Query<PageAssetQuery>,
    request: Request,
) -> laravel::Result<Response> {
    if page.is_deleted() || page_asset.page_id != page.id {
        return Err(laravel::abort(404));
    }
    ensure_api_page_token_scope(&page, &request).await?;
    user.authorize(PagePolicy::view, &page).await?;

    let wants_download = matches!(query.download.as_deref(), Some("1" | "true"));
    let download_name =
        (wants_download || page_asset.kind == PageAssetKind::File || page_asset.mime_type.contains("svg"))
            .then_some(page_asset.filename.as_str());
    file_storage::imported::page_response(&page_asset, download_name).await
}

pub async fn assets_destroy(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_asset: PageAsset,
    request: Request,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() || page_asset.page_id != page.id {
        return Err(laravel::abort(404));
    }
    ensure_api_page_token_scope(&page, &request).await?;
    user.authorize(PagePolicy::update, &page).await?;

    db::transaction(async |_| {
        crate::host::current().guard_page_snapshot_fence(&page).await?;
        let disk = page_asset.storage_disk.clone();
        let path = page_asset.storage_path.clone();
        page_asset.delete().await?;
        let _ = file_storage::delete_stored(&disk, &path).await;
        Ok(())
    })
    .await?;

    Ok(Json(json!({ "deleted": true })))
}

pub async fn templates_store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<ApiStoreTemplateInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let (form, request) = input.into_parts();
    page_approvals::reject_guest(&user, org.id, "External guests cannot create templates.").await?;
    if user.is_agent() {
        return Err(laravel::abort(403));
    }

    let clean_name = form.name.trim();
    if clean_name.is_empty() || clean_name.chars().count() > 200 {
        invalid!(name => "Template name must be between 1 and 200 characters.");
    }

    if form.content_json.is_some() && form.content_markdown.is_some() {
        invalid!(content_json => "Provide only one of content_json or content_markdown.");
    }

    let resolved_space = if let Some(space_id) = form.space_id {
        let sp = PageSpace::first_where(PageSpace::id.eq(space_id) & PageSpace::organization_id.eq(org.id))
            .await?
            .or_abort(404)?;
        user.authorize(PageSpacePolicy::view, &sp).await?;
        if !docs_permissions::can_create_in_space(&user, &sp, None).await? {
            return Err(laravel::abort_with(
                403,
                "You do not have permission to create templates here.",
            ));
        }
        Some(sp)
    } else {
        None
    };

    let resolved_project = if let Some(project_id) = form.project_id {
        let proj = Project::first_where(Project::id.eq(project_id) & Project::organization_id.eq(org.id))
            .await?
            .or_abort(404)?;
        user.authorize(ProjectPolicy::browse, &proj).await?;
        let can_create = user.can(ProjectPolicy::administer, &proj).await?
            || user.can(ProjectPolicy::create_issues, &proj).await?
            || user.can(ProjectPolicy::edit_issues, &proj).await?
            || user.can(PagePolicy::create_in_project, &proj).await?;
        if !can_create {
            return Err(laravel::abort_with(
                403,
                "You do not have permission to create templates in this project.",
            ));
        }
        if let Some(ref sp) = resolved_space
            && sp.project_id.is_some_and(|spid| spid != proj.id)
        {
            invalid!(project_id => "The selected project does not match.");
        }
        Some(proj)
    } else {
        None
    };

    let effective_project_id = resolved_project
        .as_ref()
        .map(|p| p.id)
        .or_else(|| resolved_space.as_ref().and_then(|s| s.project_id));
    if let Some(allowed) = guards::token_allowed_project_ids(&request)
        && effective_project_id.is_none_or(|pid| !allowed.contains(&pid))
    {
        return Err(laravel::abort_with(
            403,
            "Project-scoped API tokens can only create templates for an authorized project.",
        ));
    }

    let doc = if let Some(raw_doc) = form.content_json {
        tiptap::sanitize_doc_for_page(&raw_doc)
    } else if let Some(markdown) = form.content_markdown {
        let ctx = build_import_link_context(org.id).await?;
        let parsed = tiptap::markdown_to_doc(&markdown, &ctx);
        tiptap::sanitize_doc_for_page(&parsed.doc)
    } else {
        tiptap::empty_doc()
    };

    let slug = format!(
        "{}-{}",
        docs::slugify(clean_name),
        laravel::str::random(6).to_lowercase()
    );
    let variables_schema = serde_json::to_value(docs_templates::extract_template_variables(&doc, clean_name))
        .unwrap_or_else(|_| json!([]));
    let description = form
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let category = form
        .category
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("custom")
        .to_owned();
    let icon_emoji = form
        .icon_emoji
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let cover_color = form
        .cover_color
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let template = create!(PageTemplate {
        organization_id: Some(org.id),
        space_id: resolved_space.as_ref().map(|s| s.id),
        project_id: effective_project_id,
        slug: &slug,
        name: clean_name,
        description: description.as_deref(),
        category: &category,
        icon_emoji: icon_emoji.as_deref(),
        cover_color: cover_color.as_deref(),
        content_json: doc,
        variables_schema: variables_schema,
        is_system: false,
        created_by_id: Some(user.id),
    })
    .await?;

    Ok(Created(template_dto(&template, &user).await?))
}

pub async fn templates_show(
    Authenticated(user): Authenticated<User>,
    page_template: PageTemplate,
    request: Request,
) -> laravel::Result<Json<Value>> {
    if let Some(org_id) = page_template.organization_id {
        page_approvals::reject_guest(&user, org_id, "External guests cannot access templates.").await?;
    }
    user.authorize(PageTemplatePolicy::view, &page_template).await?;
    if let Some(allowed) = guards::token_allowed_project_ids(&request)
        && let Some(pid) = page_template.project_id
        && !allowed.contains(&pid)
    {
        return Err(laravel::abort_with(
            403,
            "API token is not authorized for this template.",
        ));
    }
    Ok(Json(template_dto(&page_template, &user).await?))
}

pub async fn templates_destroy(
    Authenticated(user): Authenticated<User>,
    page_template: PageTemplate,
    request: Request,
) -> laravel::Result<Json<Value>> {
    user.authorize(PageTemplatePolicy::view, &page_template).await?;
    if let Some(allowed) = guards::token_allowed_project_ids(&request)
        && page_template.project_id.is_none_or(|pid| !allowed.contains(&pid))
    {
        return Err(laravel::abort_with(
            403,
            "API token is not authorized to delete this template.",
        ));
    }
    user.authorize(PageTemplatePolicy::delete, &page_template).await?;
    let id = page_template.id;
    page_template.delete().await?;
    Ok(Json(json!({ "deleted": true, "id": id })))
}

pub async fn save_as_template(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<SaveAsTemplateInput>,
) -> laravel::Result<Created<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    let (form, request) = input.into_parts();
    ensure_api_page_token_scope(&page, &request).await?;
    user.authorize(PageTemplatePolicy::create_from_page, &page).await?;

    if let Some(space_id) = form.space_id {
        let Some(sp) =
            PageSpace::first_where(PageSpace::id.eq(space_id) & PageSpace::organization_id.eq(page.organization_id))
                .await?
        else {
            invalid!(space_id => "The selected space does not belong to this organization.");
        };
        user.authorize(PageSpacePolicy::view, &sp).await?;
        if let Some(allowed) = guards::token_allowed_project_ids(&request)
            && sp.project_id.is_none_or(|pid| !allowed.contains(&pid))
        {
            return Err(laravel::abort_with(
                403,
                "API token is not authorized for the selected project.",
            ));
        }
    }
    if let Some(project_id) = form.project_id {
        let Some(_proj) =
            Project::first_where(Project::id.eq(project_id) & Project::organization_id.eq(page.organization_id))
                .await?
        else {
            invalid!(project_id => "The selected project does not belong to this organization.");
        };
        if let Some(allowed) = guards::token_allowed_project_ids(&request)
            && !allowed.contains(&project_id)
        {
            return Err(laravel::abort_with(
                403,
                "API token is not authorized for the selected project.",
            ));
        }
    }

    let page_project_id = page.project_id().await?;
    let target_project_id = if guards::token_allowed_project_ids(&request).is_some() {
        form.project_id.or(page_project_id)
    } else {
        form.project_id
    };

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
        project_id: target_project_id,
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

    Ok(Created(template_dto(&template, &user).await?))
}

pub async fn change_requests_index(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    ensure_api_page_token_scope(&page, &request).await?;
    let items = docs_change_requests::list_for_page(&user, &page).await?;
    Ok(Json(json!({ "change_requests": items })))
}

pub async fn change_requests_store(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<ApiStoreChangeRequestInput>,
) -> laravel::Result<Created<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    let (form, request) = input.into_parts();
    ensure_api_page_token_scope(&page, &request).await?;
    enforce_agent_docs_write(
        &user,
        page.organization_id,
        page.project_id().await?,
        form.agent_run_id,
        &request,
    )
    .await?;
    user.authorize(PageChangeRequestPolicy::create, &page).await?;

    if form.draft_content_markdown.is_some() && form.content_markdown.is_some() {
        invalid!(content_markdown => "Provide only one of draft_content_markdown or content_markdown.");
    }
    let markdown_body = form.draft_content_markdown.or(form.content_markdown);
    if form.heading.is_some() != form.section_markdown.is_some() {
        invalid!(heading => "Provide both heading and section_markdown together.");
    }
    let section_patch = match (form.heading, form.section_markdown) {
        (Some(heading), Some(section_markdown)) => {
            let trimmed = heading.trim().to_owned();
            if trimmed.is_empty() {
                invalid!(heading => "Heading cannot be empty.");
            }
            Some((trimmed, section_markdown))
        }
        _ => None,
    };

    let provided_modes = [
        form.draft_content_json.is_some(),
        markdown_body.is_some(),
        section_patch.is_some(),
    ]
    .into_iter()
    .filter(|b| *b)
    .count();
    if provided_modes > 1 {
        invalid!(draft_content_json => "Provide at most one of draft_content_json, content_markdown, or heading + section_markdown.");
    }

    let draft_content_json = if let Some(doc) = form.draft_content_json {
        Some(doc)
    } else if let Some(markdown) = markdown_body {
        let ctx = build_import_link_context(page.organization_id).await?;
        Some(tiptap::markdown_to_doc(&markdown, &ctx).doc)
    } else if let Some((heading, section_markdown)) = section_patch {
        let blocks = if section_markdown.trim().is_empty() {
            Vec::new()
        } else {
            let ctx = build_import_link_context(page.organization_id).await?;
            let parsed = tiptap::markdown_to_doc(&section_markdown, &ctx);
            parsed
                .doc
                .get("content")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        let patched = match docs_collab::preview_section_patch(&page.content_json, &heading, &blocks, false) {
            Ok(doc) => doc,
            Err(SectionPatchError::NotFound | SectionPatchError::SectionNotFound(_)) => {
                return Err(laravel::abort_with(404, "Target heading not found."));
            }
            Err(SectionPatchError::Forbidden(msg)) => return Err(laravel::abort_with(403, msg)),
            Err(SectionPatchError::ChangeRequestRequired) => {
                return Err(laravel::abort_with(409, "Change request required."));
            }
            Err(SectionPatchError::Validation(msg)) => return Err(laravel::abort_with(422, msg)),
        };
        Some(patched)
    } else {
        None
    };

    let prov = provenance::current();
    let actor_type = if user.is_agent() {
        ActorType::Agent
    } else {
        prov.actor_type
    };
    let actor_str = actor_type.as_str();
    let corr = prov.correlation_id.clone();

    let cr = provenance::with_provenance(actor_type, Some(corr.clone()), prov.origin_rule_id, async {
        let created = docs_change_requests::create_change_request(
            &user,
            &page,
            form.title,
            form.description,
            form.draft_title,
            draft_content_json,
            Some(&request),
        )
        .await?;
        let cr_id = created.id as i64;
        db::query!(
            "UPDATE page_change_requests
             SET actor_type = {actor_str},
                 correlation_id = {corr}
             WHERE id = {cr_id}"
        )
        .update()
        .await?;
        Ok::<_, laravel::Error>(created)
    })
    .await?;
    let mut detail = docs_change_requests::get_detail(&user, &page, &cr).await?;
    detail["actor_type"] = json!(actor_type);
    detail["correlation_id"] = json!(prov.correlation_id);
    Ok(Created(json!({ "change_request": detail })))
}

pub async fn change_requests_show(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_change_request: PageChangeRequest,
    request: Request,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() || page_change_request.page_id != page.id {
        return Err(laravel::abort(404));
    }
    ensure_api_page_token_scope(&page, &request).await?;
    let detail = docs_change_requests::get_detail(&user, &page, &page_change_request).await?;
    Ok(Json(json!({ "change_request": detail })))
}

pub async fn change_requests_approve(
    Authenticated(user): Authenticated<User>,
    page: Page,
    mut page_change_request: PageChangeRequest,
    request: Request,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() || page_change_request.page_id != page.id {
        return Err(laravel::abort(404));
    }
    ensure_api_page_token_scope(&page, &request).await?;
    let approved =
        docs_change_requests::approve_change_request(&user, &page, &mut page_change_request, Some(&request)).await?;
    let detail = docs_change_requests::get_detail(&user, &page, &approved).await?;
    Ok(Json(json!({ "change_request": detail })))
}

pub async fn change_requests_merge(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_change_request: PageChangeRequest,
    request: Request,
) -> laravel::Result<Response> {
    if page.is_deleted() || page_change_request.page_id != page.id {
        return Err(laravel::abort(404));
    }
    ensure_api_page_token_scope(&page, &request).await?;
    let force_overwrite = if request.content().is_some_and(|b| !b.trim_ascii().is_empty()) {
        let form: MergeChangeRequestInput = request.validate().await?;
        form.force_overwrite.unwrap_or(false) || form.rebase.unwrap_or(false)
    } else {
        false
    };

    match docs_change_requests::merge_change_request(
        &user,
        &page,
        &page_change_request,
        force_overwrite,
        Some(&request),
    )
    .await?
    {
        MergeOutcome::StaleBase(conflict) => Ok((StatusCode::CONFLICT, Json(conflict)).into_response()),
        MergeOutcome::Merged {
            change_request,
            page: updated_page,
            version,
        } => {
            let detail = docs_change_requests::get_detail(&user, &updated_page, &change_request).await?;
            Ok(Json(json!({
                "change_request": detail,
                "page": {
                    "id": updated_page.id,
                    "title": updated_page.title,
                    "content_version": updated_page.content_version,
                    "content_json": updated_page.content_json,
                    "updated_at": updated_page.updated_at,
                },
                "merged_version_id": version.id,
                "merged_version_number": version.version_number,
            }))
            .into_response())
        }
    }
}

pub async fn change_requests_close(
    Authenticated(user): Authenticated<User>,
    page: Page,
    mut page_change_request: PageChangeRequest,
    request: Request,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() || page_change_request.page_id != page.id {
        return Err(laravel::abort(404));
    }
    ensure_api_page_token_scope(&page, &request).await?;
    let closed =
        docs_change_requests::close_change_request(&user, &page, &mut page_change_request, Some(&request)).await?;
    let detail = docs_change_requests::get_detail(&user, &page, &closed).await?;
    Ok(Json(json!({ "change_request": detail })))
}
