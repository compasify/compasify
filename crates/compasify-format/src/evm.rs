//! Time-phased performance measurement. Each posting is an increment in the same
//! currency's minor units. EV is budgeted cost of work performed, not cost spent.
pub use crate::core::round_div;
use crate::{
    Error, Result,
    core::{
        BaselineNumber, CalendarSet, Moment, Project, TaskRole, TimeBasis, TimeOfDay, schedule,
        schedule::measure_calendar_in,
    },
};
pub use chrono::{Datelike, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Posting {
    pub date: NaiveDate,
    pub planned: i64,
    pub earned: i64,
    pub actual: i64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Point {
    pub date: NaiveDate,
    pub pv: i64,
    pub ev: Option<i64>,
    pub ac: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EarnedValue {
    pub status: NaiveDate,
    pub bac: i64,
    pub pv: i64,
    pub ev: i64,
    pub ac: i64,
    pub sv: i64,
    pub cv: i64,
    pub spi: Option<f64>,
    pub cpi: Option<f64>,
    pub eac: Option<i64>,
    pub etc: Option<i64>,
    pub vac: Option<i64>,
    pub tcpi_bac: Option<f64>,
    pub curve: Vec<Point>,
}

fn add(a: i64, b: i64) -> Result<i64> {
    a.checked_add(b).ok_or(Error::Invalid("cost overflow"))
}

fn ratio(a: i64, b: i64) -> Option<f64> {
    (b > 0).then_some(a as f64 / b as f64)
}

/// A dated work-package measurement, not a cumulative snapshot. Physical progress
/// is an increment in basis points (10_000 = the entire package); costs are cents.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Measurement {
    pub uid: u32,
    pub date: NaiveDate,
    pub earned_bps: u16,
    pub actual: i64,
}

/// Pro-rate leaf budgets over baseline working time, credit milestones on finish,
/// and earn against measured physical progress. Round cumulative amounts so the
/// last day absorbs any rounding remainder. No summary budgets are double counted.
pub fn from_baseline(
    project: &Project,
    baseline: u8,
    measurements: &[Measurement],
    status: NaiveDate,
) -> Result<EarnedValue> {
    let number = BaselineNumber::new(baseline).map_err(|_| Error::Invalid("invalid baseline number"))?;
    let plan = schedule(project);
    let (calendars, _) = CalendarSet::compile(project);
    let mut budgets = BTreeMap::new();
    let mut planned = BTreeMap::new();
    let mut periods = 0;
    for task in project.tasks.iter().filter(|t| t.active && !t.is_null) {
        let row = plan
            .scheduled(task.uid())
            .ok_or(Error::Invalid("unscheduled work package"))?;
        if row.role == TaskRole::Summary {
            continue;
        }
        let base = task
            .baselines
            .get(&number)
            .ok_or(Error::Invalid("missing leaf baseline"))?;
        let budget = base.cost.ok_or(Error::Invalid("missing leaf budget"))?.get();
        if budget < 0 {
            return Err(Error::Invalid("negative leaf budget"));
        }
        budgets.insert(task.uid().get(), (budget, 0_i64));
        if budget == 0 {
            continue;
        }
        let (Some(start), Some(finish)) = (base.start, base.finish) else {
            return Err(Error::Invalid("missing baseline dates"));
        };
        if finish < start {
            return Err(Error::Invalid("reversed baseline dates"));
        }
        if start == finish || task.milestone {
            let day = planned.entry(finish.day().to_naive()).or_default();
            *day = add(*day, budget)?;
            continue;
        }
        let elapsed = base.duration.as_ref().unwrap_or(&task.duration).basis() == TimeBasis::Elapsed;
        let calendar = measure_calendar_in(project, &calendars, task).and_then(|id| calendars.get(id).ok());
        let span = |end| -> Result<i64> {
            if elapsed {
                return Ok(start.minutes_until(end).tenths());
            }
            calendar
                .and_then(|c| c.working_between(start, end).ok())
                .map(|m| m.tenths())
                .ok_or(Error::Invalid("invalid baseline calendar"))
        };
        let total = span(finish)?;
        if total <= 0 {
            return Err(Error::Invalid("no baseline working time"));
        }
        let mut cursor = start;
        let mut allocated = 0;
        while cursor < finish {
            periods += 1;
            if periods > 2_000_000 {
                return Err(Error::Invalid("baseline too large"));
            }
            let end = if cursor.day() == finish.day() {
                finish
            } else {
                cursor
                    .day()
                    .checked_add_days(1)
                    .and_then(|day| Moment::at(day, TimeOfDay::MIDNIGHT))
                    .map_err(|_| Error::Invalid("invalid baseline day"))?
            };
            let cumulative = prorate(budget, span(end)?, total)?;
            let day = planned.entry(cursor.day().to_naive()).or_default();
            *day = add(*day, cumulative - allocated)?;
            allocated = cumulative;
            cursor = end;
        }
    }
    let mut postings: Vec<_> = planned
        .into_iter()
        .map(|(date, planned)| Posting {
            date,
            planned,
            earned: 0,
            actual: 0,
        })
        .collect();
    let mut ordered = measurements.to_vec();
    ordered.sort_by_key(|m| m.date);
    for m in ordered {
        let (budget, progress) = budgets.get_mut(&m.uid).ok_or(Error::Invalid("unknown work package"))?;
        let next = *progress + i64::from(m.earned_bps);
        if next > 10_000 {
            return Err(Error::Invalid("work package exceeds 100%"));
        }
        let earned = prorate(*budget, next, 10_000)? - prorate(*budget, *progress, 10_000)?;
        postings.push(Posting {
            date: m.date,
            planned: 0,
            earned,
            actual: m.actual,
        });
        *progress = next;
    }
    earned_value(&postings, status)
}

fn prorate(budget: i64, numerator: i64, denominator: i64) -> Result<i64> {
    round_div(i128::from(budget) * i128::from(numerator), i128::from(denominator))
        .ok_or(Error::Invalid("cost overflow"))
}

/// Supply the complete performance measurement baseline, including future PV.
/// Forecast assumes current CPI persists. Undefined indices stay absent.
pub fn earned_value(postings: &[Posting], status: NaiveDate) -> Result<EarnedValue> {
    let mut days = BTreeMap::from([(status, (0, 0, 0))]);
    for p in postings {
        if p.date > status && (p.earned != 0 || p.actual != 0) {
            return Err(Error::Invalid("earned value or actual cost after status date"));
        }
        let day = days.entry(p.date).or_default();
        day.0 = add(day.0, p.planned)?;
        day.1 = add(day.1, p.earned)?;
        day.2 = add(day.2, p.actual)?;
    }
    let (mut bac, mut pv, mut ev, mut ac) = (0, 0, 0, 0);
    let mut curve = Vec::with_capacity(days.len());
    for (date, (planned, earned, actual)) in days {
        bac = add(bac, planned)?;
        ev = add(ev, earned)?;
        ac = add(ac, actual)?;
        if bac < 0 || ev < 0 || ac < 0 {
            return Err(Error::Invalid("negative cumulative cost"));
        }
        if date <= status {
            pv = bac;
        }
        curve.push(Point {
            date,
            pv: bac,
            ev: (date <= status).then_some(ev),
            ac: (date <= status).then_some(ac),
        });
    }
    if bac == 0 || curve.iter().any(|p| p.ev.is_some_and(|v| v > bac)) {
        return Err(Error::Invalid("missing or exceeded performance measurement baseline"));
    }
    let cpi = ratio(ev, ac);
    let eac = if ev == bac {
        Some(ac)
    } else if ev > 0 && ac > 0 {
        Some(
            crate::core::round_div(i128::from(bac) * i128::from(ac), i128::from(ev))
                .ok_or(Error::Invalid("forecast overflow"))?,
        )
    } else {
        None
    };
    Ok(EarnedValue {
        status,
        bac,
        pv,
        ev,
        ac,
        sv: ev - pv,
        cv: ev - ac,
        spi: ratio(ev, pv),
        cpi,
        eac,
        etc: eac.map(|v| v - ac),
        vac: eac.map(|v| bac - v),
        tcpi_bac: ratio(bac - ev, bac - ac),
        curve,
    })
}
