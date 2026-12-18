use std::collections::HashMap;

use laravel::db;
use laravel::http::{Created, Response};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use serde_json::{Value, json};

use crate::actions::issues::worklog::{LogWorkOptions, log_work_with_options};
use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{
    ActivityType, Issue, IssuePolicy, OrganizationMember, Project, TimesheetPeriod, User, UserSummary, Worklog,
    WorklogTimer, prorate_hourly_cents,
};
use crate::services::issue_security::IssueSecurityService;
use crate::services::permissions::PermissionService;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreActivityTypeInput {
    #[validate(required, max_length(80))]
    pub name: String,
    #[serde(default = "default_true")]
    pub is_billable_default: bool,
    #[serde(default)]
    pub position: i32,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StartTimerInput {
    pub issue_id: u64,
    pub activity_type_id: Option<u64>,
    #[serde(default = "default_true")]
    pub is_billable: bool,
    #[validate(max_length(1000))]
    pub description: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StopTimerInput {
    /// Optional explicit minutes override (useful when user adjusts forgotten timer or in tests).
    pub override_minutes: Option<i32>,
    #[validate(max_length(1000))]
    pub description: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreTimesheetEntryInput {
    pub issue_id: u64,
    #[validate(required, max_length(32))]
    pub entry_date: String,
    #[validate(min_value(1), max_value(1440))]
    pub minutes: i32,
    pub activity_type_id: Option<u64>,
    #[serde(default = "default_true")]
    pub is_billable: bool,
    #[validate(max_length(1000))]
    pub description: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SubmitTimesheetInput {
    #[validate(required, max_length(32))]
    pub period_start: String,
    #[validate(required, max_length(32))]
    pub period_end: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ReviewTimesheetInput {
    #[validate(required, max_length(24))]
    pub decision: String, // "approved" | "rejected"
    #[validate(max_length(1000))]
    pub review_note: Option<String>,
}

fn default_true() -> bool {
    true
}

fn parse_date(raw: &str) -> laravel::Result<Date> {
    raw.trim()
        .parse::<Date>()
        .map_err(|_| laravel::abort_with(422, "Invalid date format (expected YYYY-MM-DD)."))
}

fn current_week_bounds() -> (Date, Date) {
    let today = laravel::now().date();
    let days_from_monday = today.weekday().to_monday_zero_offset() as i64;
    let start = today.saturating_sub(laravel::time::Span::new().days(days_from_monday));
    let end = start.saturating_add(laravel::time::Span::new().days(6));
    (start, end)
}

pub async fn activity_types_index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let types = ActivityType::query()
        .filter(ActivityType::organization_id.eq(org.id) & ActivityType::is_active.eq(true))
        .order_by(ActivityType::position.asc())
        .order_by(ActivityType::name.asc())
        .get()
        .await?;
    Ok(Json(json!({ "activity_types": types })))
}

pub async fn activity_types_store(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreActivityTypeInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    .or_abort(403)?;
    laravel::abort_unless(member.role.is_admin(), 403)?;

    let act = create!(ActivityType {
        organization_id: org.id,
        name: input.name.trim(),
        is_billable_default: input.is_billable_default,
        is_active: true,
        position: input.position,
    })
    .await?;

    Ok(Created(json!({ "activity_type": act })))
}

pub async fn active_timer(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let timer = WorklogTimer::query()
        .filter(
            WorklogTimer::organization_id.eq(org.id)
                & WorklogTimer::user_id.eq(user.id)
                & WorklogTimer::stopped_at.is_null(),
        )
        .order_by(WorklogTimer::started_at.desc())
        .first()
        .await?;

    let issue_summary = match timer.as_ref() {
        Some(t) => Issue::find(t.issue_id)
            .await?
            .map(|i| json!({ "id": i.id, "key": i.key, "summary": i.summary })),
        None => None,
    };

    Ok(Json(json!({ "timer": timer, "issue": issue_summary })))
}

pub async fn start_timer(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StartTimerInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let issue = Issue::find_or_fail(input.issue_id).await?;
    laravel::abort_unless(issue.organization_id == org.id, 404)?;
    user.authorize(IssuePolicy::work, &issue).await?;

    // Stop any previously running timer for this user to avoid dual running clocks.
    let running = WorklogTimer::query()
        .filter(WorklogTimer::user_id.eq(user.id) & WorklogTimer::stopped_at.is_null())
        .get()
        .await?;
    for mut old in running {
        let now = laravel::now();
        update!(old { stopped_at: Some(now) }).await?;
    }

    let timer = create!(WorklogTimer {
        organization_id: org.id,
        user_id: user.id,
        issue_id: issue.id,
        activity_type_id: input.activity_type_id,
        is_billable: input.is_billable,
        description: input.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        started_at: laravel::now(),
        created_at: laravel::now(),
    })
    .await?;

    Ok(Created(json!({
        "timer": timer,
        "issue": { "id": issue.id, "key": issue.key, "summary": issue.summary },
    })))
}

pub async fn stop_timer(
    Authenticated(user): Authenticated<User>,
    mut timer: WorklogTimer,
    Valid(input): Valid<StopTimerInput>,
) -> laravel::Result<Json<Value>> {
    laravel::abort_unless(timer.user_id == user.id, 403)?;
    if timer.stopped_at.is_some() {
        return Err(laravel::abort_with(422, "Timer is already stopped."));
    }

    let now: Timestamp = laravel::now().into();
    let elapsed_secs = now.as_second().saturating_sub(timer.started_at.as_second()).max(60);
    let minutes = input
        .override_minutes
        .filter(|&m| m > 0)
        .unwrap_or(((elapsed_secs + 59) / 60) as i32);

    let issue = Issue::find_or_fail(timer.issue_id).await?;
    user.authorize(IssuePolicy::work, &issue).await?;

    let desc = input.description.or_else(|| timer.description.clone());
    let (updated_issue, worklog) = log_work_with_options(
        issue,
        &user,
        minutes,
        timer.started_at,
        desc,
        None,
        LogWorkOptions {
            activity_type_id: timer.activity_type_id,
            is_billable: timer.is_billable,
        },
    )
    .await?;

    update!(timer { stopped_at: Some(now) }).await?;

    Ok(Json(json!({
        "timer": timer,
        "worklog": worklog,
        "issue_time_spent_minutes": updated_issue.time_spent_minutes,
    })))
}

#[laravel::query]
pub struct TimesheetQuery {
    pub period_start: Option<String>,
    pub period_end: Option<String>,
    pub user_id: Option<u64>,
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    Query(q): Query<TimesheetQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    .or_abort(403)?;

    let (default_start, default_end) = current_week_bounds();
    let period_start = match q.period_start.as_deref() {
        Some(raw) if !raw.trim().is_empty() => parse_date(raw)?,
        _ => default_start,
    };
    let period_end = match q.period_end.as_deref() {
        Some(raw) if !raw.trim().is_empty() => parse_date(raw)?,
        _ => default_end,
    };

    let target_user_id = match q.user_id {
        Some(uid) if uid != user.id => {
            laravel::abort_unless(member.role.is_admin(), 403)?;
            let target_in_org = OrganizationMember::first_where(
                OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(uid),
            )
            .await?
            .is_some();
            laravel::abort_unless(target_in_org, 404)?;
            uid
        }
        _ => user.id,
    };

    let projects = PermissionService::browsable_projects(&user, org.id).await?;
    let project_ids: Vec<u64> = projects.iter().map(|p| p.id).collect();
    let project_map: HashMap<u64, &Project> = projects.iter().map(|p| (p.id, p)).collect();

    let all_worklogs = Worklog::query()
        .filter(Worklog::author_id.eq(target_user_id))
        .order_by(Worklog::started_at.asc())
        .get()
        .await?;
    let worklog_issue_ids: Vec<u64> = all_worklogs.iter().map(|w| w.issue_id).collect();

    let mut issues = if project_ids.is_empty() {
        Vec::new()
    } else {
        Issue::query()
            .filter(
                Issue::organization_id.eq(org.id)
                    & Issue::project_id.is_in(project_ids.clone())
                    & Issue::deleted_at.is_null(),
            )
            .order_by(Issue::updated_at.desc())
            .limit(200)
            .get()
            .await?
    };
    if !worklog_issue_ids.is_empty() {
        let wl_issues = Issue::query()
            .filter(Issue::organization_id.eq(org.id) & Issue::id.is_in(worklog_issue_ids))
            .get()
            .await?;
        for wli in wl_issues {
            if !issues.iter().any(|x| x.id == wli.id) {
                issues.push(wli);
            }
        }
    }
    let mut visible_issues = Vec::with_capacity(issues.len());
    for iss in issues {
        if IssueSecurityService::can_view(&user, &iss).await? {
            visible_issues.push(iss);
        }
    }
    let issues = visible_issues;
    let issue_map: HashMap<u64, &Issue> = issues.iter().map(|i| (i.id, i)).collect();

    let mut entries = Vec::new();
    let mut total_minutes = 0i32;
    let mut billable_minutes = 0i32;
    let mut total_cost_cents = 0i64;
    let mut total_bill_cents = 0i64;

    for w in &all_worklogs {
        let d = w
            .started_at
            .in_tz("UTC")
            .map(|z| z.date())
            .unwrap_or_else(|_| laravel::now().date());
        if d < period_start || d > period_end {
            continue;
        }
        let Some(iss) = issue_map.get(&w.issue_id) else {
            continue;
        };
        total_minutes += w.time_spent_minutes;
        if w.is_billable {
            billable_minutes += w.time_spent_minutes;
        }
        let cost = prorate_hourly_cents(
            i64::from(w.time_spent_minutes),
            i64::from(w.cost_rate_cents.unwrap_or(0)),
        );
        let bill = if w.is_billable {
            prorate_hourly_cents(
                i64::from(w.time_spent_minutes),
                i64::from(w.bill_rate_cents.unwrap_or(0)),
            )
        } else {
            0
        };
        total_cost_cents += cost;
        total_bill_cents += bill;

        entries.push(json!({
            "id": w.id,
            "issue_id": w.issue_id,
            "issue_key": iss.key,
            "issue_summary": iss.summary,
            "project_id": iss.project_id,
            "project_name": project_map.get(&iss.project_id).map(|p| p.name.as_str()).unwrap_or(""),
            "date": d.to_string(),
            "minutes": w.time_spent_minutes,
            "is_billable": w.is_billable,
            "activity_type_id": w.activity_type_id,
            "approval_status": w.approval_status,
            "description": w.description,
            "cost_cents": cost,
            "bill_cents": bill,
        }));
    }

    let current_period = TimesheetPeriod::first_where(
        TimesheetPeriod::organization_id.eq(org.id)
            & TimesheetPeriod::user_id.eq(target_user_id)
            & TimesheetPeriod::period_start.eq(period_start)
            & TimesheetPeriod::period_end.eq(period_end),
    )
    .await?;

    let pending_periods = if member.role.is_admin() {
        TimesheetPeriod::query()
            .filter(TimesheetPeriod::organization_id.eq(org.id))
            .order_by(TimesheetPeriod::period_start.desc())
            .limit(50)
            .get()
            .await?
    } else {
        TimesheetPeriod::query()
            .filter(TimesheetPeriod::organization_id.eq(org.id) & TimesheetPeriod::user_id.eq(user.id))
            .order_by(TimesheetPeriod::period_start.desc())
            .limit(20)
            .get()
            .await?
    };

    let activity_types = ActivityType::query()
        .filter(ActivityType::organization_id.eq(org.id) & ActivityType::is_active.eq(true))
        .order_by(ActivityType::position.asc())
        .get()
        .await?;

    let org_members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let members: Vec<UserSummary> = org_members.into_iter().map(|m| m.user.to_summary()).collect();

    let active_timer = WorklogTimer::query()
        .filter(
            WorklogTimer::organization_id.eq(org.id)
                & WorklogTimer::user_id.eq(user.id)
                & WorklogTimer::stopped_at.is_null(),
        )
        .first()
        .await?;
    let active_timer_issue = match active_timer.as_ref() {
        Some(t) => Issue::find(t.issue_id)
            .await?
            .filter(|i| i.organization_id == org.id)
            .map(|i| json!({ "id": i.id, "key": i.key, "summary": i.summary })),
        None => None,
    };

    let issue_options: Vec<Value> = issues
        .iter()
        .take(80)
        .map(|i| json!({ "id": i.id, "key": i.key, "summary": i.summary, "project_id": i.project_id }))
        .collect();

    let payload = json!({
        "period_start": period_start.to_string(),
        "period_end": period_end.to_string(),
        "current_period": current_period,
        "periods": pending_periods,
        "entries": entries,
        "activity_types": activity_types,
        "active_timer": active_timer,
        "active_timer_issue": active_timer_issue,
        "issue_options": issue_options,
        "members": members,
        "selected_user_id": target_user_id,
        "is_admin": member.role.is_admin(),
        "summary": {
            "total_minutes": total_minutes,
            "billable_minutes": billable_minutes,
            "non_billable_minutes": total_minutes.saturating_sub(billable_minutes),
            "total_cost_cents": total_cost_cents,
            "total_bill_cents": total_bill_cents,
        },
    });

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(payload).into_response());
    }

    Ok(inertia::render(
        "Workspace/Timesheets",
        props! {
            "organization" => json!({ "id": org.id, "name": org.name }),
            "timesheet" => payload,
        },
    )
    .into_response())
}

pub async fn store_entry(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<StoreTimesheetEntryInput>,
) -> laravel::Result<Created<Value>> {
    let issue = Issue::find_or_fail(input.issue_id).await?;
    user.authorize(IssuePolicy::work, &issue).await?;
    let date = parse_date(&input.entry_date)?;
    let started_at: Timestamp = date
        .at(9, 0, 0, 0)
        .in_tz("UTC")
        .map_err(|_| laravel::abort_with(422, "Invalid entry date."))?
        .timestamp();

    let (_, worklog) = log_work_with_options(
        issue,
        &user,
        input.minutes,
        started_at,
        input.description,
        None,
        LogWorkOptions {
            activity_type_id: input.activity_type_id,
            is_billable: input.is_billable,
        },
    )
    .await?;

    Ok(Created(json!({ "worklog": worklog })))
}

pub async fn submit_period(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<SubmitTimesheetInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let start = parse_date(&input.period_start)?;
    let end = parse_date(&input.period_end)?;
    laravel::abort_unless(end >= start, 422)?;

    // Reject overlapping submission against ANY already-approved or locked period (prevents unlock bypass!).
    let overlapping_sealed = TimesheetPeriod::query()
        .filter(
            TimesheetPeriod::organization_id.eq(org.id)
                & TimesheetPeriod::user_id.eq(user.id)
                & TimesheetPeriod::period_start.le(end)
                & TimesheetPeriod::period_end.ge(start)
                & TimesheetPeriod::status.is_in(vec!["approved".to_owned(), "locked".to_owned()]),
        )
        .first()
        .await?;
    if overlapping_sealed.is_some() {
        return Err(laravel::abort_with(
            422,
            "Cannot submit a period that overlaps an already approved or locked timesheet.",
        ));
    }

    let existing = TimesheetPeriod::first_where(
        TimesheetPeriod::organization_id.eq(org.id)
            & TimesheetPeriod::user_id.eq(user.id)
            & TimesheetPeriod::period_start.eq(start)
            & TimesheetPeriod::period_end.eq(end),
    )
    .await?;

    if let Some(ref p) = existing
        && p.status == "locked"
    {
        return Err(laravel::abort_with(422, "Timesheet period is already locked."));
    }

    // Gather all worklogs for this user inside [start, end] belonging to this org.
    let org_issue_ids: Vec<u64> = Issue::query()
        .filter(Issue::organization_id.eq(org.id) & Issue::deleted_at.is_null())
        .get()
        .await?
        .into_iter()
        .map(|i| i.id)
        .collect();
    let org_issue_set: std::collections::HashSet<u64> = org_issue_ids.into_iter().collect();

    let user_logs = Worklog::query().filter(Worklog::author_id.eq(user.id)).get().await?;

    let mut matched_ids = Vec::new();
    let mut total_minutes = 0i32;
    let mut billable_minutes = 0i32;
    for w in user_logs {
        if !org_issue_set.contains(&w.issue_id) {
            continue;
        }
        let d = w
            .started_at
            .in_tz("UTC")
            .map(|z| z.date())
            .unwrap_or_else(|_| laravel::now().date());
        if d >= start && d <= end {
            matched_ids.push(w.id);
            total_minutes += w.time_spent_minutes;
            if w.is_billable {
                billable_minutes += w.time_spent_minutes;
            }
        }
    }

    let now: Timestamp = laravel::now().into();
    let period = match existing {
        Some(mut p) => {
            update!(p {
                status: "submitted",
                submitted_at: Some(now),
                total_minutes,
                billable_minutes,
            })
            .await?;
            p
        }
        None => {
            create!(TimesheetPeriod {
                organization_id: org.id,
                user_id: user.id,
                period_start: start,
                period_end: end,
                status: "submitted",
                submitted_at: Some(now),
                total_minutes,
                billable_minutes,
            })
            .await?
        }
    };

    for wid in matched_ids {
        let pid = period.id as i64;
        let id_i64 = wid as i64;
        db::query!(
            "UPDATE worklogs SET timesheet_period_id = {pid}, approval_status = 'submitted'
             WHERE id = {id_i64} AND approval_status NOT IN ('approved', 'locked')"
        )
        .update()
        .await?;
    }

    Ok(Created(json!({ "period": period })))
}

pub async fn review_period(
    Authenticated(mut user): Authenticated<User>,
    mut period: TimesheetPeriod,
    Valid(input): Valid<ReviewTimesheetInput>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(period.organization_id == org.id, 404)?;
    let member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    .or_abort(403)?;
    laravel::abort_unless(member.role.is_admin(), 403)?;

    if period.status == "locked" {
        return Err(laravel::abort_with(422, "Locked timesheet cannot be reviewed again."));
    }

    let decision = match input.decision.as_str() {
        "approved" => "approved",
        "rejected" => "rejected",
        _ => return Err(laravel::abort_with(422, "Decision must be approved or rejected.")),
    };

    let now: Timestamp = laravel::now().into();
    update!(period {
        status: decision,
        reviewed_by: Some(user.id),
        reviewed_at: Some(now),
        review_note: input.review_note.as_deref().map(str::trim).filter(|s| !s.is_empty()),
    })
    .await?;

    let pid = period.id as i64;
    db::query!("UPDATE worklogs SET approval_status = {decision} WHERE timesheet_period_id = {pid}")
        .update()
        .await?;

    Ok(Json(json!({ "period": period })))
}

pub async fn lock_period(
    Authenticated(mut user): Authenticated<User>,
    mut period: TimesheetPeriod,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(period.organization_id == org.id, 404)?;
    let member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    .or_abort(403)?;
    laravel::abort_unless(member.role.is_admin(), 403)?;

    let now: Timestamp = laravel::now().into();
    update!(period {
        status: "locked",
        locked_at: Some(now),
    })
    .await?;

    let pid = period.id as i64;
    db::query!("UPDATE worklogs SET approval_status = 'locked' WHERE timesheet_period_id = {pid}")
        .update()
        .await?;

    Ok(Json(json!({ "period": period })))
}

pub async fn export_csv(
    Authenticated(mut user): Authenticated<User>,
    Query(q): Query<TimesheetQuery>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    .or_abort(403)?;

    let target_user_id = match q.user_id {
        Some(uid) if uid != user.id => {
            laravel::abort_unless(member.role.is_admin(), 403)?;
            let target_in_org = OrganizationMember::first_where(
                OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(uid),
            )
            .await?
            .is_some();
            laravel::abort_unless(target_in_org, 404)?;
            uid
        }
        _ => user.id,
    };

    let (default_start, default_end) = current_week_bounds();
    let start = match q.period_start.as_deref() {
        Some(raw) if !raw.trim().is_empty() => parse_date(raw)?,
        _ => default_start,
    };
    let end = match q.period_end.as_deref() {
        Some(raw) if !raw.trim().is_empty() => parse_date(raw)?,
        _ => default_end,
    };

    let issues = Issue::query()
        .filter(Issue::organization_id.eq(org.id) & Issue::deleted_at.is_null())
        .get()
        .await?;
    let issue_map: HashMap<u64, &Issue> = issues.iter().map(|i| (i.id, i)).collect();

    let worklogs = Worklog::query()
        .filter(Worklog::author_id.eq(target_user_id))
        .order_by(Worklog::started_at.asc())
        .get()
        .await?;

    let mut csv = String::from("Date,Issue Key,Summary,Minutes,Billable,Status,Cost Cents,Bill Cents\n");
    for w in worklogs {
        let d = w
            .started_at
            .in_tz("UTC")
            .map(|z| z.date())
            .unwrap_or_else(|_| laravel::now().date());
        if d < start || d > end {
            continue;
        }
        let Some(iss) = issue_map.get(&w.issue_id) else {
            continue;
        };
        let cost = prorate_hourly_cents(
            i64::from(w.time_spent_minutes),
            i64::from(w.cost_rate_cents.unwrap_or(0)),
        );
        let bill = if w.is_billable {
            prorate_hourly_cents(
                i64::from(w.time_spent_minutes),
                i64::from(w.bill_rate_cents.unwrap_or(0)),
            )
        } else {
            0
        };
        let raw_summary = iss.summary.replace('"', "\"\"");
        let safe_summary = if raw_summary.starts_with(['=', '+', '-', '@']) {
            format!("'{raw_summary}")
        } else {
            raw_summary
        };
        csv.push_str(&format!(
            "{},{},\"{}\",{},{},{},{},{}\n",
            d, iss.key, safe_summary, w.time_spent_minutes, w.is_billable, w.approval_status, cost, bill
        ));
    }

    Ok((
        [
            ("content-type", "text/csv; charset=utf-8"),
            ("content-disposition", "attachment; filename=\"timesheet-export.csv\""),
        ],
        csv,
    )
        .into_response())
}
