//! Pure scheduling over PlannerCraft project documents. Dates are project-local;
//! callers provide the anchor, current date, calendars and stable numeric UIDs.

#![forbid(unsafe_code)]

mod json;
mod leveling;
#[cfg(test)]
mod tests;

pub use json::*;
pub use leveling::{LevelingPreview, LevelingReason, level_resources};
pub use plannercraft_core as core;
pub use plannercraft_core::{Project, TaskUid};

use plannercraft_core::baseline::{self, BaselineSpec};
use plannercraft_core::schedule::explain::{self, Explanation, Side};
use plannercraft_core::{BaselineNumber, Severity, TaskOutcome};
use serde::Serialize;
use std::collections::BTreeSet;

/// Keep access to the full engine result while adapting its assignment calendars for JSON.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scheduled(pub core::Schedule);

impl std::ops::Deref for Scheduled {
    type Target = core::Schedule;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// Convert a signed, whole-day finish-to-start delay into a validated engine
/// lag. The planning document models one working day as 480 working minutes.
pub fn working_day_lag(days: i32) -> Result<core::Lag, String> {
    build_lag(f64::from(days), "day", "working", 480)
}

/// Build a validated engine lag from a signed value, unit (`minute`, `hour`,
/// `day`, `week`, `percent`), and basis (`working`, `elapsed`).
pub fn build_lag(value: f64, unit: &str, basis: &str, minutes_per_day: i64) -> Result<core::Lag, String> {
    if !value.is_finite() {
        return Err("Lag must be a finite number.".into());
    }
    let time_basis = match basis {
        "elapsed" => core::TimeBasis::Elapsed,
        _ => core::TimeBasis::Working,
    };
    let day_minutes = if time_basis == core::TimeBasis::Elapsed {
        1_440
    } else {
        minutes_per_day.clamp(60, 1_440)
    };
    let lag_value = match unit {
        "percent" => {
            let ten_thousandths = (value * 100.0).round() as i64;
            let pct = core::SignedPercent::new(ten_thousandths).map_err(|e| e.to_string())?;
            core::LagValue::Percent { percent: pct }
        }
        "minute" => core::LagValue::Time {
            minutes: core::Minutes::new(value.round() as i64),
            unit: core::DurationUnit::Minute,
        },
        "hour" => core::LagValue::Time {
            minutes: core::Minutes::new((value * 60.0).round() as i64),
            unit: core::DurationUnit::Hour,
        },
        "week" => {
            let days_per_week = if time_basis == core::TimeBasis::Elapsed { 7 } else { 5 };
            core::LagValue::Time {
                minutes: core::Minutes::new((value * (day_minutes * days_per_week) as f64).round() as i64),
                unit: core::DurationUnit::Week,
            }
        }
        _ => core::LagValue::Time {
            minutes: core::Minutes::new((value * day_minutes as f64).round() as i64),
            unit: core::DurationUnit::Day,
        },
    };
    core::Lag::new(time_basis, lag_value).map_err(|e| e.to_string())
}

/// Reject invalid model references and calculation errors (including dependency cycles).
/// Non-fatal diagnostics remain available to the caller, including fallback warnings.
pub fn schedule(project: &Project) -> Result<Scheduled, String> {
    // Deserialization bypasses LevelingDelay::new; the core otherwise ignores negative values.
    if project
        .tasks
        .iter()
        .chain(project.summary_task.iter())
        .filter_map(|task| task.leveling_delay)
        .chain(project.assignments.iter().filter_map(|a| a.leveling_delay))
        .any(|delay| delay.minutes.is_negative())
    {
        return Err("leveling.negative_delay: leveling delay must be nonnegative".into());
    }
    let mut diagnostics = project.validate();
    if diagnostics.has_errors() {
        return Err(errors(diagnostics.iter()));
    }
    let mut result = core::schedule(project);
    for item in result.diagnostics.drain(..) {
        diagnostics.push(item);
    }
    if diagnostics.has_errors() {
        return Err(errors(diagnostics.iter()));
    }
    result.diagnostics = diagnostics.finish();
    Ok(Scheduled(result))
}

fn errors<'a>(items: impl Iterator<Item = &'a core::Diagnostic>) -> String {
    items
        .filter(|d| d.severity() == Severity::Error)
        .take(8)
        .map(|d| format!("{}: {d}", d.code()))
        .collect::<Vec<_>>()
        .join("; ")
}

pub fn explain_date(project: &Project, task: TaskUid) -> Result<Explanation, String> {
    explain_side(project, task, Side::Start)
}

pub fn explain_finish(project: &Project, task: TaskUid) -> Result<Explanation, String> {
    explain_side(project, task, Side::Finish)
}

fn explain_side(project: &Project, task: TaskUid, side: Side) -> Result<Explanation, String> {
    let result = schedule(project)?;
    explain::explain(project, &result, task, side, explain::MAX_DEPTH).map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
pub struct Change {
    pub task: TaskUid,
    pub before: Option<TaskOutcome>,
    pub after: Option<TaskOutcome>,
}

fn changes(before: &Scheduled, after: &Scheduled) -> Vec<Change> {
    let tasks: BTreeSet<_> = before.tasks.keys().chain(after.tasks.keys()).copied().collect();
    tasks
        .into_iter()
        .filter_map(|task| {
            let before = before.get(task).copied();
            let after = after.get(task).copied();
            (before != after).then_some(Change { task, before, after })
        })
        .collect()
}

#[derive(Debug, Serialize)]
pub struct Scenario {
    pub schedule: Scheduled,
    pub changes: Vec<Change>,
    /// A broken but parseable base has no trustworthy dates to compare against.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_error: Option<String>,
}

/// Compare complete documents by stable UID, including additions, exclusions and removals.
pub fn what_if(project: &Project, candidate: &Project) -> Result<Scenario, String> {
    let result = schedule(candidate)?;
    let (changes, base_error) = match schedule(project) {
        Ok(before) => (changes(&before, &result), None),
        Err(error) => (Vec::new(), Some(error)),
    };
    Ok(Scenario {
        changes,
        schedule: result,
        base_error,
    })
}

/// Capture the whole project into slot 0..=10 on a copy. Overwriting replaces the slot's extras.
pub fn capture_baseline(project: &Project, number: u32, overwrite: bool) -> Result<Project, String> {
    Ok(capture_baseline_audited(project, number, overwrite)?.project)
}

#[derive(Debug, Serialize)]
pub struct BaselineCapture {
    pub project: Project,
    pub dropped_extras: Vec<(core::Subject, Vec<String>)>,
    pub skipped: Vec<TaskUid>,
    pub cost_copied: bool,
}

/// As `capture_baseline`, with the upstream skipped tasks, cost flag and discarded MSPDI keys.
pub fn capture_baseline_audited(project: &Project, number: u32, overwrite: bool) -> Result<BaselineCapture, String> {
    let number = u8::try_from(number)
        .ok()
        .and_then(|n| BaselineNumber::new(n).ok())
        .ok_or_else(|| "Baseline number must be in 0..=10".to_owned())?;
    let spec = BaselineSpec {
        number,
        scope: Default::default(),
        rollup: Default::default(),
        overwrite,
    };
    let result = schedule(project)?;
    let edit = baseline::capture(project, &result, &spec).map_err(|e| e.to_string())?;
    let mut copy = project.clone();
    let skipped = edit.skipped.clone();
    let cost_copied = edit.cost_copied;
    let dropped_extras = baseline::apply(&mut copy, number, edit);
    Ok(BaselineCapture {
        project: copy,
        dropped_extras,
        skipped,
        cost_copied,
    })
}
