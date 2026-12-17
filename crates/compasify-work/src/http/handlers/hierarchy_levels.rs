use laravel::http::{Created, Response};
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::json;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{IssueType, OrganizationHierarchyLevel, OrganizationPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreHierarchyLevelInput {
    #[validate(min_value(0), max_value(7))]
    pub level: i32,
    #[validate(required, max_length(60))]
    pub name: String,
    #[validate(max_length(32))]
    pub color: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateHierarchyLevelInput {
    #[validate(required, max_length(60))]
    pub name: Sometimes<String>,
    #[validate(max_length(32))]
    pub color: Sometimes<String>,
}

pub async fn index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let levels = OrganizationHierarchyLevel::ensure_defaults(org.id).await?;
    Ok(Json(json!({ "levels": levels })).into_response())
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreHierarchyLevelInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    OrganizationHierarchyLevel::ensure_defaults(org.id).await?;
    let name = form.name.trim().to_owned();
    let slug = name.slug();
    if slug.is_empty() {
        invalid!(name => "Hierarchy level name must contain alphanumeric characters.");
    }
    let level_exists = OrganizationHierarchyLevel::query()
        .filter(
            OrganizationHierarchyLevel::organization_id.eq(org.id)
                & OrganizationHierarchyLevel::level.eq(form.level),
        )
        .exists()
        .await?;
    if level_exists {
        invalid!(level => "A hierarchy level already exists at this rank.");
    }
    let slug_exists = OrganizationHierarchyLevel::query()
        .filter(
            OrganizationHierarchyLevel::organization_id.eq(org.id)
                & OrganizationHierarchyLevel::slug.eq(&slug),
        )
        .exists()
        .await?;
    if slug_exists {
        invalid!(name => "A hierarchy level with this name already exists.");
    }

    let created = create!(OrganizationHierarchyLevel {
        organization_id: org.id,
        level: form.level,
        name: &name,
        slug: &slug,
        is_subtask_level: form.level == 0,
        color: form.color.as_deref().unwrap_or("#6366F1"),
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(created).into_response());
    }
    inertia::flash("toast", format!("Hierarchy level '{name}' created."))?;
    Ok(Redirect::back().into_response())
}

pub async fn update_level(
    Authenticated(mut user): Authenticated<User>,
    mut level: OrganizationHierarchyLevel,
    input: ValidRequest<UpdateHierarchyLevelInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    if level.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    if let Sometimes::Present(raw_name) = form.name {
        let name = raw_name.trim().to_owned();
        let slug = name.slug();
        if slug.is_empty() {
            invalid!(name => "Hierarchy level name must contain alphanumeric characters.");
        }
        let conflict = OrganizationHierarchyLevel::query()
            .filter(
                OrganizationHierarchyLevel::organization_id.eq(org.id)
                    & OrganizationHierarchyLevel::slug.eq(&slug)
                    & OrganizationHierarchyLevel::id.ne(level.id),
            )
            .exists()
            .await?;
        if conflict {
            invalid!(name => "A hierarchy level with this name already exists.");
        }
        update!(level { name: &name, slug: &slug }).await?;
    }
    if let Sometimes::Present(color) = form.color {
        update!(level { color: color.trim() }).await?;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(level).into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(mut user): Authenticated<User>,
    level: OrganizationHierarchyLevel,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    if level.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    if level.level <= 2 {
        invalid!(level => "Default hierarchy levels (0..=2) cannot be deleted.");
    }
    let in_use = IssueType::query()
        .filter(IssueType::organization_id.eq(org.id) & IssueType::hierarchy_level.eq(level.level))
        .exists()
        .await?;
    if in_use {
        invalid!(level => "Remove or reassign issue types using this hierarchy level before deleting it.");
    }

    level.delete().await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    Ok(Redirect::back().into_response())
}
