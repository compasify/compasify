use std::collections::HashSet;

use laravel::db;
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{ValidRequest, invalid};
use serde_json::{Value, json};

use crate::models::{Project, ProjectPolicy, TableView, User};

#[laravel::input]
#[validate(authenticated)]
pub struct PreferencesInput {
    pub settings: Value,
    pub expected_revision: Option<u64>,
}

fn valid_filter(value: &Value) -> bool {
    value.as_object().is_some_and(|fields| {
        fields.iter().all(|(key, value)| match key.as_str() {
            "assigneeIds" | "epicIds" => valid_ids(value, true),
            "statusIds" | "typeIds" | "labelIds" | "priorityIds" => valid_ids(value, false),
            _ => false,
        })
    })
}

fn valid_ids(value: &Value, allow_none: bool) -> bool {
    value.as_array().is_some_and(|ids| {
        ids.len() <= 200
            && ids.iter().all(|id| {
                id.as_u64().is_some_and(|id| (1..=9_007_199_254_740_991).contains(&id)) || (allow_none && id == "none")
            })
    })
}

fn valid_board_filters(snapshot: &Value) -> bool {
    snapshot.as_object().is_some_and(|fields| fields.len() == 4)
        && valid_ids(&snapshot["quickFilterIds"], false)
        && snapshot["jql"].as_str().is_some_and(|text| text.len() <= 16_384)
        && snapshot["search"].as_str().is_some_and(|text| text.len() <= 2_000)
        && snapshot["filters"].as_object().is_some_and(|filters| {
            filters.len() == 13
                && filters.iter().all(|(key, value)| match key.as_str() {
                    "text" => value.as_str().is_some_and(|text| text.len() <= 2_000),
                    "assigneeIds" | "epicIds" | "parentIds" | "teamIds" => valid_ids(value, true),
                    "statusIds" | "typeIds" | "labelIds" | "priorityIds" => valid_ids(value, false),
                    "flagged" => matches!(value.as_str(), Some("any" | "flagged" | "unflagged")),
                    "blocked" => matches!(value.as_str(), Some("any" | "blocked" | "unblocked")),
                    "subtasks" => matches!(value.as_str(), Some("any" | "has_subtasks" | "is_subtask")),
                    "due" => matches!(value.as_str(), Some("any" | "overdue" | "due_soon" | "no_due_date")),
                    _ => false,
                })
        })
}

/// Request input arrives with empty strings turned into null, but an empty search or JQL is a
/// normal part of a board snapshot, which is stored and read back as text.
fn restore_empty_board_text(settings: &mut Value) {
    let Some(views) = settings.get_mut("viewSettings").and_then(Value::as_object_mut) else {
        return;
    };
    for view in views.values_mut() {
        for path in [
            "/boardFilters/jql",
            "/boardFilters/search",
            "/boardFilters/filters/text",
        ] {
            if let Some(text) = view.pointer_mut(path).filter(|text| text.is_null()) {
                *text = json!("");
            }
        }
    }
}

fn valid_pin_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn valid_version(value: &Value) -> bool {
    matches!(value.as_str(), Some("all" | "none"))
        || value
            .as_u64()
            .is_some_and(|id| (1..=9_007_199_254_740_991).contains(&id))
}

fn valid_pins(value: &Value) -> bool {
    let mut ids = HashSet::new();
    value.as_array().is_some_and(|pins| {
        pins.len() <= 12
            && pins.iter().all(|pin| {
                pin.as_object().is_some_and(|fields| fields.len() == 3)
                    && pin["id"].as_str().is_some_and(|id| valid_pin_id(id) && ids.insert(id))
                    && matches!(pin["kind"].as_str(), Some("board" | "calendar" | "timeline"))
                    && pin["name"]
                        .as_str()
                        .is_some_and(|name| !name.trim().is_empty() && name.chars().count() <= 80)
            })
    })
}

fn valid_view_settings(kind: &str, value: &Value) -> bool {
    value.as_object().is_some_and(|settings| {
        settings.iter().all(|(key, value)| match (kind, key.as_str()) {
            (_, "filters") => valid_filter(value),
            ("board", "groupBy") => matches!(
                value.as_str(),
                Some(
                    "none"
                        | "assignee"
                        | "epic"
                        | "stories"
                        | "query"
                        | "priority"
                        | "labels"
                        | "subtask"
                        | "team"
                        | "project"
                        | "issue_type"
                )
            ),
            ("board", "boardVersion") => valid_version(value),
            ("board", "boardFilters") => valid_board_filters(value),
            ("board", "cardLayout") => value.as_object().is_some_and(|fields| {
                fields.iter().all(|(key, value)| {
                    matches!(
                        key.as_str(),
                        "show_key"
                            | "show_epic"
                            | "show_labels"
                            | "show_due_date"
                            | "show_priority"
                            | "show_story_points"
                            | "show_assignee"
                            | "show_flagged"
                            | "show_development"
                            | "show_versions"
                    ) && value.is_boolean()
                })
            }),
            ("board", "collapsedColumns") => value.as_array().is_some_and(|columns| {
                columns.len() <= 200
                    && columns
                        .iter()
                        .all(|column| column.as_str().is_some_and(|name| name.chars().count() <= 255))
            }),
            ("board", "hideDoneDays") => value.is_null() || value.as_u64().is_some_and(|days| days <= 365),
            ("board", "columnMode") => matches!(value.as_str(), Some("fixed" | "flexible")),
            ("board", "scrollMode") => matches!(value.as_str(), Some("board" | "column")),
            ("board", "compactCards") => value.is_boolean(),
            ("calendar", "weekends" | "showKey" | "showSprints" | "showReleases") => value.is_boolean(),
            ("calendar", "calendarMode") => matches!(value.as_str(), Some("week" | "month")),
            ("calendar", "calendarColor") => matches!(value.as_str(), Some("status" | "priority" | "type")),
            ("timeline", "scale") => matches!(value.as_str(), Some("day" | "week" | "month" | "quarter")),
            ("timeline", "critical" | "computed" | "timelineDependencies" | "timelineWeekends") => value.is_boolean(),
            ("timeline", "timelineColor") => matches!(value.as_str(), Some("status" | "priority" | "type" | "epic")),
            ("timeline", "timelineColumns") => valid_widgets(
                value,
                &[
                    "status",
                    "assignee",
                    "start",
                    "end",
                    "startVar",
                    "finishVar",
                    "durationVar",
                ],
            ),
            ("timeline", "order") => {
                value.as_object().is_some_and(|fields| fields.len() == 2)
                    && matches!(
                        value["field"].as_str(),
                        Some(
                            "rank" | "key" | "summary" | "status" | "assignee" | "type" | "priority" | "start" | "end"
                        )
                    )
                    && value["descending"].is_boolean()
            }
            _ => false,
        })
    })
}

fn valid_widgets(value: &Value, allowed: &[&str]) -> bool {
    value.as_array().is_some_and(|widgets| {
        widgets.len() <= allowed.len()
            && widgets.iter().enumerate().all(|(index, widget)| {
                widget.as_str().is_some_and(|id| allowed.contains(&id)) && !widgets[..index].contains(widget)
            })
    })
}

// Resolve titles on every read: a shared list can be renamed, deleted or made private.
async fn visible_lists(user: &User, project: &Project, ids: &[u64]) -> laravel::Result<Vec<Value>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let views = TableView::query()
        .filter(
            TableView::project_id.eq(project.id)
                & TableView::organization_id.eq(project.organization_id)
                & TableView::id.is_in(ids.to_vec())
                & (TableView::created_by.eq(user.id) | TableView::is_shared.eq(true)),
        )
        .get()
        .await?;
    Ok(ids
        .iter()
        .filter_map(|id| views.iter().find(|view| view.id == *id))
        .map(|view| json!({"id":view.id,"name":view.name}))
        .collect())
}

pub async fn load(user: &User, project: &Project) -> laravel::Result<Value> {
    let uid = user.id as i64;
    let pid = project.id as i64;
    let settings = db::query!("SELECT settings FROM project_preferences WHERE project_id = {pid} AND user_id = {uid}")
        .scalar::<Value>()
        .await?
        .unwrap_or_else(|| json!({}));
    resolve_preferences(user, project, settings).await
}

async fn resolve_preferences(user: &User, project: &Project, mut settings: Value) -> laravel::Result<Value> {
    settings["_revision"] = json!(settings["_revision"].as_u64().unwrap_or(0));
    if let Some(values) = settings["pinnedLists"].as_array() {
        let ids: Vec<_> = values.iter().filter_map(Value::as_u64).collect();
        settings["pinnedLists"] = Value::Array(visible_lists(user, project, &ids).await?);
    }
    Ok(settings)
}

pub async fn show(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    Ok(Json(load(&user, &project).await?))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<PreferencesInput>,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let (form, _) = input.into_parts();
    let mut settings = form.settings;
    restore_empty_board_text(&mut settings);
    let replaces_pins = settings.get("pinnedViews").is_some() || settings.get("pinnedLists").is_some();
    if replaces_pins && form.expected_revision.is_none() {
        invalid!(expected_revision => "The current preferences revision is required to replace pins.");
    }
    let valid = settings.as_object().is_some_and(|entries| {
        !entries.is_empty()
            && entries.iter().all(|(key, v)| match key.as_str() {
                "issueMode" => matches!(v.as_str(), Some("sidebar" | "modal" | "page")),
                "weekends" | "showKey" | "showSprints" | "showReleases" => v.is_boolean(),
                "boardVersion" | "backlogVersion" => valid_version(v),
                "scale" => matches!(v.as_str(), Some("day" | "week" | "month" | "quarter")),
                "daysOff" => v.as_array().is_some_and(|dates| {
                    dates.len() <= 100
                        && dates.iter().enumerate().all(|(index, date)| {
                            date.as_str()
                                .is_some_and(|text| text.len() == 10 && text.parse::<Date>().is_ok())
                                && !dates[..index].contains(date)
                        })
                }),
                "filters" => valid_filter(v),
                "summaryWidgets" => valid_widgets(
                    v,
                    &[
                        "metrics", "weekly", "status", "priority", "type", "workload", "epics", "activity", "teams",
                    ],
                ),
                "reportWidgets" => valid_widgets(v, &["overview", "sprint", "weekly", "breakdown", "aging", "catalog"]),
                "pinnedLists" => v.as_array().is_some_and(|list| list.len() <= 12),
                "pinnedViews" => valid_pins(v),
                "viewSettings" => v.as_object().is_some_and(|entries| entries.len() == 1),
                _ => false,
            })
    });
    if !valid {
        invalid!(settings => "Invalid project preferences.");
    }
    if let Some(values) = settings["pinnedLists"].as_array() {
        let mut ids = Vec::new();
        for value in values {
            let Some(id) = value.as_u64().filter(|id| (1..=9_007_199_254_740_991).contains(id)) else {
                invalid!(settings => "Invalid list id.");
            };
            if ids.contains(&id) {
                invalid!(settings => "Duplicate list id.");
            }
            ids.push(id);
        }
        let lists = visible_lists(&user, &project, &ids).await?;
        if lists.len() != ids.len() {
            invalid!(settings => "List unavailable.");
        }
    }
    let uid = user.id as i64;
    let pid = project.id as i64;
    let saved = if replaces_pins || settings.get("viewSettings").is_some() {
        let expected_revision = if replaces_pins { form.expected_revision } else { None };
        save_view_settings(uid, pid, settings, expected_revision).await?
    } else {
        // Merge only the submitted keys so concurrent changes in other views survive.
        let patch = settings.to_string();
        db::query!(
            "INSERT INTO project_preferences (project_id, user_id, settings)
            VALUES ({pid}, {uid}, CAST({patch} AS jsonb) || jsonb_build_object('_revision', 1))
            ON CONFLICT (project_id, user_id) DO UPDATE SET settings = project_preferences.settings || EXCLUDED.settings
                || jsonb_build_object('_revision', COALESCE((project_preferences.settings->>'_revision')::bigint, 0) + 1)
            RETURNING settings"
        )
        .scalar::<Value>()
        .await?.or_abort(404)?
    };
    Ok(Json(resolve_preferences(&user, &project, saved).await?))
}

async fn save_view_settings(
    uid: i64,
    pid: i64,
    mut settings: Value,
    expected_revision: Option<u64>,
) -> laravel::Result<Value> {
    db::transaction(async |_| {
        db::query!(
            "INSERT INTO project_preferences (project_id, user_id, settings) VALUES ({pid}, {uid}, jsonb_build_object())
             ON CONFLICT (project_id, user_id) DO NOTHING"
        )
        .insert()
        .await?;
        let stored = db::query!(
            "SELECT settings FROM project_preferences WHERE project_id = {pid} AND user_id = {uid} FOR UPDATE"
        )
        .scalar::<Value>()
        .await?
        .or_abort(404)?;
        if expected_revision.is_some_and(|expected| expected != stored["_revision"].as_u64().unwrap_or(0)) {
            return Err(laravel::abort(409));
        }
        let pins = settings.get("pinnedViews").unwrap_or(&stored["pinnedViews"]);
        let mut configs = stored["viewSettings"].as_object().cloned().unwrap_or_default();
        let kind_for = |id: &str| match id {
            "board" => Some("board"),
            "calendar" => Some("calendar"),
            "timeline" => Some("timeline"),
            _ => pins
                .as_array()?
                .iter()
                .find(|pin| pin["id"] == id)?
                .get("kind")?
                .as_str(),
        };
        configs.retain(|id, config| kind_for(id).is_some_and(|kind| valid_view_settings(kind, config)));
        if let Some(updates) = settings["viewSettings"].as_object() {
            for (id, config) in updates {
                if !kind_for(id).is_some_and(|kind| valid_view_settings(kind, config)) {
                    invalid!(settings => "Invalid view settings or missing pinned view.");
                }
                let mut merged = configs.get(id).and_then(Value::as_object).cloned().unwrap_or_default();
                let fields = config.as_object().expect("validated settings are an object");
                if fields.is_empty() {
                    merged.retain(|key, _| matches!(key.as_str(), "filters" | "boardVersion" | "boardFilters"));
                } else {
                    let mut fields = fields.clone();
                    if let Some(Value::Object(layout)) = fields.get_mut("cardLayout")
                        && let Some(previous) = merged.remove("cardLayout").and_then(|value| value.as_object().cloned())
                    {
                        for (key, value) in previous {
                            layout.entry(key).or_insert(value);
                        }
                    }
                    merged.extend(fields);
                }
                configs.insert(id.clone(), Value::Object(merged));
            }
        }
        settings["viewSettings"] = Value::Object(configs);
        let patch = settings.to_string();
        db::query!(
            "UPDATE project_preferences SET settings = settings || CAST({patch} AS jsonb)
            || jsonb_build_object('_revision', COALESCE((settings->>'_revision')::bigint, 0) + 1)
            WHERE project_id = {pid} AND user_id = {uid} RETURNING settings"
        )
        .scalar::<Value>()
        .await?
        .or_abort(404)
    })
    .await
}
