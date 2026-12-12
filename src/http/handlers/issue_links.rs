use laravel::broadcast;
use laravel::db;
use laravel::http::{Created, Response};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::json;

use crate::events::IssueUpdated;
use crate::models::{ActivityAction, Issue, IssueActivity, IssueLink, IssueLinkType, IssuePolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreIssueLinkInput {
    pub target_issue_id: Option<u64>,
    pub target_key: Option<String>,
    pub link_type: IssueLinkType,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteIssueLinkInput {
    pub link_id: u64,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<StoreIssueLinkInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::link, &issue).await?;
    let (form, request) = input.into_parts();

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

        let exists = IssueLink::query()
            .filter(
                IssueLink::source_issue_id.eq(issue.id)
                    & IssueLink::target_issue_id.eq(target.id)
                    & IssueLink::link_type.eq(form.link_type),
            )
            .exists()
            .await?;
        if exists {
            invalid!(target_key => "This issue link already exists.");
        }
        if form.link_type == IssueLinkType::Blocks && closes_cycle(&issue, &target).await? {
            invalid!(target_key => "This dependency would create a cycle.");
        }

        let link = create!(IssueLink {
            source_issue_id: issue.id,
            target_issue_id: target.id,
            link_type: form.link_type,
            created_by: user.id,
            created_at: laravel::now(),
        })
        .await?;

        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(user.id),
            action: ActivityAction::Linked,
            field_name: Some("link"),
            new_value: Some(json!(target.key)),
            new_display: Some(format!("{:?} {}", form.link_type, target.key)),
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

async fn closes_cycle(source: &Issue, target: &Issue) -> laravel::Result<bool> {
    let org_id = source.organization_id as i64;
    let source_id = source.id as i64;
    let target_id = target.id as i64;
    // Traverse hidden issues too. UNION terminates even for cyclic imported data.
    let reachable = db::query!(
        "WITH RECURSIVE reachable(id) AS (
             SELECT id FROM issues WHERE id = {target_id} AND organization_id = {org_id}
             UNION
             SELECT i.id FROM reachable r
             JOIN issue_links l ON l.source_issue_id = r.id AND l.link_type = 'blocks'
             JOIN issues i ON i.id = l.target_issue_id AND i.organization_id = {org_id}
         ) SELECT id FROM reachable WHERE id = {source_id} LIMIT 1"
    )
    .scalar::<i64>()
    .await?;
    Ok(reachable.is_some())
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
