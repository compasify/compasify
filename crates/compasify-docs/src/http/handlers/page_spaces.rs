use std::collections::{HashMap, HashSet};

use laravel::http::{Created, Response};
use laravel::inertia;
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest};
use serde_json::{Value, json};

use crate::http::handlers::pages::{build_space_index_payload, render_index, wants_json};
use crate::models::{Group, OrganizationMember, PagePolicy, PageSpacePolicy, Project, ProjectRole, User};
use crate::services::docs_spaces::{self, CreateSpaceParams, SpacePermissionGrantInput, UpdateSpaceParams};
use crate::services::{docs, docs_publishing};
use compasify_core::services::org_context::ensure_user_has_organization;

#[laravel::query]
pub struct SpaceIndexQuery {
    #[default]
    pub archived: bool,
}

#[laravel::query]
pub struct SpaceShowQuery {
    #[default]
    pub archived: bool,
}

#[laravel::query]
pub struct SpaceBlogQuery {
    pub limit: Option<usize>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreSpaceInput {
    #[validate(required, max_length(32))]
    pub key: String,
    #[validate(required, max_length(160))]
    pub name: String,
    pub description: Option<String>,
    #[validate(max_length(16))]
    pub kind: Option<String>,
    #[validate(max_length(64))]
    pub icon_emoji: Option<String>,
    #[validate(max_length(32))]
    pub cover_color: Option<String>,
    pub sidebar_links: Option<Value>,
    pub settings: Option<Value>,
    pub create_home_page: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateSpaceInput {
    #[validate(max_length(160))]
    pub name: Sometimes<String>,
    pub description: Sometimes<Option<String>>,
    #[validate(max_length(64))]
    pub icon_emoji: Sometimes<Option<String>>,
    #[validate(max_length(32))]
    pub cover_color: Sometimes<Option<String>>,
    pub home_page_id: Sometimes<Option<u64>>,
    pub sidebar_links: Sometimes<Value>,
    pub settings: Sometimes<Value>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateSpacePermissionsInput {
    pub grants: Vec<SpacePermissionGrantInput>,
}

fn sometimes_opt<T>(val: Sometimes<T>) -> Option<T> {
    match val {
        Sometimes::Present(v) => Some(v),
        Sometimes::Missing => None,
    }
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<SpaceIndexQuery>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let is_guest = PagePolicy::membership(&user, org.id)
        .await?
        .is_some_and(|m| m.role.is_guest());
    if !is_guest {
        docs_spaces::ensure_default_workspace_space(org.id, user.id).await?;
    }

    let spaces = docs_spaces::list_visible_spaces(&user, org.id, query.archived).await?;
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

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreSpaceInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let (form, request) = input.into_parts();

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

    let dto = docs_spaces::space_dto(&space, None);
    if wants_json(&request) {
        return Ok(Created(json!({ "space": dto })).into_response());
    }
    Ok(Redirect::to(format!("/docs/spaces/{}", space.key)).into_response())
}

pub async fn show(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
    Query(query): Query<SpaceShowQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    user.authorize(PageSpacePolicy::view, &space).await?;
    docs::ensure_system_templates().await?;

    let project = match space.project_id {
        Some(pid) => Project::find(pid).await?,
        None => None,
    };
    let payload = build_space_index_payload(&user, org.id, &space, project.as_ref(), query.archived).await?;
    render_index(payload, &request)
}

pub async fn blog_index(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
    Query(query): Query<SpaceBlogQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    user.authorize(PageSpacePolicy::view, &space).await?;

    let project = match space.project_id {
        Some(pid) => Project::find(pid).await?,
        None => None,
    };
    let limit = query.limit.unwrap_or(25).clamp(1, 100);
    let blog_posts = docs_spaces::space_blog_posts(&user, &space, limit).await?;

    if wants_json(&request) {
        return Ok(Json(json!({
            "space": docs_spaces::space_dto(&space, project.as_ref()),
            "blog_posts": blog_posts,
        }))
        .into_response());
    }

    docs::ensure_system_templates().await?;
    let payload = build_space_index_payload(&user, org.id, &space, project.as_ref(), false).await?;
    render_index(payload, &request)
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
    input: ValidRequest<UpdateSpaceInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let mut space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    let (form, request) = input.into_parts();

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
    let dto = docs_spaces::space_dto(&updated, project.as_ref());

    if wants_json(&request) {
        return Ok(Json(json!({ "space": dto })).into_response());
    }
    inertia::flash("toast", "Space settings updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let mut space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    docs_spaces::archive_space(&user, &mut space, Some(&request)).await?;

    if wants_json(&request) {
        return Ok(Json(json!({ "archived": true, "id": space.id })).into_response());
    }
    inertia::flash("toast", "Space archived.")?;
    Ok(Redirect::to("/docs").into_response())
}

/// What requiring approval before publishing would change in the space, to be read before turning
/// it on.
pub async fn publishing_impact(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    user.authorize(PageSpacePolicy::update, &space).await?;
    Ok(Json(json!(docs_publishing::link_impact(&space).await?)))
}

pub async fn permissions_index(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    user.authorize(PageSpacePolicy::manage_permissions, &space).await?;

    let permissions = docs_spaces::list_space_permissions(&space).await?;
    let groups = Group::query()
        .filter(Group::organization_id.eq(org.id))
        .order_by(Group::name.asc())
        .get()
        .await?
        .into_iter()
        .map(|g| json!({ "id": g.id, "name": g.name, "slug": g.slug }))
        .collect::<Vec<_>>();
    let project_roles = if space.project_id.is_some() {
        ProjectRole::query()
            .filter(ProjectRole::organization_id.eq(org.id))
            .order_by(ProjectRole::name.asc())
            .get()
            .await?
            .into_iter()
            .map(|r| json!({ "id": r.id, "name": r.name }))
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };

    let member_user_ids: Vec<u64> = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id))
        .pluck(OrganizationMember::user_id)
        .await?;
    let members = if member_user_ids.is_empty() {
        Vec::new()
    } else {
        User::find_many(member_user_ids)
            .await?
            .into_iter()
            .map(|u| json!({ "id": u.id, "name": u.name, "email": u.email }))
            .collect::<Vec<_>>()
    };

    Ok(Json(json!({
        "space": docs_spaces::space_dto(&space, None),
        "permissions": permissions,
        "groups": groups,
        "project_roles": project_roles,
        "members": members,
    })))
}

pub async fn permissions_update(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
    input: ValidRequest<UpdateSpacePermissionsInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    let (form, request) = input.into_parts();

    let permissions = docs_spaces::replace_space_permissions(&user, &space, form.grants, Some(&request)).await?;

    if wants_json(&request) {
        return Ok(Json(json!({ "permissions": permissions })).into_response());
    }
    inertia::flash("toast", "Space permissions updated.")?;
    Ok(Redirect::back().into_response())
}
