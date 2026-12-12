use laravel::db;
use laravel::http::{Created, Response};
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, invalid};
use serde_json::json;

use crate::actions::goals::{hydrate_goal_dtos, rollup, validate_org_owner};
use crate::models::{Goal, GoalPolicy, KeyResult, KeyResultMetricType, User};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreKeyResultInput {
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
pub struct UpdateKeyResultInput {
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

pub async fn store(
    Authenticated(user): Authenticated<User>,
    goal: Goal,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(GoalPolicy::update, &goal).await?;
    let form: StoreKeyResultInput = request.validate().await?;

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

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(kr_dto).into_response());
    }

    inertia::flash("toast", "Key result added.")?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    goal: Goal,
    mut key_result: KeyResult,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(GoalPolicy::update, &goal).await?;
    if key_result.goal_id != goal.id {
        return Err(laravel::abort(404));
    }

    let form: UpdateKeyResultInput = request.validate().await?;

    // Validate and resolve all fields before mutating any database rows.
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
        Sometimes::Present(metric_type) => metric_type,
        Sometimes::Missing => key_result.metric_type,
    };

    let next_start_value = match form.start_value {
        Sometimes::Present(sv) => {
            if !sv.is_finite() {
                invalid!(start_value => "Start value must be a valid number.");
            }
            sv
        }
        Sometimes::Missing => key_result.start_value,
    };

    let next_target_value = match form.target_value {
        Sometimes::Present(tv) => {
            if !tv.is_finite() {
                invalid!(target_value => "Target value must be a valid number.");
            }
            tv
        }
        Sometimes::Missing => key_result.target_value,
    };

    let next_current_value = match form.current_value {
        Sometimes::Present(cv) => {
            if !cv.is_finite() {
                invalid!(current_value => "Current value must be a valid number.");
            }
            cv
        }
        Sometimes::Missing => key_result.current_value,
    };

    let next_weight = match form.weight {
        Sometimes::Present(w) => {
            if !w.is_finite() {
                invalid!(weight => "Weight must be a valid number.");
            }
            w.max(0.01)
        }
        Sometimes::Missing => key_result.weight,
    };

    let next_auto_calculate = match form.auto_calculate {
        Sometimes::Present(auto_calc) => auto_calc,
        Sometimes::Missing => key_result.auto_calculate,
    };

    let next_owner_id = match form.owner_id {
        Sometimes::Present(oid) => validate_org_owner(goal.organization_id, oid).await?,
        Sometimes::Missing => key_result.owner_id,
    };

    let next_position = match form.position {
        Sometimes::Present(pos) => pos,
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

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(kr_dto).into_response());
    }

    inertia::flash("toast", "Key result updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    goal: Goal,
    key_result: KeyResult,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(GoalPolicy::update, &goal).await?;
    if key_result.goal_id != goal.id {
        return Err(laravel::abort(404));
    }

    key_result.delete().await?;
    rollup::recalculate_goal(goal.id).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", "Key result deleted.")?;
    Ok(Redirect::back().into_response())
}
