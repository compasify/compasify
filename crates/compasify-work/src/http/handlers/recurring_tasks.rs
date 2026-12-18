use laravel::http::Created;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::Sometimes;
use serde_json::{Value, json};

use crate::actions::issues::recurring::{compute_next_run_at, process_due_recurring_tasks};
use crate::models::{Issue, IssueType, Project, ProjectPolicy, RecurrenceScheduleMode, RecurringTaskRule, User};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreRecurringTaskInput {
    pub source_issue_id: Option<u64>,
    pub issue_type_id: Option<u64>,
    #[validate(required, max_length(255))]
    pub summary: String,
    pub description_json: Option<Value>,
    pub priority_id: Option<u64>,
    pub assignee_id: Option<u64>,
    #[serde(default = "default_mode")]
    pub schedule_mode: RecurrenceScheduleMode,
    #[validate(max_length(128))]
    pub cron_expression: Option<String>,
    pub interval_days: Option<i32>,
    #[serde(default = "default_true")]
    pub reset_subtasks: bool,
    #[serde(default = "default_true")]
    pub reset_checklists: bool,
    #[serde(default)]
    pub auto_assign_active_sprint: bool,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub next_run_at: Option<laravel::time::Timestamp>,
}

fn default_mode() -> RecurrenceScheduleMode {
    RecurrenceScheduleMode::Weekly
}
fn default_true() -> bool {
    true
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateRecurringTaskInput {
    #[validate(required, max_length(255))]
    pub summary: Sometimes<String>,
    pub schedule_mode: Sometimes<RecurrenceScheduleMode>,
    pub cron_expression: Sometimes<Option<String>>,
    pub interval_days: Sometimes<Option<i32>>,
    pub reset_subtasks: Sometimes<bool>,
    pub reset_checklists: Sometimes<bool>,
    pub auto_assign_active_sprint: Sometimes<bool>,
    pub enabled: Sometimes<bool>,
    pub next_run_at: Sometimes<Option<laravel::time::Timestamp>>,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let source_issue_id = request.uri().query().and_then(|qs| {
        qs.split('&').find_map(|pair| {
            let (k, v) = pair.split_once('=')?;
            (k == "source_issue_id").then(|| v.parse::<u64>().ok()).flatten()
        })
    });
    let mut query = RecurringTaskRule::query().filter(RecurringTaskRule::project_id.eq(project.id));
    if let Some(src_id) = source_issue_id {
        query = query.filter(RecurringTaskRule::source_issue_id.eq(src_id));
    }
    let rules = query.order_by(RecurringTaskRule::id.desc()).get().await?;
    Ok(Json(json!({ "rules": rules })))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<StoreRecurringTaskInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::create_issues, &project).await?;
    if let Some(src_id) = input.source_issue_id {
        let src = Issue::find_or_fail(src_id).await?;
        laravel::abort_unless(src.project_id == project.id, 404)?;
    }
    let issue_type_id = match input.issue_type_id {
        Some(id) => id,
        None => {
            IssueType::query()
                .filter(IssueType::organization_id.eq(project.organization_id) & IssueType::is_subtask.eq(false))
                .order_by(IssueType::id.asc())
                .first()
                .await?
                .or_abort(404)?
                .id
        }
    };
    let next_run_at = input
        .next_run_at
        .or_else(|| compute_next_run_at(input.schedule_mode, input.interval_days, laravel::now().timestamp()));

    let rule = create!(RecurringTaskRule {
        organization_id: project.organization_id,
        project_id: project.id,
        source_issue_id: input.source_issue_id,
        issue_type_id,
        summary: input.summary.trim(),
        description_json: input.description_json,
        priority_id: input.priority_id,
        assignee_id: input.assignee_id,
        schedule_mode: input.schedule_mode,
        cron_expression: input
            .cron_expression
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        interval_days: input.interval_days,
        reset_subtasks: input.reset_subtasks,
        reset_checklists: input.reset_checklists,
        auto_assign_active_sprint: input.auto_assign_active_sprint,
        enabled: input.enabled,
        next_run_at,
        created_by: Some(user.id),
    })
    .await?;

    Ok(Created(json!({ "rule": rule })))
}

async fn authorize_manage_recurring_rule(
    user: &User,
    project: &Project,
    rule: &RecurringTaskRule,
) -> laravel::Result<()> {
    if user.can(ProjectPolicy::administer, project).await? {
        return Ok(());
    }
    if rule.created_by == Some(user.id) && user.can(ProjectPolicy::create_issues, project).await? {
        return Ok(());
    }
    Err(laravel::abort(403))
}

pub async fn update_rule(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut rule: RecurringTaskRule,
    Valid(input): Valid<UpdateRecurringTaskInput>,
) -> laravel::Result<Json<Value>> {
    laravel::abort_unless(rule.project_id == project.id, 404)?;
    authorize_manage_recurring_rule(&user, &project, &rule).await?;

    let mut schedule_changed = false;
    if let Sometimes::Present(summary) = input.summary {
        update!(rule {
            summary: summary.trim()
        })
        .await?;
    }
    if let Sometimes::Present(schedule_mode) = input.schedule_mode {
        schedule_changed = true;
        update!(rule { schedule_mode }).await?;
    }
    if let Sometimes::Present(cron_expression) = input.cron_expression {
        schedule_changed = true;
        update!(rule { cron_expression }).await?;
    }
    if let Sometimes::Present(interval_days) = input.interval_days {
        schedule_changed = true;
        update!(rule { interval_days }).await?;
    }
    if let Sometimes::Present(reset_subtasks) = input.reset_subtasks {
        update!(rule { reset_subtasks }).await?;
    }
    if let Sometimes::Present(reset_checklists) = input.reset_checklists {
        update!(rule { reset_checklists }).await?;
    }
    if let Sometimes::Present(auto_assign_active_sprint) = input.auto_assign_active_sprint {
        update!(rule {
            auto_assign_active_sprint
        })
        .await?;
    }
    if let Sometimes::Present(enabled) = input.enabled {
        update!(rule { enabled }).await?;
    }
    if let Sometimes::Present(next_run_at) = input.next_run_at {
        update!(rule { next_run_at }).await?;
    } else if schedule_changed {
        let recomputed = compute_next_run_at(rule.schedule_mode, rule.interval_days, laravel::now().timestamp());
        update!(rule {
            next_run_at: recomputed
        })
        .await?;
    }

    Ok(Json(json!({ "rule": rule })))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    rule: RecurringTaskRule,
) -> laravel::Result<Json<Value>> {
    laravel::abort_unless(rule.project_id == project.id, 404)?;
    authorize_manage_recurring_rule(&user, &project, &rule).await?;
    rule.delete().await?;
    Ok(Json(json!({ "deleted": true })))
}

pub async fn tick(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let created = process_due_recurring_tasks(Some(project.id)).await?;
    let keys: Vec<String> = created.into_iter().map(|i| i.key).collect();
    Ok(Json(json!({
        "created_count": keys.len(),
        "created_keys": keys,
    })))
}
