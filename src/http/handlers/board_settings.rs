use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_organization_metadata_defaults;
use crate::actions::projects::create::ensure_project_default_board;
use crate::models::{BoardColumn, BoardQuickFilter, Project, ProjectPolicy, Status, SwimlaneBy, User};

#[laravel::input]
#[derive(Clone, Debug)]
pub struct BoardColumnInput {
    pub id: Option<u64>,
    pub name: String,
    #[serde(default)]
    pub position: i32,
    pub min_wip: Option<i32>,
    pub max_wip: Option<i32>,
    #[serde(default)]
    pub status_ids: Vec<u64>,
}

#[laravel::input]
#[derive(Clone, Debug)]
pub struct BoardQuickFilterInput {
    pub id: Option<u64>,
    pub name: String,
    #[serde(default)]
    pub filter_spec: Value,
    pub jql: Option<String>,
    #[serde(default)]
    pub position: i32,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateBoardSettingsInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    pub swimlane_by: Sometimes<SwimlaneBy>,
    pub swimlane_queries: Sometimes<Value>,
    pub card_layout: Sometimes<Value>,
    pub columns: Option<Vec<BoardColumnInput>>,
    pub quick_filters: Option<Vec<BoardQuickFilterInput>>,
}

pub async fn edit(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Page> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    ensure_organization_metadata_defaults(project.organization_id).await?;
    let can_administer = user.can(ProjectPolicy::administer, &project).await?;

    let board = ensure_project_default_board(&project).await?;
    let columns = BoardColumn::query()
        .filter(BoardColumn::board_id.eq(board.id))
        .order_by(BoardColumn::position.asc())
        .order_by(BoardColumn::id.asc())
        .get()
        .await?;
    let quick_filters = BoardQuickFilter::query()
        .filter(BoardQuickFilter::board_id.eq(board.id))
        .order_by(BoardQuickFilter::position.asc())
        .order_by(BoardQuickFilter::id.asc())
        .get()
        .await?;
    let statuses = Status::query()
        .filter(Status::organization_id.eq(project.organization_id))
        .order_by(Status::id)
        .get()
        .await?;

    Ok(inertia::render(
        "Projects/Settings/BoardSettings",
        props! {
            "project" => project,
            "board" => board,
            "columns" => columns,
            "quickFilters" => quick_filters,
            "statuses" => statuses,
            "canAdminister" => can_administer,
        },
    ))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<UpdateBoardSettingsInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();
    let mut board = ensure_project_default_board(&project).await?;

    if let Some(ref cols) = form.columns {
        if cols.is_empty() {
            invalid!(columns => "A board must have at least one column.");
        }
        let valid_status_ids: std::collections::HashSet<u64> = Status::query()
            .filter(Status::organization_id.eq(project.organization_id))
            .pluck(Status::id)
            .await?
            .into_iter()
            .collect();
        for c in cols {
            if c.name.trim().is_empty() {
                invalid!(columns => "Column name is required.");
            }
            if let (Some(min_w), Some(max_w)) = (c.min_wip, c.max_wip)
                && min_w > max_w
            {
                invalid!(columns => "Minimum WIP cannot exceed maximum WIP.");
            }
            for sid in &c.status_ids {
                if !valid_status_ids.contains(sid) {
                    invalid!(columns => "Invalid status in board column.");
                }
            }
        }
    }

    db::transaction(async |_| {
        if let Sometimes::Present(ref name) = form.name {
            update!(board { name: name.trim() }).await?;
        }
        if let Sometimes::Present(swimlane_by) = form.swimlane_by {
            update!(board { swimlane_by }).await?;
        }
        if let Sometimes::Present(ref queries) = form.swimlane_queries {
            update!(board {
                swimlane_queries: queries.clone()
            })
            .await?;
        }
        if let Sometimes::Present(ref layout) = form.card_layout {
            update!(board {
                card_layout: layout.clone()
            })
            .await?;
        }

        let bid = board.id as i64;
        if let Some(ref cols) = form.columns {
            db::query!("DELETE FROM board_columns WHERE board_id = {bid}")
                .delete()
                .await?;
            for (idx, c) in cols.iter().enumerate() {
                create!(BoardColumn {
                    board_id: board.id,
                    name: c.name.trim(),
                    position: idx as i32,
                    min_wip: c.min_wip,
                    max_wip: c.max_wip,
                    status_ids: json!(c.status_ids),
                })
                .await?;
            }
        }

        if let Some(ref qfs) = form.quick_filters {
            db::query!("DELETE FROM board_quick_filters WHERE board_id = {bid}")
                .delete()
                .await?;
            for (idx, qf) in qfs.iter().enumerate() {
                let spec = if qf.filter_spec.is_null() {
                    json!({})
                } else {
                    qf.filter_spec.clone()
                };
                create!(BoardQuickFilter {
                    board_id: board.id,
                    name: qf.name.trim(),
                    filter_spec: spec,
                    jql: qf.jql.as_deref().map(str::trim).filter(|s| !s.is_empty()),
                    position: idx as i32,
                })
                .await?;
            }
        }

        Ok(())
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "updated": true, "board_id": board.id })).into_response());
    }

    inertia::flash("toast", "Board settings saved.")?;
    Ok(Redirect::back().into_response())
}
