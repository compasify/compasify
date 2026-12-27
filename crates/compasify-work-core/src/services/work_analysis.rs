use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan, civil::Date};
use serde::Serialize;

use crate::models::{Issue, IssueStatusHistory, Project, Sprint, StatusCategory, User};
use crate::services::agile_reports::{
    cycle_days, end_of_utc_day, histories_by_issue, lead_days, median, round2, ts_to_utc_date, utc_today,
};
use crate::services::work_insights::{
    GroupKey, GroupNames, InsightFilter, InsightOption, STUCK_AFTER_DAYS, WorkInsightService, Workspace,
    days_in_status, filter_options, group_key, is_overdue, percentile,
};

const MAX_GROUPS: usize = 25;
const MAX_SEGMENTS: usize = 5;
const MAX_POINTS: usize = 1500;

#[derive(Serialize)]
pub struct AnalysisFilters {
    pub days: i64,
    pub issue_type_id: Option<u64>,
    pub assignee: Option<String>,
    pub issue_types: Vec<InsightOption>,
    pub assignees: Vec<InsightOption>,
    /// Statuses holding unfinished work, to list exactly the items a number counts.
    pub open_status_ids: Vec<u64>,
}

#[derive(Serialize)]
pub struct Stage {
    pub status_id: u64,
    pub name: String,
    pub category: StatusCategory,
    /// Finished items that passed through this status.
    pub items: usize,
    pub median_days: f64,
    pub p85_days: f64,
    pub average_days: f64,
    /// Part of all the time finished items spent on the way, in percent.
    pub share: f64,
    /// Items in this status today.
    pub now: usize,
}

#[derive(Serialize)]
pub struct StageReport {
    pub filters: AnalysisFilters,
    pub completed: usize,
    pub median_lead_days: Option<f64>,
    /// Time in progress against the whole time from start to finish, in percent.
    pub flow_efficiency: Option<f64>,
    pub stages: Vec<Stage>,
}

#[derive(Serialize)]
pub struct TimeTrendPoint {
    pub from: String,
    pub to: String,
    pub completed: usize,
    pub median_lead_days: Option<f64>,
    pub median_cycle_days: Option<f64>,
    pub open: usize,
    pub average_age_days: Option<f64>,
}

#[derive(Serialize)]
pub struct TimeSummary {
    pub completed: usize,
    pub median_lead_days: Option<f64>,
    pub median_cycle_days: Option<f64>,
    pub average_age_days: Option<f64>,
}

#[derive(Serialize)]
pub struct TimeTrendReport {
    pub filters: AnalysisFilters,
    pub current: TimeSummary,
    pub previous: TimeSummary,
    pub points: Vec<TimeTrendPoint>,
}

#[derive(Serialize, Default)]
pub struct WorkloadRow {
    /// `None` collects work nobody is assigned to.
    pub id: Option<u64>,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
    pub to_do: usize,
    pub in_progress: usize,
    pub points: f64,
    pub remaining_minutes: i64,
    /// Open items without a time estimate, so the remaining time is a minimum.
    pub unestimated: usize,
    pub overdue: usize,
    pub stuck: usize,
}

#[derive(Serialize)]
pub struct WorkloadReport {
    pub filters: AnalysisFilters,
    pub stuck_after_days: f64,
    pub people: Vec<WorkloadRow>,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExploreMeasure {
    Count,
    Points,
    Cycle,
    Lead,
    Wait,
    Age,
}

impl ExploreMeasure {
    pub fn parse(value: Option<&str>) -> Self {
        match value {
            Some("points") => Self::Points,
            Some("cycle") => Self::Cycle,
            Some("lead") => Self::Lead,
            Some("wait") => Self::Wait,
            Some("age") => Self::Age,
            _ => Self::Count,
        }
    }

    fn is_time(self) -> bool {
        !matches!(self, Self::Count | Self::Points)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExploreScope {
    Open,
    Created,
    Completed,
    All,
}

impl ExploreScope {
    pub fn parse(value: Option<&str>) -> Self {
        match value {
            Some("created") => Self::Created,
            Some("completed") => Self::Completed,
            Some("all") => Self::All,
            _ => Self::Open,
        }
    }
}

pub const EXPLORE_DIMENSIONS: [&str; 6] = ["status", "assignee", "type", "priority", "epic", "sprint"];

fn dimension(value: Option<&str>) -> Option<&'static str> {
    EXPLORE_DIMENSIONS.into_iter().find(|name| Some(*name) == value)
}

pub struct ExploreQuery {
    pub measure: ExploreMeasure,
    pub scope: ExploreScope,
    pub by: &'static str,
    pub split: Option<&'static str>,
}

impl ExploreQuery {
    pub fn parse(measure: Option<&str>, scope: Option<&str>, by: Option<&str>, split: Option<&str>) -> Self {
        let measure = ExploreMeasure::parse(measure);
        let by = dimension(by).unwrap_or("assignee");
        Self {
            measure,
            // A duration only exists for the work it describes.
            scope: match measure {
                ExploreMeasure::Count | ExploreMeasure::Points => ExploreScope::parse(scope),
                ExploreMeasure::Age => ExploreScope::Open,
                _ => ExploreScope::Completed,
            },
            by,
            split: dimension(split).filter(|name| *name != by),
        }
    }
}

#[derive(Serialize)]
pub struct ExploreGroup {
    pub id: Option<u64>,
    pub name: Option<String>,
    pub items: usize,
    /// A sum for counts and points, the median for durations.
    pub value: f64,
    pub p85: Option<f64>,
    /// One sum per segment, in the order of `segments`. Empty for durations.
    pub parts: Vec<f64>,
}

#[derive(Serialize)]
pub struct ExploreSegment {
    pub id: Option<u64>,
    pub name: Option<String>,
    /// Collects the segments that did not get their own color.
    pub rest: bool,
}

#[derive(Serialize)]
pub struct ExplorePoint {
    pub key: String,
    pub summary: String,
    pub group: usize,
    pub segment: usize,
    pub days: f64,
}

#[derive(Serialize)]
pub struct ExploreReport {
    pub filters: AnalysisFilters,
    pub measure: ExploreMeasure,
    pub scope: ExploreScope,
    pub by: &'static str,
    pub split: Option<&'static str>,
    pub items: usize,
    pub value: Option<f64>,
    pub groups: Vec<ExploreGroup>,
    pub hidden_groups: usize,
    pub segments: Vec<ExploreSegment>,
    /// One dot per item, only for durations.
    pub points: Vec<ExplorePoint>,
    pub hidden_points: usize,
}

struct Period {
    from: Date,
    to: Date,
}

impl Period {
    fn last(days: i64) -> Self {
        let to = utc_today();
        Self {
            from: to.minus((days - 1).days()),
            to,
        }
    }

    fn before(&self, days: i64) -> Self {
        Self {
            from: self.from.minus(days.days()),
            to: self.from.minus(1.day()),
        }
    }

    fn contains(&self, at: Timestamp) -> bool {
        (self.from..=self.to).contains(&ts_to_utc_date(at))
    }

    /// The end of the last day, or now while that day is still running.
    fn end(&self) -> Timestamp {
        end_of_utc_day(self.to).min(laravel::now().into())
    }
}

type Histories = HashMap<u64, Vec<IssueStatusHistory>>;
type MeasuredGroup<'a> = (GroupKey, Vec<(&'a Issue, f64)>);

pub struct WorkAnalysisService;

impl WorkAnalysisService {
    pub async fn stages(user: &User, project: &Project, filter: InsightFilter) -> laravel::Result<StageReport> {
        let (work, filters) = load(user, project, filter).await?;
        let period = Period::last(filters.days);
        let finished = finished_in(&work, &period);
        let histories = histories_of(&finished).await?;

        let mut times: HashMap<u64, Vec<f64>> = HashMap::new();
        let mut active = 0.0;
        let mut whole = 0.0;
        for (issue, resolved_at) in &finished {
            let Some(rows) = histories.get(&issue.id) else { continue };
            for (status_id, days) in stage_days(issue, rows, *resolved_at) {
                match work.statuses.get(&status_id).map(|status| status.category) {
                    None | Some(StatusCategory::Done) => continue,
                    Some(StatusCategory::InProgress) => active += days,
                    Some(StatusCategory::ToDo) => {}
                }
                whole += days;
                times.entry(status_id).or_default().push(days);
            }
        }
        let mut now: HashMap<u64, usize> = HashMap::new();
        for issue in &work.issues {
            if issue.status.category != StatusCategory::Done {
                *now.entry(issue.status_id).or_default() += 1;
                times.entry(issue.status_id).or_default();
            }
        }

        let mut stages: Vec<Stage> = times
            .into_iter()
            .filter_map(|(status_id, mut days)| {
                let status = work.statuses.get(&status_id)?;
                days.sort_by(f64::total_cmp);
                let sum: f64 = days.iter().sum();
                Some(Stage {
                    status_id,
                    name: status.name.clone(),
                    category: status.category,
                    items: days.len(),
                    p85_days: percentile(&days, 85).unwrap_or(0.0),
                    average_days: round2(sum / days.len().max(1) as f64),
                    share: if whole > 0.0 { round2(sum / whole * 100.0) } else { 0.0 },
                    now: now.get(&status_id).copied().unwrap_or(0),
                    median_days: median(days),
                })
            })
            .collect();
        stages.sort_by(|a, b| {
            let rank = |stage: &Stage| stage.category != StatusCategory::ToDo;
            rank(a)
                .cmp(&rank(b))
                .then(b.share.total_cmp(&a.share))
                .then(a.name.cmp(&b.name))
        });

        let leads: Vec<f64> = finished.iter().map(|(issue, at)| lead_days(issue, *at)).collect();
        Ok(StageReport {
            filters,
            completed: finished.len(),
            median_lead_days: median_of(leads),
            flow_efficiency: (whole > 0.0).then(|| round2(active / whole * 100.0)),
            stages,
        })
    }

    pub async fn time_trends(
        user: &User,
        project: &Project,
        filter: InsightFilter,
    ) -> laravel::Result<TimeTrendReport> {
        let (work, filters) = load(user, project, filter).await?;
        let days = filters.days;
        let current = Period::last(days);
        let previous = current.before(days);
        let finished = finished_in(
            &work,
            &Period {
                from: previous.from,
                to: current.to,
            },
        );
        let histories = histories_of(&finished).await?;

        // Weeks count back from today, so the newest one is always complete.
        let step = if days <= 14 { 1 } else { 7 };
        let mut points = Vec::new();
        let mut to = current.to;
        while to >= current.from {
            let period = Period {
                from: to.minus((step - 1).days()).max(current.from),
                to,
            };
            let summary = time_summary(&work, &finished, &histories, &period);
            points.push(TimeTrendPoint {
                from: period.from.to_string(),
                to: period.to.to_string(),
                completed: summary.completed,
                median_lead_days: summary.median_lead_days,
                median_cycle_days: summary.median_cycle_days,
                open: open_ages(&work, period.end()).len(),
                average_age_days: summary.average_age_days,
            });
            to = to.minus(step.days());
        }
        points.reverse();

        Ok(TimeTrendReport {
            current: time_summary(&work, &finished, &histories, &current),
            previous: time_summary(&work, &finished, &histories, &previous),
            filters,
            points,
        })
    }

    pub async fn workload(user: &User, project: &Project, filter: InsightFilter) -> laravel::Result<WorkloadReport> {
        let (work, filters) = load(user, project, filter).await?;
        let started: Vec<u64> = work
            .issues
            .iter()
            .filter(|issue| issue.status.category == StatusCategory::InProgress)
            .map(|issue| issue.id)
            .collect();
        let histories = histories_by_issue(&started).await?;
        let today = utc_today();

        let mut people: HashMap<Option<u64>, WorkloadRow> = HashMap::new();
        for issue in &work.issues {
            let started = match issue.status.category {
                StatusCategory::Done => continue,
                StatusCategory::InProgress => true,
                StatusCategory::ToDo => false,
            };
            let person = issue.assignee.as_ref();
            let row = people.entry(person.map(|user| user.id)).or_insert_with(|| WorkloadRow {
                id: person.map(|user| user.id),
                name: person.map(|user| user.name.clone()),
                avatar_url: person.and_then(User::avatar_url),
                ..Default::default()
            });
            if started {
                row.in_progress += 1;
                row.stuck += usize::from(days_in_status(issue, histories.get(&issue.id)) >= STUCK_AFTER_DAYS);
            } else {
                row.to_do += 1;
            }
            row.points += issue.story_points.unwrap_or(0.0);
            row.overdue += usize::from(is_overdue(issue, today));
            match issue.remaining_estimate_minutes.or(issue.original_estimate_minutes) {
                Some(minutes) => row.remaining_minutes += i64::from(minutes.max(0)),
                None => row.unestimated += 1,
            }
        }
        let mut people: Vec<WorkloadRow> = people.into_values().collect();
        people.sort_by(|a, b| {
            (a.id.is_none(), Reverse(a.to_do + a.in_progress), &a.name, a.id).cmp(&(
                b.id.is_none(),
                Reverse(b.to_do + b.in_progress),
                &b.name,
                b.id,
            ))
        });
        Ok(WorkloadReport {
            filters,
            stuck_after_days: STUCK_AFTER_DAYS,
            people,
        })
    }

    pub async fn explore(
        user: &User,
        project: &Project,
        filter: InsightFilter,
        query: ExploreQuery,
    ) -> laravel::Result<ExploreReport> {
        let (work, filters) = load(user, project, filter).await?;
        let period = Period::last(filters.days);
        let sprints = Sprint::query()
            .filter(Sprint::project_id.eq(project.id))
            .order_by(Sprint::position.asc())
            .get()
            .await?;
        let names = GroupNames::new(&work.epic_names, &sprints);

        let chosen: Vec<&Issue> = work
            .issues
            .iter()
            .filter(|issue| match query.scope {
                ExploreScope::All => true,
                ExploreScope::Open => issue.status.category != StatusCategory::Done,
                ExploreScope::Created => period.contains(issue.created_at),
                ExploreScope::Completed => finished_at(issue).is_some_and(|at| period.contains(at)),
            })
            .collect();
        let histories = if matches!(query.measure, ExploreMeasure::Cycle | ExploreMeasure::Wait) {
            histories_by_issue(&chosen.iter().map(|issue| issue.id).collect::<Vec<_>>()).await?
        } else {
            Histories::new()
        };

        let measured: Vec<(&Issue, f64)> = chosen
            .into_iter()
            .filter_map(|issue| {
                let value = match query.measure {
                    ExploreMeasure::Count => 1.0,
                    ExploreMeasure::Points => issue.story_points.unwrap_or(0.0),
                    ExploreMeasure::Lead => lead_days(issue, finished_at(issue)?),
                    ExploreMeasure::Cycle => cycle_days(
                        issue,
                        histories.get(&issue.id),
                        &work.in_progress_ids,
                        finished_at(issue)?,
                    ),
                    ExploreMeasure::Wait => wait_days(issue, histories.get(&issue.id)?, &work.in_progress_ids)?,
                    ExploreMeasure::Age => age_days(issue, laravel::now().into()),
                };
                Some((issue, value))
            })
            .collect();

        Ok(explore_report(filters, &query, &measured, &names))
    }
}

async fn load(user: &User, project: &Project, filter: InsightFilter) -> laravel::Result<(Workspace, AnalysisFilters)> {
    let mut work = WorkInsightService::load(user, project).await?;
    let (issue_types, assignees) = filter_options(&work.issues);
    work.issues.retain(|issue| filter.matches(issue));
    let mut open_status_ids: Vec<u64> = work
        .issues
        .iter()
        .filter(|issue| issue.status.category != StatusCategory::Done)
        .map(|issue| issue.status_id)
        .collect();
    open_status_ids.sort_unstable();
    open_status_ids.dedup();
    Ok((
        work,
        AnalysisFilters {
            days: filter.days.clamp(7, 180),
            issue_type_id: filter.issue_type_id,
            assignee: filter.assignee,
            issue_types,
            assignees,
            open_status_ids,
        },
    ))
}

fn finished_at(issue: &Issue) -> Option<Timestamp> {
    issue
        .resolved_at
        .filter(|_| issue.status.category == StatusCategory::Done)
}

fn finished_in<'a>(work: &'a Workspace, period: &Period) -> Vec<(&'a Issue, Timestamp)> {
    work.issues
        .iter()
        .filter_map(|issue| Some((issue, finished_at(issue)?)))
        .filter(|(_, at)| period.contains(*at))
        .collect()
}

async fn histories_of(finished: &[(&Issue, Timestamp)]) -> laravel::Result<Histories> {
    histories_by_issue(&finished.iter().map(|(issue, _)| issue.id).collect::<Vec<_>>()).await
}

fn days_between(from: Timestamp, to: Timestamp) -> f64 {
    (to.as_second() - from.as_second()).max(0) as f64 / 86_400.0
}

fn age_days(issue: &Issue, at: Timestamp) -> f64 {
    round2(days_between(issue.created_at, at))
}

fn median_of(values: Vec<f64>) -> Option<f64> {
    (!values.is_empty()).then(|| median(values))
}

/// Days a finished item spent in each status it passed through.
fn stage_days(issue: &Issue, rows: &[IssueStatusHistory], resolved_at: Timestamp) -> HashMap<u64, f64> {
    let mut days: HashMap<u64, f64> = HashMap::new();
    if let Some(first) = rows.first()
        && let Some(status_id) = first.from_status_id
    {
        *days.entry(status_id).or_default() += days_between(issue.created_at, first.entered_at);
    }
    for (index, row) in rows.iter().enumerate() {
        let left_at = row
            .exited_at
            .or_else(|| rows.get(index + 1).map(|next| next.entered_at))
            .unwrap_or(resolved_at)
            .min(resolved_at);
        *days.entry(row.to_status_id).or_default() += days_between(row.entered_at, left_at);
    }
    days
}

/// Days from creation until work first started.
fn wait_days(issue: &Issue, rows: &[IssueStatusHistory], in_progress_ids: &HashSet<u64>) -> Option<f64> {
    rows.iter()
        .find(|row| in_progress_ids.contains(&row.to_status_id))
        .map(|row| round2(days_between(issue.created_at, row.entered_at)))
}

/// Ages of the work that was open at `at`. Finished work with an unknown date is left out.
fn open_ages(work: &Workspace, at: Timestamp) -> Vec<f64> {
    work.issues
        .iter()
        .filter(|issue| {
            issue.created_at <= at
                && (issue.status.category != StatusCategory::Done || issue.resolved_at.is_some_and(|done| done > at))
        })
        .map(|issue| days_between(issue.created_at, at))
        .collect()
}

fn time_summary(
    work: &Workspace,
    finished: &[(&Issue, Timestamp)],
    histories: &Histories,
    period: &Period,
) -> TimeSummary {
    let (leads, cycles): (Vec<f64>, Vec<f64>) = finished
        .iter()
        .filter(|(_, at)| period.contains(*at))
        .map(|(issue, at)| {
            (
                lead_days(issue, *at),
                cycle_days(issue, histories.get(&issue.id), &work.in_progress_ids, *at),
            )
        })
        .unzip();
    let ages = open_ages(work, period.end());
    TimeSummary {
        completed: leads.len(),
        median_lead_days: median_of(leads),
        median_cycle_days: median_of(cycles),
        average_age_days: (!ages.is_empty()).then(|| round2(ages.iter().sum::<f64>() / ages.len() as f64)),
    }
}

fn explore_report(
    filters: AnalysisFilters,
    query: &ExploreQuery,
    measured: &[(&Issue, f64)],
    names: &GroupNames,
) -> ExploreReport {
    let is_time = query.measure.is_time();
    let segments = query
        .split
        .map_or_else(Vec::new, |split| top_segments(split, measured, names));
    let segment_of = |issue: &Issue| {
        let id = query.split.map(|split| group_key(split, issue, names).id);
        id.and_then(|id| {
            segments
                .iter()
                .position(|segment| !segment.rest && segment.id == id)
                .or_else(|| segments.iter().position(|segment| segment.rest))
        })
        .unwrap_or(0)
    };

    let mut grouped: HashMap<Option<u64>, MeasuredGroup<'_>> = HashMap::new();
    for (issue, value) in measured {
        let key = group_key(query.by, issue, names);
        grouped
            .entry(key.id)
            .or_insert_with(|| (key, Vec::new()))
            .1
            .push((issue, *value));
    }
    let mut grouped: Vec<_> = grouped.into_values().collect();
    grouped.sort_by_key(|(key, rows)| (key.order, Reverse(rows.len()), key.id));
    let hidden_groups = grouped.len().saturating_sub(MAX_GROUPS);
    grouped.truncate(MAX_GROUPS);

    let mut points = Vec::new();
    let mut groups = Vec::with_capacity(grouped.len());
    for (index, (key, rows)) in grouped.into_iter().enumerate() {
        let mut values: Vec<f64> = rows.iter().map(|(_, value)| *value).collect();
        values.sort_by(f64::total_cmp);
        let mut parts = vec![0.0; if is_time { 0 } else { segments.len() }];
        for (issue, value) in &rows {
            let segment = segment_of(issue);
            if is_time {
                points.push(ExplorePoint {
                    key: issue.key.clone(),
                    summary: issue.summary.clone(),
                    group: index,
                    segment,
                    days: *value,
                });
            } else if let Some(part) = parts.get_mut(segment) {
                *part += value;
            }
        }
        groups.push(ExploreGroup {
            id: key.id,
            name: key.name,
            items: rows.len(),
            p85: is_time.then(|| percentile(&values, 85)).flatten(),
            value: if is_time {
                median(values)
            } else {
                round2(values.iter().sum())
            },
            parts,
        });
    }
    // The slowest items are the ones worth seeing, so they are kept when there are too many.
    points.sort_by(|a, b| b.days.total_cmp(&a.days));
    let hidden_points = points.len().saturating_sub(MAX_POINTS);
    points.truncate(MAX_POINTS);

    let values: Vec<f64> = measured.iter().map(|(_, value)| *value).collect();
    ExploreReport {
        filters,
        measure: query.measure,
        scope: query.scope,
        by: query.by,
        split: query.split,
        items: measured.len(),
        value: if is_time {
            median_of(values)
        } else {
            Some(round2(values.iter().sum()))
        },
        groups,
        hidden_groups,
        segments,
        points,
        hidden_points,
    }
}

/// The largest segments get their own color and the others share one.
fn top_segments(split: &str, measured: &[(&Issue, f64)], names: &GroupNames) -> Vec<ExploreSegment> {
    let mut sizes: HashMap<Option<u64>, (GroupKey, usize)> = HashMap::new();
    for (issue, _) in measured {
        let key = group_key(split, issue, names);
        sizes.entry(key.id).or_insert_with(|| (key, 0)).1 += 1;
    }
    let mut keys: Vec<(GroupKey, usize)> = sizes.into_values().collect();
    keys.sort_by_key(|(key, size)| (Reverse(*size), key.id));
    let has_rest = keys.len() > MAX_SEGMENTS + 1;
    if has_rest {
        keys.truncate(MAX_SEGMENTS);
    }
    keys.sort_by_key(|(key, _)| (key.order, key.id));
    let mut segments: Vec<ExploreSegment> = keys
        .into_iter()
        .map(|(key, _)| ExploreSegment {
            id: key.id,
            name: key.name,
            rest: false,
        })
        .collect();
    if has_rest {
        segments.push(ExploreSegment {
            id: None,
            name: None,
            rest: true,
        });
    }
    segments
}
