use laravel::http::Created;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{
    CustomField, CustomFieldStateMachine, FieldRuleMode, OrganizationPolicy, Status, User, Workflow, WorkflowFieldRule,
};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreWorkflowFieldRuleInput {
    pub project_role_id: Option<u64>,
    pub issue_type_id: Option<u64>,
    pub status_id: u64,
    #[validate(required, max_length(120))]
    pub field_key: String,
    #[serde(default)]
    pub rule_mode: FieldRuleMode,
    pub author_exception_mode: Option<FieldRuleMode>,
    pub assignee_exception_mode: Option<FieldRuleMode>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreStateMachineRuleInput {
    pub from_value: Option<String>,
    #[validate(required, max_length(200))]
    pub to_value: String,
    #[serde(default)]
    pub allowed_role_ids: Vec<u64>,
    #[validate(max_length(1000))]
    pub guard_cql: Option<String>,
    #[serde(default)]
    pub require_comment: bool,
}

pub async fn index_field_rules(
    Authenticated(mut user): Authenticated<User>,
    workflow: Workflow,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(workflow.organization_id == org.id, 404)?;
    user.authorize(OrganizationPolicy::view, &org).await?;

    let rules = WorkflowFieldRule::query()
        .filter(WorkflowFieldRule::workflow_id.eq(workflow.id))
        .order_by(WorkflowFieldRule::status_id.asc())
        .order_by(WorkflowFieldRule::field_key.asc())
        .get()
        .await?;
    Ok(Json(json!({ "rules": rules })).into_response())
}

pub async fn store_field_rule(
    Authenticated(mut user): Authenticated<User>,
    workflow: Workflow,
    input: ValidRequest<StoreWorkflowFieldRuleInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(workflow.organization_id == org.id, 404)?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, _) = input.into_parts();

    let status_ok = Status::first_where(Status::id.eq(form.status_id) & Status::organization_id.eq(org.id))
        .await?
        .is_some();
    if !status_ok {
        invalid!(status_id => "Status not found in this organization.");
    }

    let rule = create!(WorkflowFieldRule {
        organization_id: org.id,
        workflow_id: workflow.id,
        project_role_id: form.project_role_id,
        issue_type_id: form.issue_type_id,
        status_id: form.status_id,
        field_key: form.field_key.trim().to_ascii_lowercase(),
        rule_mode: form.rule_mode,
        author_exception_mode: form.author_exception_mode,
        assignee_exception_mode: form.assignee_exception_mode,
    })
    .await?;

    Ok(Created(json!({ "rule": rule })).into_response())
}

pub async fn destroy_field_rule(
    Authenticated(mut user): Authenticated<User>,
    workflow: Workflow,
    rule: WorkflowFieldRule,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(
        workflow.organization_id == org.id && rule.workflow_id == workflow.id,
        404,
    )?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    rule.delete().await?;
    Ok(Json(json!({ "deleted": true })).into_response())
}

pub async fn index_state_machines(
    Authenticated(mut user): Authenticated<User>,
    custom_field: CustomField,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(custom_field.organization_id == org.id, 404)?;
    user.authorize(OrganizationPolicy::view, &org).await?;

    let rules = CustomFieldStateMachine::query()
        .filter(CustomFieldStateMachine::custom_field_id.eq(custom_field.id))
        .order_by(CustomFieldStateMachine::id.asc())
        .get()
        .await?;
    Ok(Json(json!({ "rules": rules })).into_response())
}

pub async fn store_state_machine(
    Authenticated(mut user): Authenticated<User>,
    custom_field: CustomField,
    input: ValidRequest<StoreStateMachineRuleInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(custom_field.organization_id == org.id, 404)?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, _) = input.into_parts();

    let from_clean = form
        .from_value
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let guard_clean = form
        .guard_cql
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let rule = create!(CustomFieldStateMachine {
        organization_id: org.id,
        custom_field_id: custom_field.id,
        from_value: from_clean,
        to_value: form.to_value.trim(),
        allowed_role_ids: Value::Array(form.allowed_role_ids.into_iter().map(|id| json!(id)).collect()),
        guard_cql: guard_clean,
        require_comment: form.require_comment,
    })
    .await?;

    Ok(Created(json!({ "rule": rule })).into_response())
}

pub async fn destroy_state_machine(
    Authenticated(mut user): Authenticated<User>,
    custom_field: CustomField,
    rule: CustomFieldStateMachine,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(
        custom_field.organization_id == org.id && rule.custom_field_id == custom_field.id,
        404,
    )?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    rule.delete().await?;
    Ok(Json(json!({ "deleted": true })).into_response())
}
