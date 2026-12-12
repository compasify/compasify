use std::collections::HashSet;

use laravel::http::Response;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use serde_json::{Map, json};

use crate::actions::forms::{FormFieldConfig, parse_fields_config};
use crate::http::handlers::project_forms::FormCustomFieldDto;
use crate::models::{Component, CustomField, FormChannel, IssueType, Label, Priority, Project, ProjectForm, Version};
use crate::services::custom_fields::{CustomFieldService, parse_string_options};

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

    if !form.is_active || project.is_archived() {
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

    let visible_fields: Vec<FormFieldConfig> = parse_fields_config(&form.fields_config)
        .into_iter()
        .filter(|f| !f.hidden && !(f.source == "standard" && f.field_key == "assignee_id"))
        .collect();

    let visible_standard_keys: HashSet<&str> = visible_fields
        .iter()
        .filter(|f| f.source == "standard")
        .map(|f| f.field_key.as_str())
        .collect();

    let visible_cf_ids: Vec<u64> = visible_fields
        .iter()
        .filter(|f| f.source == "custom")
        .filter_map(|f| {
            f.custom_field_id
                .or_else(|| CustomFieldService::parse_custom_field_id_from_key(&f.field_key))
        })
        .collect();

    let mut metadata_map = Map::new();

    if visible_standard_keys.contains("priority_id") {
        let priorities = Priority::query()
            .filter(Priority::organization_id.eq(form.organization_id))
            .order_by(Priority::rank)
            .get()
            .await?;
        metadata_map.insert("priorities".to_owned(), json!(priorities));
    }

    if visible_standard_keys.contains("labels") {
        let labels = Label::query()
            .filter(Label::organization_id.eq(form.organization_id))
            .order_by(Label::name)
            .get()
            .await?;
        metadata_map.insert("labels".to_owned(), json!(labels));
    }

    if visible_standard_keys.contains("component_ids") {
        let components = Component::query()
            .filter(Component::project_id.eq(project.id))
            .order_by(Component::name)
            .get()
            .await?;
        metadata_map.insert("components".to_owned(), json!(components));
    }

    if visible_standard_keys.contains("fix_version_ids") {
        let versions = Version::query()
            .filter(Version::project_id.eq(project.id))
            .order_by(Version::id.desc())
            .get()
            .await?;
        metadata_map.insert("versions".to_owned(), json!(versions));
    }

    if !visible_cf_ids.is_empty() {
        let custom_fields: Vec<FormCustomFieldDto> = CustomField::query()
            .filter(CustomField::organization_id.eq(form.organization_id) & CustomField::id.is_in(visible_cf_ids))
            .with(CustomField::contexts)
            .order_by(CustomField::id)
            .get()
            .await?
            .into_iter()
            .map(|cf| FormCustomFieldDto {
                id: cf.id,
                organization_id: cf.organization_id,
                name: cf.name,
                field_key: cf.field_key,
                field_type: cf.field_type,
                description: cf.description,
                options: parse_string_options(&cf.options),
                contexts: cf.contexts.to_vec(),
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

    if !form.is_active || project.is_archived() {
        return Err(laravel::abort(404));
    }
    if !form.public_enabled {
        return Err(laravel::abort(403));
    }

    crate::actions::forms::submit::submit_form(&project, &form, FormChannel::Public, None, request).await
}
