use std::collections::HashMap;

use laravel::db;
use laravel::http::{Created, Response};
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::{Value, json};

use crate::models::{
    IssueTemplate, IssueTemplatePolicy, IssueType, Organization, OrganizationPolicy, Priority, Project, ProjectPolicy,
    User,
};
use crate::services::tiptap;

#[laravel::query]
pub struct IssueTemplateIndexQuery {
    pub issue_type_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreIssueTemplateInput {
    #[validate(required, max_length(160))]
    pub name: String,
    #[validate(max_length(500))]
    pub description: Option<String>,
    pub issue_type_id: Option<u64>,
    #[validate(max_length(120))]
    pub summary_prefix: Option<String>,
    pub description_json: Option<Value>,
    pub description_html: Option<String>,
    pub description_text: Option<String>,
    pub default_priority_id: Option<u64>,
    #[serde(default)]
    pub default_labels: Vec<String>,
    #[serde(default)]
    pub is_default: bool,
    #[validate(max_length(24))]
    pub scope: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateIssueTemplateInput {
    #[validate(required, max_length(160))]
    pub name: Sometimes<String>,
    #[validate(max_length(500))]
    pub description: Sometimes<Option<String>>,
    pub issue_type_id: Sometimes<Option<u64>>,
    #[validate(max_length(120))]
    pub summary_prefix: Sometimes<Option<String>>,
    pub description_json: Sometimes<Option<Value>>,
    pub description_html: Sometimes<Option<String>>,
    pub description_text: Sometimes<Option<String>>,
    pub default_priority_id: Sometimes<Option<u64>>,
    pub default_labels: Sometimes<Vec<String>>,
    pub is_default: Sometimes<bool>,
}

pub fn template_dto(template: &IssueTemplate) -> Value {
    json!({
        "id": template.id,
        "organization_id": template.organization_id,
        "project_id": template.project_id,
        "issue_type_id": template.issue_type_id,
        "name": template.name,
        "description": template.description,
        "summary_prefix": template.summary_prefix,
        "description_json": template.description_json,
        "description_html": template.description_html,
        "default_priority_id": template.default_priority_id,
        "default_labels": template.default_label_names(),
        "is_default": template.is_default,
        "created_by": template.created_by,
        "created_at": template.created_at,
        "updated_at": template.updated_at,
    })
}

pub async fn templates_for_project(project: &Project, issue_type_id: Option<u64>) -> laravel::Result<Vec<Value>> {
    let mut query = IssueTemplate::query().filter(
        IssueTemplate::organization_id.eq(project.organization_id)
            & (IssueTemplate::project_id.eq(project.id) | IssueTemplate::project_id.is_null()),
    );
    if let Some(tid) = issue_type_id {
        query = query.filter(IssueTemplate::issue_type_id.eq(tid) | IssueTemplate::issue_type_id.is_null());
    }
    let templates = query
        .order_by(IssueTemplate::is_default.desc())
        .order_by(IssueTemplate::name.asc())
        .order_by(IssueTemplate::id.asc())
        .get()
        .await?;

    Ok(templates.iter().map(template_dto).collect())
}

pub async fn templates_for_projects(organization_id: u64, project_ids: &[u64]) -> laravel::Result<Vec<Value>> {
    let templates = if project_ids.is_empty() {
        IssueTemplate::query()
            .filter(IssueTemplate::organization_id.eq(organization_id) & IssueTemplate::project_id.is_null())
            .order_by(IssueTemplate::is_default.desc())
            .order_by(IssueTemplate::name.asc())
            .get()
            .await?
    } else {
        IssueTemplate::query()
            .filter(
                IssueTemplate::organization_id.eq(organization_id)
                    & (IssueTemplate::project_id.is_null() | IssueTemplate::project_id.is_in(project_ids)),
            )
            .order_by(IssueTemplate::is_default.desc())
            .order_by(IssueTemplate::name.asc())
            .get()
            .await?
    };

    Ok(templates.iter().map(template_dto).collect())
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<IssueTemplateIndexQuery>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let templates = templates_for_project(&project, query.issue_type_id).await?;
    Ok(Json(json!({ "templates": templates })).into_response())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreIssueTemplateInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();

    let target_project_id = match form.scope.as_deref().map(str::trim) {
        Some("organization") => {
            let org = Organization::find_or_fail(project.organization_id).await?;
            user.authorize(OrganizationPolicy::update, &org).await?;
            None
        }
        _ => Some(project.id),
    };

    validate_issue_type_and_priority(
        project.organization_id,
        target_project_id.map(|_| &project),
        form.issue_type_id,
        form.default_priority_id,
    )
    .await?;

    let (description_json, description_html) =
        normalize_description(form.description_json, form.description_html, form.description_text);
    let labels = normalize_labels(form.default_labels);

    let name = form.name.trim().to_owned();
    let description = clean_opt(form.description);
    let summary_prefix = clean_opt(form.summary_prefix);
    let is_default = form.is_default;
    let issue_type_id = form.issue_type_id;
    let default_priority_id = form.default_priority_id;
    let org_id = project.organization_id;
    let uid = user.id;

    let template = db::transaction(async |_| {
        if is_default {
            clear_default_flag(org_id, target_project_id, issue_type_id, None).await?;
        }
        create!(IssueTemplate {
            organization_id: org_id,
            project_id: target_project_id,
            issue_type_id,
            name: &name,
            description: description.as_deref(),
            summary_prefix: summary_prefix.as_deref(),
            description_json,
            description_html: description_html.as_deref(),
            default_priority_id,
            default_labels: json!(labels),
            is_default,
            created_by: Some(uid),
        })
        .await
    })
    .await?;

    if wants_json(&request) {
        return Ok(Created(json!({ "template": template_dto(&template) })).into_response());
    }

    inertia::flash("toast", format!("Template \"{}\" created.", template.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut issue_template: IssueTemplate,
    input: ValidRequest<UpdateIssueTemplateInput>,
) -> laravel::Result<Response> {
    if !belongs_to_project_or_org(&issue_template, &project) {
        return Err(laravel::abort(404));
    }
    user.authorize(IssueTemplatePolicy::manage, &issue_template).await?;
    let (form, request) = input.into_parts();

    let next_issue_type_id = match form.issue_type_id {
        Sometimes::Present(tid) => tid,
        Sometimes::Missing => issue_template.issue_type_id,
    };
    let next_priority_id = match form.default_priority_id {
        Sometimes::Present(pid) => pid,
        Sometimes::Missing => issue_template.default_priority_id,
    };
    validate_issue_type_and_priority(
        project.organization_id,
        issue_template.project_id.map(|_| &project),
        next_issue_type_id,
        next_priority_id,
    )
    .await?;

    let next_is_default = match form.is_default {
        Sometimes::Present(val) => val,
        Sometimes::Missing => issue_template.is_default,
    };

    let template_id = issue_template.id;
    let org_id = issue_template.organization_id;
    let scoped_project_id = issue_template.project_id;

    db::transaction(async |_| {
        if next_is_default {
            clear_default_flag(org_id, scoped_project_id, next_issue_type_id, Some(template_id)).await?;
        }
        if let Sometimes::Present(name) = form.name {
            let trimmed = name.trim();
            update!(issue_template { name: trimmed }).await?;
        }
        if let Sometimes::Present(description) = form.description {
            let cleaned = clean_opt(description);
            update!(issue_template {
                description: cleaned.as_deref(),
            })
            .await?;
        }
        if let Sometimes::Present(issue_type_id) = form.issue_type_id {
            update!(issue_template { issue_type_id }).await?;
        }
        if let Sometimes::Present(summary_prefix) = form.summary_prefix {
            let cleaned = clean_opt(summary_prefix);
            update!(issue_template {
                summary_prefix: cleaned.as_deref(),
            })
            .await?;
        }
        if !form.description_json.is_missing()
            || !form.description_html.is_missing()
            || !form.description_text.is_missing()
        {
            let incoming_json = match form.description_json {
                Sometimes::Present(val) => val,
                Sometimes::Missing => issue_template.description_json.clone(),
            };
            let incoming_html = match form.description_html {
                Sometimes::Present(val) => val,
                Sometimes::Missing => None,
            };
            let incoming_text = match form.description_text {
                Sometimes::Present(val) => val,
                Sometimes::Missing => None,
            };
            let (doc, html) = normalize_description(incoming_json, incoming_html, incoming_text);
            update!(issue_template {
                description_json: doc,
                description_html: html.as_deref(),
            })
            .await?;
        }
        if let Sometimes::Present(default_priority_id) = form.default_priority_id {
            update!(issue_template { default_priority_id }).await?;
        }
        if let Sometimes::Present(default_labels) = form.default_labels {
            let normalized = normalize_labels(default_labels);
            update!(issue_template {
                default_labels: json!(normalized),
            })
            .await?;
        }
        if let Sometimes::Present(is_default) = form.is_default {
            update!(issue_template { is_default }).await?;
        }
        Ok(())
    })
    .await?;

    if wants_json(&request) {
        return Ok(Json(json!({ "template": template_dto(&issue_template) })).into_response());
    }

    inertia::flash("toast", format!("Template \"{}\" updated.", issue_template.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    issue_template: IssueTemplate,
    request: Request,
) -> laravel::Result<Response> {
    if !belongs_to_project_or_org(&issue_template, &project) {
        return Err(laravel::abort(404));
    }
    user.authorize(IssueTemplatePolicy::manage, &issue_template).await?;
    let name = issue_template.name.clone();
    issue_template.delete().await?;

    if wants_json(&request) {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", format!("Template \"{name}\" deleted."))?;
    Ok(Redirect::back().into_response())
}

pub async fn apply(
    Authenticated(user): Authenticated<User>,
    project: Project,
    issue_template: IssueTemplate,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::create_issues, &project).await?;
    if !belongs_to_project_or_org(&issue_template, &project) {
        return Err(laravel::abort(404));
    }

    Ok(Json(json!({
        "template_id": issue_template.id,
        "name": issue_template.name,
        "issue_type_id": issue_template.issue_type_id,
        "summary_prefix": issue_template.summary_prefix,
        "description_json": issue_template.description_json,
        "description_html": issue_template.description_html,
        "default_priority_id": issue_template.default_priority_id,
        "default_labels": issue_template.default_label_names(),
    }))
    .into_response())
}

fn belongs_to_project_or_org(template: &IssueTemplate, project: &Project) -> bool {
    template.organization_id == project.organization_id && template.project_id.is_none_or(|pid| pid == project.id)
}

async fn validate_issue_type_and_priority(
    organization_id: u64,
    project: Option<&Project>,
    issue_type_id: Option<u64>,
    default_priority_id: Option<u64>,
) -> laravel::Result<()> {
    if let Some(tid) = issue_type_id {
        let valid_type = IssueType::query()
            .filter(IssueType::id.eq(tid) & IssueType::organization_id.eq(organization_id))
            .exists()
            .await?;
        if !valid_type {
            invalid!(issue_type_id => "Invalid issue type for this organization.");
        }
        if let Some(proj) = project
            && !proj.allows_issue_type(tid)
        {
            invalid!(issue_type_id => "This issue type is not enabled for this project.");
        }
    }
    if let Some(pid) = default_priority_id {
        let valid_priority = Priority::query()
            .filter(Priority::id.eq(pid) & Priority::organization_id.eq(organization_id))
            .exists()
            .await?;
        if !valid_priority {
            invalid!(default_priority_id => "Invalid priority for this organization.");
        }
    }
    Ok(())
}

async fn clear_default_flag(
    organization_id: u64,
    project_id: Option<u64>,
    issue_type_id: Option<u64>,
    except_id: Option<u64>,
) -> laravel::Result<()> {
    let oid = organization_id as i64;
    let pid = project_id.map(|id| id as i64);
    let tid = issue_type_id.map(|id| id as i64);
    let except = except_id.map_or(-1, |id| id as i64);
    db::query!(
        "UPDATE issue_templates
         SET is_default = FALSE
         WHERE organization_id = {oid}
           AND project_id IS NOT DISTINCT FROM {pid}::bigint
           AND issue_type_id IS NOT DISTINCT FROM {tid}::bigint
           AND id <> {except}"
    )
    .update()
    .await?;
    Ok(())
}

fn normalize_description(
    description_json: Option<Value>,
    description_html: Option<String>,
    description_text: Option<String>,
) -> (Option<Value>, Option<String>) {
    let doc = match (description_json, description_text) {
        (Some(doc), _) => Some(doc),
        (None, Some(text)) if !text.trim().is_empty() => Some(tiptap::plain_text_to_doc(&text)),
        _ => None,
    };
    let html = match (description_html.filter(|h| !h.trim().is_empty()), doc.as_ref()) {
        (Some(raw), _) => Some(raw),
        (None, Some(d)) => Some(tiptap::to_clean_html("", d, true, &HashMap::new())),
        (None, None) => None,
    };
    (doc, html)
}

fn normalize_labels(raw: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for label in raw {
        let trimmed = label.trim();
        if !trimmed.is_empty()
            && !out
                .iter()
                .any(|existing: &String| existing.eq_ignore_ascii_case(trimmed))
        {
            out.push(trimmed.to_owned());
        }
    }
    out
}

fn clean_opt(val: Option<String>) -> Option<String> {
    val.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

fn wants_json(request: &Request) -> bool {
    request.wants_json() && request.header("x-inertia").is_none()
}
