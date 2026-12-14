//! Seeded beta-PERT simulation. Every trial is scheduled by the same CPM engine,
//! including calendars, constraints, changing critical paths and signed lags.
use crate::{
    Error, Project, Result,
    core::{Duration, Minutes, ProgressState, Severity, TaskRole, TaskUid, progress, schedule},
};
use rand_chacha::{ChaCha8Rng, rand_core::SeedableRng};
use rand_distr::{Beta, Distribution};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// All three estimates are duration in tenths of a minute, in the task's time basis.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Estimate {
    pub uid: u32,
    pub optimistic: i64,
    pub likely: i64,
    pub pessimistic: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bin {
    pub from: i64,
    pub through: i64,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sensitivity {
    pub uid: u32,
    /// Pearson correlation of sampled task duration with project span; zero for constants.
    pub correlation: f64,
    pub criticality: f64,
}

/// Quantiles and inclusive bin edges are elapsed project spans in tenths of a minute.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RiskReport {
    pub trials: u32,
    pub seed: u64,
    pub p10: i64,
    pub p50: i64,
    pub p80: i64,
    pub p90: i64,
    pub histogram: Vec<Bin>,
    pub tornado: Vec<Sensitivity>,
}

#[derive(Default)]
struct Statistics {
    mean: f64,
    variance_sum: f64,
    covariance_sum: f64,
    critical: u32,
}

pub fn monte_carlo(project: &Project, estimates: &[Estimate], trials: u32, seed: u64) -> Result<RiskReport> {
    if estimates.is_empty()
        || estimates.len() > project.tasks.len()
        || !(1..=100_000).contains(&trials)
        || (project.tasks.len() + project.assignments.len() + project.resources.len() + project.calendars.len())
            .saturating_mul(trials as usize)
            > 5_000_000
    {
        return Err(Error::Invalid("invalid or excessive simulation size"));
    }
    let mut sample = project.clone();
    let base = schedule(project);
    let mut seen = BTreeSet::new();
    let mut inputs = Vec::new();
    for e in estimates {
        let uid = TaskUid::new(e.uid);
        let task = base.scheduled(uid).ok_or(Error::Invalid("unscheduled risk task"))?;
        if !seen.insert(uid)
            || task.role != TaskRole::Leaf
            || task.manual
            || !project
                .tasks
                .get(uid)
                .is_some_and(|t| progress::facts(t).state == ProgressState::NotStarted)
            || e.optimistic < 0
            || e.optimistic > e.likely
            || e.likely > e.pessimistic
            || e.pessimistic > Duration::MAX_TENTHS
        {
            return Err(Error::Invalid(
                "expected unique unstarted automatic leaves and ordered PERT estimates",
            ));
        }
        let width = (e.pessimistic - e.optimistic) as f64;
        let mode = (e.likely - e.optimistic) as f64 / width.max(1.0);
        let beta =
            Beta::new(1.0 + 4.0 * mode, 5.0 - 4.0 * mode).map_err(|_| Error::Invalid("invalid beta distribution"))?;
        inputs.push((uid, e.optimistic, width, beta, Statistics::default()));
    }
    inputs.sort_by_key(|i| i.0);
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut spans = Vec::with_capacity(trials as usize);
    let mut total = Statistics::default();
    for n in 1..=trials {
        for (uid, min, width, beta, _) in &inputs {
            let task = sample.tasks.get_mut(*uid).ok_or(Error::Invalid("missing risk task"))?;
            let value = min + (width * beta.sample(&mut rng)).round() as i64;
            task.duration = Duration::new(
                Minutes::from_tenths(value),
                task.duration.unit(),
                task.duration.basis(),
                false,
            )
            .map_err(|_| Error::Invalid("invalid sampled duration"))?;
        }
        let result = schedule(&sample);
        if result.diagnostics.iter().any(|d| d.severity() == Severity::Error) {
            return Err(Error::Invalid("trial has scheduling errors"));
        }
        let span = result.project_start.minutes_until(result.project_finish).tenths();
        spans.push(span);
        let y = span as f64;
        let dy = y - total.mean;
        total.mean += dy / f64::from(n);
        total.variance_sum += dy * (y - total.mean);
        for (uid, _, _, _, stats) in &mut inputs {
            let scheduled = result.scheduled(*uid).ok_or(Error::Invalid("excluded trial task"))?;
            stats.critical += u32::from(scheduled.critical);
            let x = sample
                .tasks
                .get(*uid)
                .ok_or(Error::Invalid("missing risk task"))?
                .duration
                .minutes()
                .tenths() as f64;
            let dx = x - stats.mean;
            stats.mean += dx / f64::from(n);
            stats.variance_sum += dx * (x - stats.mean);
            stats.covariance_sum += dx * (y - total.mean);
        }
    }
    let mut tornado: Vec<_> = inputs
        .into_iter()
        .map(|(uid, _, _, _, stats)| {
            let scale = (stats.variance_sum * total.variance_sum).sqrt();
            Sensitivity {
                uid: uid.get(),
                correlation: if scale > 0.0 {
                    (stats.covariance_sum / scale).clamp(-1.0, 1.0)
                } else {
                    0.0
                },
                criticality: f64::from(stats.critical) / f64::from(trials),
            }
        })
        .collect();
    tornado.sort_by(|a, b| b.correlation.abs().total_cmp(&a.correlation.abs()));
    spans.sort_unstable();
    // Nearest-rank quantiles; trials is nonzero and each trial adds exactly one span.
    let rank = |p: usize| spans[(p * spans.len()).div_ceil(100) - 1];
    let (low, high) = (spans[0], rank(100));
    let width = (high - low) / 20 + 1;
    let histogram = (low..=high)
        .step_by(width as usize)
        .map(|from| {
            let through = (from + width - 1).min(high);
            let count = spans.partition_point(|&v| v <= through) - spans.partition_point(|&v| v < from);
            Bin {
                from,
                through,
                count: count as u32,
            }
        })
        .collect();
    Ok(RiskReport {
        trials,
        seed,
        p10: rank(10),
        p50: rank(50),
        p80: rank(80),
        p90: rank(90),
        histogram,
        tornado,
    })
}
