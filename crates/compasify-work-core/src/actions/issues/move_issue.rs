use laravel::auth::Access;
use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::json;

use super::update::{record_activity, record_status_history_transition};
use crate::events::IssueUpdated;
use crate::models::{
    ActivityAction, Issue, IssueActivity, IssuePolicy, IssueSecurityLevel, IssueSecurityLevelMember, IssueType,
    Project, ProjectPolicy, SecurityMemberType, Status, StatusCategory, User,
};
use crate::services::workflow_engine::WorkflowEngine;

#[derive(db::FromRow)]
struct CounterRow {
    issue_counter: i64,
}

async fn destination_security(issue: &Issue, source: &Project, target: &Project) -> laravel::Result<Option<u64>> {
    let Some(scheme) = target.issue_security_scheme_id else {
        if issue.security_level_id.is_some() {
            invalid!(target_project_id => "The destination cannot preserve this issue's security level.");
        }
        return Ok(None);
    };
    let sid = scheme as i64;
    let org = issue.organization_id as i64;
    // A scheme writer may already hold the parent while removing levels.
    // Do not wait for it while holding projects and the issue.
    if db::query!(
        "SELECT id FROM issue_security_schemes WHERE id = {sid} AND organization_id = {org} FOR SHARE SKIP LOCKED"
    )
    .scalar::<i64>()
    .await?
    .is_none()
    {
        invalid!(target_project_id => "Destination security scheme is unavailable or being edited. Refresh and retry.");
    }
    let levels =
        db::query!("SELECT * FROM issue_security_levels WHERE issue_security_scheme_id = {sid} ORDER BY id FOR SHARE")
            .select_as::<IssueSecurityLevel>()
            .await?;
    if let Some(level) = issue.security_level_id {
        if source.issue_security_scheme_id != Some(scheme) || !levels.iter().any(|l| l.id == level) {
            invalid!(target_project_id => "Restricted issues require the same security scheme and level in both projects.");
        }
        // Even the same level can grant access to a different audience when
        // role membership or the project lead is resolved in the destination.
        let lid = level as i64;
        let members =
            db::query!("SELECT * FROM issue_security_level_members WHERE issue_security_level_id = {lid} FOR SHARE")
                .select_as::<IssueSecurityLevelMember>()
                .await?;
        if members.iter().any(|m| {
            matches!(
                m.member_type,
                SecurityMemberType::ProjectRole | SecurityMemberType::ProjectLead
            )
        }) {
            invalid!(target_project_id => "Cannot preserve project-relative issue security across projects.");
        }
        return Ok(Some(level));
    }
    let mut defaults = levels.iter().filter(|l| l.is_default);
    let default = defaults.next().map(|l| l.id);
    if defaults.next().is_some() {
        invalid!(target_project_id => "Destination has multiple default security levels.");
    }
    Ok(default)
}

pub async fn move_issue(
    issue: Issue,
    target_project: Project,
    target_issue_type_id: Option<u64>,
    actor: &User,
) -> laravel::Result<Issue> {
    Box::pin(move_with_status(
        issue,
        target_project,
        target_issue_type_id,
        None,
        actor,
    ))
    .await
}

pub(super) async fn move_with_status(
    issue: Issue,
    target_project: Project,
    target_issue_type_id: Option<u64>,
    mapped_status: Option<&Status>,
    actor: &User,
) -> laravel::Result<Issue> {
    if target_project.organization_id != issue.organization_id {
        invalid!(target_project_id => "Target project must belong to the same organization.");
    }
    let old_key = issue.key.clone();
    let old_project_id = issue.project_id;
    let org_id = issue.organization_id as i64;
    let target_pid = target_project.id as i64;

    let moved = db::transaction(async |_| {
        // Lock both projects in ID order, including opposing moves. Recheck
        // the source snapshot and the destination before allocating a key.
        let source_pid = old_project_id as i64;
        let projects =
            db::query!("SELECT * FROM projects WHERE id IN ({source_pid}, {target_pid}) ORDER BY id FOR NO KEY UPDATE")
                .select_as::<Project>()
                .await?;
        let source = projects.iter().find(|p| p.id == old_project_id).or_abort(404)?;
        let target_project = projects.iter().find(|p| p.id == target_project.id).or_abort(404)?;
        let iid = issue.id as i64;
        let current = db::query!(
            "SELECT * FROM issues WHERE id = {iid} AND deleted_at IS NULL AND archived_at IS NULL FOR UPDATE"
        )
        .select_one_as::<Issue>()
        .await?
        .or_abort(404)?;
        laravel::abort_unless(IssuePolicy::view(actor, &current).await? == Access::allow(), 404)?;
        laravel::abort_unless(
            ProjectPolicy::browse(actor, target_project).await? == Access::allow(),
            404,
        )?;
        if current.project_id != old_project_id
            || current.organization_id != issue.organization_id
            || current.issue_type_id != issue.issue_type_id
            || current.status_id != issue.status_id
            || current.updated_at != issue.updated_at
            || current.key != old_key
        {
            return Err(laravel::abort(409));
        }
        let mut issue = current;
        actor.authorize(IssuePolicy::update, &issue).await?;
        actor.authorize(ProjectPolicy::create_issues, target_project).await?;
        laravel::abort_unless(target_project.organization_id == issue.organization_id, 404)?;
        if target_project.id == issue.project_id {
            invalid!(target_project_id => "Issue is already in the selected project.");
        }
        let current_type = IssueType::find_or_fail(issue.issue_type_id).await?;
        let next_type = if let Some(type_id) = target_issue_type_id.filter(|&id| id != current_type.id) {
            IssueType::first_where(IssueType::id.eq(type_id) & IssueType::organization_id.eq(issue.organization_id))
                .await?
        } else {
            Some(current_type.clone())
        };
        let Some(next_type) = next_type else {
            invalid!(issue_type_id => "Invalid issue type.");
        };
        if !target_project.allows_issue_type(next_type.id) {
            invalid!(issue_type_id => "Choose an issue type that is available in the target project.");
        }
        let loses_epic_type = current_type.hierarchy_level >= 2 && next_type.hierarchy_level < 2;
        if current_type.is_subtask
            || current_type.hierarchy_level == 0
            || next_type.is_subtask
            || next_type.hierarchy_level == 0
            || (next_type.hierarchy_level >= 2 && (issue.parent_id.is_some() || issue.epic_id.is_some()))
            || db::query!(
                "SELECT EXISTS (
                SELECT 1 FROM issues child JOIN issue_types t ON t.id = child.issue_type_id
                WHERE (child.parent_id = {iid} AND (t.is_subtask OR t.hierarchy_level = 0))
                   OR ({loses_epic_type} AND (child.epic_id = {iid} OR child.parent_id = {iid}))
            )"
            )
            .scalar::<bool>()
            .await?
            .unwrap_or(true)
        {
            invalid!(target_project_id => "This move cannot preserve the issue hierarchy.");
        }
        let current_security = issue.security_level_id;
        let security_level_id = destination_security(&issue, source, target_project).await?;
        if current_security.is_some() {
            // Membership may have changed while waiting for the level lock.
            laravel::abort_unless(IssuePolicy::view(actor, &issue).await? == Access::allow(), 404)?;
        }
        let previous = issue.status_id;
        let next = mapped_status.map_or(previous, |s| s.id);
        let remap = next != issue.status_id;
        if remap {
            actor.authorize(IssuePolicy::transition, &issue).await?;
            actor
                .authorize(ProjectPolicy::transition_issues, target_project)
                .await?;
        }
        WorkflowEngine::permit_status_mapping(
            remap.then_some((source, issue.issue_type_id)),
            (target_project, next_type.id),
            next,
        )
        .await?;
        let target_key = &target_project.key;
        let counter = db::query!(
            "UPDATE projects SET issue_counter = issue_counter + 1 WHERE id = {target_pid} RETURNING issue_counter"
        )
        .update_returning_as::<CounterRow>()
        .await?
        .or_abort(404)?;

        let new_number = counter.issue_counter;
        let new_key = format!("{target_key}-{new_number}");

        // Clear any stale redirect pointing to the newly allocated key (handles A -> B -> A round-trips)
        db::query!("DELETE FROM issue_key_redirects WHERE organization_id = {org_id} AND old_key = {new_key}")
            .delete()
            .await?;

        update!(issue {
            project_id: target_project.id,
            issue_type_id: next_type.id,
            key: &new_key,
            issue_number: new_number,
            sprint_id: None::<u64>,
            security_level_id,
        })
        .await?;

        if let Some(level) = security_level_id
            && current_security != security_level_id
        {
            record_activity(
                issue.id,
                actor.id,
                "security_level_id",
                None,
                Some(json!(level)),
                None,
                None,
            )
            .await?;
        }

        if let Some(status) = mapped_status.filter(|_| remap) {
            let resolved_at = if status.category == StatusCategory::Done {
                issue.resolved_at.or_else(|| Some(laravel::now().into()))
            } else {
                None
            };
            let old_name = Status::find(previous).await?.map(|s| s.name.clone());
            update!(issue {
                status_id: next,
                resolved_at
            })
            .await?;
            record_status_history_transition(issue.id, Some(previous), next).await?;
            record_activity(
                issue.id,
                actor.id,
                "status_id",
                Some(json!(previous)),
                Some(json!(next)),
                old_name,
                Some(status.name.clone()),
            )
            .await?;
        }

        db::query!("DELETE FROM issue_components WHERE issue_id = {iid}")
            .delete()
            .await?;
        db::query!("DELETE FROM issue_fix_versions WHERE issue_id = {iid}")
            .delete()
            .await?;
        db::query!("DELETE FROM issue_affects_versions WHERE issue_id = {iid}")
            .delete()
            .await?;
        let now = laravel::now();
        db::query!(
            "INSERT INTO issue_key_redirects (organization_id, old_key, issue_id, created_at)
             VALUES ({org_id}, {old_key}, {iid}, {now})
             ON CONFLICT (organization_id, old_key)
             DO UPDATE SET issue_id = EXCLUDED.issue_id, created_at = EXCLUDED.created_at"
        )
        .insert()
        .await?;

        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(actor.id),
            action: ActivityAction::Moved,
            field_name: Some("key"),
            old_value: Some(json!(old_key)),
            new_value: Some(json!(new_key)),
            old_display: Some(old_key.clone()),
            new_display: Some(new_key.clone()),
            created_at: &now,
        })
        .await?;

        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(actor.id),
            action: ActivityAction::Moved,
            field_name: Some("project_id"),
            old_value: Some(json!(old_project_id)),
            new_value: Some(json!(target_project.id)),
            old_display: Some(old_key.clone()),
            new_display: Some(target_project.name.clone()),
            created_at: &now,
        })
        .await?;

        Ok(issue)
    })
    .await?;

    let _ = broadcast::event(IssueUpdated {
        issue_id: moved.id,
        organization_id: moved.organization_id,
        project_id: moved.project_id,
        issue_key: moved.key.clone(),
        actor_id: actor.id,
        updated_fields: vec!["key".into(), "project_id".into()],
        description_version: moved.description_version,
        assignee_changed: false,
        mentioned_user_ids: Vec::new(),
        mentioned_team_ids: Vec::new(),
        automation_depth: 0,
    })
    .to_others()
    .await;
    crate::listeners::project_issues::announce_project_issues(old_project_id).await;

    let rollup = db::transaction(async |_| {
        crate::host::current()
            .recalculate_goal_rollups(&[moved.id], &[old_project_id, moved.project_id])
            .await
    })
    .await;
    if let Err(error) = rollup {
        tracing::warn!(issue_id = moved.id, %error, "Could not recalculate goals after issue move");
    }

    Ok(moved)
}
