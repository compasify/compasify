use laravel::http::{Created, Response};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::json;

use crate::models::{
    ActivityAction, BoardColumn, Issue, IssueActivity, IssuePolicy, IssueProjectPlacement, Project, ProjectPolicy, User,
};

#[laravel::input]
#[validate(authenticated)]
pub struct StorePlacementInput {
    pub project_id: u64,
    pub board_column_override: Option<u64>,
}

pub async fn index(Authenticated(user): Authenticated<User>, issue: Issue) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::view, &issue).await?;
    let rows = IssueProjectPlacement::query()
        .filter(IssueProjectPlacement::issue_id.eq(issue.id))
        .with(IssueProjectPlacement::project)
        .order_by(IssueProjectPlacement::id.asc())
        .get()
        .await?;

    let mut placements = Vec::new();
    for row in rows {
        if user.can(ProjectPolicy::browse, &row.project).await? {
            placements.push(json!({
                "id": row.id,
                "project_id": row.project_id,
                "project_key": row.project.key,
                "project_name": row.project.name,
                "board_column_override": row.board_column_override,
                "created_at": row.created_at,
            }));
        }
    }

    Ok(Json(json!({ "placements": placements })).into_response())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<StorePlacementInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::update, &issue).await?;
    let (form, request) = input.into_parts();

    if form.project_id == issue.project_id {
        invalid!(project_id => "This issue already belongs to that Home Project.");
    }
    let Some(target) = Project::first_where(
        Project::id.eq(form.project_id) & Project::organization_id.eq(issue.organization_id),
    )
    .await?
    else {
        return Err(laravel::abort(404));
    };
    user.authorize(ProjectPolicy::browse, &target).await?;
    if target.is_archived() {
        return Err(laravel::abort(403));
    }

    if let Some(col_id) = form.board_column_override {
        let valid_col = BoardColumn::find(col_id).await?.is_some();
        if !valid_col {
            invalid!(board_column_override => "Board column not found.");
        }
    }

    let exists = IssueProjectPlacement::query()
        .filter(
            IssueProjectPlacement::issue_id.eq(issue.id) & IssueProjectPlacement::project_id.eq(target.id),
        )
        .exists()
        .await?;
    if exists {
        invalid!(project_id => "This issue is already placed in the target project.");
    }

    let placement = create!(IssueProjectPlacement {
        issue_id: issue.id,
        project_id: target.id,
        board_column_override: form.board_column_override,
        added_by: Some(user.id),
        created_at: laravel::now(),
    })
    .await?;

    create!(IssueActivity {
        issue_id: issue.id,
        actor_id: Some(user.id),
        action: ActivityAction::Updated,
        field_name: Some("placements"),
        new_value: Some(json!(target.key)),
        new_display: Some(format!("Added to project {}", target.key)),
        created_at: laravel::now(),
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(json!({
            "id": placement.id,
            "issue_id": placement.issue_id,
            "project_id": target.id,
            "project_key": target.key,
            "project_name": target.name,
            "board_column_override": placement.board_column_override,
        }))
        .into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    target: Project,
    request: Request,
) -> laravel::Result<Response> {
    if target.organization_id != issue.organization_id {
        return Err(laravel::abort(404));
    }
    let can_edit_issue = user.can(IssuePolicy::update, &issue).await?;
    let can_admin_target = user.can(ProjectPolicy::administer, &target).await?;
    if !can_edit_issue && !can_admin_target {
        return Err(laravel::abort(403));
    }

    let placement = IssueProjectPlacement::first_where(
        IssueProjectPlacement::issue_id.eq(issue.id) & IssueProjectPlacement::project_id.eq(target.id),
    )
    .await?
    .or_abort(404)?;

    placement.delete().await?;

    create!(IssueActivity {
        issue_id: issue.id,
        actor_id: Some(user.id),
        action: ActivityAction::Updated,
        field_name: Some("placements"),
        old_value: Some(json!(target.key)),
        old_display: Some(format!("Removed from project {}", target.key)),
        created_at: laravel::now(),
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    Ok(Redirect::back().into_response())
}
