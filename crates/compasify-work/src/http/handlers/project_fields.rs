use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::{Map, Value, json};

use crate::models::{CustomField, CustomFieldContext, Project, ProjectPolicy, User};
use crate::services::audit_logger::AuditLogger;

#[laravel::input]
#[validate(authenticated)]
pub struct ToggleProjectFieldInput {
    pub enabled: bool,
}

fn parse_u64_array(val: Option<&Value>) -> Vec<u64> {
    val.and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default()
}

pub fn disabled_field_ids_for_project(project: &Project) -> Vec<u64> {
    parse_u64_array(project.feature_flags.get("disabled_custom_field_ids"))
}

pub fn is_field_enabled_in_project(project: &Project, contexts: &[CustomFieldContext], field_id: u64) -> bool {
    if disabled_field_ids_for_project(project).contains(&field_id) {
        return false;
    }
    if contexts.is_empty() {
        return true;
    }
    contexts.iter().any(|ctx| {
        let proj_ids = parse_u64_array(ctx.project_ids.as_ref());
        proj_ids.is_empty() || proj_ids.contains(&project.id)
    })
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut project: Project,
    custom_field: CustomField,
    input: ValidRequest<ToggleProjectFieldInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    if custom_field.organization_id != project.organization_id {
        return Err(laravel::abort(404));
    }

    let (form, request) = input.into_parts();

    let contexts = CustomFieldContext::query()
        .filter(CustomFieldContext::custom_field_id.eq(custom_field.id))
        .order_by(CustomFieldContext::id)
        .get()
        .await?;

    let mut flags = project.feature_flags.as_object().cloned().unwrap_or_else(Map::new);
    let mut disabled = parse_u64_array(flags.get("disabled_custom_field_ids"));

    if form.enabled {
        disabled.retain(|id| *id != custom_field.id);

        let context_allows = contexts.is_empty()
            || contexts.iter().any(|ctx| {
                let proj_ids = parse_u64_array(ctx.project_ids.as_ref());
                proj_ids.is_empty() || proj_ids.contains(&project.id)
            });

        if !context_allows {
            if let Some(mut first_ctx) = contexts.into_iter().next() {
                let mut ids = parse_u64_array(first_ctx.project_ids.as_ref());
                if !ids.contains(&project.id) {
                    ids.push(project.id);
                }
                update!(first_ctx {
                    project_ids: Some(json!(ids)),
                })
                .await?;
            } else {
                create!(CustomFieldContext {
                    custom_field_id: custom_field.id,
                    project_ids: Some(json!([project.id])),
                    issue_type_ids: None::<Value>,
                    default_value: None::<Value>,
                    is_required: false,
                })
                .await?;
            }
        }
    } else if !disabled.contains(&custom_field.id) {
        disabled.push(custom_field.id);
    }

    disabled.sort_unstable();
    disabled.dedup();
    if disabled.is_empty() {
        flags.remove("disabled_custom_field_ids");
    } else {
        flags.insert("disabled_custom_field_ids".to_owned(), json!(disabled));
    }
    let next_flags = Value::Object(flags);
    update!(project {
        feature_flags: next_flags,
    })
    .await?;

    let _ = AuditLogger::record(
        project.organization_id,
        Some(user.id),
        "projects",
        if form.enabled {
            "project_field.enabled"
        } else {
            "project_field.disabled"
        },
        Some("Project"),
        Some(project.id),
        format!(
            "{} field '{}' on {}",
            if form.enabled { "Enabled" } else { "Disabled" },
            custom_field.name,
            project.key
        ),
        json!({ "custom_field_id": custom_field.id, "enabled": form.enabled }),
        None,
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "enabled": form.enabled })).into_response());
    }

    inertia::flash(
        "toast",
        if form.enabled {
            format!("Field '{}' added to project.", custom_field.name)
        } else {
            format!("Field '{}' removed from project.", custom_field.name)
        },
    )?;
    Ok(Redirect::back().into_response())
}
