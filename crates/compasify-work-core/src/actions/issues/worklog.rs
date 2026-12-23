use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use laravel::time::Timestamp;
use serde_json::json;

use crate::events::IssueUpdated;
use crate::models::{ActivityAction, CapacityRate, Issue, IssueActivity, JobRole, TimesheetPeriod, User, Worklog};

#[derive(Clone, Copy)]
enum BareNumber {
    Minutes,
    Hours,
}

/// Parses a duration from the API and other machine callers, where a number without a unit means minutes.
pub fn parse_jira_duration(input: &str) -> Option<i32> {
    parse_duration(input, BareNumber::Minutes).filter(|&minutes| minutes > 0)
}

/// Parses a duration a person typed in a form, where a number without a unit means hours. Zero is accepted.
pub fn parse_entered_duration(input: &str) -> Option<i32> {
    parse_duration(input, BareNumber::Hours)
}

pub fn invalid_duration_message(locale: &str) -> &'static str {
    if locale == "vi" {
        "Thời gian không hợp lệ. Hãy nhập ví dụ 2h, 1,5h, 1h30 hoặc 45m; chỉ nhập số thì tính là giờ."
    } else {
        "Enter a valid duration such as 2h, 1.5h, 1h30 or 45m. A number on its own means hours."
    }
}

fn parse_duration(input: &str, bare: BareNumber) -> Option<i32> {
    let text = input.trim().to_lowercase().replace(',', ".");
    if text.is_empty() {
        return None;
    }
    if let Some((hours, minutes)) = text.split_once(':') {
        let is_number = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        if !is_number(hours) || !is_number(minutes) || minutes.len() != 2 {
            return None;
        }
        let minutes: i32 = minutes.parse().ok().filter(|&m| m < 60)?;
        return hours.parse::<i32>().ok()?.checked_mul(60)?.checked_add(minutes);
    }

    let mut total = 0.0_f64;
    let mut previous_unit = None;
    let mut rest = text.as_str();
    while !rest.is_empty() {
        let number_len = rest
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(rest.len());
        let (number, tail) = rest.split_at(number_len);
        if !number.starts_with(|c: char| c.is_ascii_digit()) || !number.ends_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        let is_whole = !number.contains('.');
        let value: f64 = number.parse().ok()?;

        let tail = tail.trim_start();
        let Some(unit) = tail.chars().next() else {
            total += match (previous_unit, bare) {
                (Some('h'), _) if is_whole && value < 60.0 => value,
                (None, BareNumber::Minutes) if is_whole => value,
                (None, BareNumber::Hours) => value * 60.0,
                _ => return None,
            };
            break;
        };
        let minutes_per_unit = match unit {
            'w' => 5.0 * 8.0 * 60.0,
            'd' => 8.0 * 60.0,
            'h' => 60.0,
            'm' if is_whole => 1.0,
            _ => return None,
        };
        total += value * minutes_per_unit;
        previous_unit = Some(unit);
        rest = tail[unit.len_utf8()..].trim_start();
    }

    let total = total.round();
    (total <= f64::from(i32::MAX)).then_some(total as i32)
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

pub struct LogWorkOptions {
    pub activity_type_id: Option<u64>,
    pub is_billable: bool,
}

impl Default for LogWorkOptions {
    fn default() -> Self {
        Self {
            activity_type_id: None,
            is_billable: true,
        }
    }
}

/// Resolve effective-dated `(cost_rate_cents, bill_rate_cents, currency_code)` for an author on a project at `date`.
pub async fn resolve_effective_dual_rate(
    project_id: u64,
    author_id: u64,
    team_id: Option<u64>,
    started_at: Timestamp,
) -> laravel::Result<(Option<i32>, Option<i32>, String)> {
    let date = started_at
        .in_tz("UTC")
        .map(|z| z.date())
        .unwrap_or_else(|_| laravel::now().date());
    let member_key = format!("member:{author_id}");

    let member_rate = CapacityRate::query()
        .filter(
            CapacityRate::project_id.eq(project_id)
                & CapacityRate::resource.eq(&member_key)
                & CapacityRate::effective_from.le(date),
        )
        .order_by(CapacityRate::effective_from.desc())
        .first()
        .await?;

    let chosen = match member_rate {
        Some(r) => Some(r),
        None => {
            if let Some(tid) = team_id {
                let team_key = format!("team:{tid}");
                CapacityRate::query()
                    .filter(
                        CapacityRate::project_id.eq(project_id)
                            & CapacityRate::resource.eq(&team_key)
                            & CapacityRate::effective_from.le(date),
                    )
                    .order_by(CapacityRate::effective_from.desc())
                    .first()
                    .await?
            } else {
                None
            }
        }
    };

    if let Some(rate) = chosen {
        let mut cost = rate.cost_rate_cents.or(rate.hourly_cents);
        let mut bill = rate.bill_rate_cents.or(rate.hourly_cents);
        let mut currency = rate.currency_code.clone();
        if (cost.is_none() || bill.is_none())
            && let Some(role_id) = rate.job_role_id
            && let Some(role) = JobRole::find(role_id).await?
        {
            if cost.is_none() {
                cost = Some(role.default_cost_rate_cents as i32);
            }
            if bill.is_none() {
                bill = Some(role.default_bill_rate_cents as i32);
            }
            if currency.is_empty() {
                currency = role.currency_code;
            }
        }
        return Ok((
            cost,
            bill,
            if currency.is_empty() {
                "USD".to_owned()
            } else {
                currency
            },
        ));
    }

    Ok((None, None, "USD".to_owned()))
}

pub async fn log_work(
    issue: Issue,
    author: &User,
    time_spent_minutes: i32,
    started_at: Timestamp,
    description: Option<String>,
    remaining_estimate_minutes: Option<i32>,
) -> laravel::Result<(Issue, Worklog)> {
    log_work_with_options(
        issue,
        author,
        time_spent_minutes,
        started_at,
        description,
        remaining_estimate_minutes,
        LogWorkOptions::default(),
    )
    .await
}

pub async fn log_work_with_options(
    mut issue: Issue,
    author: &User,
    time_spent_minutes: i32,
    started_at: Timestamp,
    description: Option<String>,
    remaining_estimate_minutes: Option<i32>,
    options: LogWorkOptions,
) -> laravel::Result<(Issue, Worklog)> {
    let entry_date = started_at
        .in_tz("UTC")
        .map(|z| z.date())
        .unwrap_or_else(|_| laravel::now().date());

    // Prevent retroactive worklogs inside an already-locked timesheet period.
    let locked_period = TimesheetPeriod::query()
        .filter(
            TimesheetPeriod::organization_id.eq(issue.organization_id)
                & TimesheetPeriod::user_id.eq(author.id)
                & TimesheetPeriod::period_start.le(entry_date)
                & TimesheetPeriod::period_end.ge(entry_date)
                & TimesheetPeriod::status.eq("locked"),
        )
        .first()
        .await?;
    if locked_period.is_some() {
        return Err(laravel::abort_with(
            422,
            "Timesheet period is locked and cannot accept new worklogs.",
        ));
    }

    let (cost_rate_cents, bill_rate_cents, currency_code) =
        resolve_effective_dual_rate(issue.project_id, author.id, issue.team_id, started_at).await?;

    let (issue, worklog) = db::transaction(async |_| {
        let worklog = create!(Worklog {
            issue_id: issue.id,
            author_id: author.id,
            time_spent_minutes,
            started_at,
            description: description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            activity_type_id: options.activity_type_id,
            is_billable: options.is_billable,
            approval_status: "draft",
            cost_rate_cents,
            bill_rate_cents,
            currency_code: &currency_code,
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
    if worklog.approval_status == "locked" || worklog.approval_status == "approved" {
        return Err(laravel::abort_with(
            422,
            "Approved or locked worklogs cannot be deleted.",
        ));
    }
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

#[cfg(test)]
mod tests {
    use super::{parse_entered_duration, parse_jira_duration};

    #[test]
    fn both_parsers_accept_the_ways_people_write_hours() {
        for parse in [parse_entered_duration, parse_jira_duration] {
            for (input, minutes) in [
                ("1.5h", 90),
                ("1,5h", 90),
                ("1h30", 90),
                ("1h 30m", 90),
                ("1:30", 90),
                ("1 h", 60),
                ("0:45", 45),
                ("45m", 45),
                ("1d 2h", 600),
                ("1w", 2400),
            ] {
                assert_eq!(parse(input), Some(minutes), "{input}");
            }
        }
    }

    #[test]
    fn a_bare_number_means_hours_only_when_a_person_typed_it() {
        assert_eq!(parse_entered_duration("2"), Some(120));
        assert_eq!(parse_entered_duration("1,5"), Some(90));
        assert_eq!(parse_entered_duration("0"), Some(0));

        assert_eq!(parse_jira_duration("2"), Some(2));
        assert_eq!(parse_jira_duration("90"), Some(90));
        assert_eq!(parse_jira_duration("1.5"), None);
        assert_eq!(parse_jira_duration("0"), None);
    }

    #[test]
    fn malformed_durations_are_rejected() {
        for input in [
            "",
            "  ",
            "abc",
            "h",
            "-1h",
            "1.2.3h",
            ".5h",
            "1h75",
            "1:5",
            "1:75",
            "1:30:00",
            "1d 3",
            "5x",
            "1.5m",
            "99999999999999h",
        ] {
            assert_eq!(parse_entered_duration(input), None, "{input}");
            assert_eq!(parse_jira_duration(input), None, "{input}");
        }
    }
}
