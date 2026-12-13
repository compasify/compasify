use std::collections::BTreeSet;

use laravel::db;
use laravel::http::Created;
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::projects::create::ensure_project_default_board;
use crate::models::{
    BoardColumn, Issue, IssueType, Organization, OrganizationPolicy, Project, ProjectPolicy, Status, StatusCategory,
    User, WorkflowStatus, WorkflowTransition,
};
use crate::services::workflow_engine::WorkflowEngine;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreBoardColumnInput {
    #[validate(required, max_length(80))]
    pub name: String,
    pub category: Option<StatusCategory>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateBoardColumnInput {
    #[validate(required, max_length(80))]
    pub name: Sometimes<String>,
    pub min_wip: Sometimes<Option<i32>>,
    pub max_wip: Sometimes<Option<i32>>,
}

#[laravel::query]
pub struct DestroyBoardColumnQuery {
    pub move_to_column_id: Option<u64>,
}

fn status_ids_of(column: &BoardColumn) -> Vec<u64> {
    serde_json::from_value(column.status_ids.clone()).unwrap_or_default()
}

fn wants_json(request: &Request) -> bool {
    request.wants_json() && request.header("x-inertia").is_none()
}

pub(super) async fn lock_for_board_admin(user: &User, project_id: u64, board_id: u64) -> laravel::Result<Project> {
    crate::actions::sprints::lock_project(project_id).await?;
    let pid = project_id as i64;
    let bid = board_id as i64;
    db::query!("SELECT id FROM boards WHERE id = {bid} AND project_id = {pid} FOR NO KEY UPDATE")
        .scalar::<i64>()
        .await?
        .or_abort(404)?;
    let project = Project::find_or_fail(project_id).await?;
    user.authorize(ProjectPolicy::administer, &project).await?;
    Ok(project)
}

async fn require_columns_snapshot(board_id: u64, expected: Option<&str>) -> laravel::Result<()> {
    let columns = super::board_settings::board_columns(board_id).await?;
    let current = super::board_settings::columns_fingerprint(board_id, &columns);
    if expected != Some(current.as_str()) {
        return Err(laravel::abort_with(409, "Board columns changed. Refresh and retry."));
    }
    Ok(())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreBoardColumnInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();
    let board = ensure_project_default_board(&project).await?;

    let name = form.name.trim().to_owned();
    let slug = name.slug();
    if slug.is_empty() {
        invalid!(name => "Status name must contain alphanumeric characters.");
    }

    let column = db::transaction(async |_| {
        let project = lock_for_board_admin(&user, project.id, board.id).await?;
        let columns = BoardColumn::query()
            .filter(BoardColumn::board_id.eq(board.id))
            .get()
            .await?;
        if columns.iter().any(|c| c.name.eq_ignore_ascii_case(&name)) {
            invalid!(name => "A column with this name already exists.");
        }
        let status_key = Status::organization_id.eq(project.organization_id) & Status::slug.eq(&slug);
        let existing_status = Status::first_where(status_key.clone()).await?;

        let issue_type_ids: Vec<u64> = IssueType::query()
            .filter(IssueType::organization_id.eq(project.organization_id))
            .pluck(IssueType::id)
            .await?
            .into_iter()
            .filter(|id| project.allows_issue_type(*id))
            .collect();
        let mut workflow_ids = BTreeSet::new();
        for type_id in issue_type_ids {
            if let Some(wf) = WorkflowEngine::resolve_workflow(&project, type_id).await? {
                workflow_ids.insert(wf.id);
            }
        }

        let next_position = columns.iter().map(|c| c.position).max().map_or(0, |p| p + 1);
        let org = Organization::find_or_fail(project.organization_id).await?;

        let status = match existing_status {
            Some(st) => st,
            None => {
                user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
                let category = form.category.unwrap_or(StatusCategory::InProgress);
                match Status::insert_if_slug_available(org.id, &name, &slug, category, None).await? {
                    Some(status) => status,
                    // Project locks do not serialize inserts from another project in the same organization.
                    None => Status::first_where(status_key)
                        .await?
                        .ok_or_else(|| laravel::abort_with(409, "The matching status changed. Refresh and retry."))?,
                }
            }
        };
        if columns.iter().any(|column| status_ids_of(column).contains(&status.id)) {
            invalid!(name => "This status is already shown on the board.");
        }

        for &workflow_id in &workflow_ids {
            // Serialize with workflow replacement. A column is a view, not a
            // grant to enter an existing workflow status from anywhere.
            let wid = workflow_id as i64;
            let org_id = org.id as i64;
            db::query!("SELECT id FROM workflows WHERE id = {wid} AND organization_id = {org_id} FOR UPDATE")
                .scalar::<i64>()
                .await?
                .or_abort(404)?;
            let has_status = WorkflowStatus::query()
                .filter(WorkflowStatus::workflow_id.eq(workflow_id) & WorkflowStatus::status_id.eq(status.id))
                .exists()
                .await?;
            if has_status {
                continue;
            }
            user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
            create!(WorkflowStatus {
                workflow_id,
                status_id: status.id,
            })
            .await?;
            let has_transition = WorkflowTransition::query()
                .filter(
                    WorkflowTransition::workflow_id.eq(workflow_id) & WorkflowTransition::to_status_id.eq(status.id),
                )
                .exists()
                .await?;
            if !has_transition {
                create!(WorkflowTransition {
                    workflow_id,
                    to_status_id: status.id,
                    name: &status.name,
                })
                .await?;
            }
        }

        create!(BoardColumn {
            board_id: board.id,
            name: &name,
            position: next_position,
            status_ids: json!([status.id]),
        })
        .await
    })
    .await?;

    if wants_json(&request) {
        return Ok(Created(column).into_response());
    }
    inertia::flash("toast", format!("Column '{}' added.", column.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    project: Project,
    board_column: BoardColumn,
    input: ValidRequest<UpdateBoardColumnInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let board = ensure_project_default_board(&project).await?;
    if board_column.board_id != board.id {
        return Err(laravel::abort(404));
    }
    let (form, request) = input.into_parts();
    let expected_columns = request.header("x-board-columns-fingerprint").map(str::to_owned);

    let board_column = db::transaction(async |_| {
        lock_for_board_admin(&user, project.id, board.id).await?;
        require_columns_snapshot(board.id, expected_columns.as_deref()).await?;
        let mut board_column = BoardColumn::find_or_fail(board_column.id).await?;
        let min_wip = form.min_wip.present().copied().unwrap_or(board_column.min_wip);
        let max_wip = form.max_wip.present().copied().unwrap_or(board_column.max_wip);
        if min_wip.is_some_and(|v| v < 0) || max_wip.is_some_and(|v| v < 0) {
            invalid!(max_wip => "WIP limits cannot be negative.");
        }
        if let (Some(min_w), Some(max_w)) = (min_wip, max_wip)
            && min_w > max_w
        {
            invalid!(max_wip => "Minimum WIP cannot exceed maximum WIP.");
        }

        if let Sometimes::Present(ref name) = form.name {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                invalid!(name => "Column name is required.");
            }
            let duplicate = BoardColumn::query()
                .filter(BoardColumn::board_id.eq(board.id) & BoardColumn::id.ne(board_column.id))
                .get()
                .await?
                .iter()
                .any(|c| c.name.eq_ignore_ascii_case(trimmed));
            if duplicate {
                invalid!(name => "A column with this name already exists.");
            }
            update!(board_column {
                name: trimmed,
                min_wip,
                max_wip
            })
            .await?;
        } else {
            update!(board_column { min_wip, max_wip }).await?;
        }
        Ok(board_column)
    })
    .await?;

    if wants_json(&request) {
        return Ok(Json(board_column).into_response());
    }
    inertia::flash("toast", "Column updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    board_column: BoardColumn,
    Query(query): Query<DestroyBoardColumnQuery>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let board = ensure_project_default_board(&project).await?;
    if board_column.board_id != board.id {
        return Err(laravel::abort(404));
    }
    let expected_columns = request.header("x-board-columns-fingerprint").map(str::to_owned);

    db::transaction(async |_| {
        lock_for_board_admin(&user, project.id, board.id).await?;
        require_columns_snapshot(board.id, expected_columns.as_deref()).await?;
        let board_column = BoardColumn::find_or_fail(board_column.id).await?;
        let others = BoardColumn::query()
            .filter(BoardColumn::board_id.eq(board.id) & BoardColumn::id.ne(board_column.id))
            .order_by(BoardColumn::position.asc())
            .order_by(BoardColumn::id.asc())
            .get()
            .await?;
        if others.is_empty() {
            invalid!(column => "A board must have at least one column.");
        }

        let status_ids = status_ids_of(&board_column);
        let target = match query.move_to_column_id {
            Some(target_id) => match others.iter().find(|c| c.id == target_id) {
                Some(c) => Some(c.clone()),
                None => invalid!(move_to_column_id => "Choose a column on this board."),
            },
            None => None,
        };

        if target.is_none() && !status_ids.is_empty() {
            let has_issues = Issue::query()
                .filter(Issue::project_id.eq(project.id) & Issue::status_id.is_in(&status_ids))
                .exists()
                .await?;
            if has_issues {
                invalid!(move_to_column_id => "Choose a column to move this column's work items to.");
            }
        }

        let column_id = board_column.id as i64;
        if let Some(ref target) = target {
            let mut target = target.clone();
            let mut merged = status_ids_of(&target);
            for sid in &status_ids {
                if !merged.contains(sid) {
                    merged.push(*sid);
                }
            }
            let merged: Value = json!(merged);
            update!(target { status_ids: merged }).await?;
        }
        db::query!("DELETE FROM board_columns WHERE id = {column_id}")
            .delete()
            .await?;
        for (idx, col) in others.iter().enumerate() {
            let position = idx as i32;
            if col.position != position {
                let mut col = col.clone();
                update!(col { position }).await?;
            }
        }
        Ok(())
    })
    .await?;

    if wants_json(&request) {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    inertia::flash("toast", "Column deleted.")?;
    Ok(Redirect::back().into_response())
}
