use std::collections::HashSet;

use laravel::db;
use laravel::http::{Created, Response};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde::Serialize;
use serde_json::{Value, json};

use crate::models::{Project, ProjectPolicy, TableView, TableViewPolicy, User};

#[derive(Clone, Debug, Serialize)]
pub struct TableViewDto {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub created_by: u64,
    pub name: String,
    pub is_default: bool,
    pub is_shared: bool,
    pub columns_config: Value,
    pub formula_columns: Value,
    pub rollup_columns: Value,
    pub group_by: Option<String>,
    pub sort_config: Value,
    pub conditional_rules: Value,
    pub filters_config: Value,
    pub can_edit: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreTableViewInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[serde(default)]
    pub is_default: bool,
    #[serde(default = "default_true")]
    pub is_shared: bool,
    #[serde(default = "empty_array")]
    pub columns_config: Value,
    #[serde(default = "empty_array")]
    pub formula_columns: Value,
    #[serde(default = "empty_array")]
    pub rollup_columns: Value,
    #[validate(max_length(64))]
    pub group_by: Option<String>,
    #[serde(default = "empty_array")]
    pub sort_config: Value,
    #[serde(default = "empty_array")]
    pub conditional_rules: Value,
    #[serde(default = "empty_object")]
    pub filters_config: Value,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateTableViewInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    pub is_default: Sometimes<bool>,
    pub is_shared: Sometimes<bool>,
    pub columns_config: Sometimes<Value>,
    pub formula_columns: Sometimes<Value>,
    pub rollup_columns: Sometimes<Value>,
    #[validate(max_length(64))]
    pub group_by: Sometimes<Option<String>>,
    pub sort_config: Sometimes<Value>,
    pub conditional_rules: Sometimes<Value>,
    pub filters_config: Sometimes<Value>,
}

fn default_true() -> bool {
    true
}

fn empty_array() -> Value {
    json!([])
}

fn empty_object() -> Value {
    json!({})
}

const VALID_FORMULA_FORMATS: &[&str] = &["number", "percent", "currency", "text", "boolean", "date"];
const VALID_ROLLUP_AGGREGATIONS: &[&str] = &["sum", "avg", "min", "max", "count", "percent_done"];
const VALID_ROLLUP_SCOPES: &[&str] = &["direct", "subtree"];
const VALID_CONDITIONAL_OPERATORS: &[&str] = &[
    "eq",
    "neq",
    "contains",
    "gt",
    "gte",
    "lt",
    "lte",
    "between",
    "is_empty",
    "is_not_empty",
    "is_overdue",
];
const VALID_CONDITIONAL_TARGETS: &[&str] = &["row", "cell"];
const VALID_CONDITIONAL_TONES: &[&str] = &["danger", "warning", "success", "info", "purple", "neutral"];

fn validate_columns_config(val: &Value) -> laravel::Result<()> {
    let Some(arr) = val.as_array() else {
        invalid!(columns_config => "columns_config must be a JSON array.");
    };
    for item in arr {
        let Some(obj) = item.as_object() else {
            invalid!(columns_config => "Each column entry must be an object.");
        };
        let key = obj.get("key").and_then(Value::as_str).map(str::trim).unwrap_or("");
        if key.is_empty() || key.len() > 80 {
            invalid!(columns_config => "Each column entry must have a valid key.");
        }
    }
    Ok(())
}

fn validate_formula_columns(val: &Value) -> laravel::Result<()> {
    let Some(arr) = val.as_array() else {
        invalid!(formula_columns => "formula_columns must be a JSON array.");
    };
    let mut keys = HashSet::new();
    for item in arr {
        let Some(obj) = item.as_object() else {
            invalid!(formula_columns => "Each formula column must be an object.");
        };
        let key = obj.get("key").and_then(Value::as_str).map(str::trim).unwrap_or("");
        let name = obj.get("name").and_then(Value::as_str).map(str::trim).unwrap_or("");
        let expr = obj.get("expression").and_then(Value::as_str).unwrap_or("");
        if key.is_empty() || key.len() > 64 {
            invalid!(formula_columns => "Formula column key is required and must be at most 64 characters.");
        }
        if !keys.insert(key.to_owned()) {
            invalid!(formula_columns => format!("Duplicate formula column key '{key}'."));
        }
        if name.is_empty() || name.len() > 120 {
            invalid!(formula_columns => "Formula column name is required and must be at most 120 characters.");
        }
        if expr.trim().is_empty() || expr.chars().count() > 500 {
            invalid!(formula_columns => "Formula expression must be between 1 and 500 characters.");
        }
        if let Some(fmt) = obj.get("format").and_then(Value::as_str)
            && !VALID_FORMULA_FORMATS.contains(&fmt)
        {
            invalid!(formula_columns => format!("Invalid formula format '{fmt}'."));
        }
    }
    Ok(())
}

fn validate_rollup_columns(val: &Value) -> laravel::Result<()> {
    let Some(arr) = val.as_array() else {
        invalid!(rollup_columns => "rollup_columns must be a JSON array.");
    };
    let mut keys = HashSet::new();
    for item in arr {
        let Some(obj) = item.as_object() else {
            invalid!(rollup_columns => "Each roll-up column must be an object.");
        };
        let key = obj.get("key").and_then(Value::as_str).map(str::trim).unwrap_or("");
        let name = obj.get("name").and_then(Value::as_str).map(str::trim).unwrap_or("");
        let source_field = obj
            .get("source_field")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let aggregation = obj.get("aggregation").and_then(Value::as_str).unwrap_or("");
        if key.is_empty() || key.len() > 64 {
            invalid!(rollup_columns => "Roll-up column key is required and must be at most 64 characters.");
        }
        if !keys.insert(key.to_owned()) {
            invalid!(rollup_columns => format!("Duplicate roll-up column key '{key}'."));
        }
        if name.is_empty() || name.len() > 120 {
            invalid!(rollup_columns => "Roll-up column name is required and must be at most 120 characters.");
        }
        if source_field.is_empty() || source_field.len() > 64 {
            invalid!(rollup_columns => "Roll-up source_field is required.");
        }
        if !VALID_ROLLUP_AGGREGATIONS.contains(&aggregation) {
            invalid!(rollup_columns => format!("Invalid roll-up aggregation '{aggregation}'."));
        }
        if let Some(scope) = obj.get("scope").and_then(Value::as_str)
            && !VALID_ROLLUP_SCOPES.contains(&scope)
        {
            invalid!(rollup_columns => format!("Invalid roll-up scope '{scope}'."));
        }
        if let Some(fmt) = obj.get("format").and_then(Value::as_str)
            && !VALID_FORMULA_FORMATS.contains(&fmt)
        {
            invalid!(rollup_columns => format!("Invalid roll-up format '{fmt}'."));
        }
    }
    Ok(())
}

fn validate_conditional_rules(val: &Value) -> laravel::Result<()> {
    let Some(arr) = val.as_array() else {
        invalid!(conditional_rules => "conditional_rules must be a JSON array.");
    };
    for item in arr {
        let Some(obj) = item.as_object() else {
            invalid!(conditional_rules => "Each conditional formatting rule must be an object.");
        };
        let field = obj.get("field").and_then(Value::as_str).map(str::trim).unwrap_or("");
        let operator = obj.get("operator").and_then(Value::as_str).unwrap_or("");
        if field.is_empty() || field.len() > 80 {
            invalid!(conditional_rules => "Conditional rule field is required.");
        }
        if !VALID_CONDITIONAL_OPERATORS.contains(&operator) {
            invalid!(conditional_rules => format!("Invalid conditional formatting operator '{operator}'."));
        }
        if let Some(target) = obj.get("target").and_then(Value::as_str)
            && !VALID_CONDITIONAL_TARGETS.contains(&target)
        {
            invalid!(conditional_rules => format!("Invalid conditional formatting target '{target}'."));
        }
        if let Some(tone) = obj.get("tone").and_then(Value::as_str)
            && !VALID_CONDITIONAL_TONES.contains(&tone)
        {
            invalid!(conditional_rules => format!("Invalid conditional formatting tone '{tone}'."));
        }
    }
    Ok(())
}

fn validate_sort_config(val: &Value) -> laravel::Result<()> {
    let Some(arr) = val.as_array() else {
        invalid!(sort_config => "sort_config must be a JSON array.");
    };
    for item in arr {
        let Some(obj) = item.as_object() else {
            invalid!(sort_config => "Each sort item must be an object.");
        };
        let id = obj.get("id").and_then(Value::as_str).map(str::trim).unwrap_or("");
        if id.is_empty() {
            invalid!(sort_config => "Sort item id is required.");
        }
    }
    Ok(())
}

fn validate_filters_config(val: &Value) -> laravel::Result<()> {
    if !val.is_object() {
        invalid!(filters_config => "filters_config must be a JSON object.");
    }
    Ok(())
}

pub fn to_dto(view: TableView, can_edit: bool) -> TableViewDto {
    TableViewDto {
        id: view.id,
        organization_id: view.organization_id,
        project_id: view.project_id,
        created_by: view.created_by,
        name: view.name,
        is_default: view.is_default,
        is_shared: view.is_shared,
        columns_config: view.columns_config,
        formula_columns: view.formula_columns,
        rollup_columns: view.rollup_columns,
        group_by: view.group_by,
        sort_config: view.sort_config,
        conditional_rules: view.conditional_rules,
        filters_config: view.filters_config,
        can_edit,
        created_at: view.created_at,
        updated_at: view.updated_at,
    }
}

pub async fn list_visible_for_project(user: &User, project: &Project) -> laravel::Result<Vec<TableViewDto>> {
    let views = TableView::query()
        .filter(TableView::project_id.eq(project.id) & TableView::organization_id.eq(project.organization_id))
        .order_by(TableView::is_default.desc())
        .order_by(TableView::id.asc())
        .get()
        .await?;

    let is_project_admin = user.can(ProjectPolicy::administer, project).await?;
    let mut dtos = Vec::with_capacity(views.len());
    for view in views {
        if !view.is_shared && view.created_by != user.id {
            continue;
        }
        let can_edit = view.created_by == user.id || is_project_admin;
        dtos.push(to_dto(view, can_edit));
    }
    Ok(dtos)
}

async fn clear_other_defaults(project_id: u64, keep_id: Option<u64>) -> laravel::Result<()> {
    let pid = project_id as i64;
    let now = laravel::now();
    if let Some(kid) = keep_id {
        let kid_i64 = kid as i64;
        db::query!(
            "UPDATE table_views SET is_default = false, updated_at = {now} WHERE project_id = {pid} AND id <> {kid_i64} AND is_default = true"
        )
        .update()
        .await?;
    } else {
        db::query!(
            "UPDATE table_views SET is_default = false, updated_at = {now} WHERE project_id = {pid} AND is_default = true"
        )
        .update()
        .await?;
    }
    Ok(())
}

pub async fn index(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let views = list_visible_for_project(&user, &project).await?;
    Ok(Json(views).into_response())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreTableViewInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let (form, request) = input.into_parts();

    if form.is_default {
        user.authorize(ProjectPolicy::administer, &project).await?;
    }

    let name = form.name.trim();
    if name.is_empty() {
        invalid!(name => "Table view name is required.");
    }

    validate_columns_config(&form.columns_config)?;
    validate_formula_columns(&form.formula_columns)?;
    validate_rollup_columns(&form.rollup_columns)?;
    validate_sort_config(&form.sort_config)?;
    validate_conditional_rules(&form.conditional_rules)?;
    validate_filters_config(&form.filters_config)?;

    let group_by = form.group_by.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let org_id = project.organization_id;
    let project_id = project.id;

    let created = db::transaction(async |_| {
        if form.is_default {
            clear_other_defaults(project_id, None).await?;
        }

        create!(TableView {
            organization_id: org_id,
            project_id,
            created_by: user.id,
            name,
            is_default: form.is_default,
            is_shared: form.is_shared,
            columns_config: form.columns_config,
            formula_columns: form.formula_columns,
            rollup_columns: form.rollup_columns,
            group_by,
            sort_config: form.sort_config,
            conditional_rules: form.conditional_rules,
            filters_config: form.filters_config,
        })
        .await
    })
    .await?;

    let dto = to_dto(created, true);
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(dto).into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut table_view: TableView,
    input: ValidRequest<UpdateTableViewInput>,
) -> laravel::Result<Response> {
    if table_view.project_id != project.id || table_view.organization_id != project.organization_id {
        return Err(laravel::abort(404));
    }
    user.authorize(TableViewPolicy::update, &table_view).await?;

    let (form, request) = input.into_parts();

    if let Sometimes::Present(next_default) = form.is_default
        && next_default != table_view.is_default
    {
        user.authorize(ProjectPolicy::administer, &project).await?;
    }

    if let Sometimes::Present(ref name) = form.name
        && name.trim().is_empty()
    {
        invalid!(name => "Table view name cannot be empty.");
    }
    if let Sometimes::Present(ref cols) = form.columns_config {
        validate_columns_config(cols)?;
    }
    if let Sometimes::Present(ref formulas) = form.formula_columns {
        validate_formula_columns(formulas)?;
    }
    if let Sometimes::Present(ref rollups) = form.rollup_columns {
        validate_rollup_columns(rollups)?;
    }
    if let Sometimes::Present(ref sort) = form.sort_config {
        validate_sort_config(sort)?;
    }
    if let Sometimes::Present(ref rules) = form.conditional_rules {
        validate_conditional_rules(rules)?;
    }
    if let Sometimes::Present(ref filters) = form.filters_config {
        validate_filters_config(filters)?;
    }

    let next_name = match form.name {
        Sometimes::Present(n) => n.trim().to_owned(),
        Sometimes::Missing => table_view.name.clone(),
    };
    let next_is_default = match form.is_default {
        Sometimes::Present(v) => v,
        Sometimes::Missing => table_view.is_default,
    };
    let next_is_shared = match form.is_shared {
        Sometimes::Present(v) => v,
        Sometimes::Missing => table_view.is_shared,
    };
    let next_columns = match form.columns_config {
        Sometimes::Present(v) => v,
        Sometimes::Missing => table_view.columns_config.clone(),
    };
    let next_formulas = match form.formula_columns {
        Sometimes::Present(v) => v,
        Sometimes::Missing => table_view.formula_columns.clone(),
    };
    let next_rollups = match form.rollup_columns {
        Sometimes::Present(v) => v,
        Sometimes::Missing => table_view.rollup_columns.clone(),
    };
    let next_group_by = match form.group_by {
        Sometimes::Present(v) => v.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned),
        Sometimes::Missing => table_view.group_by.clone(),
    };
    let next_sort = match form.sort_config {
        Sometimes::Present(v) => v,
        Sometimes::Missing => table_view.sort_config.clone(),
    };
    let next_rules = match form.conditional_rules {
        Sometimes::Present(v) => v,
        Sometimes::Missing => table_view.conditional_rules.clone(),
    };
    let next_filters = match form.filters_config {
        Sometimes::Present(v) => v,
        Sometimes::Missing => table_view.filters_config.clone(),
    };

    let view_id = table_view.id;
    let project_id = project.id;

    db::transaction(async |_| {
        if next_is_default {
            clear_other_defaults(project_id, Some(view_id)).await?;
        }
        update!(table_view {
            name: &next_name,
            is_default: next_is_default,
            is_shared: next_is_shared,
            columns_config: next_columns,
            formula_columns: next_formulas,
            rollup_columns: next_rollups,
            group_by: next_group_by,
            sort_config: next_sort,
            conditional_rules: next_rules,
            filters_config: next_filters,
        })
        .await?;
        Ok::<(), laravel::Error>(())
    })
    .await?;

    let dto = to_dto(table_view, true);
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(dto).into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    table_view: TableView,
    request: Request,
) -> laravel::Result<Response> {
    if table_view.project_id != project.id || table_view.organization_id != project.organization_id {
        return Err(laravel::abort(404));
    }
    user.authorize(TableViewPolicy::delete, &table_view).await?;

    table_view.delete().await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    Ok(Redirect::back().into_response())
}
