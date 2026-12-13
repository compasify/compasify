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
    pub series: Vec<CreatedResolvedPoint>,
}

fn ts_to_utc_date(ts: Timestamp) -> Date {
    ts.in_tz("UTC").map(|z| z.date()).unwrap_or(Date::ZERO)
}

fn utc_today() -> Date {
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

fn end_of_utc_day(d: Date) -> Timestamp {
    d.at(23, 59, 59, 999_000_000)
        .in_tz("UTC")
        .map(|z| z.timestamp())
        .unwrap_or_else(|_| laravel::now().into())
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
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
            let all_proj_issues = Issue::query()
                .filter(Issue::project_id.eq(project.id) & Issue::archived_at.is_null())
                .get()
                .await?;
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

        let raw_issues = Issue::query()
            .filter(Issue::project_id.eq(project.id) & Issue::archived_at.is_null())
            .get()
            .await?;
        let issues = if let Some(user) = viewer {
            IssueSecurityService::filter_visible_issues(user, project.organization_id, raw_issues).await?
        } else {
            raw_issues
        };
        let issue_ids: Vec<u64> = issues.iter().map(|i| i.id).collect();
        let histories = if issue_ids.is_empty() {
            Vec::new()
        } else {
            IssueStatusHistory::query()
                .filter(IssueStatusHistory::issue_id.is_in(&issue_ids))
                .order_by(IssueStatusHistory::entered_at.asc())
                .order_by(IssueStatusHistory::id.asc())
                .get()
                .await?
        };
        let mut hist_by_issue: HashMap<u64, Vec<IssueStatusHistory>> = HashMap::new();
        for h in histories {
            hist_by_issue.entry(h.issue_id).or_default().push(h);
        }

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
        let histories = if issue_ids.is_empty() {
            Vec::new()
        } else {
            IssueStatusHistory::query()
                .filter(IssueStatusHistory::issue_id.is_in(&issue_ids))
                .order_by(IssueStatusHistory::entered_at.asc())
                .get()
                .await?
        };
        let mut hist_by_issue: HashMap<u64, Vec<IssueStatusHistory>> = HashMap::new();
        for h in histories {
            hist_by_issue.entry(h.issue_id).or_default().push(h);
        }

        let mut points = Vec::with_capacity(filtered.len());
        let mut cycle_values = Vec::with_capacity(filtered.len());

        for issue in filtered {
            let resolved_at = issue.resolved_at.unwrap_or(issue.updated_at);
            let lead_secs = (resolved_at.as_second() - issue.created_at.as_second()).max(0) as f64;
            let lead_days = round2(lead_secs / 86400.0);

            let cycle_secs = hist_by_issue
                .get(&issue.id)
                .map(|rows| {
                    let mut sum = 0_i64;
                    for h in rows {
                        if in_progress_ids.contains(&h.to_status_id) {
                            let dur = h.duration_seconds.unwrap_or_else(|| {
                                let end = h.exited_at.unwrap_or(resolved_at);
                                (end.as_second() - h.entered_at.as_second()).max(0)
                            });
                            sum += dur;
                        }
                    }
                    sum
                })
                .unwrap_or(0);

            let cycle_days = if cycle_secs > 0 {
                round2(cycle_secs as f64 / 86400.0)
            } else {
                lead_days
            };

            cycle_values.push(cycle_days);
            let window_start = cycle_values.len().saturating_sub(5);
            let slice = &cycle_values[window_start..];
            let rolling = round2(slice.iter().sum::<f64>() / slice.len() as f64);

            points.push(ControlPoint {
                issue_id: issue.id,
                key: issue.key,
                summary: issue.summary,
                resolved_date: ts_to_utc_date(resolved_at).to_string(),
                cycle_time_days: cycle_days,
                lead_time_days: lead_days,
                rolling_avg_days: rolling,
            });
        }

        let mean_cycle_days = if cycle_values.is_empty() {
            0.0
        } else {
            round2(cycle_values.iter().sum::<f64>() / cycle_values.len() as f64)
        };

        let mut sorted = cycle_values;
        sorted.sort_by(|a, b| a.total_cmp(b));
        let median_cycle_days = if sorted.is_empty() {
            0.0
        } else if sorted.len() % 2 == 1 {
            sorted[sorted.len() / 2]
        } else {
            round2((sorted[sorted.len() / 2 - 1] + sorted[sorted.len() / 2]) / 2.0)
        };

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
        let raw_issues = Issue::query()
            .filter(Issue::project_id.eq(project.id) & Issue::archived_at.is_null() & Issue::deleted_at.is_null())
            .get()
            .await?;
        let issues = if let Some(user) = viewer {
            IssueSecurityService::filter_visible_issues(user, project.organization_id, raw_issues).await?
        } else {
            raw_issues
        };
        Ok(Self::created_vs_resolved_from_issues(&issues, days))
    }

    pub fn created_vs_resolved_from_issues(issues: &[Issue], days: i64) -> CreatedVsResolvedReport {
        let days = days.clamp(7, 180);
        let today = utc_today();
        let start_date = today.minus((days - 1).days());
        let dates = date_range(start_date, today);

        let mut created_before = 0_isize;
        let mut resolved_before = 0_isize;
        let mut created_by_day: HashMap<Date, usize> = HashMap::new();
        let mut resolved_by_day: HashMap<Date, usize> = HashMap::new();

        for issue in issues {
            let cd = ts_to_utc_date(issue.created_at);
            if cd < start_date {
                created_before += 1;
            } else if cd <= today {
                *created_by_day.entry(cd).or_insert(0) += 1;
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
            running_resolved += r as isize;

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
            series,
        }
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
