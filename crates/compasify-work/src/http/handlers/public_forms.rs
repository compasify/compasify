use std::collections::HashSet;

use compasify_core::services::organization_lifecycle;
use laravel::http::Response;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use serde_json::{Map, json};

use crate::actions::forms::{intake_fields, missing_required_intake_field};
use crate::models::{Component, FormChannel, IssueType, Label, Priority, Project, ProjectForm, Version};
use crate::services::custom_fields::CustomFieldService;

pub async fn show(Params(token): Params<String>, request: Request) -> laravel::Result<Response> {
    let Some(form) = ProjectForm::first_where(ProjectForm::public_token.eq(&token)).await? else {
        return Err(laravel::abort(404));
    };

    let Some(project) =
        Project::first_where(Project::id.eq(form.project_id) & Project::organization_id.eq(form.organization_id))
            .await?
    else {
        return Err(laravel::abort(404));
    };

    if !form.is_active || project.is_archived() || !organization_lifecycle::is_active(form.organization_id).await? {
        return Err(laravel::abort(404));
    }
    if !form.public_enabled {
        return Err(laravel::abort(403));
    }

    let Some(issue_type) = IssueType::first_where(
        IssueType::id.eq(form.issue_type_id) & IssueType::organization_id.eq(form.organization_id),
    )
    .await?
    else {
        return Err(laravel::abort(404));
    };

    let applicable = CustomFieldService::issue_fields(&project, issue_type.id, "create").await?;
    let fields = intake_fields(&form.fields_config, &applicable, FormChannel::Public);
    if missing_required_intake_field(&fields, &applicable, FormChannel::Public).is_some() {
        return Err(laravel::abort(404));
    }
    let visible_fields: Vec<_> = fields.into_iter().filter(|f| !f.hidden).collect();

    let visible_standard_keys: HashSet<&str> = visible_fields
        .iter()
        .filter(|f| f.source == "standard")
        .map(|f| f.field_key.as_str())
        .collect();

    let visible_cf_ids: Vec<u64> = visible_fields
        .iter()
        .filter(|f| f.source == "custom")
        .filter_map(|f| f.custom_id())
        .collect();

    let mut metadata_map = Map::new();

    if visible_standard_keys.contains("priority_id") {
        let priorities = Priority::query()
            .filter(Priority::organization_id.eq(form.organization_id))
            .order_by(Priority::rank)
            .get()
            .await?;
        let options: Vec<_> = priorities
            .into_iter()
            .map(|p| {
                json!({
                    "id": p.id, "name": p.name, "slug": p.slug, "color": p.color,
                })
            })
            .collect();
        metadata_map.insert("priorities".to_owned(), json!(options));
    }

    if visible_standard_keys.contains("labels") {
        let labels = Label::query()
            .filter(Label::organization_id.eq(form.organization_id))
            .order_by(Label::name)
            .get()
            .await?;
        let options: Vec<_> = labels
            .into_iter()
            .map(|label| json!({ "id": label.id, "name": label.name }))
            .collect();
        metadata_map.insert("labels".to_owned(), json!(options));
    }

    if visible_standard_keys.contains("component_ids") {
        let components = Component::query()
            .filter(Component::project_id.eq(project.id))
            .order_by(Component::name)
            .get()
            .await?;
        let options: Vec<_> = components
            .into_iter()
            .map(|component| json!({ "id": component.id, "name": component.name }))
            .collect();
        metadata_map.insert("components".to_owned(), json!(options));
    }

    if visible_standard_keys.contains("fix_version_ids") {
        let versions = Version::query()
            .filter(Version::project_id.eq(project.id))
            .order_by(Version::id.desc())
            .get()
            .await?;
        let options: Vec<_> = versions
            .into_iter()
            .map(|version| {
                json!({
                    "id": version.id,
                    "name": version.name,
                })
            })
            .collect();
        metadata_map.insert("versions".to_owned(), json!(options));
    }

    if !visible_cf_ids.is_empty() {
        let custom_fields: Vec<_> = applicable
            .into_iter()
            .filter(|field| visible_cf_ids.contains(&field.id))
            .map(|field| {
                json!({
                    "id": field.id, "name": field.name, "field_type": field.field_type,
                    "description": field.description, "options": field.options,
                })
            })
            .collect();
        metadata_map.insert("customFields".to_owned(), json!(custom_fields));
    }

    let safe_form = json!({
        "id": form.id,
        "title": form.title,
        "description": form.description,
        "allow_attachments": form.allow_attachments,
        "confirmation_message": form.confirmation_message,
        "fields_config": visible_fields,
    });
    let safe_project = json!({
        "name": project.name,
        "key": project.key,
        "avatar_color": project.avatar_color,
    });
    let safe_issue_type = json!({
        "name": issue_type.name,
        "icon": issue_type.icon,
        "color": issue_type.color,
    });
    let metadata_val = serde_json::Value::Object(metadata_map);
    let submit_url = format!("/intake/{token}");

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "form": safe_form,
            "project": safe_project,
            "issueType": safe_issue_type,
            "metadata": metadata_val,
            "submitUrl": submit_url,
        }))
        .into_response());
    }

    Ok(inertia::render(
        "Forms/PublicSubmit",
        props! {
            "form" => safe_form,
            "project" => safe_project,
            "issueType" => safe_issue_type,
            "metadata" => metadata_val,
            "submitUrl" => submit_url,
        },
    )
    .into_response())
}

pub async fn submit(Params(token): Params<String>, request: Request) -> laravel::Result<Response> {
    // Check token existence, active/archived status, and public_enabled BEFORE validating body.
    let Some(form) = ProjectForm::first_where(ProjectForm::public_token.eq(&token)).await? else {
        return Err(laravel::abort(404));
    };

    let Some(project) =
        Project::first_where(Project::id.eq(form.project_id) & Project::organization_id.eq(form.organization_id))
            .await?
    else {
        return Err(laravel::abort(404));
    };

    if !form.is_active || project.is_archived() || !organization_lifecycle::is_active(form.organization_id).await? {
        return Err(laravel::abort(404));
    }
    if !form.public_enabled {
        return Err(laravel::abort(403));
    }

    crate::actions::forms::submit::submit_form(&project, &form, FormChannel::Public, None, request).await
}
