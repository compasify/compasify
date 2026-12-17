use std::collections::BTreeSet;

use laravel::db;
use laravel::model::row;
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde::Serialize;
use serde_json::{Value, json};

use crate::models::{AutoShiftMode, Project, ProjectPolicy, ProjectSchedulingConfig, User};

#[laravel::input]
#[derive(Clone, Debug, Serialize)]
pub struct CalendarHoliday {
    pub date: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SchedulingConfigDto {
    pub auto_shift_mode: AutoShiftMode,
    pub working_days: Vec<i32>,
    pub hours_per_day: i32,
    pub holidays: Vec<CalendarHoliday>,
    pub advanced_controls_enabled: bool,
}

impl Default for SchedulingConfigDto {
    fn default() -> Self {
        Self {
            auto_shift_mode: AutoShiftMode::ManualWarning,
            working_days: vec![1, 2, 3, 4, 5],
            hours_per_day: 8,
            holidays: Vec::new(),
            advanced_controls_enabled: false,
        }
    }
}

pub async fn load_or_default(project_id: u64) -> laravel::Result<SchedulingConfigDto> {
    let Some(row) = ProjectSchedulingConfig::first_where(ProjectSchedulingConfig::project_id.eq(project_id)).await?
    else {
        return Ok(SchedulingConfigDto::default());
    };
    let working_days: Vec<i32> = serde_json::from_value(row.working_days).unwrap_or_else(|_| vec![1, 2, 3, 4, 5]);
    let holidays: Vec<CalendarHoliday> = serde_json::from_value(row.holidays).unwrap_or_default();
    Ok(SchedulingConfigDto {
        auto_shift_mode: row.auto_shift_mode,
        working_days,
        hours_per_day: row.hours_per_day,
        holidays,
        advanced_controls_enabled: row.advanced_controls_enabled,
    })
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateSchedulingConfigInput {
    pub auto_shift_mode: Sometimes<AutoShiftMode>,
    pub working_days: Sometimes<Vec<i32>>,
    pub hours_per_day: Sometimes<i32>,
    pub holidays: Sometimes<Vec<CalendarHoliday>>,
    pub advanced_controls_enabled: Sometimes<bool>,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<UpdateSchedulingConfigInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    user.authorize(ProjectPolicy::administer, &project).await?;
    if project.is_archived() {
        return Err(laravel::abort(403));
    }
    let (form, request) = input.into_parts();

    let saved = db::transaction(async |_| {
        let project = project.lock_for_planning().await?;
        let current = load_or_default(project.id).await?;

        let auto_shift_mode = match form.auto_shift_mode {
            Sometimes::Present(v) => v,
            Sometimes::Missing => current.auto_shift_mode,
        };
        let working_days = match form.working_days {
            Sometimes::Present(days) => {
                let mut set = BTreeSet::new();
                for d in days {
                    if !(1..=7).contains(&d) {
                        invalid!(working_days => "Working days must be ISO weekday numbers 1..=7.");
                    }
                    set.insert(d);
                }
                if set.is_empty() {
                    invalid!(working_days => "Select at least one working day.");
                }
                set.into_iter().collect::<Vec<_>>()
            }
            Sometimes::Missing => current.working_days,
        };
        let hours_per_day = match form.hours_per_day {
            Sometimes::Present(h) => {
                if !(1..=24).contains(&h) {
                    invalid!(hours_per_day => "Hours per day must be between 1 and 24.");
                }
                h
            }
            Sometimes::Missing => current.hours_per_day,
        };
        let holidays = match form.holidays {
            Sometimes::Present(items) => {
                if items.len() > 500 {
                    invalid!(holidays => "At most 500 holiday exceptions are allowed per project.");
                }
                let mut seen = BTreeSet::new();
                let mut cleaned = Vec::with_capacity(items.len());
                for item in items {
                    let trimmed = item.date.trim().to_owned();
                    if trimmed.parse::<Date>().is_err() {
                        invalid!(holidays => "Every holiday must use a valid YYYY-MM-DD date.");
                    }
                    if seen.insert(trimmed.clone()) {
                        cleaned.push(CalendarHoliday {
                            date: trimmed,
                            name: item.name.trim().chars().take(120).collect(),
                        });
                    }
                }
                cleaned
            }
            Sometimes::Missing => current.holidays,
        };
        let advanced_controls_enabled = match form.advanced_controls_enabled {
            Sometimes::Present(v) => v,
            Sometimes::Missing => current.advanced_controls_enabled,
        };

        let working_days_json: Value = json!(working_days);
        let holidays_json: Value = json!(holidays);

        ProjectSchedulingConfig::upsert(
            row!([ProjectSchedulingConfig {
                project_id: project.id,
                auto_shift_mode,
                working_days: working_days_json,
                hours_per_day,
                holidays: holidays_json,
                advanced_controls_enabled,
                updated_by: Some(user.id),
            }]),
            [ProjectSchedulingConfig::project_id],
            (
                ProjectSchedulingConfig::auto_shift_mode,
                ProjectSchedulingConfig::working_days,
                ProjectSchedulingConfig::hours_per_day,
                ProjectSchedulingConfig::holidays,
                ProjectSchedulingConfig::advanced_controls_enabled,
                ProjectSchedulingConfig::updated_by,
            ),
        )
        .await?;

        Ok::<SchedulingConfigDto, laravel::Error>(SchedulingConfigDto {
            auto_shift_mode,
            working_days,
            hours_per_day,
            holidays,
            advanced_controls_enabled,
        })
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(saved).into_response());
    }
    Ok(Redirect::back().into_response())
}
