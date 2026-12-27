use std::collections::HashSet;

use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::{Map, Value, json};

use crate::models::{Project, ProjectPolicy, ProjectTemplate, User};
use crate::services::audit_logger::AuditLogger;

pub const VALID_PROJECT_VIEWS: &[&str] = &[
    "summary",
    "inbox",
    "backlog",
    "board",
    "issues",
    "calendar",
    "timeline",
    "plans",
    "capacity",
    "discovery",
    "health",
    "financials",
    "governance",
    "goals",
    "forms",
    "releases",
    "components",
    "reports",
    "docs",
    "designs",
    "memory",
    "deployments",
    "archived",
    "attachments",
    "development",
    "shortcuts",
];

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateProjectViewsInput {
    pub enabled_views: Sometimes<Vec<String>>,
    pub view_config: Sometimes<Value>,
}

fn is_valid_view_key(key: &str) -> bool {
    VALID_PROJECT_VIEWS.contains(&key)
}

fn dedup_valid_keys(items: &[String], is_enabled_field: bool) -> laravel::Result<Vec<String>> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(items.len());
    for raw in items {
        let key = raw.trim();
        if !is_valid_view_key(key) {
            if is_enabled_field {
                invalid!(enabled_views => format!("Invalid project view key: '{key}'."));
            } else {
                invalid!(view_config => format!("Invalid project view key: '{key}'."));
            }
        }
        if seen.insert(key.to_owned()) {
            out.push(key.to_owned());
        }
    }
    Ok(out)
}

fn default_views_for_template(template: ProjectTemplate) -> Vec<String> {
    match template {
        ProjectTemplate::Scrum => vec![
            "backlog".into(),
            "board".into(),
            "issues".into(),
            "releases".into(),
            "components".into(),
            "reports".into(),
        ],
        ProjectTemplate::Kanban => vec![
            "board".into(),
            "issues".into(),
            "releases".into(),
            "components".into(),
            "reports".into(),
        ],
    }
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut project: Project,
    input: ValidRequest<UpdateProjectViewsInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();

    let mut next_enabled_views: Vec<String> = match form.enabled_views {
        Sometimes::Present(views) => {
            let cleaned = dedup_valid_keys(&views, true)?;
            if cleaned.is_empty() {
                invalid!(enabled_views => "At least one project view must remain enabled.");
            }
            cleaned
        }
        Sometimes::Missing => project
            .enabled_views
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .filter(|s| is_valid_view_key(s))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
    };

    let mut next_config = project.view_config.as_object().cloned().unwrap_or_else(Map::new);

    if let Sometimes::Present(incoming_cfg) = form.view_config {
        let Some(obj) = incoming_cfg.as_object() else {
            invalid!(view_config => "view_config must be a JSON object.");
        };

        if let Some(labels_val) = obj.get("labels") {
            let Some(labels_obj) = labels_val.as_object() else {
                invalid!(view_config => "view_config.labels must be an object.");
            };
            let mut sanitized_labels = Map::new();
            for (k, v) in labels_obj {
                let view_key = k.trim();
                if !is_valid_view_key(view_key) {
                    invalid!(view_config => format!("Invalid project view key in labels: '{view_key}'."));
                }
                if let Some(raw_label) = v.as_str() {
                    let trimmed = raw_label.trim();
                    if !trimmed.is_empty() {
                        let truncated: String = trimmed.chars().take(40).collect();
                        sanitized_labels.insert(view_key.to_owned(), Value::String(truncated));
                    }
                } else if !v.is_null() {
                    invalid!(view_config => "Custom tab label must be a string.");
                }
            }
            next_config.insert("labels".to_owned(), Value::Object(sanitized_labels));
        }

        if let Some(hidden_val) = obj.get("hidden_views") {
            let Some(arr) = hidden_val.as_array() else {
                invalid!(view_config => "view_config.hidden_views must be an array.");
            };
            let mut raw = Vec::with_capacity(arr.len());
            for v in arr {
                let Some(s) = v.as_str() else {
                    invalid!(view_config => "hidden_views entries must be strings.");
                };
                raw.push(s.to_owned());
            }
            let cleaned = dedup_valid_keys(&raw, false)?;
            next_config.insert("hidden_views".to_owned(), json!(cleaned));
        }

        if let Some(order_val) = obj.get("tab_order") {
            let Some(arr) = order_val.as_array() else {
                invalid!(view_config => "view_config.tab_order must be an array.");
            };
            let mut raw = Vec::with_capacity(arr.len());
            for v in arr {
                let Some(s) = v.as_str() else {
                    invalid!(view_config => "tab_order entries must be strings.");
                };
                raw.push(s.to_owned());
            }
            let cleaned = dedup_valid_keys(&raw, false)?;
            next_config.insert("tab_order".to_owned(), json!(cleaned));
        }
    }

    let hidden_set: HashSet<String> = next_config
        .get("hidden_views")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();

    let mut materialized = if next_enabled_views.is_empty() {
        default_views_for_template(project.template)
    } else {
        next_enabled_views.clone()
    };
    for extra in ["docs", "designs", "memory", "deployments"] {
        if !materialized.iter().any(|k| k == extra) && !hidden_set.contains(extra) {
            materialized.push(extra.to_owned());
        }
    }
    if materialized.is_empty() {
        invalid!(enabled_views => "At least one project view must remain visible.");
    }

    if next_enabled_views.is_empty() {
        next_enabled_views = materialized;
    }

    let enabled_json = json!(next_enabled_views);
    let config_json = Value::Object(next_config);

    update!(project {
        enabled_views: enabled_json,
        view_config: config_json,
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        project.organization_id,
        user.id,
        "projects",
        "project.views_updated",
        Some("Project"),
        Some(project.id),
        format!("Updated navigation views for project {}", project.key),
        json!({ "enabled_views": project.enabled_views }),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "enabled_views": project.enabled_views,
            "view_config": project.view_config,
        }))
        .into_response());
    }

    inertia::flash("toast", "Project views updated.")?;
    Ok(Redirect::back().into_response())
}
