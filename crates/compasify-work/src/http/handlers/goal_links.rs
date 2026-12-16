use laravel::http::{Created, Response};
use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::json;

use crate::actions::goals::{hydrate_goal_dtos, rollup};
use crate::models::{
    Goal, GoalEntityType, GoalLink, GoalPolicy, Issue, IssuePolicy, KeyResult, Project, ProjectPolicy, User,
};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreGoalLinkInput {
    pub entity_type: GoalEntityType,
    pub entity_id: u64,
    pub key_result_id: Option<u64>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    goal: Goal,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(GoalPolicy::update, &goal).await?;
    let form: StoreGoalLinkInput = request.validate().await?;

    if let Some(kr_id) = form.key_result_id {
        let valid_kr = KeyResult::query()
            .filter(KeyResult::id.eq(kr_id) & KeyResult::goal_id.eq(goal.id))
            .exists()
            .await?;
        if !valid_kr {
            invalid!(key_result_id => "Selected key result does not belong to this goal.");
        }
    }

    match form.entity_type {
        GoalEntityType::Project => {
            let Some(project) = Project::find(form.entity_id).await? else {
                invalid!(entity_id => "Target project not found.");
            };
            user.authorize(ProjectPolicy::browse, &project).await?;
            if project.organization_id != goal.organization_id {
                invalid!(entity_id => "Target project must belong to the same organization.");
            }
        }
        GoalEntityType::Epic | GoalEntityType::Issue => {
            let Some(issue) = Issue::find(form.entity_id).await? else {
                invalid!(entity_id => "Target issue not found.");
            };
            user.authorize(IssuePolicy::view, &issue).await?;
            if issue.organization_id != goal.organization_id {
                invalid!(entity_id => "Target issue must belong to the same organization.");
            }
        }
    }

    let duplicate = if let Some(kr_id) = form.key_result_id {
        GoalLink::query()
            .filter(
                GoalLink::goal_id.eq(goal.id)
                    & GoalLink::key_result_id.eq(kr_id)
                    & GoalLink::entity_type.eq(form.entity_type)
                    & GoalLink::entity_id.eq(form.entity_id),
            )
            .exists()
            .await?
    } else {
        GoalLink::query()
            .filter(
                GoalLink::goal_id.eq(goal.id)
                    & GoalLink::key_result_id.is_null()
                    & GoalLink::entity_type.eq(form.entity_type)
                    & GoalLink::entity_id.eq(form.entity_id),
            )
            .exists()
            .await?
    };

    if duplicate {
        invalid!(entity_id => "This work item is already linked.");
    }

    let created_res = create!(GoalLink {
        organization_id: goal.organization_id,
        goal_id: goal.id,
        key_result_id: form.key_result_id,
        entity_type: form.entity_type,
        entity_id: form.entity_id,
        created_by: user.id,
        created_at: laravel::now(),
    })
    .await;

    let link = match created_res {
        Ok(link) => link,
        Err(err) => {
            let msg = err.to_string().to_lowercase();
            if msg.contains("unique") || msg.contains("duplicate") || msg.contains("23505") {
                invalid!(entity_id => "This work item is already linked.");
            }
            return Err(err);
        }
    };

    let goal_after = rollup::recalculate_goal(goal.id).await?.unwrap_or(goal);
    let goal_dto = hydrate_goal_dtos(&user, goal_after.organization_id, vec![goal_after])
        .await?
        .into_iter()
        .next()
        .or_abort(404)?;

    let link_dto = if let Some(kr_id) = link.key_result_id {
        goal_dto
            .key_results
            .into_iter()
            .find(|kr| kr.id == kr_id)
            .and_then(|kr| kr.links.into_iter().find(|l| l.id == link.id))
    } else {
        goal_dto.links.into_iter().find(|l| l.id == link.id)
    }
    .or_abort(404)?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(link_dto).into_response());
    }

    inertia::flash("toast", "Work item linked to goal.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    goal: Goal,
    goal_link: GoalLink,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(GoalPolicy::update, &goal).await?;
    if goal_link.goal_id != goal.id {
        return Err(laravel::abort(404));
    }

    goal_link.delete().await?;
    rollup::recalculate_goal(goal.id).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", "Work item unlinked.")?;
    Ok(Redirect::back().into_response())
}
