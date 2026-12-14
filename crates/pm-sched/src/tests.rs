use crate::{capture_baseline, explain_date, level_resources, schedule, schedule_json, what_if};
use plannercraft_core::calendar::model::{CalendarException, DaySetting, Recurrence};
use plannercraft_core::*;

const A: TaskUid = TaskUid::new(10);
const B: TaskUid = TaskUid::new(20);
const R: ResourceUid = ResourceUid::new(3);

fn at(date: &str) -> Moment {
    date.parse().unwrap()
}

fn project() -> Project {
    let start = at("2026-10-16T08:00");
    let mut p = Project::new(ProjectInit {
        name: "Schedule".into(),
        anchor: ScheduleAnchor::FromStart(start),
        current_date: start,
        calendar_names: Default::default(),
    });
    for id in [A, B] {
        p.tasks.push(Task::new(id, id.to_string(), &p.options)).unwrap();
    }
    p
}

fn assigned() -> Project {
    let mut p = project();
    p.resources.push(Resource::new(R, "Owner".into())).unwrap();
    for id in [A, B] {
        let mut assignment = Assignment::new(AssignmentUid::new(id.get()), id, Some(R));
        assignment.work = Work::from_whole_minutes(480).unwrap();
        p.assignments.push(assignment).unwrap();
    }
    p
}

#[test]
fn json_calendar_exception_and_fractional_lag_explain_a_weekend_move() {
    let mut p = project();
    p.calendars
        .get_mut(p.calendar)
        .unwrap()
        .add_exception(CalendarException {
            name: "Closure".into(),
            period: DayRange::new("2026-10-19".parse().unwrap(), "2026-10-20".parse().unwrap()).unwrap(),
            setting: DaySetting::NonWorking,
            recurrence: Recurrence::Daily { every: 1 },
            occurrences: Some(2),
        })
        .unwrap();
    let mut link = Link::finish_to_start(A);
    link.lag = Lag::new(
        TimeBasis::Working,
        LagValue::Time {
            minutes: Minutes::from_tenths(1),
            unit: DurationUnit::Minute,
        },
    )
    .unwrap();
    p.tasks.get_mut(B).unwrap().predecessors.push(link);
    let output = schedule_json(&serde_json::to_string(&p).unwrap()).unwrap();
    let data: serde_json::Value = serde_json::from_str(&output).unwrap();
    assert_eq!(data["tasks"]["20"]["start"], "2026-10-21T08:00:06");
    let explanation = explain_date(&p, B).unwrap();
    assert_eq!(explanation.chain[0].uid, A);
    assert_eq!(explanation.date, at("2026-10-21T08:00:06"));
}

#[test]
fn summary_gate_pushes_children_and_rolls_up_their_dates() {
    let mut p = project();
    let summary = p.tasks.get_mut(B).unwrap();
    summary.predecessors.push(Link::finish_to_start(A));
    let id = TaskUid::new(30);
    let mut child = Task::new(id, "Child".into(), &p.options);
    child.outline_level = OutlineLevel::new(2).unwrap();
    p.tasks.push(child).unwrap();
    let result = schedule(&p).unwrap();
    let dates = result.scheduled(id).unwrap();
    assert_eq!(dates.start, at("2026-10-19T08:00"));
    assert_eq!(result.scheduled(B).unwrap().role, TaskRole::Summary);
    assert_eq!(result.scheduled(B).unwrap().finish, dates.finish);
    assert_eq!(explain_date(&p, id).unwrap().chain[0].uid, B);
}

#[test]
fn signed_lead_applies_to_the_correct_endpoints_for_all_link_types() {
    for (kind, expected) in [
        (LinkType::FinishToStart, "2026-10-16T14:30"),
        (LinkType::StartToStart, "2026-10-16T10:30"),
        (LinkType::FinishToFinish, "2026-10-16T13:30"),
        (LinkType::StartToFinish, "2026-10-16T09:30"),
    ] {
        let mut p = project();
        p.calendar = CalendarUid::new(2);
        let a = p.tasks.get_mut(A).unwrap();
        a.constraint = Constraint::MustStartOn {
            date: at("2026-10-16T11:00"),
        };
        a.duration = Duration::new(Minutes::new(240), DurationUnit::Hour, TimeBasis::Working, false).unwrap();
        let b = p.tasks.get_mut(B).unwrap();
        b.duration = Duration::new(Minutes::new(60), DurationUnit::Hour, TimeBasis::Working, false).unwrap();
        b.predecessors.push(Link {
            predecessor: A,
            kind,
            lag: Lag::new(
                TimeBasis::Working,
                LagValue::Time {
                    minutes: Minutes::new(-30),
                    unit: DurationUnit::Minute,
                },
            )
            .unwrap(),
        });
        let output = schedule_json(&serde_json::to_string(&p).unwrap()).unwrap();
        let data: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert_eq!(data["tasks"]["20"]["start"], expected, "{kind:?}");
    }
}

#[test]
fn model_and_network_errors_are_not_committable_scenarios() {
    let original = project();
    let mut p = original.clone();
    p.tasks.get_mut(A).unwrap().predecessors.push(Link::finish_to_start(B));
    p.tasks.get_mut(B).unwrap().predecessors.push(Link::finish_to_start(A));
    assert!(what_if(&original, &p).unwrap_err().contains("link.cycle"));
    let repair = what_if(&p, &original).unwrap();
    assert!(repair.base_error.unwrap().contains("link.cycle"));
    assert!(repair.changes.is_empty());
    assert_eq!(repair.schedule, schedule(&original).unwrap());
    assert!(
        serde_json::to_value(what_if(&original, &original).unwrap())
            .unwrap()
            .get("base_error")
            .is_none()
    );
    p.tasks.remove(B);
    assert!(schedule(&p).is_err());
    assert!(explain_date(&original, TaskUid::new(99)).is_err());
}

#[test]
fn backward_scenario_uses_the_finish_anchor_and_keeps_input_immutable() {
    let mut p = project();
    let finish = at("2026-10-26T17:00");
    p.anchor = ScheduleAnchor::FromFinish(finish);
    for uid in [A, B] {
        p.tasks.get_mut(uid).unwrap().constraint = Constraint::AsLateAsPossible;
    }
    let mut candidate = p.clone();
    candidate
        .tasks
        .get_mut(B)
        .unwrap()
        .predecessors
        .push(Link::finish_to_start(A));
    let preview = what_if(&p, &candidate).unwrap();
    assert_eq!(preview.schedule.scheduled(B).unwrap().finish, finish);
    assert_eq!(preview.schedule.scheduled(A).unwrap().start, at("2026-10-23T08:00"));
    assert!(preview.changes.iter().any(|c| c.task == A));
    assert_eq!(schedule(&p).unwrap().scheduled(A).unwrap().finish, finish);
    assert!(level_resources(&p).is_err());
}

#[test]
fn split_progress_and_all_eleven_baselines_survive_document_round_trip() {
    let mut p = project();
    let progress = &mut p.tasks.get_mut(A).unwrap().progress;
    progress.actual_start = Some(p.current_date);
    progress.actual_duration = Minutes::new(120);
    progress.resume = Some(at("2026-10-20T08:00"));
    let result = schedule(&p).unwrap();
    let split = result.scheduled(A).unwrap().progress.unwrap();
    assert_eq!(split.stop, at("2026-10-16T10:00"));
    assert_eq!(split.resume, at("2026-10-20T08:00"));
    for number in 0..=10 {
        p = capture_baseline(&p, number, false).unwrap();
    }
    assert!(capture_baseline(&p, 11, false).is_err());
    assert!(capture_baseline(&p, 0, false).is_err());
    let restored: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    assert_eq!(restored.tasks.get(A).unwrap().baselines.len(), 11);
    assert_eq!(schedule(&restored).unwrap().scheduled(A), result.scheduled(A));
}

#[test]
fn leveling_moves_lower_priority_work_and_recalculates_dependents() {
    let mut p = assigned();
    p.tasks.get_mut(A).unwrap().priority = Priority::new(100).unwrap();
    let downstream = TaskUid::new(30);
    let mut successor = Task::new(downstream, "Review".into(), &p.options);
    successor.predecessors.push(Link::finish_to_start(A));
    p.tasks.push(successor).unwrap();
    let original = p.clone();
    let preview = level_resources(&p).unwrap();
    assert_eq!(p, original);
    assert_eq!(preview.reasons.len(), 1);
    assert_eq!(preview.reasons[0].task, A);
    assert_eq!(preview.reasons[0].blocked_by, B);
    let moved = preview.project.tasks.get(A).unwrap();
    assert_eq!(moved.constraint, Constraint::AsSoonAsPossible);
    let delay = moved.leveling_delay.unwrap();
    assert!(!delay.elapsed);
    assert_eq!(delay.minutes, Minutes::new(480));
    assert_eq!(
        preview.schedule.scheduled(A).unwrap().early.start,
        original.current_date
    );
    assert!(
        explain_date(&preview.project, A)
            .unwrap()
            .steps
            .iter()
            .any(|step| matches!(step, plannercraft_core::schedule::explain::Step::LevelingDelay { .. }))
    );
    assert!(preview.unresolved.is_empty());
    assert_eq!(
        preview.schedule.scheduled(downstream).unwrap().start,
        at("2026-10-20T08:00")
    );
    assert_eq!(preview.schedule, schedule(&preview.project).unwrap());
    let data = serde_json::to_value(&preview).unwrap();
    assert_eq!(data["schedule"]["assignments"]["10"]["calendar"]["kind"], "project");
    assert_eq!(data["schedule"]["resources"]["3"]["overallocated"], false);
}

fn add_assigned(p: &mut Project, uid: TaskUid, resource: ResourceUid, constraint: Constraint) {
    let mut task = Task::new(uid, uid.to_string(), &p.options);
    task.constraint = constraint;
    p.tasks.push(task).unwrap();
    let mut assignment = Assignment::new(AssignmentUid::new(uid.get()), uid, Some(resource));
    assignment.work = Work::from_whole_minutes(480).unwrap();
    p.assignments.push(assignment).unwrap();
}

#[test]
fn pinned_friday_does_not_hide_a_levelable_monday_on_the_same_resource() {
    let mut p = assigned();
    for uid in [A, B] {
        p.tasks.get_mut(uid).unwrap().constraint = Constraint::MustStartOn { date: p.current_date };
    }
    let monday = at("2026-10-19T08:00");
    let fixed = TaskUid::new(30);
    let movable = TaskUid::new(40);
    let bound = Constraint::StartNoEarlierThan { date: monday };
    add_assigned(&mut p, fixed, R, Constraint::MustStartOn { date: monday });
    add_assigned(&mut p, movable, R, bound);
    let preview = level_resources(&p).unwrap();
    assert_eq!(preview.unresolved, vec![R]);
    assert!(!preview.limit_reached);
    assert_eq!(preview.reasons.len(), 1);
    assert_eq!(preview.reasons[0].task, movable);
    let task = preview.project.tasks.get(movable).unwrap();
    assert_eq!(task.constraint, bound);
    assert_eq!(task.leveling_delay.unwrap().minutes, Minutes::new(960));
    assert_eq!(
        preview.schedule.scheduled(movable).unwrap().start,
        at("2026-10-20T08:00")
    );
    assert!(preview.schedule.resources[&R].overloads.iter().all(|o| o.to < monday));
}

#[test]
fn retargeting_a_working_delay_keeps_the_constraint_and_follows_a_new_anchor() {
    let mut p = assigned();
    p.tasks.get_mut(A).unwrap().leveling_delay = LevelingDelay::new(Minutes::new(480), DurationUnit::Day, false);
    p.tasks.get_mut(B).unwrap().constraint = Constraint::MustStartOn {
        date: at("2026-10-19T08:00"),
    };
    let preview = level_resources(&p).unwrap();
    assert!(preview.unresolved.is_empty());
    let task = preview.project.tasks.get(A).unwrap();
    assert_eq!(task.constraint, Constraint::AsSoonAsPossible);
    assert_eq!(task.leveling_delay.unwrap().minutes, Minutes::new(960));
    let mut shifted = preview.project;
    shifted.anchor = ScheduleAnchor::FromStart(at("2026-10-19T08:00"));
    assert_eq!(
        schedule(&shifted).unwrap().scheduled(A).unwrap().start,
        at("2026-10-21T08:00")
    );
}

#[test]
fn leveling_cannot_create_an_earlier_conflict_on_another_resource_via_a_lead() {
    let mut p = assigned();
    let other = ResourceUid::new(4);
    p.resources.push(Resource::new(other, "Other".into())).unwrap();
    let tuesday = at("2026-10-20T08:00");
    p.tasks.get_mut(A).unwrap().constraint = Constraint::StartNoEarlierThan { date: tuesday };
    p.tasks.get_mut(B).unwrap().constraint = Constraint::MustStartOn { date: tuesday };
    let dependent = TaskUid::new(30);
    add_assigned(&mut p, dependent, other, Constraint::AsSoonAsPossible);
    add_assigned(
        &mut p,
        TaskUid::new(40),
        other,
        Constraint::MustStartOn {
            date: at("2026-10-19T08:00"),
        },
    );
    p.tasks.get_mut(dependent).unwrap().predecessors.push(Link {
        predecessor: A,
        kind: LinkType::StartToStart,
        lag: Lag::new(
            TimeBasis::Working,
            LagValue::Time {
                minutes: Minutes::new(-960),
                unit: DurationUnit::Day,
            },
        )
        .unwrap(),
    });
    let mut trial = p.clone();
    trial.tasks.get_mut(A).unwrap().leveling_delay =
        LevelingDelay::new(Minutes::new(1440), DurationUnit::Minute, false);
    let worse = schedule(&trial).unwrap();
    assert!(!worse.resources[&R].overallocated);
    assert!(worse.resources[&other].overloads[0].from < tuesday);
    let preview = level_resources(&p).unwrap();
    assert_eq!(preview.project, p);
    assert!(preview.reasons.is_empty());
    assert_eq!(preview.unresolved, vec![R]);
}

#[test]
fn delay_cannot_push_a_successor_past_its_deadline() {
    let mut p = assigned();
    p.tasks.get_mut(B).unwrap().priority = Priority::new(1000).unwrap();
    let mut successor = Task::new(TaskUid::new(30), "Review".into(), &p.options);
    successor.predecessors.push(Link::finish_to_start(A));
    successor.deadline = Some(at("2026-10-19T17:00"));
    p.tasks.push(successor).unwrap();
    let preview = level_resources(&p).unwrap();
    assert_eq!(preview.project, p);
    assert_eq!(preview.unresolved, vec![R]);
}

#[test]
fn baseline_audit_reports_only_discarded_slot_keys() {
    let mut p = capture_baseline(&project(), 0, false).unwrap();
    for key in ["Baseline#0/Cost", "Baseline#1/Cost"] {
        p.tasks.get_mut(A).unwrap().extras.0.push(ExtraEntry {
            origin: "mspdi".into(),
            key: key.into(),
            payload: "42".into(),
        });
    }
    let audit = crate::capture_baseline_audited(&p, 0, true).unwrap();
    assert_eq!(
        audit.dropped_extras,
        vec![(Subject::Task(A), vec!["Baseline#0/Cost".to_string()])]
    );
    assert_eq!(audit.project.tasks.get(A).unwrap().extras.0[0].key, "Baseline#1/Cost");
    assert_eq!(audit.project, capture_baseline(&p, 0, true).unwrap());
}

#[test]
fn negative_delays_are_rejected_even_when_deserialized() {
    let p = assigned();
    for collection in ["tasks", "assignments"] {
        let mut doc = serde_json::to_value(&p).unwrap();
        doc[collection][0]["leveling_delay"] = serde_json::json!({"minutes":-1,"unit":"minute","elapsed":false});
        assert!(schedule_json(&doc.to_string()).is_err());
    }
}

#[test]
fn pinned_conflicts_remain_visible_and_resource_calendars_intersect() {
    let mut p = assigned();
    p.resources.get_mut(R).unwrap().calendar = Some(p.calendar);
    for uid in [A, B] {
        let task = p.tasks.get_mut(uid).unwrap();
        task.calendar = Some(CalendarUid::new(2));
        task.constraint = Constraint::MustStartOn { date: p.current_date };
    }
    let preview = level_resources(&p).unwrap();
    assert_eq!(preview.unresolved, vec![R]);
    assert!(preview.changes.is_empty());
    assert_eq!(preview.schedule.scheduled(A).unwrap().finish, at("2026-10-16T17:00"));
    let data = serde_json::to_value(&preview).unwrap();
    assert_eq!(
        data["schedule"]["assignments"]["10"]["calendar"]["kind"],
        "intersection"
    );
}

#[test]
fn imported_precedence_uses_signed_working_days_in_the_preview_document() {
    let mut p = project();
    let mut link = Link::finish_to_start(A);
    link.lag = crate::working_day_lag(2).unwrap();
    p.tasks.get_mut(B).unwrap().predecessors.push(link);
    let output = schedule_json(&serde_json::to_string(&p).unwrap()).unwrap();
    let data: serde_json::Value = serde_json::from_str(&output).unwrap();
    // A finishes on Friday; two working days of lag are Monday and Tuesday.
    assert_eq!(data["tasks"]["20"]["start"], "2026-10-21T08:00");
    p.tasks.get_mut(B).unwrap().predecessors[0].lag = crate::working_day_lag(-1).unwrap();
    assert_eq!(
        schedule(&p).unwrap().scheduled(B).unwrap().start,
        at("2026-10-16T08:00")
    );
    assert!(crate::working_day_lag(i32::MAX).is_err());
}
