use laravel::http::Created;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

use crate::http::handlers::issue_checklists::items_for_issue;
use crate::models::{ChecklistTemplate, Issue, IssueChecklistItem, IssuePolicy, Project, ProjectPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreChecklistTemplateInput {
    #[validate(required, max_length(120))]
    pub name: String,
    pub issue_type_id: Option<u64>,
    #[serde(default)]
    pub auto_apply: bool,
    pub items: Value,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApplyChecklistTemplateInput {
    pub template_id: u64,
}

pub async fn index(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let templates = ChecklistTemplate::query()
        .filter(
            ChecklistTemplate::organization_id.eq(project.organization_id)
                & (ChecklistTemplate::project_id.eq(project.id) | ChecklistTemplate::project_id.is_null()),
        )
        .order_by(ChecklistTemplate::name.asc())
        .get()
        .await?;
    Ok(Json(json!({ "templates": templates })).into_response())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreChecklistTemplateInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, _) = input.into_parts();

    let tpl = create!(ChecklistTemplate {
        organization_id: project.organization_id,
        project_id: Some(project.id),
        issue_type_id: form.issue_type_id,
        name: form.name.trim(),
        items: form.items,
        auto_apply: form.auto_apply,
        created_by: Some(user.id),
    })
    .await?;

    Ok(Created(json!({ "template": tpl })).into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    template: ChecklistTemplate,
) -> laravel::Result<Response> {
    if let Some(pid) = template.project_id {
        let project = Project::find_or_fail(pid).await?;
        user.authorize(ProjectPolicy::administer, &project).await?;
    } else {
        let org = crate::models::Organization::find_or_fail(template.organization_id).await?;
        user.authorize(crate::models::OrganizationPolicy::manage_schemes, &org)
            .await?;
    }
    template.delete().await?;
    Ok(Json(json!({ "deleted": true })).into_response())
}

pub async fn apply_to_issue(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<ApplyChecklistTemplateInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::update, &issue).await?;
    let (form, _) = input.into_parts();

    let tpl = ChecklistTemplate::first_where(
        ChecklistTemplate::id.eq(form.template_id)
            & ChecklistTemplate::organization_id.eq(issue.organization_id),
    )
    .await?
    .or_abort(404)?;

    let existing = IssueChecklistItem::query()
        .filter(IssueChecklistItem::issue_id.eq(issue.id))
        .get()
        .await?;
    let mut next_pos = existing.iter().map(|i| i.position).max().unwrap_or(-1) + 1;

    if let Some(arr) = tpl.items.as_array() {
        for entry in arr {
            let title = entry
                .as_str()
                .or_else(|| entry.get("title").and_then(Value::as_str))
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if let Some(t) = title {
                create!(IssueChecklistItem {
                    issue_id: issue.id,
                    title: t,
                    is_completed: false,
                    position: next_pos,
                    assignee_id: entry.get("assignee_id").and_then(Value::as_u64),
                    created_by: Some(user.id),
                })
                .await?;
                next_pos += 1;
            }
        }
    }

    let items = items_for_issue(&user, issue.organization_id, issue.id).await?;
    Ok(Json(json!({ "items": items })).into_response())
}
