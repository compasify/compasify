use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use laravel::auth::Access;
use laravel::broadcast;
use laravel::db;
use laravel::http::{Created, Response};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::events::page_events::PageDatabaseUpdated;
use crate::models::{
    OrganizationMember, Page, PageContentType, PageDatabase, PageDatabaseColumnType, PageDatabaseEntry,
    PageDatabasePolicy, PageDatabaseView, PageDatabaseViewLayout, PagePolicy, PageSpace, Project, User,
};
use crate::services::{database_formula, docs, docs_approvals, docs_spaces, tiptap};
use crate::support::lexorank;
use compasify_core::services::org_context::ensure_user_has_organization;

const MAX_COLUMNS: usize = 50;
const MAX_OPTIONS: usize = 50;
const MAX_FILTERS: usize = 20;
const MAX_SORTS: usize = 5;
/// What a column's footer can show; the browser works the figure out from the rows it shows.
const CALCULATIONS: [&str; 16] = [
    "entries",
    "percent_empty",
    "filled",
    "empty",
    "unique",
    "percent_filled",
    "sum",
    "average",
    "median",
    "min",
    "max",
    "earliest",
    "latest",
    "checked",
    "unchecked",
    "percent_checked",
];

#[laravel::query]
pub struct ShowDatabaseQuery {
    pub view_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreDatabaseInput {
    #[validate(required, max_length(200))]
    pub title: String,
    #[validate(max_length(2000))]
    pub description: Option<String>,
    pub source_page_id: Option<u64>,
    pub columns_schema: Option<Value>,
    pub initial_rows: Option<Vec<Value>>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateDatabaseInput {
    #[validate(max_length(200))]
    pub title: Sometimes<String>,
    #[validate(max_length(2000))]
    pub description: Sometimes<Option<String>>,
    pub columns_schema: Sometimes<Value>,
    /// Renamed options as `{ column_id: { old: new } }`, so rows and filters keep pointing at them.
    pub option_renames: Option<Value>,
    /// New columns that start with another column's values, as `{ new_id: old_id }`.
    pub column_copies: Option<HashMap<String, String>>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreDatabaseViewInput {
    #[validate(max_length(120))]
    pub name: Option<String>,
    #[validate(max_length(16))]
    pub layout: Option<String>,
    pub page_id: Option<u64>,
    #[validate(max_length(64))]
    pub group_by_column_id: Option<String>,
    pub filters: Option<Value>,
    pub sorts: Option<Value>,
    pub visible_column_ids: Option<Value>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateDatabaseViewInput {
    #[validate(max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(16))]
    pub layout: Sometimes<String>,
    pub group_by_column_id: Sometimes<Option<String>>,
    pub filters: Sometimes<Value>,
    pub sorts: Sometimes<Value>,
    pub visible_column_ids: Sometimes<Value>,
    pub calculations: Sometimes<Value>,
    #[validate(max_length(64))]
    pub frozen_column_id: Sometimes<Option<String>>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreDatabaseRowInput {
    pub cells: Option<Value>,
    #[validate(max_length(64))]
    pub sort_order: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateDatabaseRowInput {
    pub cells: Sometimes<Value>,
    #[validate(max_length(64))]
    pub sort_order: Sometimes<String>,
}

#[laravel::input]
#[derive(Default)]
pub struct ExpandRowPayload {
    #[validate(max_length(500))]
    pub title: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ColumnDef {
    id: String,
    name: String,
    #[serde(rename = "type")]
    col_type: PageDatabaseColumnType,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    options: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    width: Option<u64>,
    #[serde(flatten)]
    computed: ColumnSource,
}

/// Where a relation, rollup or formula column takes its values from.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct ColumnSource {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    database_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    relation_column_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    target_column_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    aggregate: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expression: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ViewFilter {
    column_id: String,
    op: String,
    #[serde(default)]
    value: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ViewSort {
    column_id: String,
    direction: String,
}

#[derive(db::FromRow)]
struct RowLockState {
    linked_page_id: Option<i64>,
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    user.authorize(crate::models::PageSpacePolicy::view, &space).await?;

    let dbs = PageDatabase::query()
        .filter(PageDatabase::organization_id.eq(org.id) & PageDatabase::space_id.eq(space.id))
        .order_by(PageDatabase::created_at.desc())
        .order_by(PageDatabase::id.desc())
        .get()
        .await?;

    let mut visible = Vec::new();
    for db_row in dbs {
        if PageDatabasePolicy::view(&user, &db_row).await? == Access::allow() {
            visible.push(shown_database_dto(&db_row).await?);
        }
    }

    Ok(Json(json!({ "databases": visible })))
}

/// A new database page starts without columns, so its first editor picks a template or a blank table.
pub async fn create_default_database_for_page(
    organization_id: u64,
    space_id: u64,
    page_id: u64,
    title: &str,
    actor_id: u64,
) -> laravel::Result<PageDatabase> {
    let clean_title: String = {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            "Untitled database".to_owned()
        } else {
            trimmed.chars().take(200).collect()
        }
    };

    let database = db::transaction(async |_| {
        let database = create!(PageDatabase {
            organization_id,
            space_id,
            source_page_id: Some(page_id),
            title: &clean_title,
            description: None::<&str>,
            columns_schema: json!([]),
            created_by_id: actor_id,
            updated_by_id: Some(actor_id),
        })
        .await?;

        create!(PageDatabaseView {
            organization_id,
            database_id: database.id,
            page_id: Some(page_id),
            name: "Default view",
            layout: PageDatabaseViewLayout::Table,
            group_by_column_id: None::<&str>,
            filters: json!([]),
            sorts: json!([]),
            visible_column_ids: json!([]),
            calculations: json!({}),
            created_by_id: actor_id,
        })
        .await?;

        Ok(database)
    })
    .await?;

    broadcast_database_updated(space_id, database.id, actor_id, "created").await;
    Ok(database)
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
    input: ValidRequest<StoreDatabaseInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    user.authorize(PageDatabasePolicy::create_in_space, &space).await?;

    let (form, _req) = input.into_parts();
    let title = form.title.trim().chars().take(200).collect::<String>();
    if title.is_empty() {
        invalid!(title => "Database title is required.");
    }
    let description = form
        .description
        .map(|d| d.trim().chars().take(2000).collect::<String>())
        .filter(|d| !d.is_empty());

    let source_page_id = match form.source_page_id {
        Some(pid) => {
            let page = Page::find(pid).await?.or_abort(422)?;
            if page.organization_id != org.id || page.is_deleted() {
                invalid!(source_page_id => "Source page does not belong to this organization.");
            }
            user.authorize(PagePolicy::update, &page).await?;
            let page_space = page.resolve_space().await?;
            if page_space.as_ref().map(|s| s.id) != Some(space.id) {
                invalid!(source_page_id => "The source page must belong to this project.");
            }
            Some(page.id)
        }
        None => None,
    };

    let cols = match form.columns_schema {
        Some(raw) => parse_columns_schema(&raw)?,
        None => default_columns(),
    };
    ensure_linkable(&user, org.id, &cols).await?;
    let columns_json = serde_json::to_value(&cols).unwrap_or_else(|_| json!([]));
    let visible_ids: Vec<String> = cols.iter().map(|c| c.id.clone()).collect();

    let mut validated_initial_cells = Vec::new();
    if let Some(rows) = form.initial_rows {
        if rows.len() > 200 {
            invalid!(initial_rows => "Cannot seed more than 200 initial rows.");
        }
        for raw_cells in rows {
            let clean_cells = validate_cells(&raw_cells, &cols, None)?;
            validate_person_cell_members(org.id, &cols, &clean_cells, None).await?;
            validated_initial_cells.push(clean_cells);
        }
    }

    let org_id = org.id;
    let space_id = space.id;
    let actor_id = user.id;

    let (database, view, created_rows) = db::transaction(async |_| {
        let database = create!(PageDatabase {
            organization_id: org_id,
            space_id,
            source_page_id,
            title: &title,
            description: description.as_deref(),
            columns_schema: columns_json.clone(),
            created_by_id: actor_id,
            updated_by_id: Some(actor_id),
        })
        .await?;

        let view = create!(PageDatabaseView {
            organization_id: org_id,
            database_id: database.id,
            page_id: source_page_id,
            name: "Default view",
            layout: PageDatabaseViewLayout::Table,
            group_by_column_id: None::<&str>,
            filters: json!([]),
            sorts: json!([]),
            visible_column_ids: json!(visible_ids),
            calculations: json!({}),
            created_by_id: actor_id,
        })
        .await?;

        let mut rows_out = Vec::with_capacity(validated_initial_cells.len());
        let mut prev_rank: Option<String> = None;
        for cells in validated_initial_cells {
            let rank = match prev_rank.as_deref() {
                Some(r) => lexorank::after(r),
                None => lexorank::INITIAL_RANK.to_owned(),
            };
            prev_rank = Some(rank.clone());
            let row = create!(PageDatabaseEntry {
                organization_id: org_id,
                database_id: database.id,
                sort_order: &rank,
                cells,
                created_by_id: actor_id,
                updated_by_id: Some(actor_id),
            })
            .await?;
            rows_out.push(row);
        }

        Ok((database, view, rows_out))
    })
    .await?;

    broadcast_database_updated(space.id, database.id, user.id, "created").await;

    let payload = build_database_show_payload(&user, &database, &[view.clone()], &view, &created_rows).await?;
    Ok(Created(payload).into_response())
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    page_database: PageDatabase,
    Query(query): Query<ShowDatabaseQuery>,
) -> laravel::Result<Json<Value>> {
    user.authorize(PageDatabasePolicy::view, &page_database).await?;

    let views = PageDatabaseView::query()
        .filter(PageDatabaseView::database_id.eq(page_database.id))
        .order_by(PageDatabaseView::id.asc())
        .get()
        .await?;

    // A page can still name a view that was deleted; it then shows the first one.
    let requested = query.view_id.and_then(|vid| views.iter().find(|v| v.id == vid));
    let active_view = if let Some(view) = requested.or(views.first()) {
        view.clone()
    } else {
        create!(PageDatabaseView {
            organization_id: page_database.organization_id,
            database_id: page_database.id,
            page_id: page_database.source_page_id,
            name: "Default view",
            layout: PageDatabaseViewLayout::Table,
            filters: json!([]),
            sorts: json!([]),
            visible_column_ids: json!([]),
            calculations: json!({}),
            created_by_id: page_database.created_by_id,
        })
        .await?
    };

    let mut all_rows = PageDatabaseEntry::query()
        .filter(PageDatabaseEntry::database_id.eq(page_database.id))
        .order_by(PageDatabaseEntry::sort_order.asc())
        .order_by(PageDatabaseEntry::id.asc())
        .get()
        .await?;

    let cols = parse_columns_from_value(&page_database.columns_schema);
    let relations = compute_cells(&user, &page_database, &cols, &mut all_rows).await?;
    let filtered_rows = apply_view_filters_and_sorts(&all_rows, &cols, &active_view);

    let views_list = if views.is_empty() {
        vec![active_view.clone()]
    } else {
        views
    };
    let mut payload =
        build_database_show_payload(&user, &page_database, &views_list, &active_view, &filtered_rows).await?;
    payload["relations"] = json!(relations);
    Ok(Json(payload))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut page_database: PageDatabase,
    input: ValidRequest<UpdateDatabaseInput>,
) -> laravel::Result<Json<Value>> {
    user.authorize(PageDatabasePolicy::update, &page_database).await?;
    let (form, _req) = input.into_parts();

    if let Sometimes::Present(raw_title) = form.title {
        let title = raw_title.trim().chars().take(200).collect::<String>();
        if title.is_empty() {
            invalid!(title => "Database title cannot be empty.");
        }
        update!(page_database {
            title: &title,
            updated_by_id: Some(user.id),
        })
        .await?;
    }

    if let Sometimes::Present(desc_opt) = form.description {
        let clean = desc_opt
            .map(|d| d.trim().chars().take(2000).collect::<String>())
            .filter(|d| !d.is_empty());
        update!(page_database {
            description: clean.as_deref(),
            updated_by_id: Some(user.id),
        })
        .await?;
    }

    if let Sometimes::Present(raw_schema) = form.columns_schema {
        let before = parse_columns_from_value(&page_database.columns_schema);
        let cols = parse_columns_schema(&raw_schema)?;
        ensure_linkable(&user, page_database.organization_id, &cols).await?;
        let renames = parse_option_renames(form.option_renames.as_ref(), &cols);
        let copies = form.column_copies.unwrap_or_default();
        page_database = db::transaction(async |_| {
            let mut database = page_database.clone();
            let mut cols = cols.clone();
            follow_column_changes(&database, &before, &mut cols, &renames, &copies).await?;
            update!(database {
                columns_schema: serde_json::to_value(&cols).unwrap_or_else(|_| json!([])),
                updated_by_id: Some(user.id),
            })
            .await?;
            Ok(database)
        })
        .await?;
    }

    docs_approvals::database_changed(page_database.organization_id, page_database.id, user.id).await?;
    broadcast_database_updated(page_database.space_id, page_database.id, user.id, "updated").await;

    Ok(Json(json!({ "database": database_summary_dto(&page_database) })))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    page_database: PageDatabase,
) -> laravel::Result<Json<Value>> {
    user.authorize(PageDatabasePolicy::delete, &page_database).await?;
    let space_id = page_database.space_id;
    let db_id = page_database.id;
    let organization_id = page_database.organization_id;
    page_database.delete().await?;
    docs_approvals::database_changed(organization_id, db_id, user.id).await?;
    broadcast_database_updated(space_id, db_id, user.id, "deleted").await;
    Ok(Json(json!({ "deleted": true, "id": db_id })))
}

pub async fn store_view(
    Authenticated(user): Authenticated<User>,
    page_database: PageDatabase,
    input: ValidRequest<StoreDatabaseViewInput>,
) -> laravel::Result<Response> {
    user.authorize(PageDatabasePolicy::update, &page_database).await?;
    let (form, _req) = input.into_parts();

    let name = form
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Linked view")
        .chars()
        .take(120)
        .collect::<String>();

    let layout = match form.layout.as_deref() {
        Some(raw) => {
            let Some(parsed) = PageDatabaseViewLayout::parse(raw) else {
                invalid!(layout => "Layout must be table, board, calendar, gallery or timeline.");
            };
            parsed
        }
        None => PageDatabaseViewLayout::Table,
    };

    let page_id = match form.page_id {
        Some(pid) => {
            let page = Page::find(pid).await?.or_abort(422)?;
            if page.organization_id != page_database.organization_id || page.is_deleted() {
                invalid!(page_id => "Page does not belong to this organization.");
            }
            user.authorize(PagePolicy::view, &page).await?;
            Some(page.id)
        }
        None => None,
    };

    let cols = parse_columns_from_value(&page_database.columns_schema);
    let col_ids: HashSet<&str> = cols.iter().map(|c| c.id.as_str()).collect();

    let group_by_column_id = sanitize_group_by(form.group_by_column_id.as_deref(), &col_ids)?;
    let filters = match form.filters {
        Some(raw) => sanitize_filters(&raw, &col_ids)?,
        None => json!([]),
    };
    let sorts = match form.sorts {
        Some(raw) => sanitize_sorts(&raw, &col_ids)?,
        None => json!([]),
    };
    let visible_column_ids = match form.visible_column_ids {
        Some(raw) => sanitize_visible_columns(&raw, &col_ids)?,
        None => json!(cols.iter().map(|c| c.id.clone()).collect::<Vec<_>>()),
    };

    let view = create!(PageDatabaseView {
        organization_id: page_database.organization_id,
        database_id: page_database.id,
        page_id,
        name: &name,
        layout,
        group_by_column_id: group_by_column_id.as_deref(),
        filters,
        sorts,
        visible_column_ids,
        calculations: json!({}),
        created_by_id: user.id,
    })
    .await?;

    broadcast_database_updated(page_database.space_id, page_database.id, user.id, "view_created").await;
    Ok(Created(json!({ "view": view_dto(&view) })).into_response())
}

pub async fn update_view(
    Authenticated(user): Authenticated<User>,
    mut page_database_view: PageDatabaseView,
    input: ValidRequest<UpdateDatabaseViewInput>,
) -> laravel::Result<Json<Value>> {
    let database = PageDatabase::find(page_database_view.database_id)
        .await?
        .or_abort(404)?;
    user.authorize(PageDatabasePolicy::update, &database).await?;
    let (form, _req) = input.into_parts();

    let cols = parse_columns_from_value(&database.columns_schema);
    let col_ids: HashSet<&str> = cols.iter().map(|c| c.id.as_str()).collect();

    if let Sometimes::Present(raw_name) = form.name {
        let name = raw_name.trim().chars().take(120).collect::<String>();
        if name.is_empty() {
            invalid!(name => "View name cannot be empty.");
        }
        update!(page_database_view { name: &name }).await?;
    }

    if let Sometimes::Present(raw_layout) = form.layout {
        let Some(layout) = PageDatabaseViewLayout::parse(&raw_layout) else {
            invalid!(layout => "Layout must be table, board, calendar, gallery or timeline.");
        };
        update!(page_database_view { layout }).await?;
    }

    if let Sometimes::Present(group_opt) = form.group_by_column_id {
        let clean = sanitize_group_by(group_opt.as_deref(), &col_ids)?;
        update!(page_database_view {
            group_by_column_id: clean.as_deref(),
        })
        .await?;
    }

    if let Sometimes::Present(raw_filters) = form.filters {
        let filters = sanitize_filters(&raw_filters, &col_ids)?;
        update!(page_database_view { filters }).await?;
    }

    if let Sometimes::Present(raw_sorts) = form.sorts {
        let sorts = sanitize_sorts(&raw_sorts, &col_ids)?;
        update!(page_database_view { sorts }).await?;
    }

    if let Sometimes::Present(raw_visible) = form.visible_column_ids {
        let visible_column_ids = sanitize_visible_columns(&raw_visible, &col_ids)?;
        update!(page_database_view { visible_column_ids }).await?;
    }

    if let Sometimes::Present(raw_calculations) = form.calculations {
        let calculations = sanitize_calculations(&raw_calculations, &col_ids)?;
        update!(page_database_view { calculations }).await?;
    }

    if let Sometimes::Present(frozen) = form.frozen_column_id {
        let frozen = frozen.filter(|id| col_ids.contains(id.as_str()));
        update!(page_database_view {
            frozen_column_id: frozen.as_deref()
        })
        .await?;
    }

    broadcast_database_updated(database.space_id, database.id, user.id, "view_updated").await;
    Ok(Json(json!({ "view": view_dto(&page_database_view) })))
}

pub async fn destroy_view(
    Authenticated(user): Authenticated<User>,
    page_database_view: PageDatabaseView,
) -> laravel::Result<Json<Value>> {
    let database = PageDatabase::find(page_database_view.database_id)
        .await?
        .or_abort(404)?;
    user.authorize(PageDatabasePolicy::update, &database).await?;
    let views = PageDatabaseView::query()
        .filter(PageDatabaseView::database_id.eq(database.id))
        .count()
        .await?;
    if views <= 1 {
        invalid!(view => "A table needs at least one view.");
    }
    let view_id = page_database_view.id;
    page_database_view.delete().await?;
    broadcast_database_updated(database.space_id, database.id, user.id, "view_deleted").await;
    Ok(Json(json!({ "deleted": true, "id": view_id })))
}

pub async fn store_row(
    Authenticated(user): Authenticated<User>,
    page_database: PageDatabase,
    input: ValidRequest<StoreDatabaseRowInput>,
) -> laravel::Result<Response> {
    user.authorize(PageDatabasePolicy::update, &page_database).await?;
    let (form, _req) = input.into_parts();

    let cols = parse_columns_from_value(&page_database.columns_schema);
    let cells = match form.cells {
        Some(raw) => {
            let clean = validate_cells(&raw, &cols, None)?;
            validate_person_cell_members(page_database.organization_id, &cols, &clean, None).await?;
            clean
        }
        None => json!({}),
    };

    let sort_order = match form.sort_order.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(rank) => rank.chars().take(64).collect::<String>(),
        None => {
            let last = PageDatabaseEntry::query()
                .filter(PageDatabaseEntry::database_id.eq(page_database.id))
                .order_by(PageDatabaseEntry::sort_order.desc())
                .order_by(PageDatabaseEntry::id.desc())
                .first()
                .await?;
            match last {
                Some(r) => lexorank::after(&r.sort_order),
                None => lexorank::INITIAL_RANK.to_owned(),
            }
        }
    };

    let row = create!(PageDatabaseEntry {
        organization_id: page_database.organization_id,
        database_id: page_database.id,
        sort_order: &sort_order,
        cells,
        created_by_id: user.id,
        updated_by_id: Some(user.id),
    })
    .await?;

    docs_approvals::database_changed(page_database.organization_id, page_database.id, user.id).await?;
    broadcast_database_updated(page_database.space_id, page_database.id, user.id, "row_created").await;
    let issue_previews = resolve_row_issue_previews(&user, page_database.organization_id, &[row.clone()]).await?;
    Ok(Created(json!({
        "row": row_dto(&row),
        "issue_previews": issue_previews,
    }))
    .into_response())
}

pub async fn update_row(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<UpdateDatabaseRowInput>,
) -> laravel::Result<Json<Value>> {
    let (form, request) = input.into_parts();
    let mut page_database_row: PageDatabaseEntry = request.model("page_database_row").await?;
    let database = PageDatabase::find(page_database_row.database_id).await?.or_abort(404)?;
    user.authorize(PageDatabasePolicy::update, &database).await?;

    let cols = parse_columns_from_value(&database.columns_schema);

    if let Sometimes::Present(raw_cells) = form.cells {
        let merged = validate_cells(&raw_cells, &cols, Some(&page_database_row.cells))?;
        validate_person_cell_members(database.organization_id, &cols, &merged, raw_cells.as_object()).await?;
        update!(page_database_row {
            cells: merged,
            updated_by_id: Some(user.id),
        })
        .await?;
    }

    if let Sometimes::Present(raw_sort) = form.sort_order {
        let clean = raw_sort.trim().chars().take(64).collect::<String>();
        if clean.is_empty() {
            invalid!(sort_order => "Sort order cannot be empty.");
        }
        update!(page_database_row {
            sort_order: &clean,
            updated_by_id: Some(user.id),
        })
        .await?;
    }

    docs_approvals::database_changed(database.organization_id, database.id, user.id).await?;
    broadcast_database_updated(database.space_id, database.id, user.id, "row_updated").await;
    let issue_previews =
        resolve_row_issue_previews(&user, database.organization_id, &[page_database_row.clone()]).await?;
    Ok(Json(json!({
        "row": row_dto(&page_database_row),
        "issue_previews": issue_previews,
    })))
}

pub async fn destroy_row(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Json<Value>> {
    let page_database_row: PageDatabaseEntry = request.model("page_database_row").await?;
    let database = PageDatabase::find(page_database_row.database_id).await?.or_abort(404)?;
    user.authorize(PageDatabasePolicy::update, &database).await?;
    let row_id = page_database_row.id;
    page_database_row.delete().await?;
    docs_approvals::database_changed(database.organization_id, database.id, user.id).await?;
    broadcast_database_updated(database.space_id, database.id, user.id, "row_deleted").await;
    Ok(Json(json!({ "deleted": true, "id": row_id })))
}

pub async fn expand_row(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Json<Value>> {
    let page_database_row: PageDatabaseEntry = request.model("page_database_row").await?;
    let database = PageDatabase::find(page_database_row.database_id).await?.or_abort(404)?;
    user.authorize(PageDatabasePolicy::update, &database).await?;

    let space = PageSpace::find(database.space_id).await?.or_abort(404)?;
    if space.organization_id != database.organization_id {
        return Err(laravel::abort(404));
    }
    let project = match space.project_id {
        Some(pid) => Project::find(pid).await?,
        None => None,
    };

    let body_payload: ExpandRowPayload = request.json::<ExpandRowPayload>().unwrap_or_default();

    let row_id = page_database_row.id;
    let row_id_i64 = row_id as i64;
    let cols = parse_columns_from_value(&database.columns_schema);
    let fallback_title = derive_row_page_title(body_payload.title.as_deref(), &page_database_row.cells, &cols);

    let parent_id: Option<u64> = match database.source_page_id {
        Some(spid) => match Page::find(spid).await? {
            Some(sp)
                if !sp.is_deleted()
                    && sp.moved_to_page_id.is_none()
                    && sp.organization_id == database.organization_id
                    && sp.resolve_space().await?.as_ref().map(|s| s.id) == Some(space.id) =>
            {
                match sp.content_type {
                    PageContentType::Page => Some(sp.id),
                    // A database page holds no sub-pages, so the row's page goes next to it.
                    PageContentType::Database => sp.parent_id,
                    _ => None,
                }
            }
            _ => None,
        },
        None => None,
    };

    let (page_id, url, created_now) = db::transaction(async |_| {
        let locked = db::query!("SELECT linked_page_id FROM page_database_rows WHERE id = {row_id_i64} FOR UPDATE")
            .select_one_as::<RowLockState>()
            .await?
            .or_abort(404)?;

        if let Some(existing_pid) = locked.linked_page_id.map(|id| id as u64)
            && let Some(existing_page) = Page::find(existing_pid).await?
            && !existing_page.is_deleted()
        {
            return Ok((
                existing_page.id,
                existing_page.url_for(project.as_ref().map(|p| p.id)),
                false,
            ));
        }

        let created_page = docs::create_page_in_space(
            &user,
            docs::NewSpacePage {
                organization_id: database.organization_id,
                space: &space,
                project: project.as_ref(),
                parent_id,
                title: fallback_title.clone(),
                icon_emoji: None,
                cover_color: None,
                access: crate::models::PageAccess::Public,
                content_type: PageContentType::Page,
                content_json: Some(tiptap::empty_doc()),
                external: None,
            },
        )
        .await?;

        let new_pid_i64 = created_page.id as i64;
        let actor_i64 = user.id as i64;
        let now: Timestamp = laravel::now().into();
        db::query!(
            "UPDATE page_database_rows
             SET linked_page_id = {new_pid_i64}, updated_by_id = {actor_i64}, updated_at = {now}
             WHERE id = {row_id_i64}"
        )
        .update()
        .await?;

        Ok((
            created_page.id,
            created_page.url_for(project.as_ref().map(|p| p.id)),
            true,
        ))
    })
    .await?;

    if created_now {
        broadcast_database_updated(database.space_id, database.id, user.id, "row_expanded").await;
    }

    Ok(Json(json!({
        "page_id": page_id,
        "url": url,
    })))
}

pub(super) async fn broadcast_database_updated(space_id: u64, database_id: u64, actor_id: u64, action: &str) {
    let _ = broadcast::event(PageDatabaseUpdated {
        space_id,
        database_id,
        actor_id,
        action: action.to_owned(),
    })
    .to_others()
    .await;
}

type OptionRenames = HashMap<String, HashMap<String, String>>;

/// Keeps only renames whose new name is an option of that column.
fn parse_option_renames(raw: Option<&Value>, cols: &[ColumnDef]) -> OptionRenames {
    let mut renames: OptionRenames = raw
        .and_then(|value| serde_json::from_value(value.clone()).ok())
        .unwrap_or_default();
    renames.retain(|id, names| {
        let options = cols.iter().find(|c| &c.id == id).map(|c| c.options.as_slice());
        names.retain(|old, new| old != new && options.is_some_and(|options| options.contains(new)));
        !names.is_empty()
    });
    renames
}

fn rename_option(renames: &OptionRenames, column_id: &str, value: &mut Value) -> bool {
    let renamed = value
        .as_str()
        .and_then(|old| renames.get(column_id).and_then(|names| names.get(old)))
        .cloned();
    match renamed {
        Some(new) => {
            *value = Value::String(new);
            true
        }
        None => false,
    }
}

/// Brings rows and views in line after the columns change: cells of a deleted column go away, renamed
/// options are renamed everywhere, and a new column shows in views that list their columns.
async fn follow_column_changes(
    database: &PageDatabase,
    before: &[ColumnDef],
    after: &mut [ColumnDef],
    renames: &OptionRenames,
    copies: &HashMap<String, String>,
) -> laravel::Result<()> {
    let old_types: HashMap<&str, PageDatabaseColumnType> = before.iter().map(|c| (c.id.as_str(), c.col_type)).collect();
    let new_ids: HashSet<String> = after.iter().map(|c| c.id.clone()).collect();
    let added: Vec<String> = after
        .iter()
        .map(|c| c.id.clone())
        .filter(|id| !old_types.contains_key(id.as_str()))
        .collect();
    let removed: Vec<&str> = old_types.keys().copied().filter(|id| !new_ids.contains(*id)).collect();
    let copies: Vec<(&String, &String)> = copies
        .iter()
        .filter(|(new, old)| {
            let new_type = after.iter().find(|c| &c.id == *new).map(|c| c.col_type);
            added.contains(new) && new_type.is_some() && new_type == old_types.get(old.as_str()).copied()
        })
        .collect();
    let retyped: HashMap<String, PageDatabaseColumnType> = after
        .iter()
        .filter_map(|c| {
            let old = *old_types.get(c.id.as_str())?;
            (old != c.col_type).then(|| (c.id.clone(), old))
        })
        .collect();
    if added.is_empty() && removed.is_empty() && renames.is_empty() && retyped.is_empty() {
        return Ok(());
    }

    if !removed.is_empty() || !renames.is_empty() || !copies.is_empty() || !retyped.is_empty() {
        let rows = PageDatabaseEntry::query()
            .filter(PageDatabaseEntry::database_id.eq(database.id))
            .order_by(PageDatabaseEntry::sort_order.asc())
            .get()
            .await?;
        let names = person_names(&rows, &retyped).await?;
        for mut row in rows {
            let Some(mut cells) = row.cells.as_object().cloned() else {
                continue;
            };
            let mut changed = false;
            for (new, old) in &copies {
                if let Some(value) = cells.get(*old).cloned() {
                    cells.insert((*new).clone(), value);
                    changed = true;
                }
            }
            for id in &removed {
                changed |= cells.remove(*id).is_some();
            }
            for id in renames.keys() {
                if let Some(value) = cells.get_mut(id) {
                    changed |= rename_option(renames, id, value);
                }
            }
            for col in after.iter_mut() {
                let Some(from) = retyped.get(&col.id) else { continue };
                let Some(value) = cells.remove(&col.id) else { continue };
                let converted = convert_cell(*from, col, &value, &names);
                if !converted.is_null() {
                    cells.insert(col.id.clone(), converted);
                }
                changed = true;
            }
            if changed {
                update!(row {
                    cells: Value::Object(cells)
                })
                .await?;
            }
        }
    }

    let views = PageDatabaseView::query()
        .filter(PageDatabaseView::database_id.eq(database.id))
        .get()
        .await?;
    for mut view in views {
        let mut visible: Vec<String> = serde_json::from_value(view.visible_column_ids.clone()).unwrap_or_default();
        // An empty list already means every column.
        if !visible.is_empty() {
            visible.retain(|id| new_ids.contains(id.as_str()));
            visible.extend(added.iter().cloned());
        }
        let mut filters: Vec<ViewFilter> = serde_json::from_value(view.filters.clone()).unwrap_or_default();
        // A comparison made for the old type means nothing for the new one.
        filters.retain(|f| new_ids.contains(f.column_id.as_str()) && !retyped.contains_key(&f.column_id));
        for filter in &mut filters {
            rename_option(renames, &filter.column_id, &mut filter.value);
        }
        let mut sorts: Vec<ViewSort> = serde_json::from_value(view.sorts.clone()).unwrap_or_default();
        sorts.retain(|s| new_ids.contains(s.column_id.as_str()));
        let group_by = view
            .group_by_column_id
            .clone()
            .filter(|id| new_ids.contains(id.as_str()));
        let mut calculations = view.calculations.as_object().cloned().unwrap_or_default();
        calculations.retain(|id, _| new_ids.contains(id.as_str()));
        let frozen = view.frozen_column_id.clone().filter(|id| new_ids.contains(id.as_str()));
        update!(view {
            frozen_column_id: frozen.as_deref(),
            calculations: Value::Object(calculations),
            visible_column_ids: json!(visible),
            filters: json!(filters),
            sorts: json!(sorts),
            group_by_column_id: group_by.as_deref(),
        })
        .await?;
    }
    Ok(())
}

/// Names of the people in columns that stop being person columns.
async fn person_names(
    rows: &[PageDatabaseEntry],
    retyped: &HashMap<String, PageDatabaseColumnType>,
) -> laravel::Result<HashMap<u64, String>> {
    let ids: HashSet<u64> = retyped
        .iter()
        .filter(|(_, from)| **from == PageDatabaseColumnType::Person)
        .flat_map(|(id, _)| rows.iter().filter_map(|row| row.cells.get(id.as_str())?.as_u64()))
        .collect();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let users = User::find_many(ids.into_iter().collect::<Vec<_>>()).await?;
    Ok(users.into_iter().map(|u| (u.id, u.name)).collect())
}

/// A cell's value after its column changes type; null when it does not fit the new one.
/// Values that become options are added to the column's list.
fn convert_cell(
    from: PageDatabaseColumnType,
    to: &mut ColumnDef,
    value: &Value,
    names: &HashMap<u64, String>,
) -> Value {
    use PageDatabaseColumnType as Type;
    let text = match value {
        Value::String(s) => s.trim().to_owned(),
        Value::Bool(true) => "✓".to_owned(),
        Value::Number(_) if from == Type::Person => value
            .as_u64()
            .and_then(|id| names.get(&id).cloned())
            .unwrap_or_default(),
        // Whole numbers are stored as floats; written out they lose the ".0".
        Value::Number(n) => n.as_f64().map(|n| n.to_string()).unwrap_or_default(),
        _ => String::new(),
    };
    if text.is_empty() {
        return Value::Null;
    }
    let candidate = match to.col_type {
        Type::Checkbox => {
            let yes = ["✓", "true", "yes", "x", "1", "có"].contains(&text.to_lowercase().as_str());
            return if yes { Value::Bool(true) } else { Value::Null };
        }
        Type::Select | Type::Status => {
            let option: String = text.chars().take(64).collect();
            if !to.options.contains(&option) && to.options.len() < MAX_OPTIONS {
                to.options.push(option.clone());
            }
            return Value::String(option);
        }
        Type::Person | Type::Relation | Type::Rollup | Type::Formula => return Value::Null,
        Type::Text | Type::Number | Type::Date | Type::IssueLink => Value::String(text),
    };
    validate_cell_value(to, &candidate).unwrap_or(Value::Null)
}

fn default_columns() -> Vec<ColumnDef> {
    vec![
        ColumnDef {
            id: "title".to_owned(),
            name: "Title".to_owned(),
            col_type: PageDatabaseColumnType::Text,
            options: Vec::new(),
            width: Some(240),
            computed: ColumnSource::default(),
        },
        ColumnDef {
            id: "status".to_owned(),
            name: "Status".to_owned(),
            col_type: PageDatabaseColumnType::Status,
            options: vec!["Todo".to_owned(), "In Progress".to_owned(), "Done".to_owned()],
            width: Some(150),
            computed: ColumnSource::default(),
        },
        ColumnDef {
            id: "assignee".to_owned(),
            name: "Assignee".to_owned(),
            col_type: PageDatabaseColumnType::Person,
            options: Vec::new(),
            width: Some(160),
            computed: ColumnSource::default(),
        },
    ]
}

fn parse_columns_schema(raw: &Value) -> laravel::Result<Vec<ColumnDef>> {
    let Some(arr) = raw.as_array() else {
        invalid!(columns_schema => "Columns schema must be an array.");
    };
    if arr.len() > MAX_COLUMNS {
        invalid!(columns_schema => "At most 50 columns are allowed in an inline database.");
    }

    let mut seen_ids = HashSet::new();
    let mut cols = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(obj) = item.as_object() else {
            invalid!(columns_schema => "Each column definition must be an object.");
        };
        let raw_id = obj.get("id").and_then(Value::as_str).unwrap_or("").trim();
        if raw_id.is_empty()
            || raw_id.len() > 64
            || !raw_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            invalid!(columns_schema => "Column IDs must be 1..=64 alphanumeric, '-', or '_' characters.");
        }
        if !seen_ids.insert(raw_id.to_owned()) {
            invalid!(columns_schema => "Column IDs must be unique.");
        }

        let Some(name) = obj
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(80).collect::<String>())
        else {
            invalid!(columns_schema => "Each column must have a non-empty name.");
        };

        let raw_type = obj.get("type").and_then(Value::as_str).unwrap_or("text");
        let Some(col_type) = PageDatabaseColumnType::parse(raw_type) else {
            invalid!(columns_schema => "Invalid column type in columns_schema.");
        };

        let mut options = Vec::new();
        if let Some(raw_opts) = obj.get("options") {
            let Some(opts_arr) = raw_opts.as_array() else {
                invalid!(columns_schema => "Column options must be an array.");
            };
            let mut seen_opts = HashSet::new();
            for opt in opts_arr.iter().take(MAX_OPTIONS) {
                let opt_str = opt
                    .as_str()
                    .or_else(|| opt.get("label").and_then(Value::as_str))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.chars().take(64).collect::<String>());
                if let Some(s) = opt_str
                    && seen_opts.insert(s.clone())
                {
                    options.push(s);
                }
            }
        }

        let width = obj.get("width").and_then(Value::as_u64).map(|w| w.clamp(60, 800));

        let computed = parse_column_source(col_type, obj)?;

        cols.push(ColumnDef {
            id: raw_id.to_owned(),
            name,
            col_type,
            options,
            width,
            computed,
        });
    }

    for col in &cols {
        let is_relation = |id: &str| {
            cols.iter()
                .any(|c| c.id == id && c.col_type == PageDatabaseColumnType::Relation)
        };
        if col.col_type == PageDatabaseColumnType::Rollup
            && !col.computed.relation_column_id.as_deref().is_some_and(is_relation)
        {
            invalid!(columns_schema => "A rollup needs a relation column of this database.");
        }
    }

    Ok(cols)
}

fn parse_column_source(
    col_type: PageDatabaseColumnType,
    obj: &serde_json::Map<String, Value>,
) -> laravel::Result<ColumnSource> {
    let text = |key: &str, limit: usize| {
        obj.get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(limit).collect::<String>())
    };
    let mut source = ColumnSource::default();
    match col_type {
        PageDatabaseColumnType::Relation => {
            source.database_id = obj.get("database_id").and_then(Value::as_u64);
            if source.database_id.is_none() {
                invalid!(columns_schema => "Choose the database this relation points to.");
            }
        }
        PageDatabaseColumnType::Rollup => {
            source.relation_column_id = text("relation_column_id", 64);
            source.target_column_id = text("target_column_id", 64);
            source.aggregate = text("aggregate", 16);
            if !source
                .aggregate
                .as_deref()
                .is_some_and(|a| database_formula::AGGREGATES.contains(&a))
            {
                invalid!(columns_schema => "Choose how the rollup combines its values.");
            }
        }
        PageDatabaseColumnType::Formula => {
            source.expression = text("expression", database_formula::MAX_EXPRESSION_CHARS);
            // Checked with empty cells, so a formula that cannot be read is never saved.
            if let Err(message) =
                database_formula::evaluate(source.expression.as_deref().unwrap_or(""), &|_| Value::Null)
            {
                invalid!(columns_schema => message);
            }
        }
        _ => {}
    }
    Ok(source)
}

struct RelatedRow {
    id: u64,
    title: String,
    cells: Value,
}

/// Fills relation, rollup and formula cells for reading, and lists what each relation can link to.
/// A related database the reader may not see contributes nothing.
async fn compute_cells(
    user: &User,
    db: &PageDatabase,
    cols: &[ColumnDef],
    rows: &mut [PageDatabaseEntry],
) -> laravel::Result<HashMap<String, Value>> {
    let mut related: HashMap<&str, Vec<RelatedRow>> = HashMap::new();
    let mut relations = HashMap::new();
    for col in cols.iter().filter(|c| c.col_type == PageDatabaseColumnType::Relation) {
        let Some(target_id) = col.computed.database_id else {
            continue;
        };
        let Some(target) = PageDatabase::find(target_id).await? else {
            continue;
        };
        if target.organization_id != db.organization_id
            || PageDatabasePolicy::view(user, &target).await? != Access::allow()
        {
            continue;
        }
        let target_cols = parse_columns_from_value(&target.columns_schema);
        let entries = PageDatabaseEntry::query()
            .filter(PageDatabaseEntry::database_id.eq(target.id))
            .order_by(PageDatabaseEntry::sort_order.asc())
            .order_by(PageDatabaseEntry::id.asc())
            .get()
            .await?;
        let list: Vec<RelatedRow> = entries
            .into_iter()
            .map(|entry| RelatedRow {
                id: entry.id,
                title: derive_row_page_title(None, &entry.cells, &target_cols),
                cells: entry.cells.clone(),
            })
            .collect();
        relations.insert(
            col.id.clone(),
            json!({
                "rows": list.iter().map(|r| json!({ "id": r.id, "title": r.title })).collect::<Vec<_>>(),
                "columns": target_cols.iter().map(|c| json!({ "id": c.id, "name": c.name })).collect::<Vec<_>>(),
            }),
        );
        related.insert(col.id.as_str(), list);
    }

    for row in rows.iter_mut() {
        let mut cells = row.cells.as_object().cloned().unwrap_or_default();
        // In column order, so a formula can use the rollups and formulas before it.
        for col in cols {
            let value = match col.col_type {
                PageDatabaseColumnType::Rollup => {
                    let source = &col.computed;
                    let Some(relation) = source.relation_column_id.as_deref() else {
                        continue;
                    };
                    let Some(list) = related.get(relation) else {
                        continue;
                    };
                    let linked = cells
                        .get(relation)
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    let values: Vec<Value> = linked
                        .iter()
                        .filter_map(Value::as_u64)
                        .filter_map(|id| list.iter().find(|r| r.id == id))
                        .map(|r| {
                            source
                                .target_column_id
                                .as_deref()
                                .and_then(|column| r.cells.get(column))
                                .cloned()
                                .unwrap_or(Value::Null)
                        })
                        .collect();
                    database_formula::aggregate(source.aggregate.as_deref().unwrap_or("count"), &values)
                }
                PageDatabaseColumnType::Formula => {
                    let lookup = |name: &str| {
                        cols.iter()
                            .find(|c| c.name.eq_ignore_ascii_case(name))
                            .and_then(|c| cells.get(&c.id))
                            .cloned()
                            .unwrap_or(Value::Null)
                    };
                    database_formula::evaluate(col.computed.expression.as_deref().unwrap_or(""), &lookup)
                        .unwrap_or(Value::Null)
                }
                _ => continue,
            };
            cells.insert(col.id.clone(), value);
        }
        row.cells = Value::Object(cells);
    }

    Ok(relations)
}

/// A relation may only point at a database of this organization that its author can read.
async fn ensure_linkable(user: &User, organization_id: u64, cols: &[ColumnDef]) -> laravel::Result<()> {
    for target_id in cols.iter().filter_map(|c| c.computed.database_id) {
        let allowed = match PageDatabase::find(target_id).await? {
            Some(target) => {
                target.organization_id == organization_id
                    && PageDatabasePolicy::view(user, &target).await? == Access::allow()
            }
            None => false,
        };
        if !allowed {
            invalid!(columns_schema => "That database cannot be linked.");
        }
    }
    Ok(())
}

fn parse_columns_from_value(raw: &Value) -> Vec<ColumnDef> {
    raw.as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|item| serde_json::from_value::<ColumnDef>(item.clone()).ok())
                .collect()
        })
        .unwrap_or_default()
}

fn validate_cells(raw: &Value, cols: &[ColumnDef], existing: Option<&Value>) -> laravel::Result<Value> {
    let Some(obj) = raw.as_object() else {
        invalid!(cells => "Row cells must be a JSON object.");
    };

    let col_map: HashMap<&str, &ColumnDef> = cols.iter().map(|c| (c.id.as_str(), c)).collect();
    let mut out = existing.and_then(Value::as_object).cloned().unwrap_or_default();

    for (key, val) in obj {
        let Some(col) = col_map.get(key.as_str()) else {
            continue;
        };
        if val.is_null() {
            out.remove(key);
            continue;
        }
        let clean = validate_cell_value(col, val)?;
        if clean.is_null() {
            out.remove(key);
        } else {
            out.insert(key.clone(), clean);
        }
    }

    Ok(Value::Object(out))
}

async fn validate_person_cell_members(
    organization_id: u64,
    cols: &[ColumnDef],
    cells: &Value,
    updated_keys: Option<&serde_json::Map<String, Value>>,
) -> laravel::Result<()> {
    let person_cols: HashSet<&str> = cols
        .iter()
        .filter(|c| c.col_type == PageDatabaseColumnType::Person)
        .map(|c| c.id.as_str())
        .collect();
    if person_cols.is_empty() {
        return Ok(());
    }
    let Some(obj) = cells.as_object() else {
        return Ok(());
    };

    let mut user_ids = HashSet::new();
    for (k, v) in obj {
        if let Some(patch_obj) = updated_keys
            && !patch_obj.contains_key(k.as_str())
        {
            continue;
        }
        if person_cols.contains(k.as_str())
            && let Some(uid) = v.as_u64()
        {
            user_ids.insert(uid);
        }
    }
    if user_ids.is_empty() {
        return Ok(());
    }

    let id_vec: Vec<u64> = user_ids.iter().copied().collect();
    let valid_ids: HashSet<u64> = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(organization_id) & OrganizationMember::user_id.is_in(&id_vec))
        .pluck(OrganizationMember::user_id)
        .await?
        .into_iter()
        .collect();
    for uid in user_ids {
        if !valid_ids.contains(&uid) {
            invalid!(cells => format!("User {uid} is not a member of this organization."));
        }
    }
    Ok(())
}

fn validate_cell_value(col: &ColumnDef, val: &Value) -> laravel::Result<Value> {
    match col.col_type {
        PageDatabaseColumnType::Text => {
            let Some(s) = val.as_str() else {
                invalid!(cells => format!("Column '{}' expects a string value.", col.name));
            };
            Ok(Value::String(s.trim().chars().take(2000).collect()))
        }
        PageDatabaseColumnType::Number => {
            let num = val
                .as_f64()
                .or_else(|| val.as_str().and_then(|s| s.trim().parse::<f64>().ok()));
            let Some(n) = num.filter(|n| n.is_finite()) else {
                invalid!(cells => format!("Column '{}' expects a valid number.", col.name));
            };
            Ok(json!(n))
        }
        PageDatabaseColumnType::Checkbox => {
            let Some(b) = val.as_bool() else {
                invalid!(cells => format!("Column '{}' expects a boolean.", col.name));
            };
            Ok(Value::Bool(b))
        }
        PageDatabaseColumnType::Date => {
            let Some(s) = val.as_str().map(str::trim) else {
                invalid!(cells => format!("Column '{}' expects an ISO date (YYYY-MM-DD).", col.name));
            };
            if s.is_empty() {
                return Ok(Value::Null);
            }
            if !is_valid_iso_date(s) {
                invalid!(cells => format!("Column '{}' expects an ISO date (YYYY-MM-DD).", col.name));
            }
            Ok(Value::String(s.to_owned()))
        }
        PageDatabaseColumnType::Select | PageDatabaseColumnType::Status => {
            let Some(s) = val.as_str().map(str::trim) else {
                invalid!(cells => format!("Column '{}' expects a string option.", col.name));
            };
            if s.is_empty() {
                return Ok(Value::Null);
            }
            let clean: String = s.chars().take(64).collect();
            if !col.options.is_empty() && !col.options.iter().any(|opt| opt == &clean) {
                invalid!(cells => format!("Invalid option '{}' for column '{}'.", clean, col.name));
            }
            Ok(Value::String(clean))
        }
        PageDatabaseColumnType::Person => {
            let uid = val
                .as_u64()
                .or_else(|| val.get("id").and_then(Value::as_u64))
                .or_else(|| val.as_str().and_then(|s| s.trim().parse::<u64>().ok()));
            let Some(id) = uid.filter(|&id| id > 0) else {
                invalid!(cells => format!("Column '{}' expects a valid user ID.", col.name));
            };
            Ok(json!(id))
        }
        PageDatabaseColumnType::IssueLink => {
            let raw_key = val
                .as_str()
                .or_else(|| val.get("key").and_then(Value::as_str))
                .map(|s| s.trim().to_ascii_uppercase())
                .unwrap_or_default();
            if raw_key.is_empty() {
                return Ok(Value::Null);
            }
            if !is_valid_issue_key(&raw_key) {
                invalid!(cells => format!("Column '{}' expects a valid issue key (e.g. ENG-12).", col.name));
            }
            Ok(Value::String(raw_key))
        }
        PageDatabaseColumnType::Relation => {
            let Some(items) = val.as_array() else {
                invalid!(cells => format!("Column '{}' expects a list of rows.", col.name));
            };
            let ids: Vec<u64> = items.iter().filter_map(Value::as_u64).take(50).collect();
            Ok(if ids.is_empty() { Value::Null } else { json!(ids) })
        }
        // Worked out when read; whatever a client sends is not stored.
        PageDatabaseColumnType::Rollup | PageDatabaseColumnType::Formula => Ok(Value::Null),
    }
}

fn is_valid_iso_date(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let Ok(year) = raw[0..4].parse::<u32>() else {
        return false;
    };
    let Ok(month) = raw[5..7].parse::<u32>() else {
        return false;
    };
    let Ok(day) = raw[8..10].parse::<u32>() else {
        return false;
    };
    (1900..=2200).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day)
}

fn is_valid_issue_key(key: &str) -> bool {
    let Some((prefix, num)) = key.split_once('-') else {
        return false;
    };
    (2..=10).contains(&prefix.len())
        && prefix.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        && !num.is_empty()
        && num.len() <= 10
        && num.chars().all(|c| c.is_ascii_digit())
}

fn sanitize_group_by(raw: Option<&str>, col_ids: &HashSet<&str>) -> laravel::Result<Option<String>> {
    let Some(val) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if !col_ids.contains(val) {
        invalid!(group_by_column_id => "Selected group-by column does not exist in this database.");
    }
    Ok(Some(val.to_owned()))
}

fn sanitize_filters(raw: &Value, col_ids: &HashSet<&str>) -> laravel::Result<Value> {
    let Some(arr) = raw.as_array() else {
        invalid!(filters => "View filters must be an array.");
    };
    let mut out = Vec::new();
    for item in arr.iter().take(MAX_FILTERS) {
        let Some(obj) = item.as_object() else {
            invalid!(filters => "Each filter must be an object.");
        };
        let col_id = obj.get("column_id").and_then(Value::as_str).unwrap_or("").trim();
        if !col_ids.contains(col_id) {
            continue;
        }
        let op = match obj.get("op").and_then(Value::as_str).map(str::trim) {
            Some(op @ ("eq" | "neq" | "contains" | "not_contains" | "gt" | "lt" | "is_empty" | "is_not_empty")) => {
                op.to_owned()
            }
            _ => "eq".to_owned(),
        };
        let value = obj.get("value").cloned().unwrap_or(Value::Null);
        out.push(ViewFilter {
            column_id: col_id.to_owned(),
            op,
            value,
        });
    }
    Ok(serde_json::to_value(out).unwrap_or_else(|_| json!([])))
}

fn sanitize_sorts(raw: &Value, col_ids: &HashSet<&str>) -> laravel::Result<Value> {
    let Some(arr) = raw.as_array() else {
        invalid!(sorts => "View sorts must be an array.");
    };
    let mut out = Vec::new();
    for item in arr.iter().take(MAX_SORTS) {
        let Some(obj) = item.as_object() else {
            invalid!(sorts => "Each sort rule must be an object.");
        };
        let col_id = obj.get("column_id").and_then(Value::as_str).unwrap_or("").trim();
        if !col_ids.contains(col_id) {
            continue;
        }
        let direction = match obj.get("direction").and_then(Value::as_str).map(str::trim) {
            Some("desc") => "desc".to_owned(),
            _ => "asc".to_owned(),
        };
        out.push(ViewSort {
            column_id: col_id.to_owned(),
            direction,
        });
    }
    Ok(serde_json::to_value(out).unwrap_or_else(|_| json!([])))
}

fn sanitize_visible_columns(raw: &Value, col_ids: &HashSet<&str>) -> laravel::Result<Value> {
    let Some(arr) = raw.as_array() else {
        invalid!(visible_column_ids => "Visible column IDs must be an array.");
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in arr {
        if let Some(id) = item.as_str().map(str::trim)
            && col_ids.contains(id)
            && seen.insert(id.to_owned())
        {
            out.push(id.to_owned());
        }
    }
    Ok(json!(out))
}

fn sanitize_calculations(raw: &Value, col_ids: &HashSet<&str>) -> laravel::Result<Value> {
    let Some(chosen) = raw.as_object() else {
        invalid!(calculations => "Calculations must be an object of column IDs.");
    };
    let mut out = serde_json::Map::new();
    for (id, kind) in chosen {
        if !kind.as_str().is_some_and(|k| CALCULATIONS.contains(&k)) {
            invalid!(calculations => "Unknown calculation.");
        }
        if col_ids.contains(id.as_str()) {
            out.insert(id.clone(), kind.clone());
        }
    }
    Ok(Value::Object(out))
}

fn apply_view_filters_and_sorts(
    rows: &[PageDatabaseEntry],
    cols: &[ColumnDef],
    view: &PageDatabaseView,
) -> Vec<PageDatabaseEntry> {
    let filters: Vec<ViewFilter> = serde_json::from_value(view.filters.clone()).unwrap_or_default();
    let sorts: Vec<ViewSort> = serde_json::from_value(view.sorts.clone()).unwrap_or_default();
    let col_map: HashMap<&str, &ColumnDef> = cols.iter().map(|c| (c.id.as_str(), c)).collect();

    let mut filtered: Vec<PageDatabaseEntry> = rows
        .iter()
        .filter(|row| row_matches_filters(row, &filters, &col_map))
        .cloned()
        .collect();

    if !sorts.is_empty() {
        filtered.sort_by(|a, b| {
            for sort in &sorts {
                let va = a.cells.get(&sort.column_id);
                let vb = b.cells.get(&sort.column_id);
                let col_type = col_map.get(sort.column_id.as_str()).map(|c| c.col_type);
                let ord = compare_cell_values(va, vb, col_type);
                if ord != Ordering::Equal {
                    return if sort.direction == "desc" { ord.reverse() } else { ord };
                }
            }
            a.sort_order.cmp(&b.sort_order).then_with(|| a.id.cmp(&b.id))
        });
    }

    filtered
}

fn row_matches_filters(row: &PageDatabaseEntry, filters: &[ViewFilter], col_map: &HashMap<&str, &ColumnDef>) -> bool {
    for f in filters {
        let Some(col) = col_map.get(f.column_id.as_str()) else {
            continue;
        };
        let col_type = Some(col.col_type);
        let cell = row.cells.get(&f.column_id);
        let is_empty = match cell {
            None | Some(Value::Null) => true,
            Some(Value::String(s)) => s.trim().is_empty(),
            _ => false,
        };
        let matched = match f.op.as_str() {
            "is_empty" => is_empty,
            "is_not_empty" => !is_empty,
            "eq" => values_equal(cell, Some(&f.value)),
            "neq" => !values_equal(cell, Some(&f.value)),
            "contains" => value_as_lower_text(cell).contains(&value_as_lower_text(Some(&f.value))),
            "not_contains" => !value_as_lower_text(cell).contains(&value_as_lower_text(Some(&f.value))),
            "gt" => compare_cell_values(cell, Some(&f.value), col_type) == Ordering::Greater,
            "lt" => compare_cell_values(cell, Some(&f.value), col_type) == Ordering::Less,
            _ => true,
        };
        if !matched {
            return false;
        }
    }
    true
}

fn values_equal(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (None | Some(Value::Null), None | Some(Value::Null)) => true,
        (Some(Value::Bool(x)), Some(Value::Bool(y))) => x == y,
        (Some(Value::Number(x)), Some(Value::Number(y))) => x.as_f64() == y.as_f64(),
        _ => value_as_lower_text(a) == value_as_lower_text(b),
    }
}

fn value_as_lower_text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.trim().to_ascii_lowercase(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(other) => other.to_string().to_ascii_lowercase(),
    }
}

fn value_as_f64(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
        .filter(|n| n.is_finite())
}

fn compare_cell_values(a: Option<&Value>, b: Option<&Value>, col_type: Option<PageDatabaseColumnType>) -> Ordering {
    match (a, b) {
        (None | Some(Value::Null), None | Some(Value::Null)) => Ordering::Equal,
        (None | Some(Value::Null), _) => Ordering::Greater,
        (_, None | Some(Value::Null)) => Ordering::Less,
        (Some(va), Some(vb)) => {
            if (col_type == Some(PageDatabaseColumnType::Number) || (va.is_number() && vb.is_number()))
                && let (Some(na), Some(nb)) = (value_as_f64(va), value_as_f64(vb))
            {
                return na.partial_cmp(&nb).unwrap_or(Ordering::Equal);
            }
            if let (Some(ba), Some(bb)) = (va.as_bool(), vb.as_bool()) {
                return ba.cmp(&bb);
            }
            value_as_lower_text(Some(va)).cmp(&value_as_lower_text(Some(vb)))
        }
    }
}

async fn resolve_row_issue_previews(
    user: &User,
    organization_id: u64,
    rows: &[PageDatabaseEntry],
) -> laravel::Result<HashMap<String, Value>> {
    let mut keys = Vec::new();
    let mut seen = HashSet::new();
    for row in rows {
        if let Some(obj) = row.cells.as_object() {
            for val in obj.values() {
                if let Some(raw_key) = val.as_str().map(|s| s.trim().to_ascii_uppercase())
                    && is_valid_issue_key(&raw_key)
                    && seen.insert(raw_key.clone())
                {
                    keys.push(raw_key);
                }
            }
        }
    }
    if keys.is_empty() {
        return Ok(HashMap::new());
    }

    let resolved = docs::resolve_issue_refs(organization_id, &keys).await?;
    let mut previews = HashMap::new();
    for key in keys {
        let preview = match resolved.get(&key) {
            Some(issue) => crate::host::current().issue_preview(user, issue.id).await?,
            None => None,
        };
        previews.insert(
            key.clone(),
            preview.unwrap_or_else(|| json!({ "key": key, "restricted": true })),
        );
    }
    Ok(previews)
}

async fn resolve_row_person_users(
    viewer: &User,
    organization_id: u64,
    cols: &[ColumnDef],
    rows: &[PageDatabaseEntry],
    view: &PageDatabaseView,
) -> laravel::Result<HashMap<u64, Value>> {
    let person_cols: HashSet<&str> = cols
        .iter()
        .filter(|c| c.col_type == PageDatabaseColumnType::Person)
        .map(|c| c.id.as_str())
        .collect();
    if person_cols.is_empty() {
        return Ok(HashMap::new());
    }

    let mut user_ids = HashSet::new();
    for row in rows {
        if let Some(obj) = row.cells.as_object() {
            for (k, v) in obj {
                if person_cols.contains(k.as_str())
                    && let Some(uid) = v.as_u64()
                {
                    user_ids.insert(uid);
                }
            }
        }
    }
    // People named by the view's filters, who may be on none of the rows it shows.
    let filters: Vec<ViewFilter> = serde_json::from_value(view.filters.clone()).unwrap_or_default();
    user_ids.extend(
        filters
            .iter()
            .filter(|f| person_cols.contains(f.column_id.as_str()))
            .filter_map(|f| f.value.as_u64()),
    );
    if user_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let id_vec: Vec<u64> = user_ids.into_iter().collect();
    let org_member_ids: HashSet<u64> = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(organization_id) & OrganizationMember::user_id.is_in(&id_vec))
        .pluck(OrganizationMember::user_id)
        .await?
        .into_iter()
        .collect();
    if org_member_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let is_guest = PagePolicy::membership(viewer, organization_id)
        .await?
        .is_some_and(|m| m.role.is_guest());

    let valid_ids: Vec<u64> = org_member_ids.into_iter().collect();
    let users = User::find_many(valid_ids).await?;
    let mut map = HashMap::with_capacity(users.len());
    for u in users {
        let mut summary = json!(u.to_summary());
        if is_guest && let Some(obj) = summary.as_object_mut() {
            obj.insert("email".to_owned(), Value::Null);
        }
        map.insert(u.id, summary);
    }
    Ok(map)
}

async fn build_database_show_payload(
    user: &User,
    db: &PageDatabase,
    views: &[PageDatabaseView],
    active_view: &PageDatabaseView,
    rows: &[PageDatabaseEntry],
) -> laravel::Result<Value> {
    let cols = parse_columns_from_value(&db.columns_schema);
    let can_edit = PageDatabasePolicy::update(user, db).await? == Access::allow();
    let issue_previews = resolve_row_issue_previews(user, db.organization_id, rows).await?;
    let person_users = resolve_row_person_users(user, db.organization_id, &cols, rows, active_view).await?;

    Ok(json!({
        "database": shown_database_dto(db).await?,
        "view": view_dto(active_view),
        "views": views.iter().map(view_dto).collect::<Vec<_>>(),
        "rows": rows.iter().map(row_dto).collect::<Vec<_>>(),
        "issue_previews": issue_previews,
        "person_users": person_users,
        "can_edit": can_edit,
    }))
}

fn derive_row_page_title(explicit: Option<&str>, cells: &Value, cols: &[ColumnDef]) -> String {
    if let Some(t) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        return docs::normalize_title(t);
    }
    if let Some(obj) = cells.as_object() {
        for col in cols {
            if col.col_type == PageDatabaseColumnType::Text
                && let Some(s) = obj.get(&col.id).and_then(Value::as_str).map(str::trim)
                && !s.is_empty()
            {
                return docs::normalize_title(s);
            }
        }
        if let Some(s) = obj.get("title").and_then(Value::as_str).map(str::trim)
            && !s.is_empty()
        {
            return docs::normalize_title(s);
        }
    }
    "Untitled Row".to_owned()
}

/// A database that is a page of its own goes by the page's title, which is the one people edit.
async fn shown_database_dto(db: &PageDatabase) -> laravel::Result<Value> {
    let page = match db.source_page_id {
        Some(id) => Page::find(id).await?,
        None => None,
    };
    let mut dto = database_summary_dto(db);
    let page = page.filter(|page| page.content_type == PageContentType::Database);
    dto["is_page"] = json!(page.is_some());
    let space = PageSpace::find(db.space_id).await?.or_abort(404)?;
    dto["project_key"] = json!(docs_spaces::shown_key(&space).await?);
    if let Some(page) = page {
        dto["title"] = json!(page.title);
    }
    Ok(dto)
}

fn database_summary_dto(db: &PageDatabase) -> Value {
    json!({
        "id": db.id,
        "organization_id": db.organization_id,
        "space_id": db.space_id,
        "source_page_id": db.source_page_id,
        "title": db.title,
        "description": db.description,
        "columns_schema": db.columns_schema,
        "created_by_id": db.created_by_id,
        "updated_by_id": db.updated_by_id,
        "created_at": db.created_at,
        "updated_at": db.updated_at,
    })
}

fn view_dto(view: &PageDatabaseView) -> Value {
    json!({
        "id": view.id,
        "database_id": view.database_id,
        "page_id": view.page_id,
        "name": view.name,
        "layout": view.layout,
        "group_by_column_id": view.group_by_column_id,
        "filters": view.filters,
        "sorts": view.sorts,
        "visible_column_ids": view.visible_column_ids,
        "calculations": view.calculations,
        "frozen_column_id": view.frozen_column_id,
        "created_at": view.created_at,
        "updated_at": view.updated_at,
    })
}

fn row_dto(row: &PageDatabaseEntry) -> Value {
    json!({
        "id": row.id,
        "database_id": row.database_id,
        "sort_order": row.sort_order,
        "cells": row.cells,
        "linked_page_id": row.linked_page_id,
        "created_at": row.created_at,
        "updated_at": row.updated_at,
    })
}
