use std::collections::{HashMap, HashSet};

use compasify_format::evm::{Datelike, NaiveDate, Posting, Weekday, round_div};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use serde_json::Value;

use crate::models::{CapacityRate, Project, ProjectPolicy, ScheduleBaseline, StatusCategory, User, Worklog};

#[derive(Debug, serde::Serialize)]
pub struct ProjectEvmDiagnostics {
    pub baseline_slot: i32,
    pub status_date: String,
    pub leaf_count: usize,
    pub baselined_count: usize,
    pub unbaselined_count: usize,
    pub priced_count: usize,
    pub unpriced_count: usize,
    pub excluded_summary_count: usize,
}

#[derive(Debug, serde::Serialize)]
pub struct ProjectEvmReport {
    pub evm: Option<compasify_format::EarnedValue>,
    pub diagnostics: ProjectEvmDiagnostics,
}

fn civil_to_naive(date: Date) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(
        i32::from(date.year()),
        u32::from(date.month() as u8),
        u32::from(date.day() as u8),
    )
}

fn timestamp_to_naive(ts: Timestamp) -> Option<NaiveDate> {
    ts.in_tz("UTC").ok().and_then(|z| civil_to_naive(z.date()))
}

fn parse_baseline_date(value: &Value) -> Option<NaiveDate> {
    let raw = value.as_str()?.trim();
    let prefix = raw.get(..10).unwrap_or(raw);
    prefix.parse::<NaiveDate>().ok()
}

pub fn parse_status_date(raw: Option<&str>) -> Result<NaiveDate, &'static str> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        Some(text) => text.parse::<NaiveDate>().map_err(|_| "Invalid status date."),
        None => civil_to_naive(laravel::now().date()).ok_or("Invalid system date."),
    }
}

fn effective_hourly_cents(
    rates: &HashMap<String, Vec<(NaiveDate, Option<i32>)>>,
    resource: &str,
    date: NaiveDate,
) -> Option<i32> {
    rates
        .get(resource)?
        .iter()
        .rfind(|(effective_from, _)| *effective_from <= date)
        .and_then(|(_, cents)| *cents)
}

fn resolve_hourly_cents(
    rates: &HashMap<String, Vec<(NaiveDate, Option<i32>)>>,
    primary_user_id: Option<u64>,
    fallback_user_id: Option<u64>,
    team_id: Option<u64>,
    date: NaiveDate,
) -> Option<i32> {
    if let Some(uid) = primary_user_id
        && let Some(cents) = effective_hourly_cents(rates, &format!("member:{uid}"), date)
    {
        return Some(cents);
    }
    if let Some(uid) = fallback_user_id
        && fallback_user_id != primary_user_id
        && let Some(cents) = effective_hourly_cents(rates, &format!("member:{uid}"), date)
    {
        return Some(cents);
    }
    if let Some(tid) = team_id {
        return effective_hourly_cents(rates, &format!("team:{tid}"), date);
    }
    None
}

fn working_days_between(start: NaiveDate, end: NaiveDate) -> Result<Vec<NaiveDate>, &'static str> {
    let span = (end - start).num_days();
    if !(0..=3650).contains(&span) {
        return Err("Schedule baseline span exceeds 10 years.");
    }
    let mut weekdays = Vec::new();
    let mut all_days = Vec::with_capacity((span + 1) as usize);
    let mut cursor = start;
    while cursor <= end {
        all_days.push(cursor);
        if !matches!(cursor.weekday(), Weekday::Sat | Weekday::Sun) {
            weekdays.push(cursor);
        }
        cursor = cursor.succ_opt().ok_or("Invalid calendar date.")?;
    }
    if weekdays.is_empty() {
        Ok(all_days)
    } else {
        Ok(weekdays)
    }
}

/// Compute integrated ANSI/EIA-748 Project Earned Value Management metrics and S-curve.
///
/// Only non-summary visible active leaves contribute to BAC/PV/EV/AC so parent epics and
/// parent issues never double-count child budgets. Unbaselined and unpriced leaves degrade
/// gracefully with diagnostic counters instead of failing.
pub async fn compute_project_evm(
    user: &User,
    project: &Project,
    baseline_slot: i32,
    status_date: NaiveDate,
) -> laravel::Result<Result<ProjectEvmReport, &'static str>> {
    user.authorize(ProjectPolicy::browse, project).await?;
    user.authorize(ProjectPolicy::administer, project).await?;

    if !(0..=10).contains(&baseline_slot) {
        return Ok(Err("Baseline slot must be between 0 and 10."));
    }

    let issues = super::visible(user, project).await?;
    let visible_ids: HashSet<u64> = issues.iter().map(|i| i.id).collect();
    let mut parent_ids = HashSet::new();
    for issue in &issues {
        if let Some(pid) = issue.parent_id.filter(|id| visible_ids.contains(id)) {
            parent_ids.insert(pid);
        }
        if let Some(eid) = issue.epic_id.filter(|id| visible_ids.contains(id)) {
            parent_ids.insert(eid);
        }
    }

    let mut leaves = Vec::with_capacity(issues.len());
    let mut excluded_summary_count = 0usize;
    for issue in issues {
        if issue.issue_type.hierarchy_level >= 2 || parent_ids.contains(&issue.id) {
            excluded_summary_count += 1;
        } else {
            leaves.push(issue);
        }
    }

    let mut baseline_dates: HashMap<u64, (Option<NaiveDate>, Option<NaiveDate>)> = HashMap::new();
    if let Some(snapshot) = ScheduleBaseline::first_where(
        ScheduleBaseline::project_id.eq(project.id) & ScheduleBaseline::slot.eq(baseline_slot),
    )
    .await?
    {
        for row in snapshot.dates.as_array().into_iter().flatten() {
            if let Some(id) = row["id"].as_u64() {
                baseline_dates.insert(
                    id,
                    (parse_baseline_date(&row["start"]), parse_baseline_date(&row["end"])),
                );
            }
        }
    }

    let mut rates: HashMap<String, Vec<(NaiveDate, Option<i32>)>> = HashMap::new();
    for rate in CapacityRate::query()
        .filter(CapacityRate::project_id.eq(project.id))
        .order_by(CapacityRate::effective_from.asc())
        .get()
        .await?
    {
        if let Some(from) = civil_to_naive(rate.effective_from) {
            rates.entry(rate.resource).or_default().push((from, rate.hourly_cents));
        }
    }

    let leaf_ids: Vec<u64> = leaves.iter().map(|i| i.id).collect();
    let mut worklogs_by_issue: HashMap<u64, Vec<Worklog>> = HashMap::new();
    if !leaf_ids.is_empty() {
        for wl in Worklog::query()
            .filter(Worklog::issue_id.is_in(&leaf_ids))
            .order_by(Worklog::started_at.asc())
            .order_by(Worklog::id.asc())
            .get()
            .await?
        {
            worklogs_by_issue.entry(wl.issue_id).or_default().push(wl);
        }
    }

    let mut postings = Vec::new();
    let mut baselined_count = 0usize;
    let mut unbaselined_count = 0usize;
    let mut priced_count = 0usize;
    let mut unpriced_count = 0usize;
    let mut total_bac: i64 = 0;

    for leaf in &leaves {
        let (plan_start, plan_end) = match baseline_dates.get(&leaf.id).copied() {
            Some((Some(s), Some(e))) => {
                baselined_count += 1;
                if s <= e { (s, e) } else { (e, s) }
            }
            Some((Some(s), None)) | Some((None, Some(s))) => {
                baselined_count += 1;
                (s, s)
            }
            _ => {
                unbaselined_count += 1;
                let i_start = leaf.start_date.and_then(civil_to_naive);
                let i_end = leaf.due_date.and_then(civil_to_naive);
                match (i_start, i_end) {
                    (Some(s), Some(e)) => {
                        if s <= e {
                            (s, e)
                        } else {
                            (e, s)
                        }
                    }
                    (Some(s), None) | (None, Some(s)) => (s, s),
                    (None, None) => (status_date, status_date),
                }
            }
        };

        let est_minutes = leaf.original_estimate_minutes.filter(|&m| m > 0);
        let planned_cents_rate =
            resolve_hourly_cents(&rates, leaf.assignee_id, None, leaf.team_id, plan_start).filter(|&c| c >= 0);

        let budget: i64 = match (est_minutes, planned_cents_rate) {
            (Some(mins), Some(cents)) => {
                let Some(value) = round_div(i128::from(mins) * i128::from(cents), 60) else {
                    return Ok(Err("Cost overflow while calculating planned budget."));
                };
                priced_count += 1;
                value
            }
            _ => {
                unpriced_count += 1;
                0
            }
        };

        if budget > 0 {
            let days = match working_days_between(plan_start, plan_end) {
                Ok(days) => days,
                Err(msg) => return Ok(Err(msg)),
            };
            let count = days.len() as i128;
            let mut allocated = 0_i64;
            for (idx, day) in days.into_iter().enumerate() {
                let Some(cum_next) = round_div(i128::from(budget) * (idx as i128 + 1), count) else {
                    return Ok(Err("Cost overflow while prorating planned value."));
                };
                let delta = cum_next - allocated;
                allocated = cum_next;
                if delta != 0 {
                    postings.push(Posting {
                        date: day,
                        planned: delta,
                        earned: 0,
                        actual: 0,
                    });
                }
            }
            let Some(next_bac) = total_bac.checked_add(budget) else {
                return Ok(Err("Total project budget overflow."));
            };
            total_bac = next_bac;
        }

        let mut cum_spent_minutes = 0_i64;
        let mut cum_earned_cents = 0_i64;
        let leaf_worklogs = worklogs_by_issue.get(&leaf.id).map(Vec::as_slice).unwrap_or(&[]);

        for wl in leaf_worklogs {
            let Some(wl_date) = timestamp_to_naive(wl.started_at) else {
                continue;
            };
            if wl_date > status_date {
                continue;
            }
            let mins = i64::from(wl.time_spent_minutes.max(0));
            let actual_cents = if mins > 0 {
                match resolve_hourly_cents(&rates, Some(wl.author_id), leaf.assignee_id, leaf.team_id, wl_date)
                    .filter(|&c| c >= 0)
                {
                    Some(cents) => match round_div(i128::from(mins) * i128::from(cents), 60) {
                        Some(v) => v,
                        None => return Ok(Err("Cost overflow while calculating actual cost.")),
                    },
                    None => 0,
                }
            } else {
                0
            };

            let earned_delta = if budget > 0
                && let Some(orig) = est_minutes
                && mins > 0
            {
                cum_spent_minutes = cum_spent_minutes.saturating_add(mins);
                let capped = cum_spent_minutes.min(i64::from(orig));
                let Some(cum_next) = round_div(i128::from(budget) * i128::from(capped), i128::from(orig)) else {
                    return Ok(Err("Cost overflow while calculating earned value."));
                };
                let delta = (cum_next - cum_earned_cents).max(0);
                cum_earned_cents += delta;
                delta
            } else {
                0
            };

            if earned_delta > 0 || actual_cents > 0 {
                postings.push(Posting {
                    date: wl_date,
                    planned: 0,
                    earned: earned_delta,
                    actual: actual_cents,
                });
            }
        }

        if leaf.status.category == StatusCategory::Done && budget > 0 {
            let completion_date = match leaf.resolved_at {
                Some(ts) => timestamp_to_naive(ts).filter(|&d| d <= status_date),
                None => Some(status_date),
            };
            if let Some(done_date) = completion_date {
                let remaining_ev = budget - cum_earned_cents;
                if remaining_ev > 0 {
                    postings.push(Posting {
                        date: done_date,
                        planned: 0,
                        earned: remaining_ev,
                        actual: 0,
                    });
                }
            }
        } else if leaf_worklogs.is_empty()
            && leaf.status.category == StatusCategory::InProgress
            && budget > 0
            && leaf.time_spent_minutes > 0
            && let Some(orig) = est_minutes
        {
            let capped = i64::from(leaf.time_spent_minutes.min(orig));
            let Some(earned) = round_div(i128::from(budget) * i128::from(capped), i128::from(orig)) else {
                return Ok(Err("Cost overflow while calculating earned value."));
            };
            if earned > 0 {
                postings.push(Posting {
                    date: status_date,
                    planned: 0,
                    earned,
                    actual: 0,
                });
            }
        }
    }

    let evm = if total_bac > 0 {
        match compasify_format::earned_value(&postings, status_date) {
            Ok(report) => Some(report),
            Err(_) => return Ok(Err("Could not compute project earned value from postings.")),
        }
    } else {
        None
    };

    Ok(Ok(ProjectEvmReport {
        evm,
        diagnostics: ProjectEvmDiagnostics {
            baseline_slot,
            status_date: status_date.to_string(),
            leaf_count: leaves.len(),
            baselined_count,
            unbaselined_count,
            priced_count,
            unpriced_count,
            excluded_summary_count,
        },
    }))
}
