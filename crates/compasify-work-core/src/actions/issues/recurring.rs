use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan};

use crate::actions::issues::create::{CreateIssueParams, create_issue_with_sprint};
use crate::models::{
    Issue, IssueChecklistItem, Project, RecurrenceScheduleMode, RecurringTaskRule, Sprint, SprintState, User,
};

pub fn compute_next_run_at(
    mode: RecurrenceScheduleMode,
    interval_days: Option<i32>,
    from: Timestamp,
) -> Option<Timestamp> {
    let days = match mode {
        RecurrenceScheduleMode::Daily => interval_days.unwrap_or(1).max(1) as i64,
        RecurrenceScheduleMode::Weekly => interval_days.unwrap_or(7).max(1) as i64,
        RecurrenceScheduleMode::Monthly => interval_days.unwrap_or(30).max(1) as i64,
        RecurrenceScheduleMode::Cron => interval_days.unwrap_or(1).max(1) as i64,
        RecurrenceScheduleMode::AfterCompletion => return None,
    };
    from.checked_add((days * 24).hours()).ok()
}

pub async fn spawn_occurrence(rule: &mut RecurringTaskRule) -> laravel::Result<Issue> {
    let project = Project::find_or_fail(rule.project_id).await?;
    let reporter_id = rule.created_by.or(project.lead_id);
    let reporter = match reporter_id {
        Some(uid) => User::find(uid).await?,
        None => None,
    };
    let reporter = match reporter {
        Some(u) => u,
        None => User::query().order_by(User::id.asc()).first().await?.or_abort(404)?,
    };

    let active_sprint_id = if rule.auto_assign_active_sprint {
        Sprint::query()
            .filter(Sprint::project_id.eq(project.id) & Sprint::state.eq(SprintState::Active))
            .order_by(Sprint::id.asc())
            .first()
            .await?
            .map(|s| s.id)
    } else {
        None
    };

    let created = create_issue_with_sprint(
        CreateIssueParams {
            project: project.clone(),
            reporter: reporter.clone(),
            issue_type_id: rule.issue_type_id,
            status_id: None,
            priority_id: rule.priority_id,
            summary: rule.summary.clone(),
            description_json: rule.description_json.clone(),
            assignee_id: rule.assignee_id,
            team_id: None,
            parent_id: None,
            epic_id: None,
            story_points: None,
            original_estimate_minutes: None,
            start_date: None,
            due_date: None,
            labels: Vec::new(),
            component_ids: Vec::new(),
            fix_version_ids: Vec::new(),
            affects_version_ids: Vec::new(),
            automation_depth: 1,
        },
        active_sprint_id,
    )
    .await?;

    // Clone & reset checklists/subtasks from source_issue_id when configured
    if let Some(src_id) = rule.source_issue_id {
        if rule.reset_checklists {
            let items = IssueChecklistItem::query()
                .filter(IssueChecklistItem::issue_id.eq(src_id))
                .order_by(IssueChecklistItem::position.asc())
                .get()
                .await?;
            for item in items {
                let _ = create!(IssueChecklistItem {
                    issue_id: created.id,
                    title: &item.title,
                    is_completed: false,
                    position: item.position,
                    assignee_id: item.assignee_id,
                    due_date: item.due_date,
                    created_by: Some(reporter.id),
                })
                .await;
            }
        }
        if rule.reset_subtasks {
            let subtasks = Issue::query()
                .filter(Issue::parent_id.eq(src_id) & Issue::deleted_at.is_null())
                .order_by(Issue::id.asc())
                .get()
                .await?;
            for sub in subtasks {
                let _ = create_issue_with_sprint(
                    CreateIssueParams {
                        project: project.clone(),
                        reporter: reporter.clone(),
                        issue_type_id: sub.issue_type_id,
                        status_id: None,
                        priority_id: Some(sub.priority_id),
                        summary: sub.summary,
                        description_json: sub.description_json,
                        assignee_id: sub.assignee_id,
                        team_id: sub.team_id,
                        parent_id: Some(created.id),
                        epic_id: None,
                        story_points: sub.story_points,
                        original_estimate_minutes: sub.original_estimate_minutes,
                        start_date: None,
                        due_date: None,
                        labels: Vec::new(),
                        component_ids: Vec::new(),
                        fix_version_ids: Vec::new(),
                        affects_version_ids: Vec::new(),
                        automation_depth: 1,
                    },
                    active_sprint_id,
                )
                .await;
            }
        }
    }

    let now_ts = laravel::now().timestamp();
    let next_run_at = compute_next_run_at(rule.schedule_mode, rule.interval_days, now_ts);
    let next_source_id = if rule.schedule_mode == RecurrenceScheduleMode::AfterCompletion {
        Some(created.id)
    } else {
        rule.source_issue_id
    };
    update!(*rule {
        source_issue_id: next_source_id,
        last_run_at: Some(now_ts),
        next_run_at,
    })
    .await?;

    Ok(created)
}

/// Evaluates all enabled scheduled recurring rules (`next_run_at <= now`) and
/// materializes their next issue occurrences.
pub async fn process_due_recurring_tasks(project_id_filter: Option<u64>) -> laravel::Result<Vec<Issue>> {
    let now_ts = laravel::now().timestamp();
    let mut query = RecurringTaskRule::query().filter(
        RecurringTaskRule::enabled.eq(true)
            & RecurringTaskRule::schedule_mode.ne(RecurrenceScheduleMode::AfterCompletion)
            & RecurringTaskRule::next_run_at.is_not_null()
            & RecurringTaskRule::next_run_at.le(now_ts)
            & RecurringTaskRule::organization_id
                .is_not_in(compasify_core::services::organization_lifecycle::disabled_ids().await?),
    );
    if let Some(pid) = project_id_filter {
        query = query.filter(RecurringTaskRule::project_id.eq(pid));
    }
    let due_rules = query
        .order_by(RecurringTaskRule::next_run_at.asc())
        .limit(100)
        .get()
        .await?;
    let mut created = Vec::new();
    for mut rule in due_rules {
        if let Ok(issue) = spawn_occurrence(&mut rule).await {
            created.push(issue);
        }
    }
    Ok(created)
}

/// Called when an issue transitions into a Done status: spawns the next occurrence
/// for any enabled `after_completion` rule referencing `completed_issue.id`.
pub async fn trigger_after_completion_recurrence(completed_issue: &Issue) -> laravel::Result<Vec<Issue>> {
    let rules = RecurringTaskRule::query()
        .filter(
            RecurringTaskRule::enabled.eq(true)
                & RecurringTaskRule::project_id.eq(completed_issue.project_id)
                & RecurringTaskRule::source_issue_id.eq(completed_issue.id)
                & RecurringTaskRule::schedule_mode.eq(RecurrenceScheduleMode::AfterCompletion),
        )
        .get()
        .await?;

    let mut created = Vec::new();
    for mut rule in rules {
        if let Ok(issue) = spawn_occurrence(&mut rule).await {
            created.push(issue);
        }
    }
    Ok(created)
}
