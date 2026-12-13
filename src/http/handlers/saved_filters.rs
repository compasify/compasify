use std::collections::{HashMap, HashSet};

use laravel::db;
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
    SavedFilterPolicy, SavedFilterShareEntry, Team, User, UserSummary,
};
use crate::services::jql_executor::{JqlExecError, JqlExecutor};
use crate::services::permissions::PermissionService;

#[laravel::input]
#[derive(Clone, Debug)]
pub struct FilterShareInput {
    pub share_type: FilterShareScope,
    pub target_id: Option<u64>,
    #[serde(default = "default_share_permission")]
    pub permission: String,
}

fn default_share_permission() -> String {
    "view".to_owned()
}

#[derive(Serialize)]
pub struct SavedFilterShareDto {
    pub share_type: FilterShareScope,
    pub target_id: Option<u64>,
    pub target_name: Option<String>,
    pub permission: String,
}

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
    pub share_target_name: Option<String>,
    pub shares: Vec<SavedFilterShareDto>,
    pub is_favorite: bool,
    pub can_edit: bool,
    pub can_manage_sharing: bool,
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
    #[serde(default)]
    pub shares: Vec<FilterShareInput>,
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
    pub shares: Sometimes<Vec<FilterShareInput>>,
}

struct ShareNameMaps {
    users: HashMap<u64, String>,
    groups: HashMap<u64, String>,
    teams: HashMap<u64, String>,
    projects: HashMap<u64, String>,
}

impl ShareNameMaps {
    fn resolve(&self, scope: FilterShareScope, target_id: Option<u64>) -> Option<String> {
        let id = target_id?;
        match scope {
            FilterShareScope::User => self.users.get(&id).cloned(),
            FilterShareScope::Group => self.groups.get(&id).cloned(),
            FilterShareScope::Team => self.teams.get(&id).cloned(),
            FilterShareScope::Project => self.projects.get(&id).cloned(),
            FilterShareScope::Private | FilterShareScope::Organization => None,
        }
    }
}

async fn load_visible_filter_dtos(
    user: &User,
    org_id: u64,
    names: &ShareNameMaps,
) -> laravel::Result<Vec<SavedFilterDto>> {
    let all_filters = SavedFilter::query()
        .filter(SavedFilter::organization_id.eq(org_id))
        .with((SavedFilter::owner, SavedFilter::subscriptions))
        .order_by(SavedFilter::name)
        .get()
        .await?;

    let fav_ids: HashSet<u64> = FilterFavorite::user_favorite_ids(user.id).await?.into_iter().collect();
    let mut filters = Vec::new();
    for f in all_filters {
        if user.can(SavedFilterPolicy::view, &f).await? {
            let can_edit = user.can(SavedFilterPolicy::update, &f).await?;
            let can_manage_sharing = user.can(SavedFilterPolicy::manage_sharing, &f).await?;
            let is_favorite = fav_ids.contains(&f.id);
            let raw_shares = SavedFilterShareEntry::for_filter(f.id).await?;
            let shares = raw_shares
                .into_iter()
                .map(|s| SavedFilterShareDto {
                    target_name: names.resolve(s.share_type, s.target_id),
                    share_type: s.share_type,
                    target_id: s.target_id,
                    permission: s.permission,
                })
                .collect();
            let share_target_name = names.resolve(f.share_scope, f.share_target_id);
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
                share_target_name,
                shares,
                is_favorite,
                can_edit,
                can_manage_sharing,
                subscriptions: f
                    .subscriptions
                    .iter()
                    .filter(|subscription| can_edit || subscription.created_by == user.id)
                    .cloned()
                    .collect(),
                created_at: f.created_at,
                updated_at: f.updated_at,
            });
        }
    }
    Ok(filters)
}

pub async fn index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Page> {
    let org = ensure_user_has_organization(&mut user).await?;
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

    let names = ShareNameMaps {
        users: users.iter().map(|u| (u.id, u.name.clone())).collect(),
        groups: groups.iter().map(|g| (g.id, g.name.clone())).collect(),
        teams: teams.iter().map(|t| (t.id, t.name.clone())).collect(),
        projects: projects
            .iter()
            .map(|p| (p.id, format!("{} — {}", p.key, p.name)))
            .collect(),
    };
    let filters = load_visible_filter_dtos(&user, org.id, &names).await?;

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

pub async fn list_json(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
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
    let names = ShareNameMaps {
        users: users.iter().map(|u| (u.id, u.name.clone())).collect(),
        groups: groups.iter().map(|g| (g.id, g.name.clone())).collect(),
        teams: teams.iter().map(|t| (t.id, t.name.clone())).collect(),
        projects: projects
            .iter()
            .map(|p| (p.id, format!("{} — {}", p.key, p.name)))
            .collect(),
    };
    let mut filters = load_visible_filter_dtos(&user, org.id, &names).await?;
    filters.sort_by(|a, b| b.is_favorite.cmp(&a.is_favorite).then_with(|| a.name.cmp(&b.name)));
    Ok(Json(json!({
        "filters": filters,
        "users": users,
        "groups": groups,
    })))
}

async fn validate_share_entries(
    org_id: u64,
    inputs: &[FilterShareInput],
) -> laravel::Result<Vec<SavedFilterShareEntry>> {
    if inputs.len() > 50 {
        invalid!(shares => "At most 50 share rules are allowed.");
    }
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(inputs.len());
    for entry in inputs {
        if matches!(entry.share_type, FilterShareScope::Private) {
            continue;
        }
        let target_id = validate_filter_share_target(org_id, entry.share_type, entry.target_id).await?;
        let permission = match entry.permission.as_str() {
            "edit" => "edit".to_owned(),
            "view" | "" => "view".to_owned(),
            _ => invalid!(shares => "Share permission must be 'view' or 'edit'."),
        };
        let key = (format!("{:?}", entry.share_type), target_id);
        if !seen.insert(key) {
            continue;
        }
        out.push(SavedFilterShareEntry {
            share_type: entry.share_type,
            target_id,
            permission,
        });
    }
    Ok(out)
}

pub(crate) async fn validate_filter_share_target(
    org_id: u64,
    scope: FilterShareScope,
    target_id: Option<u64>,
) -> laravel::Result<Option<u64>> {
    match scope {
        FilterShareScope::Private | FilterShareScope::Organization => Ok(None),
        FilterShareScope::User => {
            let Some(uid) = target_id else {
                invalid!(share_target_id => "Select a user to share with.");
            };
            let belongs = OrganizationMember::query()
                .filter(OrganizationMember::organization_id.eq(org_id) & OrganizationMember::user_id.eq(uid))
                .exists()
                .await?;
            if !belongs {
                invalid!(share_target_id => "Selected user does not belong to this organization.");
            }
            Ok(Some(uid))
        }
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

    validate_jql(&user, org.id, &form.jql).await?;
    let validated_target_id = validate_filter_share_target(org.id, form.share_scope, form.share_target_id).await?;
    let validated_shares = validate_share_entries(org.id, &form.shares).await?;

    let filter = db::transaction(async |_| {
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
        if !validated_shares.is_empty() {
            SavedFilterShareEntry::replace_for_filter(filter.id, &validated_shares).await?;
        }
        Ok(filter)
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
    filter: SavedFilter,
    input: ValidRequest<UpdateSavedFilterInput>,
) -> laravel::Result<Response> {
    user.authorize(SavedFilterPolicy::update, &filter).await?;
    let (form, request) = input.into_parts();

    if let Sometimes::Present(ref jql) = form.jql {
        validate_jql(&user, filter.organization_id, jql).await?;
    }
    let changes_sharing = form.share_scope.present().is_some()
        || form.share_target_id.present().is_some()
        || form.shares.present().is_some();
    let validated_shares = match form.shares {
        Sometimes::Present(ref entries) => Some(validate_share_entries(filter.organization_id, entries).await?),
        Sometimes::Missing => None,
    };
    let id = filter.id as i64;
    let filter = db::transaction(async |_| {
        db::query!("SELECT id FROM saved_filters WHERE id = {id} FOR UPDATE")
            .scalar::<i64>()
            .await?
            .or_abort(404)?;
        let mut filter = SavedFilter::first_where(SavedFilter::id.eq(filter.id))
            .await?
            .or_abort(404)?;
        user.authorize(SavedFilterPolicy::update, &filter).await?;
        if changes_sharing {
            user.authorize(SavedFilterPolicy::manage_sharing, &filter).await?;
        }

        let scope = match form.share_scope {
            Sometimes::Present(scope) => scope,
            Sometimes::Missing => filter.share_scope,
        };
        let target = match form.share_target_id {
            Sometimes::Present(target) => target,
            Sometimes::Missing if scope == filter.share_scope => filter.share_target_id,
            Sometimes::Missing => None,
        };
        let target = if form.share_scope.present().is_some() || form.share_target_id.present().is_some() {
            validate_filter_share_target(filter.organization_id, scope, target).await?
        } else {
            target
        };
        let name = match form.name {
            Sometimes::Present(name) => name.trim().to_owned(),
            Sometimes::Missing => filter.name.clone(),
        };
        let jql = match form.jql {
            Sometimes::Present(jql) => jql.trim().to_owned(),
            Sometimes::Missing => filter.jql.clone(),
        };
        let description = match form.description {
            Sometimes::Present(description) => description
                .map(|description| description.trim().to_owned())
                .filter(|description| !description.is_empty()),
            Sometimes::Missing => filter.description.clone(),
        };
        let columns = match form.columns {
            Sometimes::Present(columns) => columns,
            Sometimes::Missing => filter.columns.clone(),
        };
        update!(filter {
            name: name.as_str(),
            jql: jql.as_str(),
            description: description.as_deref(),
            columns: columns,
            share_scope: scope,
            share_target_id: target,
        })
        .await?;
        if let Some(ref shares) = validated_shares {
            SavedFilterShareEntry::replace_for_filter(filter.id, shares).await?;
        }
        Ok(filter)
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(filter).into_response());
    }

    inertia::flash("toast", "Filter updated.")?;
    Ok(Redirect::back().into_response())
}

pub(crate) async fn validate_jql(user: &User, org_id: u64, jql: &str) -> laravel::Result<()> {
    match JqlExecutor::validate_jql(user, org_id, jql).await {
        Ok(()) => Ok(()),
        Err(JqlExecError::Jql(err)) => invalid!(jql => err.to_string()),
        Err(JqlExecError::Framework(err)) => Err(err),
    }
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
