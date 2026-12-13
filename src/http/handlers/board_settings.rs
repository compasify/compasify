use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::actions::organizations::bootstrap::ensure_organization_metadata_defaults;
use crate::actions::projects::create::ensure_project_default_board;
use crate::models::{Board, BoardColumn, BoardQuickFilter, Project, ProjectPolicy, Status, SwimlaneBy, User};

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
    pub filter_spec: Sometimes<Option<Value>>,
    pub jql: Sometimes<Option<String>>,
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
    pub expected_columns: Option<String>,
    pub expected_quick_filters: Option<String>,
    pub expected_metadata: Option<String>,
}

fn metadata_fingerprint(board: &Board) -> String {
    let snapshot = json!([
        board.id,
        board.name,
        board.swimlane_by,
        board.swimlane_queries,
        board.card_layout
    ]);
    hex::encode(Sha256::digest(snapshot.to_string().as_bytes()))
}

pub(super) fn columns_fingerprint(board_id: u64, columns: &[BoardColumn]) -> String {
    let snapshot: Vec<_> = columns
        .iter()
        .map(|c| (&c.id, &c.name, c.position, c.min_wip, c.max_wip, &c.status_ids))
        .collect();
    hex::encode(Sha256::digest(json!([board_id, snapshot]).to_string().as_bytes()))
}

fn quick_filters_fingerprint(board_id: u64, filters: &[BoardQuickFilter]) -> String {
    let snapshot: Vec<_> = filters
        .iter()
        .map(|f| (&f.id, &f.name, f.position, &f.filter_spec, &f.jql))
        .collect();
    hex::encode(Sha256::digest(json!([board_id, snapshot]).to_string().as_bytes()))
}

pub(super) async fn board_columns(board_id: u64) -> laravel::Result<Vec<BoardColumn>> {
    BoardColumn::query()
        .filter(BoardColumn::board_id.eq(board_id))
        .order_by(BoardColumn::position.asc())
        .order_by(BoardColumn::id.asc())
        .get()
        .await
}

async fn board_quick_filters(board_id: u64) -> laravel::Result<Vec<BoardQuickFilter>> {
    BoardQuickFilter::query()
        .filter(BoardQuickFilter::board_id.eq(board_id))
        .order_by(BoardQuickFilter::position.asc())
        .order_by(BoardQuickFilter::id.asc())
        .get()
        .await
}

pub async fn edit(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Page> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    ensure_organization_metadata_defaults(project.organization_id).await?;
    let can_administer = user.can(ProjectPolicy::administer, &project).await?;

    let board = ensure_project_default_board(&project).await?;
    let metadata_fingerprint = metadata_fingerprint(&board);
    let columns = board_columns(board.id).await?;
    let quick_filters = board_quick_filters(board.id).await?;
    let columns_fingerprint = columns_fingerprint(board.id, &columns);
    let quick_filters_fingerprint = quick_filters_fingerprint(board.id, &quick_filters);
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
            "metadataFingerprint" => metadata_fingerprint,
            "columns" => columns,
            "columnsFingerprint" => columns_fingerprint,
            "quickFilters" => quick_filters,
            "quickFiltersFingerprint" => quick_filters_fingerprint,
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
    let board = ensure_project_default_board(&project).await?;
    let changes_metadata = form.name.present().is_some()
        || form.swimlane_by.present().is_some()
        || form.swimlane_queries.present().is_some()
        || form.card_layout.present().is_some();

    let conflict = db::transaction(async |_| {
        let project = super::board_columns::lock_for_board_admin(&user, project.id, board.id).await?;
        let mut board = Board::find_or_fail(board.id).await?;
        if changes_metadata && form.expected_metadata.as_deref() != Some(metadata_fingerprint(&board).as_str()) {
            return Ok(Some("Board metadata changed. Refresh and retry."));
        }
        let mut existing_columns = HashMap::new();
        let mut existing_filters = HashMap::new();
        if form.columns.is_some() {
            let columns = board_columns(board.id).await?;
            let current = columns_fingerprint(board.id, &columns);
            if form.expected_columns.as_deref() != Some(current.as_str()) {
                return Ok(Some("Board columns changed. Refresh and retry."));
            }
            existing_columns.extend(columns.into_iter().map(|column| (column.id, column)));
        }
        if form.quick_filters.is_some() {
            let filters = board_quick_filters(board.id).await?;
            let current = quick_filters_fingerprint(board.id, &filters);
            if form.expected_quick_filters.as_deref() != Some(current.as_str()) {
                return Ok(Some("Board quick filters changed. Refresh and retry."));
            }
            existing_filters.extend(filters.into_iter().map(|filter| (filter.id, filter)));
        }

        if let Some(ref cols) = form.columns {
            if cols.is_empty() {
                invalid!(columns => "A board must have at least one column.");
            }
            let valid_status_ids: HashSet<u64> = Status::query()
                .filter(Status::organization_id.eq(project.organization_id))
                .pluck(Status::id)
                .await?
                .into_iter()
                .collect();
            let mut mapped_status_ids = HashSet::new();
            for c in cols {
                if c.name.trim().is_empty() {
                    invalid!(columns => "Column name is required.");
                }
                if c.min_wip.is_some_and(|value| value < 0) || c.max_wip.is_some_and(|value| value < 0) {
                    invalid!(columns => "WIP limits cannot be negative.");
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
                    if !mapped_status_ids.insert(*sid) {
                        invalid!(columns => "A status may only be mapped once.");
                    }
                }
            }
        }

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

        if let Some(ref cols) = form.columns {
            for (idx, c) in cols.iter().enumerate() {
                let name = c.name.trim();
                let position = idx as i32;
                let (min_wip, max_wip) = (c.min_wip, c.max_wip);
                let status_ids = json!(c.status_ids);
                if let Some(id) = c.id {
                    let Some(mut column) = existing_columns.remove(&id) else {
                        invalid!(columns => "Column IDs must be distinct and belong to this board.");
                    };
                    update!(column {
                        name,
                        position,
                        min_wip,
                        max_wip,
                        status_ids
                    })
                    .await?;
                } else {
                    create!(BoardColumn {
                        board_id: board.id,
                        name,
                        position,
                        min_wip,
                        max_wip,
                        status_ids
                    })
                    .await?;
                }
            }
            for column in existing_columns.into_values() {
                column.delete().await?;
            }
        }

        if let Some(ref qfs) = form.quick_filters {
            for (idx, qf) in qfs.iter().enumerate() {
                let spec = qf
                    .filter_spec
                    .present()
                    .map(|spec| spec.clone().unwrap_or_else(|| json!({})));
                let name = qf.name.trim();
                let jql = qf
                    .jql
                    .present()
                    .map(|jql| jql.as_deref().map(str::trim).filter(|s| !s.is_empty()));
                let position = idx as i32;
                if let Some(id) = qf.id {
                    let Some(mut filter) = existing_filters.remove(&id) else {
                        invalid!(quick_filters => "Quick-filter IDs must be distinct and belong to this board.");
                    };
                    let spec = spec.unwrap_or_else(|| filter.filter_spec.clone());
                    let jql = jql.unwrap_or(filter.jql.as_deref()).map(str::to_owned);
                    update!(filter {
                        name,
                        filter_spec: spec,
                        jql,
                        position
                    })
                    .await?;
                } else {
                    create!(BoardQuickFilter {
                        board_id: board.id,
                        name,
                        filter_spec: spec.unwrap_or_else(|| json!({})),
                        jql: jql.flatten(),
                        position
                    })
                    .await?;
                }
            }
            for filter in existing_filters.into_values() {
                filter.delete().await?;
            }
        }

        Ok(None)
    })
    .await?;
    if let Some(message) = conflict {
        // A rendered Inertia error page bypasses the client's conflict callback.
        return Ok((StatusCode::CONFLICT, Json(json!({ "message": message }))).into_response());
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "updated": true, "board_id": board.id })).into_response());
    }

    inertia::flash("toast", "Board settings saved.")?;
    Ok(Redirect::back().into_response())
}
