use std::collections::HashSet;

use laravel::http::Created;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{
    FilterFavorite, FilterShareScope, FilterSubscription, Group, OrganizationMember, Project, SavedFilter,
    SavedFilterPolicy, Team, User, UserSummary,
};
use crate::services::jql_executor::{JqlExecError, JqlExecutor};
use crate::services::permissions::PermissionService;

#[derive(Serialize)]
pub struct SavedFilterDto {
    pub id: u64,
    pub organization_id: u64,
    pub owner_id: u64,
    pub owner_name: String,
    pub name: String,
    pub description: Option<String>,
    pub jql: String,
    pub columns: Value,
    pub share_scope: FilterShareScope,
    pub share_target_id: Option<u64>,
    pub is_favorite: bool,
    pub can_edit: bool,
    pub subscriptions: Vec<FilterSubscription>,
    pub created_at: laravel::time::Timestamp,
    pub updated_at: laravel::time::Timestamp,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreSavedFilterInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(500))]
    pub description: Option<String>,
    #[validate(required)]
    pub jql: String,
    #[serde(default = "default_columns")]
    pub columns: Value,
    #[serde(default)]
    pub share_scope: FilterShareScope,
    pub share_target_id: Option<u64>,
}

fn default_columns() -> Value {
    json!([
        "key",
        "summary",
        "issue_type",
        "status",
        "priority",
        "assignee",
        "updated"
    ])
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateSavedFilterInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(500))]
    pub description: Sometimes<Option<String>>,
    pub jql: Sometimes<String>,
    pub columns: Sometimes<Value>,
    pub share_scope: Sometimes<FilterShareScope>,
    pub share_target_id: Sometimes<Option<u64>>,
}

pub async fn index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Page> {
    let org = ensure_user_has_organization(&mut user).await?;
    let all_filters = SavedFilter::query()
        .filter(SavedFilter::organization_id.eq(org.id))
        .with((SavedFilter::owner, SavedFilter::subscriptions))
        .order_by(SavedFilter::name)
        .get()
        .await?;

    let fav_ids: HashSet<u64> = FilterFavorite::user_favorite_ids(user.id).await?.into_iter().collect();
    let mut filters = Vec::new();
    for f in all_filters {
        if user.can(SavedFilterPolicy::view, &f).await? {
            let can_edit = user.can(SavedFilterPolicy::update, &f).await?;
            let is_favorite = fav_ids.contains(&f.id);
            filters.push(SavedFilterDto {
                id: f.id,
                organization_id: f.organization_id,
                owner_id: f.owner_id,
                owner_name: f.owner.name.clone(),
                name: f.name,
                description: f.description,
                jql: f.jql,
                columns: f.columns,
                share_scope: f.share_scope,
                share_target_id: f.share_target_id,
                is_favorite,
                can_edit,
                subscriptions: f.subscriptions.to_vec(),
                created_at: f.created_at,
                updated_at: f.updated_at,
            });
        }
    }

    let projects = PermissionService::browsable_projects(&user, org.id).await?;
    let groups = Group::query()
        .filter(Group::organization_id.eq(org.id))
        .order_by(Group::name)
        .get()
        .await?;
    let teams = Team::query()
        .filter(Team::organization_id.eq(org.id))
        .order_by(Team::name)
        .get()
        .await?;
    let users: Vec<UserSummary> = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id))
        .with(OrganizationMember::user)
        .get()
        .await?
        .into_iter()
        .map(|m| m.user.to_summary())
        .collect();

    Ok(inertia::render(
        "Filters/Index",
        props! {
            "organization" => org,
            "filters" => filters,
            "projects" => projects,
            "groups" => groups,
            "teams" => teams,
            "users" => users,
        },
    ))
}

async fn validate_filter_share_target(
    org_id: u64,
    scope: FilterShareScope,
    target_id: Option<u64>,
) -> laravel::Result<Option<u64>> {
    match scope {
        FilterShareScope::Private | FilterShareScope::Organization => Ok(None),
        FilterShareScope::Project => {
            let Some(pid) = target_id else {
                invalid!(share_target_id => "A project ID is required when sharing with a project.");
            };
            let ok = Project::query()
                .filter(Project::id.eq(pid) & Project::organization_id.eq(org_id))
                .exists()
                .await?;
            if !ok {
                invalid!(share_target_id => "Selected project does not belong to this organization.");
            }
            Ok(Some(pid))
        }
        FilterShareScope::Group => {
            let Some(gid) = target_id else {
                invalid!(share_target_id => "A group ID is required when sharing with a group.");
            };
            let ok = Group::query()
                .filter(Group::id.eq(gid) & Group::organization_id.eq(org_id))
                .exists()
                .await?;
            if !ok {
                invalid!(share_target_id => "Selected group does not belong to this organization.");
            }
            Ok(Some(gid))
        }
        FilterShareScope::Team => {
            let Some(tid) = target_id else {
                invalid!(share_target_id => "A team ID is required when sharing with a team.");
            };
            let ok = Team::query()
                .filter(Team::id.eq(tid) & Team::organization_id.eq(org_id))
                .exists()
                .await?;
            if !ok {
                invalid!(share_target_id => "Selected team does not belong to this organization.");
            }
            Ok(Some(tid))
        }
    }
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreSavedFilterInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let (form, request) = input.into_parts();

    if let Err(JqlExecError::Jql(err)) = JqlExecutor::validate_jql(&user, org.id, &form.jql).await {
        invalid!(jql => err.to_string());
    }
    let validated_target_id = validate_filter_share_target(org.id, form.share_scope, form.share_target_id).await?;

    let filter = create!(SavedFilter {
        organization_id: org.id,
        owner_id: user.id,
        name: form.name.trim(),
        description: form.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        jql: form.jql.trim(),
        columns: form.columns,
        share_scope: form.share_scope,
        share_target_id: validated_target_id,
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(filter).into_response());
    }

    inertia::flash("toast", format!("Filter '{}' saved.", filter.name))?;
    Ok(Redirect::to(format!("/issues?filter={}", filter.id)).into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut filter: SavedFilter,
    input: ValidRequest<UpdateSavedFilterInput>,
) -> laravel::Result<Response> {
    user.authorize(SavedFilterPolicy::update, &filter).await?;
    let (form, request) = input.into_parts();

    if let Sometimes::Present(ref jql_str) = form.jql {
        if let Err(JqlExecError::Jql(err)) = JqlExecutor::validate_jql(&user, filter.organization_id, jql_str).await {
            invalid!(jql => err.to_string());
        }
        update!(filter { jql: jql_str.trim() }).await?;
    }
    if let Sometimes::Present(ref name) = form.name {
        update!(filter { name: name.trim() }).await?;
    }
    if let Sometimes::Present(ref desc) = form.description {
        update!(filter {
            description: desc.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;
    }
    if let Sometimes::Present(cols) = form.columns {
        update!(filter { columns: cols }).await?;
    }
    let next_scope = match form.share_scope {
        Sometimes::Present(s) => s,
        Sometimes::Missing => filter.share_scope,
    };
    let next_target = match form.share_target_id {
        Sometimes::Present(t) => t,
        Sometimes::Missing => filter.share_target_id,
    };
    let validated_target = if form.share_scope.present().is_some() || form.share_target_id.present().is_some() {
        Some(validate_filter_share_target(filter.organization_id, next_scope, next_target).await?)
    } else {
        None
    };

    if let Some(target_id) = validated_target {
        update!(filter {
            share_scope: next_scope,
            share_target_id: target_id,
        })
        .await?;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(filter).into_response());
    }

    inertia::flash("toast", "Filter updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    filter: SavedFilter,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(SavedFilterPolicy::delete, &filter).await?;
    filter.delete().await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", "Filter deleted.")?;
    Ok(Redirect::back().into_response())
}

pub async fn favorite(
    Authenticated(user): Authenticated<User>,
    filter: SavedFilter,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(SavedFilterPolicy::view, &filter).await?;
    FilterFavorite::favorite(filter.id, user.id).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "favorited": true })).into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn unfavorite(
    Authenticated(user): Authenticated<User>,
    filter: SavedFilter,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(SavedFilterPolicy::view, &filter).await?;
    FilterFavorite::unfavorite(filter.id, user.id).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "favorited": false })).into_response());
    }
    Ok(Redirect::back().into_response())
}
