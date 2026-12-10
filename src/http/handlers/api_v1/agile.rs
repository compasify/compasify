use laravel::http::Created;
use laravel::model::create;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::Valid;
use serde_json::json;

use crate::models::{Board, BoardColumn, BoardQuickFilter, Project, ProjectPolicy, Sprint, SprintState, User};

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStoreSprintInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(1000))]
    pub goal: Option<String>,
    pub start_date: Option<Timestamp>,
    pub end_date: Option<Timestamp>,
}

pub async fn sprints_index(
    Authenticated(user): Authenticated<User>,
    project: Project,
) -> laravel::Result<Json<Vec<Sprint>>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let sprints = Sprint::query()
        .filter(Sprint::project_id.eq(project.id))
        .order_by(Sprint::position.asc())
        .order_by(Sprint::id.asc())
        .get()
        .await?;
    Ok(Json(sprints))
}

pub async fn sprints_store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(form): Valid<ApiStoreSprintInput>,
) -> laravel::Result<Created<Sprint>> {
    user.authorize(ProjectPolicy::manage_sprints, &project).await?;
    let count = Sprint::query()
        .filter(Sprint::project_id.eq(project.id))
        .count()
        .await?;
    let sprint = create!(Sprint {
        project_id: project.id,
        name: form.name.trim(),
        goal: form.goal.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        state: SprintState::Future,
        position: count as i32 + 1,
        start_date: form.start_date,
        end_date: form.end_date,
    })
    .await?;
    Ok(Created(sprint))
}

pub async fn boards_show(
    Authenticated(user): Authenticated<User>,
    board: Board,
) -> laravel::Result<Json<serde_json::Value>> {
    let project = Project::find_or_fail(board.project_id).await?;
    user.authorize(ProjectPolicy::browse, &project).await?;

    let columns = BoardColumn::query()
        .filter(BoardColumn::board_id.eq(board.id))
        .order_by(BoardColumn::position.asc())
        .get()
        .await?;
    let quick_filters = BoardQuickFilter::query()
        .filter(BoardQuickFilter::board_id.eq(board.id))
        .order_by(BoardQuickFilter::position.asc())
        .get()
        .await?;

    Ok(Json(json!({
        "board": board,
        "columns": columns,
        "quick_filters": quick_filters,
    })))
}
