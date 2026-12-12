use crate::{Change, Project, Scheduled, TaskUid, changes, schedule};
use plannercraft_core::{
    AssignmentRole, AssignmentSchedule, CalendarSet, CompiledCalendar, Constraint, Diagnostic, DurationUnit,
    EffectiveCalendar, LevelingDelay, Minutes, Moment, Overload, Priority, ResourceUid, ScheduleAnchor, TaskRole,
    Units,
};
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

/// Bound repeated CPM calculations even for an infeasible resource network.
const MAX_TRIALS: usize = 128;
const MAX_WINDOWS: usize = 4096;

#[derive(Default)]
struct Budget {
    trials: usize,
    windows: usize,
}

impl Budget {
    fn exhausted(&self) -> bool {
        self.trials >= MAX_TRIALS || self.windows >= MAX_WINDOWS
    }
}

#[derive(Debug, Serialize)]
pub struct LevelingReason {
    pub task: TaskUid,
    pub resource: ResourceUid,
    pub priority: u16,
    pub overload: Overload,
    pub blocked_by: TaskUid,
    pub not_before: Moment,
}

#[derive(Debug, Serialize)]
pub struct LevelingPreview {
    pub project: Project,
    pub schedule: Scheduled,
    pub changes: Vec<Change>,
    pub reasons: Vec<LevelingReason>,
    pub unresolved: Vec<ResourceUid>,
    pub limit_reached: bool,
}

/// Greedy whole-task leveling for forward schedules. The proposed document makes
/// each delay explicit in working minutes, preserving the original constraint.
/// Re-run CPM on every trial, including dependents, calendars and date constraints.
pub fn level_resources(project: &Project) -> Result<LevelingPreview, String> {
    if matches!(project.anchor, ScheduleAnchor::FromFinish(_)) {
        return Err("Resource leveling requires a forward schedule".into());
    }
    let original = schedule(project)?;
    let (calendars, _) = CalendarSet::compile(project);
    let mut project = project.clone();
    let mut current = original.clone();
    let mut budget = Budget::default();
    let mut reasons = Vec::new();
    while !budget.exhausted() {
        let Some((reason, next)) = try_delay(&mut project, &current, &calendars, &mut budget) else {
            break;
        };
        reasons.push(reason);
        current = next;
    }
    let unresolved: Vec<_> = current
        .resources
        .iter()
        .filter_map(|(&uid, load)| load.overallocated.then_some(uid))
        .collect();
    Ok(LevelingPreview {
        project,
        changes: changes(&original, &current),
        schedule: current,
        reasons,
        limit_reached: (budget.exhausted() || original.resources.values().any(|load| load.truncated))
            && !unresolved.is_empty(),
        unresolved,
    })
}

fn working(calendars: &CalendarSet, calendar: EffectiveCalendar, at: Moment) -> bool {
    let works = |uid| calendars.get(uid).and_then(|c| c.is_working(at)).unwrap_or(false);
    match calendar {
        EffectiveCalendar::Elapsed => true,
        EffectiveCalendar::Project(uid) | EffectiveCalendar::Task(uid) | EffectiveCalendar::Resource(uid) => works(uid),
        EffectiveCalendar::Intersection { task, resource } => works(task) && works(resource),
    }
}

// R-173: a multi-resource task uses the union of its effective work calendars.
fn placement(calendars: &CalendarSet, current: &Scheduled, task: TaskUid) -> Option<CompiledCalendar> {
    let scales: BTreeSet<_> = current
        .assignments
        .values()
        .filter(|a| a.task == task && a.role == AssignmentRole::Work)
        .map(|a| a.calendar)
        .collect();
    let mut combined: Option<CompiledCalendar> = None;
    for scale in scales {
        let calendar = match scale {
            EffectiveCalendar::Elapsed => return None,
            EffectiveCalendar::Task(uid) | EffectiveCalendar::Project(uid) | EffectiveCalendar::Resource(uid) => {
                calendars.get(uid).ok()?.clone()
            }
            EffectiveCalendar::Intersection { task, resource } => calendars
                .get(task)
                .ok()?
                .intersect(calendars.get(resource).ok()?)
                .ok()?,
        };
        combined = Some(match combined {
            None => calendar,
            Some(previous) => previous.union(&calendar).ok()?,
        });
    }
    combined
}

// R-178: delay is relative to the network's start-side bound, before SNET and
// finish-side links. The first positive delay exposes that bound as early.start.
fn delayed(
    project: &mut Project,
    current: &Scheduled,
    calendars: &CalendarSet,
    reason: &LevelingReason,
    budget: &mut Budget,
) -> Option<Scheduled> {
    let task = reason.task;
    let calendar = placement(calendars, current, task)?;
    let mut origin = current.scheduled(task)?.early.start;
    let previous = project.tasks.get(task)?.leveling_delay;
    for _ in 0..2 {
        if budget.trials >= MAX_TRIALS {
            break;
        }
        let minutes = calendar.working_between(origin, reason.not_before).ok()?;
        if minutes <= previous.map_or(Minutes::ZERO, |d| d.minutes) {
            break;
        }
        let delay = LevelingDelay::new(minutes, DurationUnit::Minute, false)?;
        project.tasks.get_mut(task)?.leveling_delay = Some(delay);
        budget.trials += 1;
        let trial = schedule(project);
        project.tasks.get_mut(task)?.leveling_delay = previous;
        let next = trial.ok()?;
        let dates = next.scheduled(task)?;
        if dates.early.start != origin {
            origin = dates.early.start;
            continue;
        }
        if dates.start >= reason.not_before
            && !dates.degraded
            && next.scheduled(reason.blocked_by)?.start == current.scheduled(reason.blocked_by)?.start
            && improves(current, &next, reason.resource, reason.overload)
        {
            project.tasks.get_mut(task)?.leveling_delay = Some(delay);
            return Some(next);
        }
        break;
    }
    None
}

fn try_delay(
    project: &mut Project,
    current: &Scheduled,
    calendars: &CalendarSet,
    budget: &mut Budget,
) -> Option<(LevelingReason, Scheduled)> {
    let mut assignments: BTreeMap<ResourceUid, Vec<&AssignmentSchedule>> = BTreeMap::new();
    for assignment in current.assignments.values() {
        if let Some(resource) = assignment.resource
            && assignment.effective_units != Units::ZERO
            && current.resources.get(&resource).is_some_and(|load| load.overallocated)
        {
            assignments.entry(resource).or_default().push(assignment);
        }
    }
    // Each resource's windows are already ordered; keep only its next window in memory.
    let mut conflicts: BinaryHeap<_> = current
        .resources
        .iter()
        .filter_map(|(&uid, load)| load.overloads.first().map(|o| Reverse((o.from, uid, 0usize))))
        .collect();
    let mut attempted = BTreeSet::new();
    while let Some(Reverse((from, resource, index))) = conflicts.pop() {
        if budget.exhausted() {
            return None;
        }
        budget.windows += 1;
        let windows = &current.resources.get(&resource)?.overloads;
        let overload = *windows.get(index)?;
        if let Some(next) = windows.get(index + 1) {
            conflicts.push(Reverse((next.from, resource, index + 1)));
        }
        let Some(group) = assignments.get(&resource) else {
            continue;
        };
        let active: Vec<_> = group
            .iter()
            .copied()
            .filter(|a| a.span.start <= from && from < a.span.finish && working(calendars, a.calendar, from))
            .collect();
        // Lowest priority yields first; prefer more float, then preserve the lower UID.
        let mut movable: Vec<_> = active
            .iter()
            .filter_map(|a| {
                let task = project.tasks.get(a.task)?;
                let dates = current.scheduled(a.task)?;
                (a.role == AssignmentRole::Work
                    && a.calendar != EffectiveCalendar::Elapsed
                    && dates.role == TaskRole::Leaf
                    && !dates.manual
                    && !dates.degraded
                    && dates.progress.is_none()
                    && task.priority.get() < Priority::MAX
                    && task.leveling_delay.is_none_or(|delay| !delay.elapsed)
                    && matches!(
                        task.constraint,
                        Constraint::AsSoonAsPossible | Constraint::StartNoEarlierThan { .. }
                    ))
                .then_some((task.priority.get(), Reverse(dates.total_slack), Reverse(a.task)))
            })
            .collect();
        movable.sort_unstable();
        movable.dedup();
        for (priority, _, Reverse(task)) in movable {
            let Some((not_before, blocked_by)) = active
                .iter()
                .filter(|a| a.task != task)
                .map(|a| (a.span.finish, a.task))
                .min()
            else {
                continue;
            };
            if budget.trials >= MAX_TRIALS {
                return None;
            }
            if !attempted.insert((resource, task, blocked_by, not_before)) {
                continue;
            }
            let reason = LevelingReason {
                task,
                resource,
                priority,
                overload,
                blocked_by,
                not_before,
            };
            if let Some(next) = delayed(project, current, calendars, &reason, budget) {
                return Some((reason, next));
            }
        }
    }
    None
}

fn improves(before: &Scheduled, after: &Scheduled, resource: ResourceUid, overload: Overload) -> bool {
    // Compare the full prefix, not just the first overload. An earlier pinned
    // conflict may remain, but no resource can gain an earlier or larger one.
    for (uid, load) in &after.resources {
        let Some(old) = before.resources.get(uid) else {
            return false;
        };
        if load.truncated || old.truncated {
            return false;
        }
        for new in load.overloads.iter().take_while(|o| o.from <= overload.from) {
            let index = old.overloads.partition_point(|o| o.to <= new.from);
            let Some(prior) = old.overloads.get(index) else {
                return false;
            };
            if prior.from > new.from
                || new.peak > prior.peak
                || new.to > prior.to
                || (*uid == resource && new.to > overload.from && new.peak >= overload.peak)
            {
                return false;
            }
        }
    }
    !after.diagnostics.iter().any(|d| {
        matches!(
            d,
            Diagnostic::ConstraintOverride { .. }
                | Diagnostic::ConstraintNotHonored { .. }
                | Diagnostic::LinkManualNotHonored { .. }
                | Diagnostic::TaskDeadlineMissed { .. }
        ) && !before.diagnostics.contains(d)
    })
}
