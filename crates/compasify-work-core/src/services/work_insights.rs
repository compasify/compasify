use std::collections::{HashMap, HashSet};

use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan, civil::Date};
use serde::Serialize;

use crate::models::{
    Issue, IssueStatusHistory, Project, Sprint, SprintState, Status, StatusCategory, User, Version, VersionStatus,
};
use crate::services::agile_reports::{
    AgileReportService, CreatedResolvedPoint, cycle_days, histories_by_issue, median, round2, ts_to_utc_date, utc_today,
};
use crate::services::issue_security::IssueSecurityService;

/// Days without a status change after which started work counts as stuck.
pub const STUCK_AFTER_DAYS: f64 = 14.0;

#[derive(Default)]
pub struct InsightFilter {
    pub days: i64,
    pub issue_type_id: Option<u64>,
    /// A user id, or `none` for work nobody is assigned to.
    pub assignee: Option<String>,
}

impl InsightFilter {
    pub(crate) fn matches(&self, issue: &Issue) -> bool {
        self.issue_type_id.is_none_or(|id| issue.issue_type_id == id)
            && match self.assignee.as_deref() {
                None | Some("") => true,
                Some("none") => issue.assignee_id.is_none(),
                Some(id) => id.parse().ok() == issue.assignee_id && issue.assignee_id.is_some(),
            }
    }
}

#[derive(Serialize)]
pub struct InsightOption {
    pub id: u64,
    pub name: String,
}

#[derive(Serialize)]
pub struct InsightPerson {
    pub id: u64,
    pub name: String,
    pub avatar_url: Option<String>,
}

impl InsightPerson {
    fn of(user: &User) -> Self {
        Self {
            id: user.id,
            name: user.name.clone(),
            avatar_url: user.avatar_url(),
        }
    }
}

#[derive(Serialize)]
pub struct PeriodStats {
    pub created: usize,
    pub completed: usize,
    pub median_cycle_days: Option<f64>,
    /// Unfinished items at the end of the period.
    pub open: usize,
}

#[derive(Serialize)]
pub struct AttentionCounts {
    pub overdue: usize,
    pub unassigned: usize,
    pub stuck: usize,
    /// Finished items whose completion date is unknown, usually from an import.
    pub undated_completed: usize,
}

#[derive(Serialize)]
pub struct SprintProgress {
    pub id: u64,
    pub name: String,
    pub goal: Option<String>,
    pub start_date: Option<Date>,
    pub end_date: Option<Date>,
    pub to_do: usize,
    pub in_progress: usize,
    pub done: usize,
    pub points_total: f64,
    pub points_done: f64,
}

#[derive(Serialize)]
pub struct ReportAvailability {
    pub sprints: bool,
    pub releases: bool,
    pub epics: bool,
}

#[derive(Serialize)]
pub struct InsightOverview {
    pub days: i64,
    pub from: String,
    pub to: String,
    pub total: usize,
    pub done: usize,
    pub current: PeriodStats,
    pub previous: PeriodStats,
    pub attention: AttentionCounts,
    pub trend: Vec<CreatedResolvedPoint>,
    pub breakdowns: Vec<Breakdown>,
    pub oldest: Vec<AgingItem>,
    pub active_sprint: Option<SprintProgress>,
    pub available: ReportAvailability,
    pub issue_types: Vec<InsightOption>,
    pub assignees: Vec<InsightOption>,
}

#[derive(Serialize)]
pub struct BreakdownGroup {
    /// `None` collects items without a value for this dimension.
    pub id: Option<u64>,
    /// `None` with an `id` means the viewer may not see that value.
    pub name: Option<String>,
    pub avatar_url: Option<String>,
    pub to_do: usize,
    pub in_progress: usize,
    pub done: usize,
    pub to_do_points: f64,
    pub in_progress_points: f64,
    pub done_points: f64,
    #[serde(skip)]
    order: i64,
}

#[derive(Serialize)]
pub struct Breakdown {
    pub dimension: &'static str,
    pub groups: Vec<BreakdownGroup>,
}

#[derive(Serialize)]
pub struct BreakdownReport {
    pub total: usize,
    pub breakdowns: Vec<Breakdown>,
}

#[derive(Serialize)]
pub struct AgingItem {
    pub issue_id: u64,
    pub key: String,
    pub summary: String,
    pub status: String,
    pub status_id: u64,
    pub category: StatusCategory,
    pub assignee: Option<InsightPerson>,
    pub due_date: Option<Date>,
    pub overdue: bool,
    pub age_days: f64,
    pub days_in_status: f64,
}

#[derive(Serialize)]
pub struct AgingReport {
    pub stuck_after_days: f64,
    /// How long finished work took in the last 180 days, to judge ages against.
    pub cycle_p50_days: Option<f64>,
    pub cycle_p85_days: Option<f64>,
    pub items: Vec<AgingItem>,
}

pub(crate) struct Workspace {
    pub issues: Vec<Issue>,
    pub done_ids: HashSet<u64>,
    pub in_progress_ids: HashSet<u64>,
    pub statuses: HashMap<u64, Status>,
    /// Names of the epics the viewer may see, taken before any filter.
    pub epic_names: HashMap<u64, String>,
}

pub struct WorkInsightService;

impl WorkInsightService {
    pub async fn overview(user: &User, project: &Project, filter: InsightFilter) -> laravel::Result<InsightOverview> {
        let days = filter.days.clamp(7, 180);
        let mut work = Self::load(user, project).await?;
        let (issue_types, assignees) = filter_options(&work.issues);
        let has_epics = work.issues.iter().any(|issue| issue.issue_type.hierarchy_level >= 2);
        work.issues.retain(|issue| filter.matches(issue));

        let sprints = Sprint::query()
            .filter(Sprint::project_id.eq(project.id))
            .order_by(Sprint::position.asc())
            .get()
            .await?;
        let has_releases = Version::query()
            .filter(Version::project_id.eq(project.id) & Version::status.ne(VersionStatus::Archived))
            .count()
            .await?
            > 0;

        let today = utc_today();
        let from = today.minus((days - 1).days());
        let previous_from = from.minus(days.days());
        let previous_to = from.minus(1.day());

        let relevant: Vec<u64> = work
            .issues
            .iter()
            .filter(|issue| match issue.status.category {
                StatusCategory::InProgress => true,
                StatusCategory::Done => issue.resolved_at.is_some_and(|at| ts_to_utc_date(at) >= previous_from),
                StatusCategory::ToDo => false,
            })
            .map(|issue| issue.id)
            .collect();
        let histories = histories_by_issue(&relevant).await?;

        let mut oldest: Vec<AgingItem> = work
            .issues
            .iter()
            .filter(|issue| issue.status.category == StatusCategory::InProgress)
            .map(|issue| aging_item(issue, histories.get(&issue.id), today))
            .collect();
        let stuck = oldest
            .iter()
            .filter(|item| item.days_in_status >= STUCK_AFTER_DAYS)
            .count();
        oldest.sort_by(|a, b| b.days_in_status.total_cmp(&a.days_in_status));
        oldest.truncate(6);

        let open = |issue: &&Issue| issue.status.category != StatusCategory::Done;
        let attention = AttentionCounts {
            overdue: work.issues.iter().filter(|issue| is_overdue(issue, today)).count(),
            unassigned: work
                .issues
                .iter()
                .filter(open)
                .filter(|i| i.assignee_id.is_none())
                .count(),
            stuck,
            undated_completed: work
                .issues
                .iter()
                .filter(|issue| issue.status.category == StatusCategory::Done && issue.resolved_at.is_none())
                .count(),
        };

        let active_sprint = sprints
            .iter()
            .find(|sprint| sprint.state == SprintState::Active)
            .map(|sprint| sprint_progress(sprint, &work.issues));

        Ok(InsightOverview {
            days,
            from: from.to_string(),
            to: today.to_string(),
            total: work.issues.len(),
            done: work
                .issues
                .iter()
                .filter(|issue| issue.status.category == StatusCategory::Done)
                .count(),
            current: period_stats(&work, &histories, from, today),
            previous: period_stats(&work, &histories, previous_from, previous_to),
            attention,
            trend: AgileReportService::created_vs_resolved_from_issues(&work.issues, &work.done_ids, days).series,
            breakdowns: breakdowns(&work.issues, &work.epic_names, &sprints),
            oldest,
            active_sprint,
            available: ReportAvailability {
                sprints: !sprints.is_empty(),
                releases: has_releases,
                epics: has_epics,
            },
            issue_types,
            assignees,
        })
    }

    pub async fn breakdown(user: &User, project: &Project) -> laravel::Result<BreakdownReport> {
        let work = Self::load(user, project).await?;
        let sprints = Sprint::query()
            .filter(Sprint::project_id.eq(project.id))
            .order_by(Sprint::position.asc())
            .get()
            .await?;
        Ok(BreakdownReport {
            total: work.issues.len(),
            breakdowns: breakdowns(&work.issues, &work.epic_names, &sprints),
        })
    }

    pub async fn aging(user: &User, project: &Project) -> laravel::Result<AgingReport> {
        let work = Self::load(user, project).await?;
        let today = utc_today();
        let recent = today.minus(180.days());
        let relevant: Vec<u64> = work
            .issues
            .iter()
            .filter(|issue| {
                issue.status.category != StatusCategory::Done
                    || issue.resolved_at.is_some_and(|at| ts_to_utc_date(at) >= recent)
            })
            .map(|issue| issue.id)
            .collect();
        let histories = histories_by_issue(&relevant).await?;

        let mut cycles = completed_cycles(&work, &histories, recent, today);
        cycles.sort_by(f64::total_cmp);
        let mut items: Vec<AgingItem> = work
            .issues
            .iter()
            .filter(|issue| issue.status.category != StatusCategory::Done)
            .map(|issue| aging_item(issue, histories.get(&issue.id), today))
            .collect();
        items.sort_by(|a, b| b.days_in_status.total_cmp(&a.days_in_status));

        Ok(AgingReport {
            stuck_after_days: STUCK_AFTER_DAYS,
            cycle_p50_days: percentile(&cycles, 50),
            cycle_p85_days: percentile(&cycles, 85),
            items,
        })
    }

    pub(crate) async fn load(user: &User, project: &Project) -> laravel::Result<Workspace> {
        let candidates: Vec<Issue> = Issue::query()
            .filter(Issue::project_id.eq(project.id) & Issue::archived_at.is_null() & Issue::deleted_at.is_null())
            .with((Issue::issue_type, Issue::status, Issue::priority, Issue::assignee))
            .get()
            .await?
            .into_iter()
            .filter(Issue::is_active_work_item)
            .collect();
        let issues = IssueSecurityService::filter_visible_issues(user, project.organization_id, candidates).await?;
        let mut done_ids = HashSet::new();
        let mut in_progress_ids = HashSet::new();
        let mut statuses = HashMap::new();
        for status in Status::query()
            .filter(Status::organization_id.eq(project.organization_id))
            .get()
            .await?
        {
            match status.category {
                StatusCategory::Done => done_ids.insert(status.id),
                StatusCategory::InProgress => in_progress_ids.insert(status.id),
                StatusCategory::ToDo => false,
            };
            statuses.insert(status.id, status);
        }
        Ok(Workspace {
            epic_names: epic_names(&issues),
            statuses,
            issues,
            done_ids,
            in_progress_ids,
        })
    }
}

pub(crate) fn filter_options(issues: &[Issue]) -> (Vec<InsightOption>, Vec<InsightOption>) {
    let mut types: HashMap<u64, String> = HashMap::new();
    let mut people: HashMap<u64, String> = HashMap::new();
    for issue in issues {
        types
            .entry(issue.issue_type_id)
            .or_insert_with(|| issue.issue_type.name.clone());
        if let Some(user) = issue.assignee.as_ref() {
            people.entry(user.id).or_insert_with(|| user.name.clone());
        }
    }
    let sorted = |names: HashMap<u64, String>| {
        let mut options: Vec<InsightOption> = names.into_iter().map(|(id, name)| InsightOption { id, name }).collect();
        options.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        options
    };
    (sorted(types), sorted(people))
}

fn epic_names(issues: &[Issue]) -> HashMap<u64, String> {
    let used: HashSet<u64> = issues.iter().filter_map(|issue| issue.epic_id).collect();
    issues
        .iter()
        .filter(|issue| used.contains(&issue.id))
        .map(|issue| (issue.id, format!("{} · {}", issue.key, issue.summary)))
        .collect()
}

pub(crate) fn is_overdue(issue: &Issue, today: Date) -> bool {
    issue.status.category != StatusCategory::Done && issue.due_date.is_some_and(|date| date < today)
}

fn completed_cycles(
    work: &Workspace,
    histories: &HashMap<u64, Vec<IssueStatusHistory>>,
    from: Date,
    to: Date,
) -> Vec<f64> {
    work.issues
        .iter()
        .filter(|issue| issue.status.category == StatusCategory::Done)
        .filter_map(|issue| {
            let at = issue.resolved_at?;
            let date = ts_to_utc_date(at);
            (date >= from && date <= to).then(|| cycle_days(issue, histories.get(&issue.id), &work.in_progress_ids, at))
        })
        .collect()
}

fn period_stats(
    work: &Workspace,
    histories: &HashMap<u64, Vec<IssueStatusHistory>>,
    from: Date,
    to: Date,
) -> PeriodStats {
    let cycles = completed_cycles(work, histories, from, to);
    let created_on = |issue: &Issue| ts_to_utc_date(issue.created_at);
    PeriodStats {
        created: work
            .issues
            .iter()
            .filter(|issue| (from..=to).contains(&created_on(issue)))
            .count(),
        completed: cycles.len(),
        median_cycle_days: (!cycles.is_empty()).then(|| median(cycles)),
        open: work
            .issues
            .iter()
            .filter(|issue| {
                created_on(issue) <= to
                    && (issue.status.category != StatusCategory::Done
                        || issue.resolved_at.is_some_and(|at| ts_to_utc_date(at) > to))
            })
            .count(),
    }
}

/// Nearest-rank percentile of values sorted in ascending order.
pub(crate) fn percentile(sorted: &[f64], rank: usize) -> Option<f64> {
    let position = (sorted.len() * rank).div_ceil(100).max(1);
    sorted.get(position - 1).copied()
}

fn days_since(at: Timestamp) -> f64 {
    let now: Timestamp = laravel::now().into();
    round2((now.as_second() - at.as_second()).max(0) as f64 / 86_400.0)
}

pub(crate) fn days_in_status(issue: &Issue, history: Option<&Vec<IssueStatusHistory>>) -> f64 {
    let entered_at = history
        .and_then(|rows| rows.last())
        .filter(|row| row.to_status_id == issue.status_id)
        .map_or(issue.created_at, |row| row.entered_at);
    days_since(entered_at)
}

fn aging_item(issue: &Issue, history: Option<&Vec<IssueStatusHistory>>, today: Date) -> AgingItem {
    AgingItem {
        issue_id: issue.id,
        key: issue.key.clone(),
        summary: issue.summary.clone(),
        status: issue.status.name.clone(),
        status_id: issue.status_id,
        category: issue.status.category,
        assignee: issue.assignee.as_ref().map(InsightPerson::of),
        due_date: issue.due_date,
        overdue: is_overdue(issue, today),
        age_days: days_since(issue.created_at),
        days_in_status: days_in_status(issue, history),
    }
}

fn sprint_progress(sprint: &Sprint, issues: &[Issue]) -> SprintProgress {
    let mut progress = SprintProgress {
        id: sprint.id,
        name: sprint.name.clone(),
        goal: sprint.goal.clone(),
        start_date: sprint.started_at.or(sprint.start_date).map(ts_to_utc_date),
        end_date: sprint.end_date.map(ts_to_utc_date),
        to_do: 0,
        in_progress: 0,
        done: 0,
        points_total: 0.0,
        points_done: 0.0,
    };
    for issue in issues.iter().filter(|issue| issue.sprint_id == Some(sprint.id)) {
        let points = issue.story_points.unwrap_or(0.0);
        progress.points_total += points;
        match issue.status.category {
            StatusCategory::ToDo => progress.to_do += 1,
            StatusCategory::InProgress => progress.in_progress += 1,
            StatusCategory::Done => {
                progress.done += 1;
                progress.points_done += points;
            }
        }
    }
    progress
}

pub(crate) struct GroupKey {
    pub id: Option<u64>,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
    /// Groups sort by this first, then by size.
    pub order: i64,
}

pub(crate) struct GroupNames<'a> {
    epics: &'a HashMap<u64, String>,
    sprints: HashMap<u64, (usize, &'a str)>,
}

impl<'a> GroupNames<'a> {
    pub fn new(epics: &'a HashMap<u64, String>, sprints: &'a [Sprint]) -> Self {
        Self {
            epics,
            sprints: sprints
                .iter()
                .enumerate()
                .map(|(index, sprint)| (sprint.id, (index, sprint.name.as_str())))
                .collect(),
        }
    }
}

/// The group an item belongs to when work is divided by `dimension`.
pub(crate) fn group_key(dimension: &str, issue: &Issue, names: &GroupNames) -> GroupKey {
    let named = |id: u64, name: &str, order: i64| GroupKey {
        id: Some(id),
        name: Some(name.to_owned()),
        avatar_url: None,
        order,
    };
    let none = || GroupKey {
        id: None,
        name: None,
        avatar_url: None,
        order: i64::MAX,
    };
    match dimension {
        "assignee" => issue.assignee.as_ref().map_or_else(none, |user| GroupKey {
            avatar_url: user.avatar_url(),
            ..named(user.id, &user.name, 0)
        }),
        "type" => named(issue.issue_type_id, &issue.issue_type.name, 0),
        "priority" => named(issue.priority_id, &issue.priority.name, i64::from(issue.priority.rank)),
        "epic" => issue.epic_id.map_or_else(none, |id| GroupKey {
            id: Some(id),
            name: names.epics.get(&id).cloned(),
            avatar_url: None,
            order: 0,
        }),
        "sprint" => issue
            .sprint_id
            .and_then(|id| {
                names
                    .sprints
                    .get(&id)
                    .map(|(index, name)| named(id, name, *index as i64))
            })
            .unwrap_or_else(none),
        _ => {
            let order = match issue.status.category {
                StatusCategory::ToDo => 0,
                StatusCategory::InProgress => 1,
                StatusCategory::Done => 2,
            };
            named(issue.status_id, &issue.status.name, order)
        }
    }
}

fn breakdowns(issues: &[Issue], epics: &HashMap<u64, String>, sprints: &[Sprint]) -> Vec<Breakdown> {
    let names = GroupNames::new(epics, sprints);
    ["status", "assignee", "type", "priority", "epic", "sprint"]
        .into_iter()
        .map(|dimension| breakdown(dimension, issues, |issue| group_key(dimension, issue, &names)))
        .collect()
}

fn breakdown(dimension: &'static str, issues: &[Issue], key: impl Fn(&Issue) -> GroupKey) -> Breakdown {
    let mut groups: HashMap<Option<u64>, BreakdownGroup> = HashMap::new();
    for issue in issues {
        let key = key(issue);
        let group = groups.entry(key.id).or_insert(BreakdownGroup {
            id: key.id,
            name: key.name,
            avatar_url: key.avatar_url,
            to_do: 0,
            in_progress: 0,
            done: 0,
            to_do_points: 0.0,
            in_progress_points: 0.0,
            done_points: 0.0,
            order: key.order,
        });
        let points = issue.story_points.unwrap_or(0.0);
        match issue.status.category {
            StatusCategory::ToDo => {
                group.to_do += 1;
                group.to_do_points += points;
            }
            StatusCategory::InProgress => {
                group.in_progress += 1;
                group.in_progress_points += points;
            }
            StatusCategory::Done => {
                group.done += 1;
                group.done_points += points;
            }
        }
    }
    let mut groups: Vec<BreakdownGroup> = groups.into_values().collect();
    let size = |group: &BreakdownGroup| group.to_do + group.in_progress + group.done;
    groups.sort_by_key(|group| (group.order, std::cmp::Reverse(size(group)), group.id));
    Breakdown { dimension, groups }
}

#[cfg(test)]
mod tests {
    use super::percentile;

    #[test]
    fn percentiles_use_the_nearest_observed_value() {
        assert_eq!(percentile(&[], 50), None);
        assert_eq!(percentile(&[3.0], 85), Some(3.0));
        let ten: Vec<f64> = (1..=10).map(f64::from).collect();
        assert_eq!(percentile(&ten, 50), Some(5.0));
        assert_eq!(percentile(&ten, 85), Some(9.0));
    }
}
