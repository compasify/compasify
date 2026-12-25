use std::collections::{HashMap, HashSet};

use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan, civil::Date};
use serde::Serialize;

use crate::models::{
    Issue, IssueStatusHistory, Project, Sprint, SprintEvent, SprintEventType, SprintState, Status, StatusCategory, User,
};
use crate::services::issue_security::IssueSecurityService;

#[derive(Serialize)]
pub struct BurndownPoint {
    pub date: String,
    pub ideal: f64,
    pub actual: Option<f64>,
}

#[derive(Serialize)]
pub struct ScopeCreepItem {
    pub date: String,
    pub occurred_at: Timestamp,
    pub issue_id: u64,
    pub issue_key: String,
    pub event_type: SprintEventType,
    pub delta_points: f64,
    pub story_points: Option<f64>,
}

#[derive(Serialize)]
pub struct BurndownReport {
    pub sprint: Option<Sprint>,
    pub sprints: Vec<Sprint>,
    pub metric: String,
    pub initial_scope: f64,
    pub remaining_scope: f64,
    pub series: Vec<BurndownPoint>,
    pub scope_events: Vec<ScopeCreepItem>,
}

#[derive(Serialize)]
pub struct VelocitySprintRow {
    pub sprint_id: u64,
    pub sprint_name: String,
    pub state: SprintState,
    pub committed_points: f64,
    pub completed_points: f64,
    pub committed_count: usize,
    pub completed_count: usize,
}

#[derive(Serialize)]
pub struct VelocityReport {
    pub sprints: Vec<VelocitySprintRow>,
    pub average_velocity_points: f64,
    pub average_velocity_count: f64,
}

#[derive(Serialize)]
pub struct CfdPoint {
    pub date: String,
    pub to_do: usize,
    pub in_progress: usize,
    pub done: usize,
}

#[derive(Serialize)]
pub struct CfdReport {
    pub days: i64,
    pub series: Vec<CfdPoint>,
}

#[derive(Serialize)]
pub struct ControlPoint {
    pub issue_id: u64,
    pub key: String,
    pub summary: String,
    pub resolved_date: String,
    pub cycle_time_days: f64,
    pub lead_time_days: f64,
    pub rolling_avg_days: f64,
}

#[derive(Serialize)]
pub struct ControlReport {
    pub days: i64,
    pub mean_cycle_days: f64,
    pub median_cycle_days: f64,
    pub points: Vec<ControlPoint>,
}

#[derive(Serialize)]
pub struct CreatedResolvedPoint {
    pub date: String,
    pub created: usize,
    pub resolved: usize,
    pub cumulative_unresolved: isize,
}

#[derive(Serialize)]
pub struct CreatedVsResolvedReport {
    pub days: i64,
    pub total_created: usize,
    pub total_resolved: usize,
    /// Finished items without a completion date, usually from an import.
    pub undated_completed: usize,
    pub series: Vec<CreatedResolvedPoint>,
}

#[derive(Serialize)]
pub struct BurnupPoint {
    pub date: String,
    pub total_scope: f64,
    pub completed: Option<f64>,
    pub ideal_completed: f64,
}

#[derive(Serialize)]
pub struct BurnupReport {
    pub sprint: Option<Sprint>,
    pub sprints: Vec<Sprint>,
    pub metric: String,
    pub total_scope: f64,
    pub completed_scope: f64,
    pub series: Vec<BurnupPoint>,
    pub scope_events: Vec<ScopeCreepItem>,
}

#[derive(Serialize)]
pub struct ReleaseBurndownSprintRow {
    pub sprint_id: u64,
    pub sprint_name: String,
    pub state: SprintState,
    pub completed: f64,
    pub remaining: f64,
    pub added_scope: f64,
}

#[derive(Serialize)]
pub struct ReleaseBurndownOption {
    pub id: u64,
    pub name: String,
    pub key: Option<String>,
}

#[derive(Serialize)]
pub struct ReleaseBurndownReport {
    pub target_kind: String,
    pub target_id: Option<u64>,
    pub target_name: Option<String>,
    pub metric: String,
    pub total_scope: f64,
    pub completed_scope: f64,
    pub remaining_scope: f64,
    pub average_velocity: f64,
    pub predicted_sprints_remaining: Option<f64>,
    pub options: Vec<ReleaseBurndownOption>,
    pub sprints: Vec<ReleaseBurndownSprintRow>,
}

pub(crate) fn ts_to_utc_date(ts: Timestamp) -> Date {
    ts.in_tz("UTC").map(|z| z.date()).unwrap_or(Date::ZERO)
}

pub(crate) fn utc_today() -> Date {
    ts_to_utc_date(laravel::now().into())
}

fn event_points(ev: &SprintEvent, metric_mode: &str) -> f64 {
    if metric_mode == "count" {
        1.0
    } else {
        ev.story_points.unwrap_or(0.0)
    }
}

fn is_sprint_close_rollover(ev: &SprintEvent, sprint_closed_at: Option<Timestamp>) -> bool {
    ev.event_type == SprintEventType::Removed && sprint_closed_at.is_some_and(|c| ev.occurred_at >= c)
}

fn date_range(start: Date, end: Date) -> Vec<Date> {
    let mut dates = Vec::new();
    let mut cur = start;
    let mut guard = 0;
    while cur <= end && guard < 366 {
        dates.push(cur);
        cur = cur.plus(1.day());
        guard += 1;
    }
    dates
}

pub(crate) fn end_of_utc_day(d: Date) -> Timestamp {
    d.at(23, 59, 59, 999_000_000)
        .in_tz("UTC")
        .map(|z| z.timestamp())
        .unwrap_or_else(|_| laravel::now().into())
}

pub(crate) fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub(crate) fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    match values.len() {
        0 => 0.0,
        len if len % 2 == 1 => values[middle],
        _ => round2((values[middle - 1] + values[middle]) / 2.0),
    }
}

pub(crate) async fn histories_by_issue(issue_ids: &[u64]) -> laravel::Result<HashMap<u64, Vec<IssueStatusHistory>>> {
    let mut by_issue: HashMap<u64, Vec<IssueStatusHistory>> = HashMap::new();
    if issue_ids.is_empty() {
        return Ok(by_issue);
    }
    let histories = IssueStatusHistory::query()
        .filter(IssueStatusHistory::issue_id.is_in(issue_ids))
        .order_by(IssueStatusHistory::entered_at.asc())
        .order_by(IssueStatusHistory::id.asc())
        .get()
        .await?;
    for history in histories {
        by_issue.entry(history.issue_id).or_default().push(history);
    }
    Ok(by_issue)
}

pub(crate) fn lead_days(issue: &Issue, resolved_at: Timestamp) -> f64 {
    round2((resolved_at.as_second() - issue.created_at.as_second()).max(0) as f64 / 86400.0)
}

/// Time spent in progress, or the time since creation for work that skipped that stage.
pub(crate) fn cycle_days(
    issue: &Issue,
    history: Option<&Vec<IssueStatusHistory>>,
    in_progress_ids: &HashSet<u64>,
    resolved_at: Timestamp,
) -> f64 {
    let seconds: i64 = history
        .into_iter()
        .flatten()
        .filter(|row| in_progress_ids.contains(&row.to_status_id))
        .map(|row| {
            row.duration_seconds.unwrap_or_else(|| {
                let end = row.exited_at.unwrap_or(resolved_at);
                (end.as_second() - row.entered_at.as_second()).max(0)
            })
        })
        .sum();
    if seconds > 0 {
        round2(seconds as f64 / 86400.0)
    } else {
        lead_days(issue, resolved_at)
    }
}

pub struct AgileReportService;

impl AgileReportService {
    pub async fn burndown(project: &Project, sprint_id: Option<u64>, metric: &str) -> laravel::Result<BurndownReport> {
        Self::burndown_inner(None, project, sprint_id, metric).await
    }

    pub async fn burndown_for_user(
        user: &User,
        project: &Project,
        sprint_id: Option<u64>,
        metric: &str,
    ) -> laravel::Result<BurndownReport> {
        Self::burndown_inner(Some(user), project, sprint_id, metric).await
    }

    async fn burndown_inner(
        viewer: Option<&User>,
        project: &Project,
        sprint_id: Option<u64>,
        metric: &str,
    ) -> laravel::Result<BurndownReport> {
        let metric_mode = if metric == "count" { "count" } else { "points" };
        let sprints = Sprint::query()
            .filter(Sprint::project_id.eq(project.id))
            .order_by(Sprint::position.asc())
            .order_by(Sprint::id.desc())
            .get()
            .await?;

        let selected_sprint = if let Some(sid) = sprint_id {
            sprints.iter().find(|s| s.id == sid).cloned()
        } else {
            sprints
                .iter()
                .find(|s| s.state == SprintState::Active)
                .or_else(|| sprints.iter().find(|s| s.state == SprintState::Closed))
                .or_else(|| sprints.first())
                .cloned()
        };

        let Some(sprint) = selected_sprint else {
            return Ok(BurndownReport {
                sprint: None,
                sprints,
                metric: metric_mode.to_owned(),
                initial_scope: 0.0,
                remaining_scope: 0.0,
                series: Vec::new(),
                scope_events: Vec::new(),
            });
        };

        let statuses = Status::query()
            .filter(Status::organization_id.eq(project.organization_id))
            .get()
            .await?;
        let done_status_ids: HashSet<u64> = statuses
            .iter()
            .filter(|s| s.category == StatusCategory::Done)
            .map(|s| s.id)
            .collect();

        let raw_events = SprintEvent::query()
            .filter(SprintEvent::sprint_id.eq(sprint.id))
            .order_by(SprintEvent::occurred_at.asc())
            .order_by(SprintEvent::id.asc())
            .get()
            .await?;

        let raw_current_sprint_issues = Issue::query()
            .filter(Issue::project_id.eq(project.id) & Issue::sprint_id.eq(sprint.id) & Issue::archived_at.is_null())
            .get()
            .await?;

        let mut involved_issue_ids: HashSet<u64> = raw_events.iter().map(|e| e.issue_id).collect();
        for iss in &raw_current_sprint_issues {
            involved_issue_ids.insert(iss.id);
        }

        let issue_vec: Vec<u64> = involved_issue_ids.iter().copied().collect();
        let all_involved_issues = if issue_vec.is_empty() {
            Vec::new()
        } else {
            Issue::query()
                .filter(Issue::id.is_in(issue_vec.clone()) & Issue::archived_at.is_null())
                .get()
                .await?
        };
        let visible_issues = if let Some(user) = viewer {
            IssueSecurityService::filter_visible_issues(user, project.organization_id, all_involved_issues).await?
        } else {
            all_involved_issues
        };

        let issues_map: HashMap<u64, Issue> = visible_issues.into_iter().map(|i| (i.id, i)).collect();
        let visible_ids: HashSet<u64> = issues_map.keys().copied().collect();

        let (events, current_sprint_issues, history_issue_vec) = if viewer.is_some() {
            let filtered_events: Vec<SprintEvent> = raw_events
                .into_iter()
                .filter(|e| visible_ids.contains(&e.issue_id))
                .collect();
            let filtered_current: Vec<Issue> = raw_current_sprint_issues
                .into_iter()
                .filter(|i| visible_ids.contains(&i.id))
                .collect();
            let hist_vec: Vec<u64> = visible_ids.iter().copied().collect();
            (filtered_events, filtered_current, hist_vec)
        } else {
            (raw_events, raw_current_sprint_issues, issue_vec)
        };

        let histories = if history_issue_vec.is_empty() {
            Vec::new()
        } else {
            IssueStatusHistory::query()
                .filter(IssueStatusHistory::issue_id.is_in(&history_issue_vec))
                .order_by(IssueStatusHistory::entered_at.asc())
                .order_by(IssueStatusHistory::id.asc())
                .get()
                .await?
        };
        let mut histories_by_issue: HashMap<u64, Vec<IssueStatusHistory>> = HashMap::new();
        for h in histories {
            histories_by_issue.entry(h.issue_id).or_default().push(h);
        }

        let start_ts = sprint.started_at.or(sprint.start_date).unwrap_or(sprint.created_at);
        let end_ts = sprint
            .closed_at
            .or(sprint.end_date)
            .unwrap_or_else(|| start_ts.plus(14.days()));

        let start_date = ts_to_utc_date(start_ts);
        let mut end_date = ts_to_utc_date(end_ts);
        if end_date < start_date {
            end_date = start_date;
        }
        let days = date_range(start_date, end_date);
        let today = utc_today();

        // Build initial scope and scope creep events
        let baseline_cutoff = start_ts.plus(5.seconds());
        let mut issue_points_in_sprint: HashMap<u64, f64> = HashMap::new();
        let mut initial_scope = 0.0_f64;
        let mut scope_events = Vec::new();

        if events.is_empty() {
            for iss in &current_sprint_issues {
                let val = if metric_mode == "count" {
                    1.0
                } else {
                    iss.story_points.unwrap_or(0.0)
                };
                issue_points_in_sprint.insert(iss.id, val);
                initial_scope += val;
            }
        } else {
            for ev in &events {
                let pts = event_points(ev, metric_mode);
                let key = issues_map
                    .get(&ev.issue_id)
                    .map(|i| i.key.clone())
                    .unwrap_or_else(|| format!("#{}", ev.issue_id));

                if ev.occurred_at <= baseline_cutoff {
                    match ev.event_type {
                        SprintEventType::Added => {
                            issue_points_in_sprint.insert(ev.issue_id, pts);
                        }
                        SprintEventType::Removed => {
                            if !is_sprint_close_rollover(ev, sprint.closed_at) {
                                issue_points_in_sprint.remove(&ev.issue_id);
                            }
                        }
                        SprintEventType::PointsChanged => {
                            if issue_points_in_sprint.contains_key(&ev.issue_id) {
                                issue_points_in_sprint.insert(ev.issue_id, pts);
                            }
                        }
                        SprintEventType::Completed => {}
                    }
                } else {
                    match ev.event_type {
                        SprintEventType::Added => {
                            let prev = issue_points_in_sprint.insert(ev.issue_id, pts).unwrap_or(0.0);
                            let delta = pts - prev;
                            scope_events.push(ScopeCreepItem {
                                date: ts_to_utc_date(ev.occurred_at).to_string(),
                                occurred_at: ev.occurred_at,
                                issue_id: ev.issue_id,
                                issue_key: key,
                                event_type: ev.event_type,
                                delta_points: round2(delta),
                                story_points: ev.story_points,
                            });
                        }
                        SprintEventType::Removed => {
                            if !is_sprint_close_rollover(ev, sprint.closed_at)
                                && let Some(prev) = issue_points_in_sprint.remove(&ev.issue_id)
                            {
                                scope_events.push(ScopeCreepItem {
                                    date: ts_to_utc_date(ev.occurred_at).to_string(),
                                    occurred_at: ev.occurred_at,
                                    issue_id: ev.issue_id,
                                    issue_key: key,
                                    event_type: ev.event_type,
                                    delta_points: round2(-prev),
                                    story_points: ev.story_points,
                                });
                            }
                        }
                        SprintEventType::PointsChanged if metric_mode == "points" => {
                            let prev = issue_points_in_sprint.get(&ev.issue_id).copied().unwrap_or(0.0);
                            issue_points_in_sprint.insert(ev.issue_id, pts);
                            let delta = pts - prev;
                            if delta.abs() > f64::EPSILON {
                                scope_events.push(ScopeCreepItem {
                                    date: ts_to_utc_date(ev.occurred_at).to_string(),
                                    occurred_at: ev.occurred_at,
                                    issue_id: ev.issue_id,
                                    issue_key: key,
                                    event_type: ev.event_type,
                                    delta_points: round2(delta),
                                    story_points: ev.story_points,
                                });
                            }
                        }
                        _ => {}
                    }
                }
            }

            // Recompute initial scope strictly from baseline events
            initial_scope = 0.0;
            let mut baseline_map: HashMap<u64, f64> = HashMap::new();
            for ev in events.iter().filter(|e| e.occurred_at <= baseline_cutoff) {
                let pts = event_points(ev, metric_mode);
                match ev.event_type {
                    SprintEventType::Added => {
                        baseline_map.insert(ev.issue_id, pts);
                    }
                    SprintEventType::Removed => {
                        if !is_sprint_close_rollover(ev, sprint.closed_at) {
                            baseline_map.remove(&ev.issue_id);
                        }
                    }
                    SprintEventType::PointsChanged => {
                        if baseline_map.contains_key(&ev.issue_id) {
                            baseline_map.insert(ev.issue_id, pts);
                        }
                    }
                    SprintEventType::Completed => {}
                }
            }
            for v in baseline_map.values() {
                initial_scope += *v;
            }
        }

        let total_steps = (days.len().saturating_sub(1)).max(1) as f64;
        let mut series = Vec::with_capacity(days.len());
        let mut latest_remaining = initial_scope;

        for (idx, &day) in days.iter().enumerate() {
            let ideal = if days.len() <= 1 {
                0.0
            } else {
                round2((initial_scope * (1.0 - (idx as f64 / total_steps))).max(0.0))
            };

            let show_actual = sprint.state == SprintState::Closed || day <= today;
            let actual = if show_actual {
                let cutoff = end_of_utc_day(day);
                let rem = compute_remaining_at(
                    cutoff,
                    &BurndownRemainingCtx {
                        sprint_closed_at: sprint.closed_at,
                        events: &events,
                        current_issues: &current_sprint_issues,
                        issues_map: &issues_map,
                        histories_by_issue: &histories_by_issue,
                        done_status_ids: &done_status_ids,
                        metric_mode,
                    },
                );
                latest_remaining = rem;
                Some(round2(rem))
            } else {
                None
            };

            series.push(BurndownPoint {
                date: day.to_string(),
                ideal,
                actual,
            });
        }

        Ok(BurndownReport {
            sprint: Some(sprint),
            sprints,
            metric: metric_mode.to_owned(),
            initial_scope: round2(initial_scope),
            remaining_scope: round2(latest_remaining),
            series,
            scope_events,
        })
    }

    pub async fn velocity(project: &Project) -> laravel::Result<VelocityReport> {
        Self::velocity_inner(None, project).await
    }

    pub async fn velocity_for_user(user: &User, project: &Project) -> laravel::Result<VelocityReport> {
        Self::velocity_inner(Some(user), project).await
    }

    async fn velocity_inner(viewer: Option<&User>, project: &Project) -> laravel::Result<VelocityReport> {
        let sprints = Sprint::query()
            .filter(
                Sprint::project_id.eq(project.id)
                    & (Sprint::state.eq(SprintState::Closed) | Sprint::state.eq(SprintState::Active)),
            )
            .order_by(Sprint::started_at.asc())
            .order_by(Sprint::position.asc())
            .order_by(Sprint::id.asc())
            .get()
            .await?;

        let statuses = Status::query()
            .filter(Status::organization_id.eq(project.organization_id))
            .get()
            .await?;
        let done_status_ids: HashSet<u64> = statuses
            .iter()
            .filter(|s| s.category == StatusCategory::Done)
            .map(|s| s.id)
            .collect();

        let visible_ids: Option<HashSet<u64>> = if let Some(user) = viewer {
            let all_proj_issues: Vec<Issue> = Issue::query()
                .filter(Issue::project_id.eq(project.id) & Issue::archived_at.is_null())
                .get()
                .await?
                .into_iter()
                .filter(Issue::is_active_work_item)
                .collect();
            let filtered =
                IssueSecurityService::filter_visible_issues(user, project.organization_id, all_proj_issues).await?;
            Some(filtered.into_iter().map(|i| i.id).collect())
        } else {
            None
        };

        let mut rows = Vec::with_capacity(sprints.len());
        let mut closed_points_sum = 0.0_f64;
        let mut closed_count_sum = 0_usize;
        let mut closed_sprints = 0_usize;

        for sprint in sprints {
            let raw_events = SprintEvent::query()
                .filter(SprintEvent::sprint_id.eq(sprint.id))
                .order_by(SprintEvent::occurred_at.asc())
                .order_by(SprintEvent::id.asc())
                .get()
                .await?;
            let raw_current_issues = Issue::query()
                .filter(
                    Issue::project_id.eq(project.id) & Issue::sprint_id.eq(sprint.id) & Issue::archived_at.is_null(),
                )
                .get()
                .await?;

            let (events, current_issues) = if let Some(ref vis) = visible_ids {
                (
                    raw_events
                        .into_iter()
                        .filter(|e| vis.contains(&e.issue_id))
                        .collect::<Vec<_>>(),
                    raw_current_issues
                        .into_iter()
                        .filter(|i| vis.contains(&i.id))
                        .collect::<Vec<_>>(),
                )
            } else {
                (raw_events, raw_current_issues)
            };

            let start_ts = sprint.started_at.or(sprint.start_date).unwrap_or(sprint.created_at);
            let baseline_cutoff = start_ts.plus(5.seconds());

            let (committed_points, committed_count) = if events.is_empty() {
                let pts: f64 = current_issues.iter().filter_map(|i| i.story_points).sum();
                (pts, current_issues.len())
            } else {
                let mut baseline: HashMap<u64, f64> = HashMap::new();
                for ev in events.iter().filter(|e| e.occurred_at <= baseline_cutoff) {
                    match ev.event_type {
                        SprintEventType::Added => {
                            baseline.insert(ev.issue_id, ev.story_points.unwrap_or(0.0));
                        }
                        SprintEventType::Removed => {
                            if !is_sprint_close_rollover(ev, sprint.closed_at) {
                                baseline.remove(&ev.issue_id);
                            }
                        }
                        SprintEventType::PointsChanged => {
                            if baseline.contains_key(&ev.issue_id) {
                                baseline.insert(ev.issue_id, ev.story_points.unwrap_or(0.0));
                            }
                        }
                        SprintEventType::Completed => {}
                    }
                }
                (baseline.values().sum(), baseline.len())
            };

            let (completed_points, completed_count) = if sprint.state == SprintState::Closed {
                let completed_events: Vec<&SprintEvent> = events
                    .iter()
                    .filter(|e| e.event_type == SprintEventType::Completed)
                    .collect();
                if !completed_events.is_empty() {
                    let mut seen = HashSet::new();
                    let mut pts = 0.0;
                    for ev in completed_events {
                        if seen.insert(ev.issue_id) {
                            pts += ev.story_points.unwrap_or(0.0);
                        }
                    }
                    (pts, seen.len())
                } else {
                    let done_issues: Vec<&Issue> = current_issues
                        .iter()
                        .filter(|i| done_status_ids.contains(&i.status_id))
                        .collect();
                    let pts: f64 = done_issues.iter().filter_map(|i| i.story_points).sum();
                    (pts, done_issues.len())
                }
            } else {
                let done_issues: Vec<&Issue> = current_issues
                    .iter()
                    .filter(|i| done_status_ids.contains(&i.status_id))
                    .collect();
                let pts: f64 = done_issues.iter().filter_map(|i| i.story_points).sum();
                (pts, done_issues.len())
            };

            if sprint.state == SprintState::Closed {
                closed_points_sum += completed_points;
                closed_count_sum += completed_count;
                closed_sprints += 1;
            }

            rows.push(VelocitySprintRow {
                sprint_id: sprint.id,
                sprint_name: sprint.name,
                state: sprint.state,
                committed_points: round2(committed_points),
                completed_points: round2(completed_points),
                committed_count,
                completed_count,
            });
        }

        let average_velocity_points = if closed_sprints > 0 {
            round2(closed_points_sum / closed_sprints as f64)
        } else {
            0.0
        };
        let average_velocity_count = if closed_sprints > 0 {
            round2(closed_count_sum as f64 / closed_sprints as f64)
        } else {
            0.0
        };

        Ok(VelocityReport {
            sprints: rows,
            average_velocity_points,
            average_velocity_count,
        })
    }

    pub async fn cfd(project: &Project, days: i64) -> laravel::Result<CfdReport> {
        Self::cfd_inner(None, project, days).await
    }

    pub async fn cfd_for_user(user: &User, project: &Project, days: i64) -> laravel::Result<CfdReport> {
        Self::cfd_inner(Some(user), project, days).await
    }

    async fn cfd_inner(viewer: Option<&User>, project: &Project, days: i64) -> laravel::Result<CfdReport> {
        let days = days.clamp(7, 180);
        let today = utc_today();
        let start_date = today.minus((days - 1).days());
        let dates = date_range(start_date, today);

        let statuses = Status::query()
            .filter(Status::organization_id.eq(project.organization_id))
            .get()
            .await?;
        let status_cat: HashMap<u64, StatusCategory> = statuses.into_iter().map(|s| (s.id, s.category)).collect();

        let raw_issues: Vec<Issue> = Issue::query()
            .filter(Issue::project_id.eq(project.id) & Issue::archived_at.is_null() & Issue::deleted_at.is_null())
            .get()
            .await?
            .into_iter()
            .filter(Issue::is_active_work_item)
            .collect();
        let issues = if let Some(user) = viewer {
            IssueSecurityService::filter_visible_issues(user, project.organization_id, raw_issues).await?
        } else {
            raw_issues
        };
        let issue_ids: Vec<u64> = issues.iter().map(|i| i.id).collect();
        let hist_by_issue = histories_by_issue(&issue_ids).await?;

        let mut series = Vec::with_capacity(dates.len());
        for d in dates {
            let cutoff = end_of_utc_day(d);
            let mut to_do = 0_usize;
            let mut in_progress = 0_usize;
            let mut done = 0_usize;

            for issue in &issues {
                if issue.created_at > cutoff {
                    continue;
                }
                let sid = hist_by_issue
                    .get(&issue.id)
                    .and_then(|list| list.iter().rfind(|h| h.entered_at <= cutoff).map(|h| h.to_status_id))
                    .unwrap_or(issue.status_id);

                match status_cat.get(&sid).copied().unwrap_or(StatusCategory::ToDo) {
                    StatusCategory::ToDo => to_do += 1,
                    StatusCategory::InProgress => in_progress += 1,
                    StatusCategory::Done => done += 1,
                }
            }

            series.push(CfdPoint {
                date: d.to_string(),
                to_do,
                in_progress,
                done,
            });
        }

        Ok(CfdReport { days, series })
    }

    pub async fn control(project: &Project, days: i64) -> laravel::Result<ControlReport> {
        Self::control_inner(None, project, days).await
    }

    pub async fn control_for_user(user: &User, project: &Project, days: i64) -> laravel::Result<ControlReport> {
        Self::control_inner(Some(user), project, days).await
    }

    async fn control_inner(viewer: Option<&User>, project: &Project, days: i64) -> laravel::Result<ControlReport> {
        let days = days.clamp(7, 365);
        let cutoff = end_of_utc_day(utc_today()).minus(days.days());

        let statuses = Status::query()
            .filter(Status::organization_id.eq(project.organization_id))
            .get()
            .await?;
        let in_progress_ids: HashSet<u64> = statuses
            .iter()
            .filter(|s| s.category == StatusCategory::InProgress)
            .map(|s| s.id)
            .collect();

        let raw_completed = Issue::query()
            .filter(Issue::project_id.eq(project.id) & Issue::resolved_at.is_not_null() & Issue::archived_at.is_null())
            .order_by(Issue::resolved_at.asc())
            .get()
            .await?;
        let completed = if let Some(user) = viewer {
            IssueSecurityService::filter_visible_issues(user, project.organization_id, raw_completed).await?
        } else {
            raw_completed
        };

        let filtered: Vec<Issue> = completed
            .into_iter()
            .filter(|i| i.resolved_at.is_some_and(|r| r >= cutoff))
            .collect();

        let issue_ids: Vec<u64> = filtered.iter().map(|i| i.id).collect();
        let hist_by_issue = histories_by_issue(&issue_ids).await?;

        let mut points = Vec::with_capacity(filtered.len());
        let mut cycle_values = Vec::with_capacity(filtered.len());

        for issue in filtered {
            let resolved_at = issue.resolved_at.unwrap_or(issue.updated_at);
            let lead_time_days = lead_days(&issue, resolved_at);
            let cycle_time_days = cycle_days(&issue, hist_by_issue.get(&issue.id), &in_progress_ids, resolved_at);

            cycle_values.push(cycle_time_days);
            let window_start = cycle_values.len().saturating_sub(5);
            let slice = &cycle_values[window_start..];
            let rolling = round2(slice.iter().sum::<f64>() / slice.len() as f64);

            points.push(ControlPoint {
                issue_id: issue.id,
                key: issue.key,
                summary: issue.summary,
                resolved_date: ts_to_utc_date(resolved_at).to_string(),
                cycle_time_days,
                lead_time_days,
                rolling_avg_days: rolling,
            });
        }

        let mean_cycle_days = if cycle_values.is_empty() {
            0.0
        } else {
            round2(cycle_values.iter().sum::<f64>() / cycle_values.len() as f64)
        };

        let median_cycle_days = median(cycle_values);

        Ok(ControlReport {
            days,
            mean_cycle_days,
            median_cycle_days,
            points,
        })
    }

    pub async fn created_vs_resolved(project: &Project, days: i64) -> laravel::Result<CreatedVsResolvedReport> {
        Self::created_vs_resolved_inner(None, project, days).await
    }

    pub async fn created_vs_resolved_for_user(
        user: &User,
        project: &Project,
        days: i64,
    ) -> laravel::Result<CreatedVsResolvedReport> {
        Self::created_vs_resolved_inner(Some(user), project, days).await
    }

    async fn created_vs_resolved_inner(
        viewer: Option<&User>,
        project: &Project,
        days: i64,
    ) -> laravel::Result<CreatedVsResolvedReport> {
        let raw_issues: Vec<Issue> = Issue::query()
            .filter(Issue::project_id.eq(project.id) & Issue::archived_at.is_null() & Issue::deleted_at.is_null())
            .get()
            .await?
            .into_iter()
            .filter(Issue::is_active_work_item)
            .collect();
        let issues = if let Some(user) = viewer {
            IssueSecurityService::filter_visible_issues(user, project.organization_id, raw_issues).await?
        } else {
            raw_issues
        };
        let done_status_ids: HashSet<u64> = Status::query()
            .filter(Status::organization_id.eq(project.organization_id) & Status::category.eq(StatusCategory::Done))
            .get()
            .await?
            .into_iter()
            .map(|status| status.id)
            .collect();
        Ok(Self::created_vs_resolved_from_issues(&issues, &done_status_ids, days))
    }

    pub fn created_vs_resolved_from_issues(
        issues: &[Issue],
        done_status_ids: &HashSet<u64>,
        days: i64,
    ) -> CreatedVsResolvedReport {
        let days = days.clamp(7, 180);
        let today = utc_today();
        let start_date = today.minus((days - 1).days());
        let dates = date_range(start_date, today);

        let mut created_before = 0_isize;
        let mut resolved_before = 0_isize;
        let mut created_by_day: HashMap<Date, usize> = HashMap::new();
        let mut resolved_by_day: HashMap<Date, usize> = HashMap::new();
        // Imported work can be finished without a completion date. It is no longer
        // open, so it must not inflate the backlog, and its date is never guessed.
        let mut undated_by_day: HashMap<Date, isize> = HashMap::new();
        let mut undated_completed = 0_usize;

        for issue in issues {
            let cd = ts_to_utc_date(issue.created_at);
            if cd < start_date {
                created_before += 1;
            } else if cd <= today {
                *created_by_day.entry(cd).or_insert(0) += 1;
            }

            if issue.resolved_at.is_none() && done_status_ids.contains(&issue.status_id) {
                undated_completed += 1;
                if cd < start_date {
                    resolved_before += 1;
                } else {
                    *undated_by_day.entry(cd).or_insert(0) += 1;
                }
            }

            if let Some(res) = issue.resolved_at {
                let rd = ts_to_utc_date(res);
                if rd < start_date {
                    resolved_before += 1;
                } else if rd <= today {
                    *resolved_by_day.entry(rd).or_insert(0) += 1;
                }
            }
        }

        let mut running_created = created_before;
        let mut running_resolved = resolved_before;
        let mut total_created = 0_usize;
        let mut total_resolved = 0_usize;
        let mut series = Vec::with_capacity(dates.len());

        for d in dates {
            let c = created_by_day.get(&d).copied().unwrap_or(0);
            let r = resolved_by_day.get(&d).copied().unwrap_or(0);
            total_created += c;
            total_resolved += r;
            running_created += c as isize;
            running_resolved += r as isize + undated_by_day.get(&d).copied().unwrap_or(0);

            series.push(CreatedResolvedPoint {
                date: d.to_string(),
                created: c,
                resolved: r,
                cumulative_unresolved: (running_created - running_resolved).max(0),
            });
        }

        CreatedVsResolvedReport {
            days,
            total_created,
            total_resolved,
            undated_completed,
            series,
        }
    }

    /// Sprint Burnup chart: tracks total scope line vs completed work line day
    /// by day so scope creep is visually separated from delivery progress.
    pub async fn sprint_burnup(
        project: &Project,
        viewer: &User,
        sprint_id: Option<u64>,
        metric: &str,
    ) -> laravel::Result<BurnupReport> {
        let burndown = Self::burndown_for_user(viewer, project, sprint_id, metric).await?;
        let metric_mode = burndown.metric.clone();

        let Some(ref selected) = burndown.sprint else {
            return Ok(BurnupReport {
                sprint: None,
                sprints: burndown.sprints,
                metric: metric_mode,
                total_scope: 0.0,
                completed_scope: 0.0,
                series: Vec::new(),
                scope_events: Vec::new(),
            });
        };

        let mut scope_delta_by_date: HashMap<String, f64> = HashMap::new();
        for ev in &burndown.scope_events {
            *scope_delta_by_date.entry(ev.date.clone()).or_default() += ev.delta_points;
        }

        let mut running_scope = burndown.initial_scope;
        let total_days = burndown.series.len().saturating_sub(1).max(1) as f64;
        let mut series = Vec::with_capacity(burndown.series.len());

        for (idx, pt) in burndown.series.iter().enumerate() {
            if let Some(&delta) = scope_delta_by_date.get(&pt.date) {
                running_scope = (running_scope + delta).max(0.0);
            }
            let completed = pt.actual.map(|rem| (running_scope - rem).max(0.0));
            let ideal_completed = running_scope * (idx as f64 / total_days);
            series.push(BurnupPoint {
                date: pt.date.clone(),
                total_scope: (running_scope * 100.0).round() / 100.0,
                completed: completed.map(|c| (c * 100.0).round() / 100.0),
                ideal_completed: (ideal_completed * 100.0).round() / 100.0,
            });
        }

        let final_scope = series.last().map_or(burndown.initial_scope, |p| p.total_scope);
        let completed_scope = series
            .iter()
            .rev()
            .find_map(|p| p.completed)
            .unwrap_or((final_scope - burndown.remaining_scope).max(0.0));

        Ok(BurnupReport {
            sprint: Some(selected.clone()),
            sprints: burndown.sprints,
            metric: metric_mode,
            total_scope: final_scope,
            completed_scope,
            series,
            scope_events: burndown.scope_events,
        })
    }

    /// Release Burndown chart across sprints for a Fix Version, including
    /// velocity-based sprint forecast.
    pub async fn release_burndown(
        project: &Project,
        viewer: &User,
        version_id: Option<u64>,
        metric: &str,
    ) -> laravel::Result<ReleaseBurndownReport> {
        let versions = crate::models::Version::query()
            .filter(crate::models::Version::project_id.eq(project.id))
            .order_by(crate::models::Version::release_date.asc())
            .get()
            .await?;

        let options: Vec<ReleaseBurndownOption> = versions
            .iter()
            .map(|v| ReleaseBurndownOption {
                id: v.id,
                name: v.name.clone(),
                key: None,
            })
            .collect();

        let selected = version_id
            .and_then(|id| versions.iter().find(|v| v.id == id))
            .or_else(|| versions.first());

        let Some(ver) = selected else {
            return Ok(ReleaseBurndownReport {
                target_kind: "release".into(),
                target_id: None,
                target_name: None,
                metric: if metric == "count" { "count" } else { "points" }.into(),
                total_scope: 0.0,
                completed_scope: 0.0,
                remaining_scope: 0.0,
                average_velocity: 0.0,
                predicted_sprints_remaining: None,
                options,
                sprints: Vec::new(),
            });
        };

        let vid = ver.id as i64;
        let pid = project.id as i64;
        let raw_issues = laravel::db::query!(
            "SELECT i.* FROM issues i
             JOIN issue_fix_versions ifv ON ifv.issue_id = i.id
             WHERE ifv.version_id = {vid} AND i.project_id = {pid} AND i.deleted_at IS NULL"
        )
        .select_as::<Issue>()
        .await?;

        let visible_issues =
            IssueSecurityService::filter_visible_issues(viewer, project.organization_id, raw_issues).await?;
        Self::build_scoped_burndown(
            project,
            "release",
            ver.id,
            ver.name.clone(),
            metric,
            options,
            visible_issues,
        )
        .await
    }

    /// Epic Burndown chart across sprints for an Epic (including child issues
    /// linked by `epic_id` or `parent_id`), with velocity-based forecast.
    pub async fn epic_burndown(
        project: &Project,
        viewer: &User,
        epic_id: Option<u64>,
        metric: &str,
    ) -> laravel::Result<ReleaseBurndownReport> {
        let epic_type_ids: Vec<u64> = crate::models::IssueType::query()
            .filter(
                crate::models::IssueType::organization_id.eq(project.organization_id)
                    & crate::models::IssueType::hierarchy_level.ge(2),
            )
            .get()
            .await?
            .into_iter()
            .map(|t| t.id)
            .collect();

        let raw_epics = if epic_type_ids.is_empty() {
            Vec::new()
        } else {
            Issue::query()
                .filter(
                    Issue::project_id.eq(project.id)
                        & Issue::issue_type_id.is_in(epic_type_ids)
                        & Issue::deleted_at.is_null(),
                )
                .order_by(Issue::created_at.desc())
                .get()
                .await?
        };
        let epics = IssueSecurityService::filter_visible_issues(viewer, project.organization_id, raw_epics).await?;

        let options: Vec<ReleaseBurndownOption> = epics
            .iter()
            .map(|e| ReleaseBurndownOption {
                id: e.id,
                name: e.summary.clone(),
                key: Some(e.key.clone()),
            })
            .collect();

        let selected = epic_id
            .and_then(|id| epics.iter().find(|e| e.id == id))
            .or_else(|| epics.first());

        let Some(epic) = selected else {
            return Ok(ReleaseBurndownReport {
                target_kind: "epic".into(),
                target_id: None,
                target_name: None,
                metric: if metric == "count" { "count" } else { "points" }.into(),
                total_scope: 0.0,
                completed_scope: 0.0,
                remaining_scope: 0.0,
                average_velocity: 0.0,
                predicted_sprints_remaining: None,
                options,
                sprints: Vec::new(),
            });
        };

        let eid = epic.id as i64;
        let org_id = project.organization_id as i64;
        let raw_children = laravel::db::query!(
            "SELECT * FROM issues
             WHERE organization_id = {org_id}
               AND deleted_at IS NULL
               AND (epic_id = {eid} OR parent_id = {eid})"
        )
        .select_as::<Issue>()
        .await?;

        let visible_children =
            IssueSecurityService::filter_visible_issues(viewer, project.organization_id, raw_children).await?;
        Self::build_scoped_burndown(
            project,
            "epic",
            epic.id,
            format!("{} — {}", epic.key, epic.summary),
            metric,
            options,
            visible_children,
        )
        .await
    }

    async fn build_scoped_burndown(
        project: &Project,
        target_kind: &str,
        target_id: u64,
        target_name: String,
        metric: &str,
        options: Vec<ReleaseBurndownOption>,
        issues: Vec<Issue>,
    ) -> laravel::Result<ReleaseBurndownReport> {
        let metric_mode = if metric == "count" { "count" } else { "points" };
        let done_ids: HashSet<u64> = Status::query()
            .filter(Status::organization_id.eq(project.organization_id) & Status::category.eq(StatusCategory::Done))
            .get()
            .await?
            .into_iter()
            .map(|s| s.id)
            .collect();

        let weight = |i: &Issue| -> f64 {
            if metric_mode == "count" {
                1.0
            } else {
                i.story_points.unwrap_or(0.0)
            }
        };

        let total_scope: f64 = issues.iter().map(weight).sum();
        let completed_scope: f64 = issues
            .iter()
            .filter(|i| done_ids.contains(&i.status_id))
            .map(weight)
            .sum();
        let remaining_scope = (total_scope - completed_scope).max(0.0);

        let mut sprints = Sprint::query()
            .filter(Sprint::project_id.eq(project.id))
            .order_by(Sprint::start_date.asc())
            .get()
            .await?;
        sprints.sort_by_key(|s| (s.start_date, s.position, s.id));

        let mut rows = Vec::new();
        let mut cumulative_done = 0.0_f64;
        let mut closed_velocities = Vec::new();

        for sp in sprints {
            let sp_issues: Vec<&Issue> = issues.iter().filter(|i| i.sprint_id == Some(sp.id)).collect();
            let sp_completed: f64 = sp_issues
                .iter()
                .filter(|i| done_ids.contains(&i.status_id))
                .map(|i| weight(i))
                .sum();
            let sp_added: f64 = sp_issues.iter().map(|i| weight(i)).sum();
            cumulative_done += sp_completed;
            let sp_remaining = (total_scope - cumulative_done).max(0.0);
            if sp.state == SprintState::Closed && sp_completed > 0.0 {
                closed_velocities.push(sp_completed);
            }
            rows.push(ReleaseBurndownSprintRow {
                sprint_id: sp.id,
                sprint_name: sp.name,
                state: sp.state,
                completed: (sp_completed * 100.0).round() / 100.0,
                remaining: (sp_remaining * 100.0).round() / 100.0,
                added_scope: (sp_added * 100.0).round() / 100.0,
            });
        }

        let avg_velocity = if closed_velocities.is_empty() {
            let nonzero: Vec<f64> = rows.iter().map(|r| r.completed).filter(|v| *v > 0.0).collect();
            if nonzero.is_empty() {
                0.0
            } else {
                nonzero.iter().sum::<f64>() / (nonzero.len() as f64)
            }
        } else {
            let recent: Vec<f64> = closed_velocities.into_iter().rev().take(3).collect();
            recent.iter().sum::<f64>() / (recent.len() as f64)
        };

        let predicted_sprints_remaining = if remaining_scope <= 0.0 {
            Some(0.0)
        } else if avg_velocity > 0.0 {
            Some(((remaining_scope / avg_velocity) * 10.0).ceil() / 10.0)
        } else {
            None
        };

        Ok(ReleaseBurndownReport {
            target_kind: target_kind.into(),
            target_id: Some(target_id),
            target_name: Some(target_name),
            metric: metric_mode.into(),
            total_scope: (total_scope * 100.0).round() / 100.0,
            completed_scope: (completed_scope * 100.0).round() / 100.0,
            remaining_scope: (remaining_scope * 100.0).round() / 100.0,
            average_velocity: (avg_velocity * 100.0).round() / 100.0,
            predicted_sprints_remaining,
            options,
            sprints: rows,
        })
    }
}

struct BurndownRemainingCtx<'a> {
    sprint_closed_at: Option<Timestamp>,
    events: &'a [SprintEvent],
    current_issues: &'a [Issue],
    issues_map: &'a HashMap<u64, Issue>,
    histories_by_issue: &'a HashMap<u64, Vec<IssueStatusHistory>>,
    done_status_ids: &'a HashSet<u64>,
    metric_mode: &'a str,
}

fn compute_remaining_at(cutoff: Timestamp, ctx: &BurndownRemainingCtx<'_>) -> f64 {
    let mut active_in_sprint: HashMap<u64, f64> = HashMap::new();

    if ctx.events.is_empty() {
        for iss in ctx.current_issues {
            if iss.created_at <= cutoff {
                let pts = if ctx.metric_mode == "count" {
                    1.0
                } else {
                    iss.story_points.unwrap_or(0.0)
                };
                active_in_sprint.insert(iss.id, pts);
            }
        }
    } else {
        for ev in ctx.events {
            if ev.occurred_at > cutoff {
                break;
            }
            let pts = event_points(ev, ctx.metric_mode);
            match ev.event_type {
                SprintEventType::Added => {
                    active_in_sprint.insert(ev.issue_id, pts);
                }
                SprintEventType::Removed => {
                    if !is_sprint_close_rollover(ev, ctx.sprint_closed_at) {
                        active_in_sprint.remove(&ev.issue_id);
                    }
                }
                SprintEventType::PointsChanged => {
                    if active_in_sprint.contains_key(&ev.issue_id) {
                        active_in_sprint.insert(ev.issue_id, pts);
                    }
                }
                SprintEventType::Completed => {}
            }
        }
    }

    let mut remaining = 0.0;
    for (issue_id, pts) in active_in_sprint {
        let is_done = if let Some(hist) = ctx.histories_by_issue.get(&issue_id) {
            hist.iter()
                .rfind(|h| h.entered_at <= cutoff)
                .map(|h| ctx.done_status_ids.contains(&h.to_status_id))
                .unwrap_or_else(|| {
                    ctx.issues_map
                        .get(&issue_id)
                        .is_some_and(|i| i.resolved_at.is_some_and(|r| r <= cutoff))
                })
        } else {
            ctx.issues_map
                .get(&issue_id)
                .is_some_and(|i| i.resolved_at.is_some_and(|r| r <= cutoff))
        };
        if !is_done {
            remaining += pts;
        }
    }
    remaining
}
