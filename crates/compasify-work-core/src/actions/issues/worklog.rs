use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use laravel::time::Timestamp;
use serde_json::json;

use crate::events::IssueUpdated;
use crate::models::{ActivityAction, Issue, IssueActivity, User, Worklog};

pub fn parse_jira_duration(input: &str) -> Option<i32> {
    let trimmed = input.trim().to_lowercase();
    if trimmed.is_empty() {
        return None;
    }

    if let Ok(mins) = trimmed.parse::<i32>() {
        return (mins > 0).then_some(mins);
    }

    let mut total_minutes: i32 = 0;
    let mut num_buf = String::new();
    let mut matched_any = false;

    for ch in trimmed.chars() {
        if ch.is_ascii_digit() {
            num_buf.push(ch);
        } else if ch.is_whitespace() {
            if !num_buf.is_empty() {
                return None;
            }
        } else {
            let val: i32 = num_buf.parse().ok()?;
            num_buf.clear();
            let multiplier = match ch {
                'w' => 5 * 8 * 60, // Jira standard 5d/w, 8h/d
                'd' => 8 * 60,     // Jira standard 8h/d
                'h' => 60,
                'm' => 1,
                _ => return None,
            };
            total_minutes = total_minutes.checked_add(val.checked_mul(multiplier)?)?;
            matched_any = true;
        }
    }

    if !num_buf.is_empty() {
        // Trailing number without unit treated as minutes if no unit matched, else invalid
        if !matched_any {
            let val: i32 = num_buf.parse().ok()?;
            total_minutes = val;
            matched_any = true;
        } else {
            return None;
        }
    }

    (matched_any && total_minutes > 0).then_some(total_minutes)
}

pub fn format_minutes(minutes: i32) -> String {
    if minutes <= 0 {
        return "0m".to_owned();
    }
    let d = minutes / (8 * 60);
    let rem = minutes % (8 * 60);
    let h = rem / 60;
    let m = rem % 60;
    let mut parts = Vec::new();
    if d > 0 {
        parts.push(format!("{d}d"));
    }
    if h > 0 {
        parts.push(format!("{h}h"));
    }
    if m > 0 {
        parts.push(format!("{m}m"));
    }
    parts.join(" ")
}

pub async fn log_work(
    mut issue: Issue,
    author: &User,
    time_spent_minutes: i32,
    started_at: Timestamp,
    description: Option<String>,
    remaining_estimate_minutes: Option<i32>,
) -> laravel::Result<(Issue, Worklog)> {
    let (issue, worklog) = db::transaction(async |_| {
        let worklog = create!(Worklog {
            issue_id: issue.id,
            author_id: author.id,
            time_spent_minutes,
            started_at,
            description: description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;

        let new_spent = issue.time_spent_minutes.saturating_add(time_spent_minutes);
        let new_remaining = match remaining_estimate_minutes {
            Some(explicit) => Some(explicit.max(0)),
            None => issue
                .remaining_estimate_minutes
                .map(|rem| rem.saturating_sub(time_spent_minutes).max(0)),
        };

        update!(issue {
            time_spent_minutes: new_spent,
            remaining_estimate_minutes: new_remaining,
        })
        .await?;

        if issue.parent_id.is_some() {
            crate::actions::issues::hierarchy::recalculate_ancestor_rollups(issue.parent_id).await?;
        }

        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(author.id),
            action: ActivityAction::Worklog,
            field_name: Some("time_spent_minutes"),
            old_value: Some(json!(new_spent - time_spent_minutes)),
            new_value: Some(json!(new_spent)),
            old_display: Some(format_minutes(new_spent - time_spent_minutes)),
            new_display: Some(format!(
                "Logged {} (total {})",
                format_minutes(time_spent_minutes),
                format_minutes(new_spent)
            )),
            created_at: laravel::now(),
        })
        .await?;

        Ok((issue, worklog))
    })
    .await?;

    let _ = broadcast::event(IssueUpdated {
        issue_id: issue.id,
        organization_id: issue.organization_id,
        project_id: issue.project_id,
        issue_key: issue.key.clone(),
        actor_id: author.id,
        updated_fields: vec!["worklog".into(), "time_spent_minutes".into()],
        description_version: issue.description_version,
        assignee_changed: false,
        mentioned_user_ids: Vec::new(),
        mentioned_team_ids: Vec::new(),
        automation_depth: 0,
    })
    .to_others()
    .await;

    Ok((issue, worklog))
}

pub async fn delete_worklog(mut issue: Issue, worklog: Worklog, actor: &User) -> laravel::Result<Issue> {
    let removed_minutes = worklog.time_spent_minutes;

    let issue = db::transaction(async |_| {
        worklog.delete().await?;

        let new_spent = issue.time_spent_minutes.saturating_sub(removed_minutes).max(0);
        let new_remaining = issue
            .remaining_estimate_minutes
            .map(|rem| rem.saturating_add(removed_minutes));

        update!(issue {
            time_spent_minutes: new_spent,
            remaining_estimate_minutes: new_remaining,
        })
        .await?;

        if issue.parent_id.is_some() {
            crate::actions::issues::hierarchy::recalculate_ancestor_rollups(issue.parent_id).await?;
        }

        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(actor.id),
            action: ActivityAction::Worklog,
            field_name: Some("time_spent_minutes"),
            old_value: Some(json!(new_spent + removed_minutes)),
            new_value: Some(json!(new_spent)),
            old_display: Some(format_minutes(new_spent + removed_minutes)),
            new_display: Some(format!("Removed worklog ({})", format_minutes(removed_minutes))),
            created_at: laravel::now(),
        })
        .await?;

        Ok(issue)
    })
    .await?;

    let _ = broadcast::event(IssueUpdated {
        issue_id: issue.id,
        organization_id: issue.organization_id,
        project_id: issue.project_id,
        issue_key: issue.key.clone(),
        actor_id: actor.id,
        updated_fields: vec!["time_spent_minutes".into()],
        description_version: issue.description_version,
        assignee_changed: false,
        mentioned_user_ids: Vec::new(),
        mentioned_team_ids: Vec::new(),
        automation_depth: 0,
    })
    .to_others()
    .await;

    Ok(issue)
}

/// Historical time was already accounted for in the imported estimate. Unlike
/// log_work this must not decrement remaining, broadcast, or emit a new activity.
/// The caller holds the issue lock and owns the source identity and transaction.
pub async fn import_work(
    issue: i64,
    author: i64,
    minutes: i32,
    started: Timestamp,
    created: Timestamp,
    description: &str,
) -> laravel::Result<i64> {
    laravel::abort_unless(minutes > 0 && description.chars().count() <= 2000, 422)?;
    let updated = db::query!(
        "UPDATE issues SET time_spent_minutes=time_spent_minutes+{minutes}
         WHERE id={issue} AND time_spent_minutes <= 2147483647-{minutes} AND deleted_at IS NULL"
    )
    .update()
    .await?;
    laravel::abort_unless(updated == 1, 409)?;
    db::query!(
        "INSERT INTO worklogs (issue_id,author_id,time_spent_minutes,started_at,description,created_at,updated_at)
         VALUES ({issue},{author},{minutes},{started},NULLIF({description},''),{created},{created}) RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .ok_or_else(|| laravel::abort(409))
}
