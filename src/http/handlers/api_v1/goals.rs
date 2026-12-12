use std::collections::HashMap;

use laravel::auth::Access;
use laravel::db;
use laravel::http::Created;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{Sometimes, Valid, invalid};
use serde_json::{Value, json};

use crate::actions::goals::{
    GoalDto, KeyResultDto, hydrate_goal_dtos, rollup, validate_org_owner, validate_parent_goal,
};
use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::http::guards;
use crate::models::{
    Goal, GoalLevel, GoalPolicy, GoalStatus, KeyResult, KeyResultMetricType, Project, ProjectPolicy, User,
};

#[laravel::query]
pub struct ApiGoalsFilterQuery {
    pub timeframe: Option<String>,
    pub level: Option<String>,
    pub status: Option<String>,
    pub project_id: Option<u64>,
    pub q: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStoreGoalInput {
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
pub struct ApiUpdateGoalInput {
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

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStoreKeyResultInput {
    #[validate(required, max_length(255))]
    pub title: String,
    pub metric_type: Option<KeyResultMetricType>,
    pub start_value: Option<f64>,
    pub target_value: Option<f64>,
    pub current_value: Option<f64>,
    pub weight: Option<f64>,
    pub auto_calculate: Option<bool>,
    pub owner_id: Option<u64>,
    pub position: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiUpdateKeyResultInput {
    #[validate(required, max_length(255))]
    pub title: Sometimes<String>,
    pub metric_type: Sometimes<KeyResultMetricType>,
    pub start_value: Sometimes<f64>,
    pub target_value: Sometimes<f64>,
    pub current_value: Sometimes<f64>,
    pub weight: Sometimes<f64>,
    pub auto_calculate: Sometimes<bool>,
    pub owner_id: Sometimes<u64>,
    pub position: Sometimes<i32>,
}

fn parse_level(raw: &str) -> Option<GoalLevel> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "organization" => Some(GoalLevel::Organization),
        "portfolio" => Some(GoalLevel::Portfolio),
        "quarterly" => Some(GoalLevel::Quarterly),
        "project" => Some(GoalLevel::Project),
        _ => None,
    }
}

fn parse_status(raw: &str) -> Option<GoalStatus> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "on_track" => Some(GoalStatus::OnTrack),
        "at_risk" => Some(GoalStatus::AtRisk),
        "behind" => Some(GoalStatus::Behind),
        "completed" => Some(GoalStatus::Completed),
        "paused" => Some(GoalStatus::Paused),
        _ => None,
    }
}

async fn filter_visible_goals(user: &User, goals: Vec<Goal>) -> laravel::Result<Vec<Goal>> {
    let mut cache: HashMap<u64, bool> = HashMap::new();
    let mut visible = Vec::with_capacity(goals.len());
    for g in goals {
        if let Some(pid) = g.project_id {
            let allowed = if let Some(&ok) = cache.get(&pid) {
                ok
            } else {
                let ok = if let Some(proj) =
                    Project::first_where(Project::id.eq(pid) & Project::organization_id.eq(g.organization_id)).await?
                {
                    ProjectPolicy::browse(user, &proj).await? == Access::allow()
                } else {
                    false
                };
                cache.insert(pid, ok);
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

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    Query(filters): Query<ApiGoalsFilterQuery>,
    request: Request,
) -> laravel::Result<Json<Vec<GoalDto>>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let all = Goal::query()
        .filter(Goal::organization_id.eq(org.id))
        .order_by(Goal::id.asc())
        .get()
        .await?;
    let mut visible = filter_visible_goals(&user, all).await?;
    if let Some(allowed) = guards::token_allowed_project_ids(&request) {
        visible.retain(|g| g.project_id.is_some_and(|pid| allowed.contains(&pid)));
    }

    let tf = filters.timeframe.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let lvl = filters.level.as_deref().and_then(parse_level);
    let st = filters.status.as_deref().and_then(parse_status);
    let q = filters
        .q
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);

    let filtered: Vec<Goal> = visible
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
        .collect();

    let dtos = hydrate_goal_dtos(&user, org.id, filtered).await?;
    Ok(Json(dtos))
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<ApiStoreGoalInput>,
) -> laravel::Result<Created<GoalDto>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let title = form.title.trim().to_owned();
    if title.is_empty() {
        invalid!(title => "Goal title is required.");
    }

    let project_id = if let Some(pid) = form.project_id {
        let Some(proj) = Project::find(pid).await? else {
            invalid!(project_id => "Selected project does not exist.");
        };
        user.authorize(GoalPolicy::create_for_project, &proj).await?;
        if proj.organization_id != org.id {
            return Err(laravel::abort(404));
        }
        Some(proj.id)
    } else {
        None
    };

    let parent_goal_id = validate_parent_goal(&user, org.id, None, form.parent_goal_id).await?;
    let owner_id = validate_org_owner(org.id, form.owner_id.unwrap_or(user.id)).await?;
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
        organization_id: org.id,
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
    let dto = hydrate_goal_dtos(&user, org.id, vec![recalculated])
        .await?
        .into_iter()
        .next()
        .or_abort(404)?;
    Ok(Created(dto))
}

pub async fn show(Authenticated(user): Authenticated<User>, goal: Goal) -> laravel::Result<Json<GoalDto>> {
    user.authorize(GoalPolicy::view, &goal).await?;
    let org_id = goal.organization_id;
    let dto = hydrate_goal_dtos(&user, org_id, vec![goal])
        .await?
        .into_iter()
        .next()
        .or_abort(404)?;
    Ok(Json(dto))
}

pub async fn update_goal(
    Authenticated(user): Authenticated<User>,
    mut goal: Goal,
    Valid(form): Valid<ApiUpdateGoalInput>,
) -> laravel::Result<Json<GoalDto>> {
    user.authorize(GoalPolicy::update, &goal).await?;
    let org_id = goal.organization_id;
    let old_parent_goal_id = goal.parent_goal_id;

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
        Sometimes::Present(ref tf) if !tf.trim().is_empty() => tf.trim().to_owned(),
        _ => goal.timeframe.clone(),
    };
    let next_level = match form.level {
        Sometimes::Present(l) => l,
        Sometimes::Missing => goal.level,
    };
    let next_status = match form.status {
        Sometimes::Present(s) => s,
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
        Sometimes::Present(p) => validate_parent_goal(&user, org_id, Some(goal.id), p).await?,
        Sometimes::Missing => goal.parent_goal_id,
    };
    let next_owner_id = match form.owner_id {
        Sometimes::Present(oid) => validate_org_owner(org_id, oid).await?,
        Sometimes::Missing => goal.owner_id,
    };
    let next_target_value = match form.target_value {
        Sometimes::Present(tv) if tv.is_finite() => tv.max(0.0),
        Sometimes::Present(_) => invalid!(target_value => "Target value must be a valid number."),
        Sometimes::Missing => goal.target_value,
    };
    let next_current_value = match form.current_value {
        Sometimes::Present(cv) if cv.is_finite() => cv,
        Sometimes::Present(_) => invalid!(current_value => "Current value must be a valid number."),
        Sometimes::Missing => goal.current_value,
    };
    let next_auto_calculate = match form.auto_calculate {
        Sometimes::Present(ac) => ac,
        Sometimes::Missing => goal.auto_calculate,
    };
    let next_due_date = match form.due_date {
        Sometimes::Present(d) => d,
        Sometimes::Missing => goal.due_date,
    };
    let next_progress_percent = if !next_auto_calculate {
        match form.progress_percent {
            Sometimes::Present(p) if p.is_finite() => rollup::round_one_decimal(p),
            Sometimes::Present(_) => invalid!(progress_percent => "Progress percent must be a valid number."),
            Sometimes::Missing => {
                if next_target_value > 0.0 {
                    rollup::round_one_decimal((next_current_value / next_target_value) * 100.0)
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
    Ok(Json(dto))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, goal: Goal) -> laravel::Result<Json<Value>> {
    user.authorize(GoalPolicy::delete, &goal).await?;
    let id = goal.id;
    let parent_goal_id = goal.parent_goal_id;
    goal.delete().await?;
    if let Some(pid) = parent_goal_id {
        rollup::recalculate_goal(pid).await?;
    }
    Ok(Json(json!({ "deleted": true, "id": id })))
}

pub async fn recalculate(Authenticated(user): Authenticated<User>, goal: Goal) -> laravel::Result<Json<GoalDto>> {
    user.authorize(GoalPolicy::update, &goal).await?;
    let org_id = goal.organization_id;
    let updated = rollup::recalculate_goal(goal.id).await?.unwrap_or(goal);
    let dto = hydrate_goal_dtos(&user, org_id, vec![updated])
        .await?
        .into_iter()
        .next()
        .or_abort(404)?;
    Ok(Json(dto))
}

pub async fn key_results_index(
    Authenticated(user): Authenticated<User>,
    goal: Goal,
) -> laravel::Result<Json<Vec<KeyResultDto>>> {
    user.authorize(GoalPolicy::view, &goal).await?;
    let org_id = goal.organization_id;
    let dto = hydrate_goal_dtos(&user, org_id, vec![goal])
        .await?
        .into_iter()
        .next()
        .or_abort(404)?;
    Ok(Json(dto.key_results))
}

pub async fn key_results_store(
    Authenticated(user): Authenticated<User>,
    goal: Goal,
    Valid(form): Valid<ApiStoreKeyResultInput>,
) -> laravel::Result<Created<KeyResultDto>> {
    user.authorize(GoalPolicy::update, &goal).await?;
    let title = form.title.trim().to_owned();
    if title.is_empty() {
        invalid!(title => "Key result title is required.");
    }
    let owner_id = validate_org_owner(goal.organization_id, form.owner_id.unwrap_or(user.id)).await?;
    let metric_type = form.metric_type.unwrap_or(KeyResultMetricType::Percentage);
    let start_value = form.start_value.unwrap_or(0.0);
    let target_value = form.target_value.unwrap_or(match metric_type {
        KeyResultMetricType::Boolean => 1.0,
        _ => 100.0,
    });
    let current_value = form.current_value.unwrap_or(start_value);
    let weight = form.weight.unwrap_or(1.0).max(0.01);
    let auto_calculate = form.auto_calculate.unwrap_or(true);
    let position = match form.position {
        Some(pos) => pos,
        None => {
            KeyResult::query()
                .filter(KeyResult::goal_id.eq(goal.id))
                .count()
                .await? as i32
        }
    };

    let now = laravel::now();
    let kr = create!(KeyResult {
        organization_id: goal.organization_id,
        goal_id: goal.id,
        owner_id,
        title: &title,
        metric_type,
        start_value,
        target_value,
        current_value,
        weight,
        progress_percent: 0.0,
        auto_calculate,
        position,
        created_at: now.clone(),
        updated_at: now,
    })
    .await?;

    let goal_after = rollup::recalculate_goal(goal.id).await?.unwrap_or(goal);
    let kr_dto = hydrate_goal_dtos(&user, goal_after.organization_id, vec![goal_after])
        .await?
        .into_iter()
        .next()
        .and_then(|g| g.key_results.into_iter().find(|k| k.id == kr.id))
        .or_abort(404)?;
    Ok(Created(kr_dto))
}

pub async fn key_results_update(
    Authenticated(user): Authenticated<User>,
    goal: Goal,
    mut key_result: KeyResult,
    Valid(form): Valid<ApiUpdateKeyResultInput>,
) -> laravel::Result<Json<KeyResultDto>> {
    user.authorize(GoalPolicy::update, &goal).await?;
    if key_result.goal_id != goal.id {
        return Err(laravel::abort(404));
    }

    let next_title = match form.title {
        Sometimes::Present(ref title) => {
            let trimmed = title.trim();
            if trimmed.is_empty() {
                invalid!(title => "Key result title is required.");
            }
            trimmed.to_owned()
        }
        Sometimes::Missing => key_result.title.clone(),
    };
    let next_metric_type = match form.metric_type {
        Sometimes::Present(m) => m,
        Sometimes::Missing => key_result.metric_type,
    };
    let next_start_value = match form.start_value {
        Sometimes::Present(sv) if sv.is_finite() => sv,
        Sometimes::Present(_) => invalid!(start_value => "Start value must be a valid number."),
        Sometimes::Missing => key_result.start_value,
    };
    let next_target_value = match form.target_value {
        Sometimes::Present(tv) if tv.is_finite() => tv,
        Sometimes::Present(_) => invalid!(target_value => "Target value must be a valid number."),
        Sometimes::Missing => key_result.target_value,
    };
    let next_current_value = match form.current_value {
        Sometimes::Present(cv) if cv.is_finite() => cv,
        Sometimes::Present(_) => invalid!(current_value => "Current value must be a valid number."),
        Sometimes::Missing => key_result.current_value,
    };
    let next_weight = match form.weight {
        Sometimes::Present(w) if w.is_finite() => w.max(0.01),
        Sometimes::Present(_) => invalid!(weight => "Weight must be a valid number."),
        Sometimes::Missing => key_result.weight,
    };
    let next_auto_calculate = match form.auto_calculate {
        Sometimes::Present(ac) => ac,
        Sometimes::Missing => key_result.auto_calculate,
    };
    let next_owner_id = match form.owner_id {
        Sometimes::Present(oid) => validate_org_owner(goal.organization_id, oid).await?,
        Sometimes::Missing => key_result.owner_id,
    };
    let next_position = match form.position {
        Sometimes::Present(p) => p,
        Sometimes::Missing => key_result.position,
    };

    let kr_id = key_result.id;
    let goal_id = goal.id;
    let goal_after = db::transaction(async |_| {
        update!(key_result {
            title: &next_title,
            metric_type: next_metric_type,
            start_value: next_start_value,
            target_value: next_target_value,
            current_value: next_current_value,
            weight: next_weight,
            auto_calculate: next_auto_calculate,
            owner_id: next_owner_id,
            position: next_position,
            updated_at: laravel::now(),
        })
        .await?;
        Ok(rollup::recalculate_goal(goal_id).await?.unwrap_or(goal))
    })
    .await?;

    let kr_dto = hydrate_goal_dtos(&user, goal_after.organization_id, vec![goal_after])
        .await?
        .into_iter()
        .next()
        .and_then(|g| g.key_results.into_iter().find(|k| k.id == kr_id))
        .or_abort(404)?;
    Ok(Json(kr_dto))
}

pub async fn key_results_destroy(
    Authenticated(user): Authenticated<User>,
    goal: Goal,
    key_result: KeyResult,
) -> laravel::Result<Json<Value>> {
    user.authorize(GoalPolicy::update, &goal).await?;
    if key_result.goal_id != goal.id {
        return Err(laravel::abort(404));
    }
    let id = key_result.id;
    key_result.delete().await?;
    rollup::recalculate_goal(goal.id).await?;
    Ok(Json(json!({ "deleted": true, "id": id })))
}
