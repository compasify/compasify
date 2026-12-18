use laravel::broadcast;
use laravel::db;
use laravel::http::{Created, Response};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::json;

use crate::events::IssueUpdated;
use crate::models::{
    ActivityAction, DependencyKind, Issue, IssueActivity, IssueLink, IssueLinkType, IssuePolicy, LagUnit, TimeBasis,
    User,
};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreIssueLinkInput {
    pub target_issue_id: Option<u64>,
    pub target_key: Option<String>,
    pub link_type: IssueLinkType,
    pub direction: Option<String>,
    pub dependency_type: Option<DependencyKind>,
    pub lag_value: Option<f64>,
    pub lag_unit: Option<LagUnit>,
    pub lag_basis: Option<TimeBasis>,
    pub delay_days: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateIssueLinkInput {
    pub dependency_type: Sometimes<DependencyKind>,
    pub lag_value: Sometimes<f64>,
    pub lag_unit: Sometimes<LagUnit>,
    pub lag_basis: Sometimes<TimeBasis>,
    pub delay_days: Sometimes<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteIssueLinkInput {
    pub link_id: u64,
}

fn validate_lag(lag_value: f64, lag_unit: LagUnit) -> laravel::Result<i32> {
    if !lag_value.is_finite() {
        invalid!(lag_value => "Lag must be a finite number.");
    }
    let limit = match lag_unit {
        LagUnit::Percent => 1000.0,
        LagUnit::Minute => 525_600.0,
        LagUnit::Hour => 8_760.0,
        LagUnit::Day => 3_650.0,
        LagUnit::Week => 520.0,
    };
    if lag_value.abs() > limit {
        invalid!(lag_value => "Lag exceeds the allowed range for this unit.");
    }
    let delay_days = match lag_unit {
        LagUnit::Day => lag_value.round() as i32,
        LagUnit::Week => (lag_value * 5.0).round() as i32,
        _ => 0,
    };
    Ok(delay_days)
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<StoreIssueLinkInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::link, &issue).await?;
    let (form, request) = input.into_parts();

    let is_inward = match form.direction.as_deref() {
        None | Some("outward") => false,
        Some("inward") => form.link_type != IssueLinkType::RelatesTo,
        Some(_) => invalid!(direction => "Direction must be 'outward' or 'inward'."),
    };

    let is_schedule_link = matches!(form.link_type, IssueLinkType::Blocks | IssueLinkType::Precedes);
    let dependency_type = if is_schedule_link {
        form.dependency_type.unwrap_or(DependencyKind::Fs)
    } else {
        DependencyKind::Fs
    };
    let lag_unit = if is_schedule_link {
        form.lag_unit.unwrap_or(LagUnit::Day)
    } else {
        LagUnit::Day
    };
    let lag_basis = if is_schedule_link {
        form.lag_basis.unwrap_or(TimeBasis::Working)
    } else {
        TimeBasis::Working
    };
    let lag_value = if is_schedule_link {
        form.lag_value.or_else(|| form.delay_days.map(f64::from)).unwrap_or(0.0)
    } else {
        0.0
    };
    let delay_days = if is_schedule_link {
        validate_lag(lag_value, lag_unit)?
    } else {
        0
    };

    let link = db::transaction(async |_| {
        // Disjoint endpoint pairs can still close the same cross-project cycle.
        let org_id = issue.organization_id as i64;
        db::query!("SELECT id FROM organizations WHERE id = {org_id} FOR NO KEY UPDATE")
            .scalar::<i64>()
            .await?
            .or_abort(404)?;

        let target = if let Some(tid) = form.target_issue_id {
            Issue::first_where(Issue::id.eq(tid) & Issue::organization_id.eq(issue.organization_id)).await?
        } else if let Some(ref key) = form.target_key {
            let upper = key.trim().to_uppercase();
            Issue::first_where(Issue::key.eq(&upper) & Issue::organization_id.eq(issue.organization_id)).await?
        } else {
            None
        };
        let target = match target {
            Some(target) if user.can(IssuePolicy::view, &target).await? => target,
            _ => invalid!(target_key => "Target issue not found in this organization."),
        };

        if target.id == issue.id {
            invalid!(target_key => "An issue cannot be linked to itself.");
        }

        let (source_issue, target_issue) = if is_inward {
            (&target, &issue)
        } else {
            (&issue, &target)
        };

        let exists = IssueLink::query()
            .filter(
                IssueLink::source_issue_id.eq(source_issue.id)
                    & IssueLink::target_issue_id.eq(target_issue.id)
                    & IssueLink::link_type.eq(form.link_type),
            )
            .exists()
            .await?;
        if exists {
            invalid!(target_key => "This issue link already exists.");
        }
        if is_schedule_link
            && crate::actions::issues::dependencies::closes_cycle_for_kind(
                source_issue,
                target_issue,
                false,
                dependency_type,
                None,
            )
            .await?
        {
            invalid!(target_key => "This dependency would create a cycle.");
        }

        let link = create!(IssueLink {
            source_issue_id: source_issue.id,
            target_issue_id: target_issue.id,
            link_type: form.link_type,
            delay_days,
            dependency_type,
            lag_value,
            lag_unit,
            lag_basis,
            created_by: user.id,
            created_at: laravel::now(),
        })
        .await?;

        let relation_label = if is_inward {
            form.link_type.inward_label()
        } else {
            form.link_type.outward_label()
        };

        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(user.id),
            action: ActivityAction::Linked,
            field_name: Some("link"),
            new_value: Some(json!({
                "target": target.key,
                "direction": if is_inward { "inward" } else { "outward" },
                "dependency_type": dependency_type,
                "lag_value": lag_value,
                "lag_unit": lag_unit,
                "lag_basis": lag_basis,
            })),
            new_display: Some(format!("{} {}", relation_label, target.key)),
            created_at: laravel::now(),
        })
        .await?;

        Ok(link)
    })
    .await?;

    let _ = broadcast::event(IssueUpdated {
        issue_id: issue.id,
        organization_id: issue.organization_id,
        project_id: issue.project_id,
        issue_key: issue.key.clone(),
        actor_id: user.id,
        updated_fields: vec!["links".into()],
        description_version: issue.description_version,
        assignee_changed: false,
        mentioned_user_ids: Vec::new(),
        mentioned_team_ids: Vec::new(),
        automation_depth: 0,
    })
    .to_others()
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(link).into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn update_by_id(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    mut link: IssueLink,
    input: ValidRequest<UpdateIssueLinkInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::link, &issue).await?;
    if link.source_issue_id != issue.id && link.target_issue_id != issue.id {
        return Err(laravel::abort(404));
    }
    if !matches!(link.link_type, IssueLinkType::Blocks | IssueLinkType::Precedes) {
        invalid!(dependency_type => "Only scheduling dependencies support dependency types and lag.");
    }
    let (form, request) = input.into_parts();

    let next_dep = match form.dependency_type {
        Sometimes::Present(v) => v,
        Sometimes::Missing => link.dependency_type,
    };
    let next_unit = match form.lag_unit {
        Sometimes::Present(v) => v,
        Sometimes::Missing => link.lag_unit,
    };
    let next_basis = match form.lag_basis {
        Sometimes::Present(v) => v,
        Sometimes::Missing => link.lag_basis,
    };
    let next_lag = match form.lag_value {
        Sometimes::Present(v) => v,
        Sometimes::Missing => match form.delay_days {
            Sometimes::Present(d) => f64::from(d),
            Sometimes::Missing => link.lag_value,
        },
    };
    let next_delay_days = validate_lag(next_lag, next_unit)?;

    let updated = db::transaction(async |_| {
        let org_id = issue.organization_id as i64;
        db::query!("SELECT id FROM organizations WHERE id = {org_id} FOR NO KEY UPDATE")
            .scalar::<i64>()
            .await?
            .or_abort(404)?;

        let source = Issue::find(link.source_issue_id).await?.or_abort(404)?;
        let target = Issue::find(link.target_issue_id).await?.or_abort(404)?;
        if crate::actions::issues::dependencies::closes_cycle_for_kind(&source, &target, false, next_dep, Some(link.id))
            .await?
        {
            invalid!(dependency_type => "Changing this dependency type would create a cycle.");
        }

        update!(link {
            dependency_type: next_dep,
            lag_value: next_lag,
            lag_unit: next_unit,
            lag_basis: next_basis,
            delay_days: next_delay_days,
        })
        .await?;

        Ok(link)
    })
    .await?;

    let _ = broadcast::event(IssueUpdated {
        issue_id: issue.id,
        organization_id: issue.organization_id,
        project_id: issue.project_id,
        issue_key: issue.key.clone(),
        actor_id: user.id,
        updated_fields: vec!["links".into()],
        description_version: issue.description_version,
        assignee_changed: false,
        mentioned_user_ids: Vec::new(),
        mentioned_team_ids: Vec::new(),
        automation_depth: 0,
    })
    .to_others()
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(updated).into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<DeleteIssueLinkInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::link, &issue).await?;
    let (form, request) = input.into_parts();

    let link = IssueLink::first_where(
        IssueLink::id.eq(form.link_id)
            & (IssueLink::source_issue_id.eq(issue.id) | IssueLink::target_issue_id.eq(issue.id)),
    )
    .await?
    .or_abort(404)?;

    perform_delete(user, issue, link, &request).await
}

pub async fn destroy_by_id(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    link: IssueLink,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::link, &issue).await?;
    if link.source_issue_id != issue.id && link.target_issue_id != issue.id {
        return Err(laravel::abort(404));
    }
    perform_delete(user, issue, link, &request).await
}

async fn perform_delete(user: User, issue: Issue, link: IssueLink, request: &Request) -> laravel::Result<Response> {
    link.delete().await?;

    let _ = broadcast::event(IssueUpdated {
        issue_id: issue.id,
        organization_id: issue.organization_id,
        project_id: issue.project_id,
        issue_key: issue.key,
        actor_id: user.id,
        updated_fields: vec!["links".into()],
        description_version: issue.description_version,
        assignee_changed: false,
        mentioned_user_ids: Vec::new(),
        mentioned_team_ids: Vec::new(),
        automation_depth: 0,
    })
    .to_others()
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    Ok(Redirect::back().into_response())
}
