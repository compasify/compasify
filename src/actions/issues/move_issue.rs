use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::json;

use crate::events::IssueUpdated;
use crate::models::{ActivityAction, Issue, IssueActivity, IssueType, Project, User};

#[derive(db::FromRow)]
struct CounterRow {
    issue_counter: i64,
}

pub async fn move_issue(
    issue: Issue,
    target_project: Project,
    target_issue_type_id: Option<u64>,
    actor: &User,
) -> laravel::Result<Issue> {
    Box::pin(move_issue_inner(issue, target_project, target_issue_type_id, actor)).await
}

async fn move_issue_inner(
    mut issue: Issue,
    target_project: Project,
    target_issue_type_id: Option<u64>,
    actor: &User,
) -> laravel::Result<Issue> {
    if target_project.organization_id != issue.organization_id {
        invalid!(target_project_id => "Target project must belong to the same organization.");
    }
    if target_project.id == issue.project_id {
        invalid!(target_project_id => "Issue is already in the selected project.");
    }

    let next_type_id = if let Some(tid) = target_issue_type_id {
        let valid = IssueType::query()
            .filter(IssueType::id.eq(tid) & IssueType::organization_id.eq(issue.organization_id))
            .exists()
            .await?;
        if !valid {
            invalid!(issue_type_id => "Invalid issue type.");
        }
        tid
    } else {
        issue.issue_type_id
    };
    if !target_project.allows_issue_type(next_type_id) {
        invalid!(issue_type_id => "Choose an issue type that is available in the target project.");
    }

    let old_key = issue.key.clone();
    let old_project_id = issue.project_id;
    let org_id = issue.organization_id as i64;
    let target_pid = target_project.id as i64;
    let target_key = target_project.key.clone();

    let moved = db::transaction(async |_| {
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
            issue_type_id: next_type_id,
            key: &new_key,
            issue_number: new_number,
            sprint_id: None::<u64>,
            security_level_id: None::<u64>,
        })
        .await?;

        let iid = issue.id as i64;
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

    crate::actions::goals::rollup::recalculate_for_issue_ids_and_projects(
        &[moved.id],
        &[old_project_id, moved.project_id],
    )
    .await?;

    Ok(moved)
}
