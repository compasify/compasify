use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::validation::invalid;
use serde_json::{Map, Value};

use crate::models::{
    CustomFieldStateMachine, FieldRuleMode, GroupMember, Issue, OrganizationMember, Project, ProjectRoleAssignment,
    Status, StatusCategory, SubjectType, User, WorkflowFieldRule,
};

async fn user_project_role_ids(user: &User, project: &Project) -> laravel::Result<HashSet<u64>> {
    let mut role_project_ids = vec![project.id];
    if project.inherit_members {
        let mut cur = project.parent_project_id;
        let mut depth = 0_u8;
        while let Some(pid) = cur
            && depth < 8
            && !role_project_ids.contains(&pid)
        {
            role_project_ids.push(pid);
            let parent = Project::find(pid).await?;
            cur = parent.filter(|p| p.inherit_members || depth == 0).and_then(|p| p.parent_project_id);
            depth += 1;
        }
    }

    let mut roles: HashSet<u64> = ProjectRoleAssignment::query()
        .filter(
            ProjectRoleAssignment::project_id.is_in(&role_project_ids)
                & ProjectRoleAssignment::subject_type.eq(SubjectType::User)
                & ProjectRoleAssignment::subject_id.eq(user.id),
        )
        .pluck(ProjectRoleAssignment::project_role_id)
        .await?
        .into_iter()
        .collect();

    let group_ids: Vec<u64> = GroupMember::query()
        .filter(GroupMember::user_id.eq(user.id))
        .pluck(GroupMember::group_id)
        .await?;
    if !group_ids.is_empty() {
        let group_roles = ProjectRoleAssignment::query()
            .filter(
                ProjectRoleAssignment::project_id.is_in(&role_project_ids)
                    & ProjectRoleAssignment::subject_type.eq(SubjectType::Group)
                    & ProjectRoleAssignment::subject_id.is_in(group_ids),
            )
            .pluck(ProjectRoleAssignment::project_role_id)
            .await?;
        roles.extend(group_roles);
    }

    Ok(roles)
}

fn rule_strictness(mode: FieldRuleMode) -> u8 {
    match mode {
        FieldRuleMode::Default => 0,
        FieldRuleMode::Required => 1,
        FieldRuleMode::ReadOnly => 2,
        FieldRuleMode::Hidden => 3,
    }
}

/// Evaluates the effective `WorkflowFieldRule` mode per `field_key` for a given
/// `(user, project, issue, workflow_id)` combining role matching plus Author and
/// Assignee exceptions. Organization admins bypass restrictions (`Default`).
pub async fn effective_field_rules(
    user: &User,
    project: &Project,
    issue: &Issue,
    workflow_id: u64,
) -> laravel::Result<HashMap<String, FieldRuleMode>> {
    let member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(project.organization_id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?;
    if member.is_some_and(|m| m.role.is_admin()) {
        return Ok(HashMap::new());
    }

    let rules = WorkflowFieldRule::query()
        .filter(
            WorkflowFieldRule::workflow_id.eq(workflow_id) & WorkflowFieldRule::status_id.eq(issue.status_id),
        )
        .get()
        .await?;
    if rules.is_empty() {
        return Ok(HashMap::new());
    }

    let role_ids = user_project_role_ids(user, project).await?;
    let is_author = issue.reporter_id == user.id;
    let is_assignee = issue.assignee_id == Some(user.id);

    let mut resolved: HashMap<String, FieldRuleMode> = HashMap::new();
    for rule in rules {
        if let Some(req_type) = rule.issue_type_id
            && req_type != issue.issue_type_id
        {
            continue;
        }
        if let Some(req_role) = rule.project_role_id
            && !role_ids.contains(&req_role)
        {
            continue;
        }

        let mut mode = rule.rule_mode;
        if is_author && let Some(exc) = rule.author_exception_mode {
            mode = exc;
        }
        if is_assignee && let Some(exc) = rule.assignee_exception_mode {
            mode = exc;
        }

        let key = rule.field_key.trim().to_ascii_lowercase();
        let entry = resolved.entry(key).or_insert(mode);
        if rule_strictness(mode) > rule_strictness(*entry) {
            *entry = mode;
        }
    }

    Ok(resolved)
}

/// Rejects any mutation touching a field marked `ReadOnly` or `Hidden` for the
/// current actor/status/role in the resolved workflow.
pub async fn enforce_field_rules_on_update(
    user: &User,
    project: &Project,
    issue: &Issue,
    touched_fields: &[String],
) -> laravel::Result<()> {
    if touched_fields.is_empty() {
        return Ok(());
    }
    let Some(workflow) =
        crate::services::workflow_engine::WorkflowEngine::resolve_workflow(project, issue.issue_type_id).await?
    else {
        return Ok(());
    };
    let rules = effective_field_rules(user, project, issue, workflow.id).await?;
    if rules.is_empty() {
        return Ok(());
    }
    for field in touched_fields {
        let norm = field.trim().to_ascii_lowercase();
        if let Some(&mode) = rules.get(&norm)
            && matches!(mode, FieldRuleMode::ReadOnly | FieldRuleMode::Hidden)
        {
            invalid!(fields => format!("Field '{field}' is read-only or hidden in the current status for your role."));
        }
    }
    Ok(())
}

/// Enforces `CustomFieldStateMachine` rules whenever a custom field value changes
/// (e.g. parallel QA Status / Approval Status state machines on Custom Select Fields).
pub async fn validate_custom_field_state_machines(
    user: &User,
    project: &Project,
    issue: &Issue,
    old_cf: &Value,
    updates: &Map<String, Value>,
    has_comment: bool,
) -> laravel::Result<()> {
    if updates.is_empty() {
        return Ok(());
    }

    let machines = CustomFieldStateMachine::query()
        .filter(CustomFieldStateMachine::organization_id.eq(project.organization_id))
        .get()
        .await?;
    if machines.is_empty() {
        return Ok(());
    }

    let mut by_cf: HashMap<u64, Vec<CustomFieldStateMachine>> = HashMap::new();
    for m in machines {
        by_cf.entry(m.custom_field_id).or_default().push(m);
    }

    let role_ids = user_project_role_ids(user, project).await?;
    let is_org_admin = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(project.organization_id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    .is_some_and(|m| m.role.is_admin());

    for (raw_key, new_val) in updates {
        let Some(cf_id) = crate::services::custom_fields::CustomFieldService::parse_custom_field_id_from_key(raw_key)
        else {
            continue;
        };
        let Some(rules) = by_cf.get(&cf_id) else {
            continue;
        };

        let old_str = old_cf
            .get(&format!("cf_{cf_id}"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let new_str = new_val
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        if old_str == new_str {
            continue;
        }
        let Some(target) = new_str else {
            continue;
        };

        let matched = rules.iter().find(|r| {
            let from_ok = match r.from_value.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                None => true,
                Some(req_from) => old_str
                    .as_deref()
                    .is_some_and(|cur| cur.eq_ignore_ascii_case(req_from)),
            };
            from_ok && r.to_value.trim().eq_ignore_ascii_case(&target)
        });

        let Some(rule) = matched else {
            invalid!(custom_fields => format!(
                "Transition from '{}' to '{}' is not allowed by the field state machine.",
                old_str.as_deref().unwrap_or("empty"),
                target
            ));
        };

        if !is_org_admin {
            let allowed_roles: Vec<u64> = rule
                .allowed_role_ids
                .as_array()
                .map(|arr| arr.iter().filter_map(Value::as_u64).collect())
                .unwrap_or_default();
            if !allowed_roles.is_empty() && !allowed_roles.iter().any(|rid| role_ids.contains(rid)) {
                invalid!(custom_fields => format!("Your role cannot transition this field to '{target}'."));
            }
        }

        if rule.require_comment && !has_comment {
            invalid!(custom_fields => format!("A comment is required to transition this field to '{target}'."));
        }

        if let Some(ref jql) = rule.guard_jql
            && !jql.trim().is_empty()
        {
            let matched_ids = crate::services::jql_executor::JqlExecutor::search_ids(
                user,
                project.organization_id,
                Some(&[project.id]),
                jql,
                500,
                0,
                false,
            )
            .await
            .map(|(ids, _)| ids)
            .unwrap_or_default();
            if !matched_ids.contains(&issue.id) {
                invalid!(custom_fields => format!("Field transition to '{target}' failed JQL guard condition."));
            }
        }
    }

    Ok(())
}

/// Returns `true` if `issue` has at least one open (non-Done) issue blocking it
/// via an `issue_links` row with `link_type = 'blocks'`.
pub async fn has_unresolved_blockers(issue: &Issue) -> laravel::Result<bool> {
    let iid = issue.id as i64;
    let done_ids: Vec<i64> = Status::query()
        .filter(Status::organization_id.eq(issue.organization_id) & Status::category.eq(StatusCategory::Done))
        .pluck(Status::id)
        .await?
        .into_iter()
        .map(|id| id as i64)
        .collect();

    if done_ids.is_empty() {
        return Ok(false);
    }

    let exists = db::query!(
        "SELECT EXISTS (
            SELECT 1
            FROM issue_links il
            JOIN issues blocker ON blocker.id = il.source_issue_id
            WHERE il.target_issue_id = {iid}
              AND il.link_type = 'blocks'
              AND blocker.deleted_at IS NULL
              AND NOT (blocker.status_id = ANY({done_ids}))
        )"
    )
    .scalar::<bool>()
    .await?
    .unwrap_or(false);

    Ok(exists)
}
