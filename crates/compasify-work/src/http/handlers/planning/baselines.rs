use std::collections::HashMap;

use laravel::db;
use laravel::model::row;
use laravel::prelude::*;
use serde_json::json;

use crate::models::{CapacityRate, Issue, Project, ProjectPolicy, ScheduleBaseline, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Snapshot {
    #[validate(min_value(0), max_value(10))]
    pub slot: i32,
    #[validate(max_length(120))]
    pub name: Option<String>,
}

fn estimate_duration_minutes(issue: &Issue, hours_per_day: i32) -> i64 {
    if let Some(duration) = issue.duration_minutes {
        return i64::from(duration);
    }
    if issue.is_milestone {
        return 0;
    }
    let day_mins = i64::from(hours_per_day.clamp(1, 24)) * 60;
    if let (Some(start), Some(end)) = (issue.start_date, issue.due_date) {
        let mut cursor = start;
        let mut workdays = 0_i64;
        let mut guard = 0;
        while cursor <= end && guard < 3650 {
            let wd = cursor.weekday().to_monday_one_offset();
            if wd <= 5 {
                workdays += 1;
            }
            cursor = cursor.tomorrow().unwrap_or(cursor);
            guard += 1;
        }
        return workdays.max(1) * day_mins;
    }
    i64::from(issue.original_estimate_minutes.unwrap_or(day_mins as i32))
}

fn resolve_hourly_cents(issue: &Issue, rates: &HashMap<String, i32>) -> i64 {
    if let Some(uid) = issue.assignee_id
        && let Some(cents) = rates.get(&format!("member:{uid}"))
    {
        return i64::from(*cents);
    }
    if let Some(tid) = issue.team_id
        && let Some(cents) = rates.get(&format!("team:{tid}"))
    {
        return i64::from(*cents);
    }
    0
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(form): Valid<Snapshot>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    db::transaction(async |_| {
        let project = project.lock_for_planning().await?;
        user.authorize(ProjectPolicy::browse, &project).await?;
        user.authorize(ProjectPolicy::administer, &project).await?;
        let issues = super::visible(&user, &project).await?;
        let config = super::config::load_or_default(project.id).await?;

        let mut latest_rates: HashMap<String, i32> = HashMap::new();
        for rate in CapacityRate::query()
            .filter(CapacityRate::project_id.eq(project.id))
            .order_by(CapacityRate::effective_from.asc())
            .get()
            .await?
        {
            if let Some(cents) = rate.hourly_cents {
                latest_rates.insert(rate.resource, cents);
            }
        }

        let mut total_duration_minutes = 0_i64;
        let mut total_work_minutes = 0_i64;
        let mut total_cost_cents = 0_i64;
        let mut rows = Vec::with_capacity(issues.len());
        for issue in &issues {
            let duration_minutes = estimate_duration_minutes(issue, config.hours_per_day);
            let work_minutes = i64::from(
                issue
                    .original_estimate_minutes
                    .or(issue.remaining_estimate_minutes)
                    .unwrap_or(duration_minutes as i32),
            );
            let hourly_cents = resolve_hourly_cents(issue, &latest_rates);
            let cost_cents = (work_minutes * hourly_cents + 30) / 60;
            total_duration_minutes += duration_minutes;
            total_work_minutes += work_minutes;
            total_cost_cents += cost_cents;
            rows.push(json!({
                "id": issue.id,
                "start": issue.start_date,
                "end": issue.due_date,
                "duration_minutes": duration_minutes,
                "work_minutes": work_minutes,
                "cost_cents": cost_cents,
            }));
        }

        let summary_json = json!({
            "task_count": rows.len(),
            "total_duration_minutes": total_duration_minutes,
            "total_work_minutes": total_work_minutes,
            "total_cost_cents": total_cost_cents,
            "captured_at": laravel::now(),
        });
        let name = form
            .name
            .map(|n| n.trim().to_owned())
            .filter(|n| !n.is_empty());

        ScheduleBaseline::upsert(
            row!([ScheduleBaseline {
                project_id: project.id,
                slot: form.slot,
                name: name.clone(),
                captured_by: Some(user.id),
                summary_json: summary_json.clone(),
                dates: json!(rows),
            }]),
            (ScheduleBaseline::project_id, ScheduleBaseline::slot),
            (
                ScheduleBaseline::name,
                ScheduleBaseline::captured_by,
                ScheduleBaseline::summary_json,
                ScheduleBaseline::dates,
            ),
        )
        .await?;
        Ok::<(), laravel::Error>(())
    })
    .await?;
    Ok(Redirect::back().into_response())
}
