use std::collections::{BTreeSet, HashMap, HashSet};

use laravel::auth::Access;
use laravel::db;
use laravel::http::{Created, Response};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{Sometimes, invalid};
use serde_json::json;

use crate::actions::goals::{
    AvailableParentGoalDto, GoalAncestorDto, GoalDto, build_linkable_targets, hydrate_goal_dtos, org_member_summaries,
    rollup, validate_org_owner, validate_parent_goal,
};
use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{Goal, GoalLevel, GoalPolicy, GoalStatus, Project, ProjectPolicy, User};
use crate::services::permissions::PermissionService;

#[laravel::query]
pub struct GoalsFilterQuery {
    pub timeframe: Option<String>,
    pub level: Option<String>,
    pub status: Option<String>,
    pub project_id: Option<u64>,
    pub q: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreGoalInput {
    #[validate(required, max_length(255))]
    pub title: String,
    #[validate(max_length(5000))]
    pub description: Option<String>,
    #[validate(max_length(64))]
    pub timeframe: Option<String>,
    pub level: Option<GoalLevel>,
    pub status: Option<GoalStatus>,
    pub project_id: Option<u64>,
    pub parent_goal_id: Option<u64>,
    pub owner_id: Option<u64>,
    pub target_value: Option<f64>,
    pub current_value: Option<f64>,
    pub progress_percent: Option<f64>,
    pub auto_calculate: Option<bool>,
    pub due_date: Option<Date>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateGoalInput {
    #[validate(required, max_length(255))]
    pub title: Sometimes<String>,
    #[validate(max_length(5000))]
    pub description: Sometimes<Option<String>>,
    #[validate(max_length(64))]
    pub timeframe: Sometimes<String>,
    pub level: Sometimes<GoalLevel>,
    pub status: Sometimes<GoalStatus>,
    pub project_id: Sometimes<Option<u64>>,
    pub parent_goal_id: Sometimes<Option<u64>>,
    pub owner_id: Sometimes<u64>,
    pub target_value: Sometimes<f64>,
    pub current_value: Sometimes<f64>,
    pub progress_percent: Sometimes<f64>,
    pub auto_calculate: Sometimes<bool>,
    pub due_date: Sometimes<Option<Date>>,
}

fn parse_goal_level(raw: &str) -> Option<GoalLevel> {
    match raw.trim().to_lowercase().as_str() {
        "organization" => Some(GoalLevel::Organization),
        "portfolio" => Some(GoalLevel::Portfolio),
        "quarterly" => Some(GoalLevel::Quarterly),
        "project" => Some(GoalLevel::Project),
        _ => None,
    }
}

fn parse_goal_status(raw: &str) -> Option<GoalStatus> {
    match raw.trim().to_lowercase().as_str() {
        "on_track" => Some(GoalStatus::OnTrack),
        "at_risk" => Some(GoalStatus::AtRisk),
        "behind" => Some(GoalStatus::Behind),
        "completed" => Some(GoalStatus::Completed),
        "paused" => Some(GoalStatus::Paused),
        _ => None,
    }
}

async fn filter_visible_org_goals(user: &User, goals: Vec<Goal>) -> laravel::Result<Vec<Goal>> {
    let mut project_browse_cache: HashMap<u64, bool> = HashMap::new();
    let mut visible = Vec::with_capacity(goals.len());

    for g in goals {
        if let Some(pid) = g.project_id {
            let allowed = if let Some(&cached) = project_browse_cache.get(&pid) {
                cached
            } else {
                let ok = if let Some(proj) =
                    Project::first_where(Project::id.eq(pid) & Project::organization_id.eq(g.organization_id)).await?
                {
                    ProjectPolicy::browse(user, &proj).await? == Access::allow()
                } else {
                    false
                };
                project_browse_cache.insert(pid, ok);
                ok
            };
            if !allowed {
                continue;
            }
        }
        visible.push(g);
    }

    Ok(visible)
}

fn apply_goal_query_filters(goals: Vec<Goal>, filters: &GoalsFilterQuery) -> Vec<Goal> {
    let tf = filters.timeframe.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let lvl = filters.level.as_deref().and_then(parse_goal_level);
    let st = filters.status.as_deref().and_then(parse_goal_status);
    let q = filters
        .q
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);

    goals
        .into_iter()
        .filter(|g| {
            if let Some(tf_val) = tf
                && g.timeframe != tf_val
            {
                return false;
            }
            if let Some(lvl_val) = lvl
                && g.level != lvl_val
            {
                return false;
            }
            if let Some(st_val) = st
                && g.status != st_val
            {
                return false;
            }
            if let Some(pid) = filters.project_id
                && g.project_id != Some(pid)
            {
                return false;
            }
            if let Some(ref search) = q {
                let in_title = g.title.to_lowercase().contains(search);
                let in_desc = g
                    .description
                    .as_deref()
                    .is_some_and(|d| d.to_lowercase().contains(search));
                if !in_title && !in_desc {
                    return false;
                }
            }
            true
        })
        .collect()
}

pub async fn workspace_index(
    Authenticated(mut user): Authenticated<User>,
    Query(filters): Query<GoalsFilterQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;

    let all_org_goals = Goal::query()
        .filter(Goal::organization_id.eq(org.id))
        .order_by(Goal::id.asc())
        .get()
        .await?;

    let visible_goals = filter_visible_org_goals(&user, all_org_goals).await?;

    let mut timeframe_set = BTreeSet::new();
    for g in &visible_goals {
        if !g.timeframe.trim().is_empty() {
            timeframe_set.insert(g.timeframe.clone());
        }
    }
    let timeframes: Vec<String> = timeframe_set.into_iter().collect();

    let filtered_goals = apply_goal_query_filters(visible_goals, &filters);
    let goal_dtos = hydrate_goal_dtos(&user, org.id, filtered_goals).await?;

    let projects: Vec<serde_json::Value> = PermissionService::browsable_projects(&user, org.id)
        .await?
        .into_iter()
        .map(|p| {
            json!({
                "id": p.id,
                "key": p.key,
                "name": p.name,
                "avatar_color": p.avatar_color,
            })
        })
        .collect();
    let members = org_member_summaries(org.id).await?;
    let linkable_targets = build_linkable_targets(&user, org.id).await?;
    let can_create = true;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "goals": goal_dtos,
            "projects": projects,
            "members": members,
            "linkableTargets": linkable_targets,
            "timeframes": timeframes,
            "canCreate": can_create,
        }))
        .into_response());
    }

    Ok(inertia::render(
        "Goals/Index",
        props! {
            "goals" => goal_dtos,
            "projects" => projects,
            "members" => members,
            "linkableTargets" => linkable_targets,
            "timeframes" => timeframes,
            "canCreate" => can_create,
        },
    )
    .into_response())
}

pub async fn project_index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(filters): Query<GoalsFilterQuery>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let can_create = user.can(GoalPolicy::create_for_project, &project).await?;

    let project_goals = Goal::query()
        .filter(Goal::organization_id.eq(project.organization_id) & Goal::project_id.eq(project.id))
        .order_by(Goal::id.asc())
        .get()
        .await?;

    let mut timeframe_set = BTreeSet::new();
    for g in &project_goals {
        if !g.timeframe.trim().is_empty() {
            timeframe_set.insert(g.timeframe.clone());
        }
    }
    let timeframes: Vec<String> = timeframe_set.into_iter().collect();

    let filtered = apply_goal_query_filters(project_goals, &filters);
    let goal_dtos = hydrate_goal_dtos(&user, project.organization_id, filtered).await?;

    let all_org_goals = Goal::query()
        .filter(Goal::organization_id.eq(project.organization_id))
        .order_by(Goal::id.asc())
        .get()
        .await?;
    let visible_org_goals = filter_visible_org_goals(&user, all_org_goals).await?;
    let available_parents: Vec<AvailableParentGoalDto> = visible_org_goals
        .into_iter()
        .map(|g| AvailableParentGoalDto {
            id: g.id,
            title: g.title,
            level: g.level,
            timeframe: g.timeframe,
        })
        .collect();

    let projects: Vec<serde_json::Value> = PermissionService::browsable_projects(&user, project.organization_id)
        .await?
        .into_iter()
        .map(|p| {
            json!({
                "id": p.id,
                "key": p.key,
                "name": p.name,
                "avatar_color": p.avatar_color,
            })
        })
        .collect();
    let members = org_member_summaries(project.organization_id).await?;
    let linkable_targets = build_linkable_targets(&user, project.organization_id).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "project": project,
            "goals": goal_dtos,
            "projects": projects,
            "members": members,
            "linkableTargets": linkable_targets,
            "timeframes": timeframes,
            "availableParents": available_parents,
            "canCreate": can_create,
        }))
        .into_response());
    }

    Ok(inertia::render(
        "Projects/Goals",
        props! {
            "project" => project,
            "goals" => goal_dtos,
            "projects" => projects,
            "members" => members,
            "linkableTargets" => linkable_targets,
            "timeframes" => timeframes,
            "availableParents" => available_parents,
            "canCreate" => can_create,
        },
    )
    .into_response())
}

pub async fn show(Authenticated(user): Authenticated<User>, goal: Goal, request: Request) -> laravel::Result<Response> {
    user.authorize(GoalPolicy::view, &goal).await?;

    let org_id = goal.organization_id;
    let goal_id = goal.id;

    let mut ancestors = Vec::new();
    let mut visited = HashSet::new();
    visited.insert(goal.id);
    let mut cursor = goal.parent_goal_id;
    while let Some(pid) = cursor {
        if !visited.insert(pid) {
            break;
        }
        let Some(parent) = Goal::find(pid).await? else {
            break;
        };
        if user.can(GoalPolicy::view, &parent).await? {
            ancestors.push(GoalAncestorDto {
                id: parent.id,
                title: parent.title,
                level: parent.level,
            });
        }
        cursor = parent.parent_goal_id;
    }
    ancestors.reverse();

    let raw_children = Goal::query()
        .filter(Goal::organization_id.eq(org_id) & Goal::parent_goal_id.eq(goal_id))
        .order_by(Goal::id.asc())
        .get()
        .await?;
    let visible_children = filter_visible_org_goals(&user, raw_children).await?;
    let child_dtos = hydrate_goal_dtos(&user, org_id, visible_children).await?;

    let all_org_goals = Goal::query()
        .filter(Goal::organization_id.eq(org_id))
        .order_by(Goal::id.asc())
        .get()
        .await?;
    let visible_org_goals = filter_visible_org_goals(&user, all_org_goals).await?;

    let mut children_by_parent: HashMap<u64, Vec<u64>> = HashMap::new();
    for g in &visible_org_goals {
        if let Some(pid) = g.parent_goal_id {
            children_by_parent.entry(pid).or_default().push(g.id);
        }
    }
    let mut excluded_ids = HashSet::new();
    let mut stack = vec![goal_id];
    while let Some(curr) = stack.pop() {
        if excluded_ids.insert(curr)
            && let Some(kids) = children_by_parent.get(&curr)
        {
            stack.extend(kids.iter().copied());
        }
    }

    let available_parents: Vec<AvailableParentGoalDto> = visible_org_goals
        .into_iter()
        .filter(|g| !excluded_ids.contains(&g.id))
        .map(|g| AvailableParentGoalDto {
            id: g.id,
            title: g.title,
            level: g.level,
            timeframe: g.timeframe,
        })
        .collect();

    let goal_dto = hydrate_goal_dtos(&user, org_id, vec![goal])
        .await?
        .into_iter()
        .next()
        .or_abort(404)?;

    let members = org_member_summaries(org_id).await?;
    let linkable_targets = build_linkable_targets(&user, org_id).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "goal": goal_dto,
            "ancestors": ancestors,
            "childGoals": child_dtos,
            "availableParents": available_parents,
            "members": members,
            "linkableTargets": linkable_targets,
        }))
        .into_response());
    }

    Ok(inertia::render(
        "Goals/Show",
        props! {
            "goal" => goal_dto,
            "ancestors" => ancestors,
            "childGoals" => child_dtos,
            "availableParents" => available_parents,
            "members" => members,
            "linkableTargets" => linkable_targets,
        },
    )
    .into_response())
}

async fn create_goal_record(
    user: &User,
    org_id: u64,
    forced_project_id: Option<u64>,
    form: StoreGoalInput,
) -> laravel::Result<GoalDto> {
    let title = form.title.trim().to_owned();
    if title.is_empty() {
        invalid!(title => "Goal title is required.");
    }

    let project_id = if let Some(pid) = forced_project_id {
        Some(pid)
    } else if let Some(pid) = form.project_id {
        let Some(proj) = Project::find(pid).await? else {
            invalid!(project_id => "Selected project does not exist.");
        };
        user.authorize(GoalPolicy::create_for_project, &proj).await?;
        if proj.organization_id != org_id {
            return Err(laravel::abort(404));
        }
        Some(proj.id)
    } else {
        None
    };

    let parent_goal_id = validate_parent_goal(user, org_id, None, form.parent_goal_id).await?;
    let owner_id = validate_org_owner(org_id, form.owner_id.unwrap_or(user.id)).await?;

    let description = form
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let timeframe = form
        .timeframe
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Q1 2027")
        .to_owned();
    let level = form.level.unwrap_or(if project_id.is_some() {
        GoalLevel::Project
    } else {
        GoalLevel::Organization
    });
    let status = form.status.unwrap_or(GoalStatus::OnTrack);
    let auto_calculate = form.auto_calculate.unwrap_or(true);
    let target_value = form.target_value.unwrap_or(100.0).max(0.0);
    let current_value = form.current_value.unwrap_or(0.0);
    let progress_percent = if auto_calculate {
        0.0
    } else if let Some(p) = form.progress_percent {
        rollup::round_one_decimal(p)
    } else if target_value > 0.0 {
        rollup::round_one_decimal((current_value / target_value) * 100.0)
    } else {
        0.0
    };

    let now = laravel::now();
    let goal = create!(Goal {
        organization_id: org_id,
        project_id,
        parent_goal_id,
        owner_id,
        title: &title,
        description,
        timeframe: &timeframe,
        level,
        status,
        target_value,
        current_value,
        progress_percent,
        auto_calculate,
        due_date: form.due_date,
        created_at: now.clone(),
        updated_at: now,
    })
    .await?;

    let recalculated = rollup::recalculate_goal(goal.id).await?.unwrap_or(goal);
    let dto = hydrate_goal_dtos(user, org_id, vec![recalculated])
        .await?
        .into_iter()
        .next()
        .or_abort(404)?;

    Ok(dto)
}

pub async fn store(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let form: StoreGoalInput = request.validate().await?;
    let dto = create_goal_record(&user, org.id, None, form).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(dto).into_response());
    }

    inertia::flash("toast", "Goal created.")?;
    Ok(Redirect::back().into_response())
}

pub async fn store_for_project(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(GoalPolicy::create_for_project, &project).await?;
    let form: StoreGoalInput = request.validate().await?;
    let dto = create_goal_record(&user, project.organization_id, Some(project.id), form).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(dto).into_response());
    }

    inertia::flash("toast", "Goal created.")?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut goal: Goal,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(GoalPolicy::update, &goal).await?;
    let form: UpdateGoalInput = request.validate().await?;

    let org_id = goal.organization_id;
    let old_parent_goal_id = goal.parent_goal_id;

    // Validate and resolve all fields before mutating any database rows.
    let next_title = match form.title {
        Sometimes::Present(ref title) => {
            let trimmed = title.trim();
            if trimmed.is_empty() {
                invalid!(title => "Goal title is required.");
            }
            trimmed.to_owned()
        }
        Sometimes::Missing => goal.title.clone(),
    };

    let next_description = match form.description {
        Sometimes::Present(ref description) => description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        Sometimes::Missing => goal.description.clone(),
    };

    let next_timeframe = match form.timeframe {
        Sometimes::Present(ref timeframe) => {
            let cleaned = timeframe.trim();
            if cleaned.is_empty() {
                goal.timeframe.clone()
            } else {
                cleaned.to_owned()
            }
        }
        Sometimes::Missing => goal.timeframe.clone(),
    };

    let next_level = match form.level {
        Sometimes::Present(level) => level,
        Sometimes::Missing => goal.level,
    };

    let next_status = match form.status {
        Sometimes::Present(status) => status,
        Sometimes::Missing => goal.status,
    };

    let next_project_id = match form.project_id {
        Sometimes::Present(Some(pid)) => {
            let Some(proj) = Project::find(pid).await? else {
                invalid!(project_id => "Selected project does not exist.");
            };
            user.authorize(GoalPolicy::create_for_project, &proj).await?;
            if proj.organization_id != org_id {
                invalid!(project_id => "Project must belong to the same organization.");
            }
            Some(proj.id)
        }
        Sometimes::Present(None) => None,
        Sometimes::Missing => goal.project_id,
    };

    let next_parent_goal_id = match form.parent_goal_id {
        Sometimes::Present(maybe_parent) => validate_parent_goal(&user, org_id, Some(goal.id), maybe_parent).await?,
        Sometimes::Missing => goal.parent_goal_id,
    };

    let next_owner_id = match form.owner_id {
        Sometimes::Present(oid) => validate_org_owner(org_id, oid).await?,
        Sometimes::Missing => goal.owner_id,
    };

    let next_target_value = match form.target_value {
        Sometimes::Present(tv) => {
            if !tv.is_finite() {
                invalid!(target_value => "Target value must be a valid number.");
            }
            tv.max(0.0)
        }
        Sometimes::Missing => goal.target_value,
    };

    let next_current_value = match form.current_value {
        Sometimes::Present(cv) => {
            if !cv.is_finite() {
                invalid!(current_value => "Current value must be a valid number.");
            }
            cv
        }
        Sometimes::Missing => goal.current_value,
    };

    let next_auto_calculate = match form.auto_calculate {
        Sometimes::Present(auto_calc) => auto_calc,
        Sometimes::Missing => goal.auto_calculate,
    };

    let next_due_date = match form.due_date {
        Sometimes::Present(due_date) => due_date,
        Sometimes::Missing => goal.due_date,
    };

    let next_progress_percent = if !next_auto_calculate {
        match form.progress_percent {
            Sometimes::Present(p) => {
                if !p.is_finite() {
                    invalid!(progress_percent => "Progress percent must be a valid number.");
                }
                rollup::round_one_decimal(p)
            }
            Sometimes::Missing => {
                if matches!(form.current_value, Sometimes::Present(_))
                    || matches!(form.target_value, Sometimes::Present(_))
                {
                    if next_target_value > 0.0 {
                        rollup::round_one_decimal((next_current_value / next_target_value) * 100.0)
                    } else {
                        0.0
                    }
                } else {
                    goal.progress_percent
                }
            }
        }
    } else {
        goal.progress_percent
    };

    let updated = db::transaction(async |_| {
        update!(goal {
            title: &next_title,
            description: next_description.clone(),
            timeframe: &next_timeframe,
            level: next_level,
            status: next_status,
            project_id: next_project_id,
            parent_goal_id: next_parent_goal_id,
            owner_id: next_owner_id,
            target_value: next_target_value,
            current_value: next_current_value,
            progress_percent: next_progress_percent,
            auto_calculate: next_auto_calculate,
            due_date: next_due_date,
            updated_at: laravel::now(),
        })
        .await?;

        let updated = rollup::recalculate_goal(goal.id).await?.unwrap_or(goal);
        if old_parent_goal_id != updated.parent_goal_id
            && let Some(old_pid) = old_parent_goal_id
        {
            rollup::recalculate_goal(old_pid).await?;
        }
        Ok(updated)
    })
    .await?;

    let dto = hydrate_goal_dtos(&user, org_id, vec![updated])
        .await?
        .into_iter()
        .next()
        .or_abort(404)?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(dto).into_response());
    }

    inertia::flash("toast", "Goal updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    goal: Goal,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(GoalPolicy::delete, &goal).await?;

    let goal_id = goal.id;
    let project_id = goal.project_id;
    let parent_goal_id = goal.parent_goal_id;

    goal.delete().await?;

    if let Some(pid) = parent_goal_id {
        rollup::recalculate_goal(pid).await?;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", "Goal deleted.")?;
    let on_show_page = request
        .header("referer")
        .is_some_and(|r| r.trim_end_matches('/').ends_with(&format!("/goals/{goal_id}")));
    if on_show_page {
        let target = if let Some(pid) = project_id {
            format!("/projects/{pid}/goals")
        } else {
            "/goals".to_owned()
        };
        return Ok(Redirect::to(&target).into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn recalculate(
    Authenticated(user): Authenticated<User>,
    goal: Goal,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(GoalPolicy::update, &goal).await?;

    let org_id = goal.organization_id;
    let updated = rollup::recalculate_goal(goal.id).await?.unwrap_or(goal);
    let dto = hydrate_goal_dtos(&user, org_id, vec![updated])
        .await?
        .into_iter()
        .next()
        .or_abort(404)?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(dto).into_response());
    }

    inertia::flash("toast", "Goal progress recalculated.")?;
    Ok(Redirect::back().into_response())
}
