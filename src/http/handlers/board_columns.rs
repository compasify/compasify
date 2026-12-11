use std::collections::HashSet;

use laravel::db;
use laravel::http::Created;
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::projects::create::ensure_project_default_board;
use crate::models::{
    Board, BoardColumn, Issue, IssueStatusHistory, IssueType, Project, ProjectPolicy, Status, StatusCategory, User,
    WorkflowStatus, WorkflowTransition,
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

/// A non-system status that no other board column in the organization maps, so the
/// column effectively owns it and may rename or remove it.
async fn column_owned_status(
    project: &Project,
    column: &BoardColumn,
    status_id: u64,
) -> laravel::Result<Option<Status>> {
    let Some(status) = Status::find(status_id).await? else {
        return Ok(None);
    };
    if status.is_system || status.organization_id != project.organization_id {
        return Ok(None);
    }
    let project_ids = Project::query()
        .filter(Project::organization_id.eq(project.organization_id))
        .pluck(Project::id)
        .await?;
    let board_ids = Board::query()
        .filter(Board::project_id.is_in(&project_ids))
        .pluck(Board::id)
        .await?;
    let mapped_elsewhere = BoardColumn::query()
        .filter(BoardColumn::board_id.is_in(&board_ids) & BoardColumn::id.ne(column.id))
        .get()
        .await?
        .iter()
        .any(|c| status_ids_of(c).contains(&status_id));
    Ok(if mapped_elsewhere { None } else { Some(status) })
}

fn wants_json(request: &Request) -> bool {
    request.wants_json() && request.header("x-inertia").is_none()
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

    let columns = BoardColumn::query()
        .filter(BoardColumn::board_id.eq(board.id))
        .get()
        .await?;
    if columns.iter().any(|c| c.name.eq_ignore_ascii_case(&name)) {
        invalid!(name => "A column with this name already exists.");
    }
    let existing_status =
        Status::first_where(Status::organization_id.eq(project.organization_id) & Status::slug.eq(&slug)).await?;
    if let Some(ref st) = existing_status
        && columns.iter().any(|c| status_ids_of(c).contains(&st.id))
    {
        invalid!(name => "This status is already shown on the board.");
    }

    let issue_type_ids: Vec<u64> = IssueType::query()
        .filter(IssueType::organization_id.eq(project.organization_id))
        .pluck(IssueType::id)
        .await?
        .into_iter()
        .filter(|id| project.allows_issue_type(*id))
        .collect();
    let mut workflow_ids = HashSet::new();
    for type_id in issue_type_ids {
        if let Some(wf) = WorkflowEngine::resolve_workflow(&project, type_id).await? {
            workflow_ids.insert(wf.id);
        }
    }

    let next_position = columns.iter().map(|c| c.position).max().map_or(0, |p| p + 1);

    let column = db::transaction(async |_| {
        let status = match existing_status.clone() {
            Some(st) => st,
            None => {
                create!(Status {
                    organization_id: project.organization_id,
                    name: &name,
                    slug: &slug,
                    category: form.category.unwrap_or(StatusCategory::InProgress),
                    is_system: false,
                })
                .await?
            }
        };

        for &workflow_id in &workflow_ids {
            let has_status = WorkflowStatus::query()
                .filter(WorkflowStatus::workflow_id.eq(workflow_id) & WorkflowStatus::status_id.eq(status.id))
                .exists()
                .await?;
            if !has_status {
                create!(WorkflowStatus {
                    workflow_id,
                    status_id: status.id,
                })
                .await?;
            }
            let has_transition = WorkflowTransition::query()
                .filter(
                    WorkflowTransition::workflow_id.eq(workflow_id)
                        & WorkflowTransition::from_status_id.is_null()
                        & WorkflowTransition::to_status_id.eq(status.id),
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
    mut board_column: BoardColumn,
    input: ValidRequest<UpdateBoardColumnInput>,
) -> laravel::Result<Response> {
    let board = ensure_project_default_board(&project).await?;
    if board_column.board_id != board.id {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();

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
        update!(board_column { name: trimmed }).await?;
        rename_owned_status(&project, &board_column, trimmed).await?;
    }
    update!(board_column { min_wip, max_wip }).await?;

    if wants_json(&request) {
        return Ok(Json(board_column).into_response());
    }
    inertia::flash("toast", "Column updated.")?;
    Ok(Redirect::back().into_response())
}

async fn rename_owned_status(project: &Project, column: &BoardColumn, name: &str) -> laravel::Result<()> {
    let [status_id] = status_ids_of(column)[..] else {
        return Ok(());
    };
    let Some(mut status) = column_owned_status(project, column, status_id).await? else {
        return Ok(());
    };
    let slug = name.slug();
    if slug.is_empty() || slug == status.slug {
        return Ok(());
    }
    let slug_taken = Status::query()
        .filter(Status::organization_id.eq(project.organization_id) & Status::slug.eq(&slug))
        .exists()
        .await?;
    if slug_taken {
        return Ok(());
    }

    let old_name = status.name.clone();
    let transitions = WorkflowTransition::query()
        .filter(
            WorkflowTransition::to_status_id.eq(status.id)
                & WorkflowTransition::from_status_id.is_null()
                & WorkflowTransition::name.eq(&old_name),
        )
        .get()
        .await?;
    db::transaction(async |_| {
        update!(status { name, slug: &slug }).await?;
        for tr in &transitions {
            let mut tr = tr.clone();
            update!(tr { name }).await?;
        }
        Ok(())
    })
    .await
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    board_column: BoardColumn,
    Query(query): Query<DestroyBoardColumnQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let board = ensure_project_default_board(&project).await?;
    if board_column.board_id != board.id {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectPolicy::administer, &project).await?;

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

    let mut orphaned_status_ids: Vec<i64> = Vec::new();
    if target.is_none() {
        for &sid in &status_ids {
            if column_owned_status(&project, &board_column, sid).await?.is_none() {
                continue;
            }
            let used = Issue::query().filter(Issue::status_id.eq(sid)).exists().await?
                || IssueStatusHistory::query()
                    .filter(IssueStatusHistory::to_status_id.eq(sid))
                    .exists()
                    .await?;
            if !used {
                orphaned_status_ids.push(sid as i64);
            }
        }
    }

    let column_id = board_column.id as i64;
    db::transaction(async |_| {
        for &sid in &orphaned_status_ids {
            db::query!("DELETE FROM statuses WHERE id = {sid}").delete().await?;
        }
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
