use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{Sometimes, ValidRequest};
use serde::Serialize;
use serde_json::json;

use crate::actions::issues::update::{UpdateIssueParams, update_issue_as_user};
use crate::actions::issues::worklog::log_work;
use crate::models::{Issue, IssuePolicy, Label, OrganizationMember, Priority, Status, User};
use crate::services::quick_actions::{ParsedQuickActions, QuickActionCommand, parse_quick_actions};

#[laravel::input]
#[validate(authenticated)]
pub struct IssueCommandInput {
    #[validate(required, max_length(2000))]
    pub command: String,
    #[serde(default)]
    pub silent: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct AppliedQuickActionsDto {
    pub applied: Vec<String>,
    pub silent: bool,
    pub remaining_body: String,
    pub issue_key: String,
    pub issue_id: u64,
}

/// Applies parsed quick-action directives to an issue under the user's permissions.
/// Used by both the Command Window (`POST /issues/{issue}/commands`) and Markdown
/// Quick Actions inside `issue_comments::store`.
pub async fn apply_quick_actions(
    user: &User,
    mut issue: Issue,
    parsed: &ParsedQuickActions,
    force_silent: bool,
) -> laravel::Result<AppliedQuickActionsDto> {
    let silent = force_silent || parsed.silent;
    let mut applied = Vec::new();
    let mut params = UpdateIssueParams::default();
    let mut needs_update = false;
    let mut worklog_entries: Vec<(i32, String)> = Vec::new();
    let mut labels_to_add: Vec<String> = Vec::new();
    let mut labels_to_remove: Vec<String> = Vec::new();

    for cmd in &parsed.commands {
        match cmd {
            QuickActionCommand::Silent => {}
            QuickActionCommand::Unassign => {
                params.assignee_id = Sometimes::Present(None);
                needs_update = true;
                applied.push("Unassigned issue".into());
            }
            QuickActionCommand::Assign { target } => {
                let target_lower = target.trim().to_ascii_lowercase();
                if target_lower == "me" || target_lower == "self" {
                    params.assignee_id = Sometimes::Present(Some(user.id));
                    needs_update = true;
                    applied.push(format!("Assigned to {}", user.name));
                } else {
                    let members = OrganizationMember::query()
                        .filter(OrganizationMember::organization_id.eq(issue.organization_id))
                        .with(OrganizationMember::user)
                        .get()
                        .await?;
                    if let Some(m) = members.into_iter().find(|m| {
                        m.user.name.eq_ignore_ascii_case(target)
                            || m.user.email.eq_ignore_ascii_case(target)
                            || m.user
                                .email
                                .split('@')
                                .next()
                                .is_some_and(|handle| handle.eq_ignore_ascii_case(target))
                    }) {
                        params.assignee_id = Sometimes::Present(Some(m.user.id));
                        needs_update = true;
                        applied.push(format!("Assigned to {}", m.user.name));
                    }
                }
            }
            QuickActionCommand::Status { name } => {
                let statuses = Status::query()
                    .filter(Status::organization_id.eq(issue.organization_id))
                    .get()
                    .await?;
                if let Some(st) = statuses
                    .into_iter()
                    .find(|s| s.name.eq_ignore_ascii_case(name) || s.slug.eq_ignore_ascii_case(name))
                {
                    params.status_id = Sometimes::Present(st.id);
                    needs_update = true;
                    applied.push(format!("Status -> {}", st.name));
                }
            }
            QuickActionCommand::Priority { name } => {
                let priorities = Priority::query()
                    .filter(Priority::organization_id.eq(issue.organization_id))
                    .get()
                    .await?;
                if let Some(pr) = priorities
                    .into_iter()
                    .find(|p| p.name.eq_ignore_ascii_case(name) || p.slug.eq_ignore_ascii_case(name))
                {
                    params.priority_id = Sometimes::Present(pr.id);
                    needs_update = true;
                    applied.push(format!("Priority -> {}", pr.name));
                }
            }
            QuickActionCommand::Due { date } => {
                params.due_date = Sometimes::Present(*date);
                needs_update = true;
                applied.push(match date {
                    Some(d) => format!("Due date -> {d}"),
                    None => "Cleared due date".into(),
                });
            }
            QuickActionCommand::Points { value } => {
                params.story_points = Sometimes::Present(*value);
                needs_update = true;
                applied.push(match value {
                    Some(v) => format!("Story points -> {v}"),
                    None => "Cleared story points".into(),
                });
            }
            QuickActionCommand::Hold { reason } => {
                params.is_on_hold = Sometimes::Present(true);
                if let Some(r) = reason {
                    params.on_hold_reason = Sometimes::Present(Some(r.clone()));
                }
                needs_update = true;
                applied.push("Marked on hold".into());
            }
            QuickActionCommand::Unhold => {
                params.is_on_hold = Sometimes::Present(false);
                params.on_hold_reason = Sometimes::Present(None);
                needs_update = true;
                applied.push("Resumed from hold".into());
            }
            QuickActionCommand::Label { name } => {
                labels_to_add.push(name.clone());
                applied.push(format!("Added label {name}"));
            }
            QuickActionCommand::Unlabel { name } => {
                labels_to_remove.push(name.clone());
                applied.push(format!("Removed label {name}"));
            }
            QuickActionCommand::Spend { minutes, raw } => {
                worklog_entries.push((*minutes, raw.clone()));
                applied.push(format!("Logged {raw}"));
            }
        }
    }

    if !labels_to_add.is_empty() || !labels_to_remove.is_empty() {
        let mut current: Vec<String> = issue
            .labels()
            .get()
            .await?
            .into_iter()
            .map(|l: Label| l.name)
            .collect();
        for rem in &labels_to_remove {
            current.retain(|existing| !existing.eq_ignore_ascii_case(rem));
        }
        current.extend(labels_to_add);
        params.labels = Sometimes::Present(current);
        needs_update = true;
    }

    if needs_update {
        issue = update_issue_as_user(issue, user, params).await?;
    }

    if !worklog_entries.is_empty() {
        let now_ts: laravel::time::Timestamp = laravel::now().into();
        for (minutes, raw) in worklog_entries {
            let (updated_issue, _) = log_work(
                issue,
                user,
                minutes,
                now_ts,
                Some(format!("Logged via quick action ({raw})")),
                None,
            )
            .await?;
            issue = updated_issue;
        }
    }

    Ok(AppliedQuickActionsDto {
        applied,
        silent,
        remaining_body: parsed.remaining_body.clone(),
        issue_key: issue.key,
        issue_id: issue.id,
    })
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<IssueCommandInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::update, &issue).await?;
    let (form, _) = input.into_parts();

    let today = laravel::now()
        .timestamp()
        .in_tz("UTC")
        .map(|z| z.date())
        .unwrap_or(Date::ZERO);
    let parsed = parse_quick_actions(&form.command, today);
    let outcome = apply_quick_actions(&user, issue, &parsed, form.silent).await?;

    Ok(Json(json!({
        "applied": outcome.applied,
        "silent": outcome.silent,
        "issue_id": outcome.issue_id,
        "issue_key": outcome.issue_key,
    }))
    .into_response())
}
