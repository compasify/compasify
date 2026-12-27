use std::collections::HashMap;

use laravel::db;
use laravel::http::{Created, Response};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::json;

use crate::actions::issues::update::{UpdateIssueParams, update_issue_as_user};
use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{
    Board, BoardColumn, BoardColumnAxis, BoardPolicy, BoardType, Issue, IssuePolicy, OrganizationPolicy, Project,
    ProjectPolicy, SavedFilter, SavedFilterPolicy, Status, StatusCategory, SwimlaneBy, User,
};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreBoardInput {
    #[validate(required, max_length(120))]
    pub name: String,
    pub board_type: Option<BoardType>,
    pub column_axis: Option<BoardColumnAxis>,
    pub saved_filter_id: Option<u64>,
    #[validate(max_length(2000))]
    pub filter_cql: Option<String>,
    pub is_default: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateBoardInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    pub board_type: Sometimes<BoardType>,
    pub column_axis: Sometimes<BoardColumnAxis>,
    pub saved_filter_id: Sometimes<Option<u64>>,
    #[validate(max_length(2000))]
    pub filter_cql: Sometimes<Option<String>>,
    pub is_default: Sometimes<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AxisMoveInput {
    pub axis: BoardColumnAxis,
    pub target_id: Option<u64>,
}

async fn seed_default_columns(board_id: u64, organization_id: u64) -> laravel::Result<()> {
    let statuses = Status::query()
        .filter(Status::organization_id.eq(organization_id))
        .order_by(Status::id)
        .get()
        .await?;

    let todo_ids: Vec<u64> = statuses
        .iter()
        .filter(|s| s.category == StatusCategory::ToDo)
        .map(|s| s.id)
        .collect();
    let in_progress_ids: Vec<u64> = statuses
        .iter()
        .filter(|s| s.category == StatusCategory::InProgress)
        .map(|s| s.id)
        .collect();
    let done_ids: Vec<u64> = statuses
        .iter()
        .filter(|s| s.category == StatusCategory::Done)
        .map(|s| s.id)
        .collect();

    for (pos, (name, status_ids)) in [
        ("To Do", todo_ids),
        ("In Progress", in_progress_ids),
        ("Done", done_ids),
    ]
    .into_iter()
    .enumerate()
    {
        create!(BoardColumn {
            board_id,
            name,
            position: pos as i32,
            status_ids: json!(status_ids),
        })
        .await?;
    }
    Ok(())
}

async fn validate_saved_filter(user: &User, org_id: u64, filter_id: Option<u64>) -> laravel::Result<Option<u64>> {
    let Some(fid) = filter_id else {
        return Ok(None);
    };
    let Some(sf) = SavedFilter::first_where(SavedFilter::id.eq(fid) & SavedFilter::organization_id.eq(org_id)).await?
    else {
        invalid!(saved_filter_id => "Saved filter not found in this organization.");
    };
    if !user.can(SavedFilterPolicy::view, &sf).await? {
        invalid!(saved_filter_id => "You do not have access to this saved filter.");
    }
    Ok(Some(sf.id))
}

pub async fn index(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let boards = Board::query()
        .filter(Board::project_id.eq(project.id))
        .order_by(Board::is_default.desc())
        .order_by(Board::position.asc())
        .order_by(Board::id.asc())
        .get()
        .await?;
    Ok(Json(json!({ "boards": boards })).into_response())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreBoardInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    user.authorize(ProjectPolicy::administer, &project).await?;
    if project.is_archived() {
        return Err(laravel::abort(403));
    }
    let (form, request) = input.into_parts();
    let name = form.name.trim().to_owned();
    let saved_filter_id = validate_saved_filter(&user, project.organization_id, form.saved_filter_id).await?;
    let filter_cql = form
        .filter_cql
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    let board = db::transaction(async |_| {
        let count = Board::query().filter(Board::project_id.eq(project.id)).count().await?;
        let make_default = form.is_default.unwrap_or(count == 0);
        if make_default {
            let pid = project.id as i64;
            db::query!("UPDATE boards SET is_default = false WHERE project_id = {pid}")
                .statement()
                .await?;
        }
        let board = create!(Board {
            organization_id: project.organization_id,
            project_id: Some(project.id),
            name: &name,
            board_type: form.board_type.unwrap_or(BoardType::Kanban),
            swimlane_by: SwimlaneBy::None,
            swimlane_queries: json!([]),
            card_layout: json!({
                "show_key": true,
                "show_assignee": true,
                "show_priority": true,
                "show_story_points": true,
                "show_labels": true,
                "show_epic": true,
                "show_due_date": true,
            }),
            saved_filter_id,
            filter_cql,
            column_axis: form.column_axis.unwrap_or(BoardColumnAxis::Status),
            is_default: make_default,
            position: count as i32,
            created_by: Some(user.id),
        })
        .await?;
        seed_default_columns(board.id, project.organization_id).await?;
        Ok::<Board, laravel::Error>(board)
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(board).into_response());
    }
    Ok(Redirect::to(format!("/projects/{}/boards/{}", project.id, board.id)).into_response())
}

pub async fn update_board(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut board: Board,
    input: ValidRequest<UpdateBoardInput>,
) -> laravel::Result<Response> {
    if board.project_id != Some(project.id) {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();

    let validated_filter = match form.saved_filter_id {
        Sometimes::Present(fid) => {
            Sometimes::Present(validate_saved_filter(&user, project.organization_id, fid).await?)
        }
        Sometimes::Missing => Sometimes::Missing,
    };

    let updated = db::transaction(async |_| {
        if let Sometimes::Present(name) = form.name {
            update!(board { name: name.trim() }).await?;
        }
        if let Sometimes::Present(board_type) = form.board_type {
            update!(board { board_type }).await?;
        }
        if let Sometimes::Present(column_axis) = form.column_axis {
            update!(board { column_axis }).await?;
        }
        if let Sometimes::Present(saved_filter_id) = validated_filter {
            update!(board { saved_filter_id }).await?;
        }
        if let Sometimes::Present(cql) = form.filter_cql {
            let cleaned = cql
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned);
            update!(board { filter_cql: cleaned }).await?;
        }
        if let Sometimes::Present(true) = form.is_default {
            let pid = project.id as i64;
            db::query!("UPDATE boards SET is_default = false WHERE project_id = {pid}")
                .statement()
                .await?;
            update!(board { is_default: true }).await?;
        }
        Ok::<Board, laravel::Error>(board)
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(updated).into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    board: Board,
    request: Request,
) -> laravel::Result<Response> {
    if board.project_id != Some(project.id) {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectPolicy::administer, &project).await?;

    let siblings = Board::query()
        .filter(Board::project_id.eq(project.id) & Board::id.ne(board.id))
        .order_by(Board::position.asc())
        .order_by(Board::id.asc())
        .get()
        .await?;
    if siblings.is_empty() {
        invalid!(board => "A project must keep at least one board.");
    }

    let was_default = board.is_default;
    board.delete().await?;
    if was_default && let Some(mut next) = siblings.into_iter().next() {
        update!(next { is_default: true }).await?;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    Ok(Redirect::to(format!("/projects/{}/board", project.id)).into_response())
}

pub async fn org_index(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::view, &org).await?;
    let boards = Board::query()
        .filter(Board::organization_id.eq(org.id) & Board::project_id.is_null())
        .order_by(Board::position.asc())
        .order_by(Board::id.asc())
        .get()
        .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "boards": boards })).into_response());
    }

    let board_ids: Vec<u64> = boards.iter().map(|b| b.id).collect();
    let mut column_counts: HashMap<u64, usize> = HashMap::new();
    if !board_ids.is_empty() {
        let cols = BoardColumn::query()
            .filter(BoardColumn::board_id.is_in(&board_ids))
            .get()
            .await?;
        for col in cols {
            *column_counts.entry(col.board_id).or_insert(0) += 1;
        }
    }

    let all_filters = SavedFilter::query()
        .filter(SavedFilter::organization_id.eq(org.id))
        .order_by(SavedFilter::name.asc())
        .get()
        .await?;
    let mut saved_filters = Vec::new();
    let mut filter_names: HashMap<u64, String> = HashMap::new();
    for sf in all_filters {
        if user.can(SavedFilterPolicy::view, &sf).await? {
            filter_names.insert(sf.id, sf.name.clone());
            saved_filters.push(json!({
                "id": sf.id,
                "name": sf.name,
                "cql": sf.cql,
            }));
        }
    }

    let mut board_dtos = Vec::with_capacity(boards.len());
    for b in boards {
        let can_delete = user.can(BoardPolicy::delete, &b).await?;
        let columns_count = column_counts.get(&b.id).copied().unwrap_or(0);
        let saved_filter_name = b.saved_filter_id.and_then(|fid| filter_names.get(&fid).cloned());
        let mut val = serde_json::to_value(&b).unwrap_or_else(|_| json!({}));
        if let Some(obj) = val.as_object_mut() {
            obj.insert("columns_count".to_owned(), json!(columns_count));
            obj.insert("saved_filter_name".to_owned(), json!(saved_filter_name));
            obj.insert("can_delete".to_owned(), json!(can_delete));
        }
        board_dtos.push(val);
    }

    Ok(inertia::render(
        "Boards/Index",
        props! {
            "organization" => org,
            "boards" => board_dtos,
            "savedFilters" => saved_filters,
        },
    )
    .into_response())
}

pub async fn org_store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreBoardInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::view, &org).await?;
    let (form, request) = input.into_parts();
    let name = form.name.trim().to_owned();
    let saved_filter_id = validate_saved_filter(&user, org.id, form.saved_filter_id).await?;
    let filter_cql = form
        .filter_cql
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    if saved_filter_id.is_none() && filter_cql.is_none() {
        invalid!(saved_filter_id => "Cross-project boards require a saved filter or CQL query.");
    }

    let board = db::transaction(async |_| {
        let board = create!(Board {
            organization_id: org.id,
            project_id: None,
            name: &name,
            board_type: form.board_type.unwrap_or(BoardType::Kanban),
            swimlane_by: SwimlaneBy::None,
            swimlane_queries: json!([]),
            card_layout: json!({
                "show_key": true,
                "show_assignee": true,
                "show_priority": true,
                "show_story_points": true,
                "show_labels": true,
                "show_epic": true,
                "show_due_date": true,
            }),
            saved_filter_id,
            filter_cql,
            column_axis: form.column_axis.unwrap_or(BoardColumnAxis::Status),
            is_default: false,
            position: 0,
            created_by: Some(user.id),
        })
        .await?;
        seed_default_columns(board.id, org.id).await?;
        Ok::<Board, laravel::Error>(board)
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(board).into_response());
    }
    Ok(Redirect::to(format!("/boards/{}", board.id)).into_response())
}

pub async fn org_destroy(
    Authenticated(user): Authenticated<User>,
    board: Board,
    request: Request,
) -> laravel::Result<Response> {
    if board.project_id.is_some() {
        return Err(laravel::abort(404));
    }
    user.authorize(BoardPolicy::delete, &board).await?;
    board.delete().await?;
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    Ok(Redirect::back().into_response())
}

/// Action Board drag-and-drop mutation: moves a card to an axis column
/// (`assignee`, `fix_version`, `priority`, or `parent`), delegating to
/// `update_issue_as_user` so Home Project authorization, hierarchy checks,
/// and activity history are strictly enforced.
pub async fn axis_move(
    Authenticated(user): Authenticated<User>,
    board: Board,
    issue: Issue,
    input: ValidRequest<AxisMoveInput>,
) -> laravel::Result<Response> {
    user.authorize(BoardPolicy::view, &board).await?;
    if issue.organization_id != board.organization_id {
        return Err(laravel::abort(404));
    }
    user.authorize(IssuePolicy::view, &issue).await?;
    let (form, request) = input.into_parts();

    let params = match form.axis {
        BoardColumnAxis::Assignee => UpdateIssueParams {
            assignee_id: Sometimes::Present(form.target_id),
            ..Default::default()
        },
        BoardColumnAxis::Priority => {
            let Some(pid) = form.target_id else {
                invalid!(target_id => "Select a valid priority.");
            };
            UpdateIssueParams {
                priority_id: Sometimes::Present(pid),
                ..Default::default()
            }
        }
        BoardColumnAxis::FixVersion => {
            let ids = form.target_id.into_iter().collect::<Vec<_>>();
            UpdateIssueParams {
                fix_version_ids: Sometimes::Present(ids),
                ..Default::default()
            }
        }
        BoardColumnAxis::Parent => UpdateIssueParams {
            parent_id: Sometimes::Present(form.target_id),
            ..Default::default()
        },
        BoardColumnAxis::Status => {
            invalid!(axis => "Use the standard status rank endpoint for status columns.");
        }
    };

    let updated = update_issue_as_user(issue, &user, params).await?;
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(updated).into_response());
    }
    Ok(Redirect::back().into_response())
}
