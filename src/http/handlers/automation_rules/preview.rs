use laravel::auth::Access;
use laravel::prelude::*;
use laravel::validation::{Valid, invalid};
use serde_json::{Value, json};

use super::{normalize_trigger_config, validate_rule_payload};
use crate::actions::organizations::bootstrap::find_user_active_organization;
use crate::listeners::automation_triggers::matches_trigger_config;
use crate::models::{
    Issue, IssuePolicy, OrganizationPolicy, Page as DocPage, PagePolicy, Project, ProjectPolicy, User,
};
use crate::services::docs_automation::resolve_page_project_id;
use crate::support::provenance::ActorType;
use crate::workflows::automation_run::{preview_rule_tree, preview_rule_tree_for_page};

#[laravel::input]
#[validate(authenticated)]
pub struct PreviewAutomationRuleInput {
    #[validate(max_length(80))]
    pub issue_key: Option<String>,
    pub page_id: Option<u64>,
    pub project_id: Option<u64>,
    #[validate(required, max_length(64))]
    pub trigger_type: String,
    #[serde(default)]
    pub trigger_config: Value,
    pub rule_tree: Value,
    #[validate(max_length(1000))]
    pub changed_fields: Option<String>,
}

pub async fn project_store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(form): Valid<PreviewAutomationRuleInput>,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    preview(&user, project.organization_id, Some(project.id), form).await
}

pub async fn admin_store(
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<PreviewAutomationRuleInput>,
) -> laravel::Result<Json<Value>> {
    let organization = find_user_active_organization(&user).await?.or_abort(403)?;
    user.authorize(OrganizationPolicy::manage_schemes, &organization)
        .await?;
    preview(&user, organization.id, form.project_id, form).await
}

async fn preview(
    user: &User,
    organization_id: u64,
    project_id: Option<u64>,
    form: PreviewAutomationRuleInput,
) -> laravel::Result<Json<Value>> {
    if !form.rule_tree.is_object() {
        invalid!(rule_tree => "The rule must contain a condition and action tree.");
    }
    let trigger_config = normalize_trigger_config(form.trigger_config);
    validate_rule_payload(organization_id, &form.trigger_type, &trigger_config, &form.rule_tree).await?;

    if let Some(page_id) = form.page_id.filter(|id| *id > 0) {
        let doc_page = DocPage::find(page_id).await?.or_abort(404)?;
        laravel::abort_unless(
            !doc_page.is_deleted()
                && doc_page.organization_id == organization_id
                && PagePolicy::view(user, &doc_page).await? == Access::allow(),
            404,
        )?;
        if let Some(pid) = project_id {
            if resolve_page_project_id(&doc_page).await? != Some(pid) {
                return Err(laravel::abort(404));
            }
        }
        if !matches!(
            form.trigger_type.as_str(),
            "page.created"
                | "page.updated"
                | "page.published"
                | "page.commented"
                | "page.approval_requested"
                | "page.approved"
                | "page.verified_expired"
                | "page.stale"
        ) {
            invalid!(trigger_type => "Only docs events can be previewed with page_id.");
        }
        let days_since_updated =
            ((laravel::now().timestamp().as_second() - doc_page.updated_at.as_second()).max(0)) / 86_400;
        let payload = json!({
            "event": &form.trigger_type,
            "page_id": doc_page.id,
            "space_id": doc_page.space_id,
            "title": &doc_page.title,
            "slug": &doc_page.slug,
            "actor_id": user.id,
            "actor_type": ActorType::Human.as_str(),
            "days_since_updated": days_since_updated,
        });
        if !matches_trigger_config(&form.trigger_type, &trigger_config, &payload, None) {
            return Ok(Json(json!({
                "trigger_matched": false,
                "steps": [{ "step": "trigger", "status": "not_matched" }],
                "actions": [],
            })));
        }
        let result = preview_rule_tree_for_page(user, &doc_page, &form.trigger_type, &payload, &form.rule_tree).await?;
        return Ok(Json(result));
    }

    let issue_key = form
        .issue_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("");
    if issue_key.is_empty() {
        invalid!(issue_key => "Provide an issue_key or page_id to preview.");
    }

    let mut issues = Issue::query()
        .filter(Issue::organization_id.eq(organization_id) & Issue::key.eq(issue_key.to_ascii_uppercase()));
    if let Some(project_id) = project_id {
        issues = issues.filter(Issue::project_id.eq(project_id));
    }
    let issue = issues.first().await?.or_abort(404)?;
    laravel::abort_unless(IssuePolicy::view(user, &issue).await? == Access::allow(), 404)?;

    let event = match form.trigger_type.as_str() {
        "field_value_changed" => "issue_updated",
        "issue_created" | "issue_transitioned" | "comment_added" => &form.trigger_type,
        _ => invalid!(trigger_type => "Only issue events can be previewed."),
    };

    let fields: Vec<_> = form
        .changed_fields
        .as_deref()
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|field| !field.is_empty())
        .collect();
    if form.trigger_type == "field_value_changed" && fields.is_empty() {
        invalid!(changed_fields => "Enter at least one changed field.");
    }
    let payload = json!({ "event": event, "actor_id": user.id, "updated_fields": fields });
    if !matches_trigger_config(&form.trigger_type, &trigger_config, &payload, Some(issue.status_id)) {
        return Ok(Json(json!({
            "trigger_matched": false,
            "steps": [{ "step": "trigger", "status": "not_matched" }],
            "actions": [],
        })));
    }
    let result = preview_rule_tree(user, &issue, &form.trigger_type, &payload, &form.rule_tree).await?;
    Ok(Json(result))
}
