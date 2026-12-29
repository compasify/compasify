use laravel::db;
use laravel::model::{create, update};
use laravel::time::{Timestamp, ToSpan, civil::Date, tz::TimeZone};
use serde::Serialize;

use crate::models::{
    Issue, Project, ProjectCycleCadence, Sprint, SprintEvent, SprintEventType, SprintState, Status, StatusCategory,
};

#[derive(Clone, Debug, Serialize)]
pub struct CycleCadenceTickResult {
    pub projects_checked: usize,
    pub cycles_closed: usize,
    pub issues_rolled_over: usize,
    pub cycles_activated: usize,
    pub cycles_created: usize,
}

fn date_to_utc_ts(d: Date) -> Timestamp {
    d.at(0, 0, 0, 0)
        .to_zoned_datetime(TimeZone::UTC)
        .map(|z| z.timestamp())
        .unwrap_or(Timestamp::UNIX_EPOCH)
}

fn ts_to_utc_date(ts: Timestamp) -> Date {
    ts.in_tz("UTC").map(|z| z.date()).unwrap_or(Date::ZERO)
}

/// Ensures at least `cadence.upcoming_count` future non-cooldown cycles exist
/// for the project, inserting optional cooldown sprints between work cycles.
pub async fn ensure_upcoming_cycles(cadence: &mut ProjectCycleCadence) -> laravel::Result<usize> {
    if !cadence.enabled {
        return Ok(0);
    }

    let existing = Sprint::query()
        .filter(Sprint::project_id.eq(cadence.project_id))
        .order_by(Sprint::end_date.asc())
        .get()
        .await?;

    let upcoming_work = existing
        .iter()
        .filter(|s| s.state == SprintState::Future && !s.is_cooldown)
        .count();

    let needed = (cadence.upcoming_count.max(1) as usize).saturating_sub(upcoming_work);
    if needed == 0 {
        return Ok(0);
    }

    let today = ts_to_utc_date(laravel::now().into());
    let mut cursor_date = existing
        .iter()
        .filter(|s| s.state != SprintState::Closed)
        .filter_map(|s| s.end_date.map(ts_to_utc_date))
        .max()
        .unwrap_or_else(|| cadence.anchor_start_date.unwrap_or(today));

    let max_pos = existing.iter().map(|s| s.position).max().unwrap_or(0);
    let mut next_pos = max_pos + 1;
    let mut next_num = cadence.next_cycle_number.max(1);
    let mut created = 0_usize;

    let dur_days = i64::from(cadence.duration_days.clamp(1, 90));
    let cooldown_days = i64::from(cadence.cooldown_days.clamp(0, 30));
    let prefix = if cadence.name_prefix.trim().is_empty() {
        "Cycle"
    } else {
        cadence.name_prefix.trim()
    };

    for _ in 0..needed {
        // Insert cooldown window before next cycle if there is already a work cycle
        // immediately preceding cursor_date and cooldown_days > 0.
        let has_prior_work = existing
            .iter()
            .any(|s| s.state != SprintState::Closed && !s.is_cooldown)
            || created > 0;
        if cooldown_days > 0 && has_prior_work {
            let cd_start = cursor_date;
            let cd_end = cd_start.checked_add(cooldown_days.days()).unwrap_or(cd_start);
            create!(Sprint {
                project_id: cadence.project_id,
                name: format!("{prefix} {next_num} Cooldown"),
                state: SprintState::Future,
                position: next_pos,
                is_cooldown: true,
                cycle_number: Some(next_num),
                start_date: Some(date_to_utc_ts(cd_start)),
                end_date: Some(date_to_utc_ts(cd_end)),
            })
            .await?;
            next_pos += 1;
            cursor_date = cd_end;
        }

        let start = cursor_date;
        let end = start.checked_add(dur_days.days()).unwrap_or(start);
        create!(Sprint {
            project_id: cadence.project_id,
            name: format!("{prefix} {next_num}"),
            state: SprintState::Future,
            position: next_pos,
            is_cooldown: false,
            cycle_number: Some(next_num),
            start_date: Some(date_to_utc_ts(start)),
            end_date: Some(date_to_utc_ts(end)),
        })
        .await?;

        next_pos += 1;
        next_num += 1;
        cursor_date = end;
        created += 1;
    }

    update!(cadence {
        next_cycle_number: next_num,
    })
    .await?;

    Ok(created)
}

/// Runs the scheduled automated cycle rollover tick across all enabled
/// `project_cycle_cadences` rows (or a single project when `only_project_id` is
/// supplied).
///
/// For each project:
/// 1. Ensures upcoming cycles exist.
/// 2. If the active sprint's `end_date <= now`, closes it and (when
///    `auto_rollover == true`) rolls over all incomplete non-Done issues into
///    the next scheduled sprint (or backlog if none).
/// 3. If no sprint is active and a Future sprint has `start_date <= now`,
///    activates it automatically.
/// 4. Replenishes upcoming future cycles to `upcoming_count`.
pub async fn process_cycle_cadences(only_project_id: Option<u64>) -> laravel::Result<CycleCadenceTickResult> {
    let cadences = if let Some(pid) = only_project_id {
        ProjectCycleCadence::query()
            .filter(ProjectCycleCadence::project_id.eq(pid) & ProjectCycleCadence::enabled.eq(true))
            .get()
            .await?
    } else {
        ProjectCycleCadence::query()
            .filter(
                ProjectCycleCadence::enabled.eq(true)
                    & ProjectCycleCadence::organization_id
                        .is_not_in(compasify_core::services::organization_lifecycle::disabled_ids().await?),
            )
            .get()
            .await?
    };

    let now: Timestamp = laravel::now().into();
    let mut stats = CycleCadenceTickResult {
        projects_checked: cadences.len(),
        cycles_closed: 0,
        issues_rolled_over: 0,
        cycles_activated: 0,
        cycles_created: 0,
    };

    for mut cadence in cadences {
        let Some(project) = Project::find(cadence.project_id).await? else {
            continue;
        };

        stats.cycles_created += ensure_upcoming_cycles(&mut cadence).await?;

        let done_status_ids: Vec<u64> = Status::query()
            .filter(Status::organization_id.eq(project.organization_id) & Status::category.eq(StatusCategory::Done))
            .get()
            .await?
            .into_iter()
            .map(|s| s.id)
            .collect();

        let sprints = Sprint::query()
            .filter(Sprint::project_id.eq(project.id))
            .order_by(Sprint::start_date.asc())
            .get()
            .await?;

        let active_sprints: Vec<Sprint> = sprints
            .iter()
            .filter(|s| s.state == SprintState::Active)
            .cloned()
            .collect();

        let mut future_sprints: Vec<Sprint> = sprints.into_iter().filter(|s| s.state == SprintState::Future).collect();
        future_sprints.sort_by_key(|s| (s.start_date, s.position, s.id));

        let mut has_active = !active_sprints.is_empty();

        for mut active in active_sprints {
            let expired = active.end_date.is_some_and(|end| end <= now);
            if !expired {
                continue;
            }
            let rollover_target = if cadence.auto_rollover {
                future_sprints
                    .iter()
                    .find(|s| !s.is_cooldown)
                    .or_else(|| future_sprints.first())
                    .map(|s| s.id)
            } else {
                None
            };

            let rolled = db::transaction(async |_| {
                let issues = Issue::query()
                    .filter(
                        Issue::project_id.eq(project.id) & Issue::sprint_id.eq(active.id) & Issue::deleted_at.is_null(),
                    )
                    .get()
                    .await?;

                let mut moved = 0_usize;
                for mut issue in issues {
                    let is_done = done_status_ids.contains(&issue.status_id);
                    if is_done {
                        create!(SprintEvent {
                            sprint_id: active.id,
                            issue_id: issue.id,
                            event_type: SprintEventType::Completed,
                            story_points: issue.story_points,
                            occurred_at: now,
                        })
                        .await?;
                    } else if cadence.auto_rollover {
                        update!(issue {
                            sprint_id: rollover_target,
                        })
                        .await?;
                        create!(SprintEvent {
                            sprint_id: active.id,
                            issue_id: issue.id,
                            event_type: SprintEventType::Removed,
                            story_points: issue.story_points,
                            occurred_at: now,
                        })
                        .await?;
                        if let Some(target_id) = rollover_target {
                            create!(SprintEvent {
                                sprint_id: target_id,
                                issue_id: issue.id,
                                event_type: SprintEventType::Added,
                                story_points: issue.story_points,
                                occurred_at: now,
                            })
                            .await?;
                        }
                        moved += 1;
                    }
                }

                update!(active {
                    state: SprintState::Closed,
                    closed_at: Some(now),
                })
                .await?;

                Ok(moved)
            })
            .await?;

            stats.cycles_closed += 1;
            stats.issues_rolled_over += rolled;
            has_active = false;
        }

        if !has_active
            && let Some(mut next_due) = future_sprints
                .into_iter()
                .find(|s| s.start_date.is_some_and(|st| st <= now))
        {
            update!(next_due {
                state: SprintState::Active,
                started_at: Some(now),
            })
            .await?;
            stats.cycles_activated += 1;
        }

        stats.cycles_created += ensure_upcoming_cycles(&mut cadence).await?;
    }

    Ok(stats)
}
