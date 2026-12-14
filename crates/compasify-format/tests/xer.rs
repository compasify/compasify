use compasify_format::{XerWarning, core::*, read_xer, read_xer_with_warnings, write_xer};

fn now() -> Moment {
    "2026-03-02T08:00".parse().unwrap()
}

fn project() -> Project {
    Project::new(ProjectInit {
        name: "Delivery".into(),
        anchor: ScheduleAnchor::FromStart(now()),
        current_date: now(),
        calendar_names: Default::default(),
    })
}

fn outline() -> Project {
    let mut p = project();
    p.summary_task = Some(Task::new(TaskUid::PROJECT_SUMMARY, "Root".into(), &p.options));
    for (id, level, name, code) in [
        (1, 1, "Phase", "A"),
        (2, 2, "Build", "A.B"),
        (3, 3, "Pour", "A.B.1"),
        (4, 2, "Inspect", "A.2"),
        (5, 1, "Inactive", "Z"),
        (6, 1, "", ""),
    ] {
        let mut t = Task::new(TaskUid::new(id), name.into(), &p.options);
        t.outline_level = OutlineLevel::new(level).unwrap();
        t.wbs = Some(code.into());
        t.active = id != 5;
        t.is_null = id == 6;
        if id == 4 || id == 5 {
            t.predecessors.push(Link::finish_to_start(TaskUid::new(3)));
        }
        p.tasks.push(t).unwrap();
    }
    let resource = ResourceUid::new(20);
    p.resources.push(Resource::new(resource, "Site".into())).unwrap();
    for (id, task) in [(11, 0), (12, 1), (0, 3), (13, 5)] {
        p.assignments
            .push(Assignment::new(
                AssignmentUid::new(id),
                TaskUid::new(task),
                Some(resource),
            ))
            .unwrap();
    }
    p
}

#[test]
fn summary_and_non_activity_rows_never_leak_into_the_network() {
    let p = outline();
    let text = write_xer(&p).unwrap();
    assert!(text.contains("%R\t2\t1\t1\tN\tA\tPhase\r\n%R\t3\t1\t2\tN\tB\tBuild"));
    let restored = read_xer(text.as_bytes(), now()).unwrap();
    assert_eq!(restored.tasks.uids().map(TaskUid::get).collect::<Vec<_>>(), [3, 4]);
    let pour = restored.tasks.get(TaskUid::new(3)).unwrap();
    assert_eq!(pour.wbs.as_deref(), Some("A.B"));
    let inspect = restored.tasks.get(TaskUid::new(4)).unwrap();
    assert_eq!(inspect.wbs.as_deref(), Some("A"));
    assert_eq!(inspect.predecessors[0].predecessor, pour.uid());
    assert_eq!(restored.assignments.len(), 1);
    let assignment = restored.assignments.at(0).unwrap();
    assert_eq!(assignment.task, pour.uid());
    assert_eq!(assignment.resource, Some(ResourceUid::new(20)));
    assert_ne!(assignment.uid().get(), 0);
    assert_eq!(assignment.work, Work::ZERO);
    assert!(!pour.milestone);
    assert_eq!(pour.duration.minutes(), Minutes::new(480));
    assert_eq!(schedule(&restored).project_finish, schedule(&p).project_finish);
    assert!(write_xer(&restored).unwrap().contains("\tB\tBuild\r\n"));
}

#[test]
fn mspdi_outline_round_trip_does_not_inflate_the_activity_count() {
    let mut project = outline();
    project.assignments = Arena::new();
    project.tasks.remove(TaskUid::new(6));
    project.tasks.remove(TaskUid::new(5));
    let xml = compasify_format::write_mspdi(&project);
    let parsed = compasify_format::read_mspdi(&xml.xml, now()).unwrap().project;
    let xer = write_xer(&parsed).unwrap();
    let copy = read_xer(xer.as_bytes(), now()).unwrap();
    assert_eq!(copy.tasks.len(), 2);
    assert_eq!(schedule(&copy).project_finish, schedule(&parsed).project_finish);
}

#[test]
fn reserved_row_in_arena_and_inactive_subtrees_are_omitted() {
    let mut p = outline();
    p.tasks.insert(0, p.summary_task.take().unwrap()).unwrap();
    let mut child = Task::new(TaskUid::new(7), "Hidden".into(), &p.options);
    child.outline_level = OutlineLevel::new(2).unwrap();
    p.tasks.push(child).unwrap();
    let text = write_xer(&p).unwrap();
    assert!(!text.contains("Hidden"));
    assert_eq!(read_xer(text.as_bytes(), now()).unwrap().tasks.len(), 2);
}

#[test]
fn summary_dependencies_are_rejected_instead_of_silently_dropped() {
    let mut p = outline();
    p.tasks.get_mut(TaskUid::new(4)).unwrap().predecessors = vec![Link::finish_to_start(TaskUid::new(2))];
    assert!(write_xer(&p).unwrap_err().to_string().contains("summary"));
}

const HEADER: &str = "ERMHDR\t20.12\n%T\tPROJECT\n%F\tproj_id\tproj_short_name\tplan_start_date\tlast_recalc_date\n%R\t42\tSite\t2026-03-02 08:00\t2026-03-04 08:00\n";

#[test]
fn caller_limits_reject_excess_input_before_parsing_the_next_activity_or_resolving_links() {
    use compasify_format::{XerLimits, read_xer_with_limits};

    let limits = XerLimits {
        max_tasks: 1,
        max_calendars: 64,
        max_work: 8_000,
    };
    let one = format!("{HEADER}%T\tTASK\n%F\ttask_id\ttask_name\ttarget_drtn_hr_cnt\n%R\t1\tBuild\t8\n");
    let valid = format!("{one}%E");
    let doc = read_xer_with_limits(valid.as_bytes(), now(), limits).unwrap();
    assert_eq!(doc.project.tasks.len(), 1);
    let excess = format!("{one}%R\tbad-id\n%E");
    let error = read_xer_with_limits(excess.as_bytes(), now(), limits).unwrap_err();
    assert!(error.to_string().contains("activity limit"));

    let limits = XerLimits {
        max_work: doc.project.calendars.len() + 1,
        ..limits
    };
    let excess = format!("{one}%T\tTASKPRED\n%F\ttask_id\tpred_task_id\tpred_type\n%R\t1\t99\tPR_FS\n%E");
    let error = read_xer_with_limits(excess.as_bytes(), now(), limits).unwrap_err();
    assert!(error.to_string().contains("work limit"));
}

#[test]
fn validates_wbs_even_for_unused_nodes_and_wrong_table_order() {
    let prefix = format!(
        "{HEADER}%T\tTASK\n%F\ttask_id\ttask_name\twbs_id\ttarget_drtn_hr_cnt\n%R\t8\tOrder\t3\t8\n%T\tPROJWBS\n%F\twbs_id\tparent_wbs_id\twbs_short_name\tproj_node_flag\n%R\t1\t987\tSite\tY\n"
    );
    for nodes in [
        "%R\t2\t1\tA\tN\n",
        "%R\t3\t999\tB\tN\n",
        "%R\t3\t1\tB\tN\n%R\t9\t10\tX\tN\n%R\t10\t9\tY\tN\n",
    ] {
        assert!(read_xer(format!("{prefix}{nodes}%E").as_bytes(), now()).is_err());
    }
    let mut deep = prefix.clone();
    for id in 2..=66 {
        deep.push_str(&format!("%R\t{id}\t{}\tX\tN\n", id - 1));
    }
    deep.push_str("%E");
    assert!(read_xer(deep.as_bytes(), now()).is_err());
    let good = format!("{prefix}%R\t3\t2\tB\tN\n%R\t2\t1\tA\tN\n%E");
    let p = read_xer(good.as_bytes(), now()).unwrap();
    assert_eq!(p.tasks.at(0).unwrap().wbs.as_deref(), Some("A.B"));
}

#[test]
fn material_and_derived_activity_rows_are_skipped_without_dangling_edges() {
    let rows = concat!(
        "%T\tTASKRSRC\n%F\ttaskrsrc_id\ttask_id\trsrc_id\ttarget_qty\n%R\t10\t1\t8\tnot-hours\n%R\t11\t2\t7\t8\n%R\t12\t1\t7\t8\n",
        "%T\tTASKPRED\n%F\ttask_id\tpred_task_id\tpred_type\n%R\t1\t2\tPR_FS\n%R\t4\t1\tPR_FS\n",
        "%T\tTASK\n%F\ttask_id\ttask_name\ttask_type\ttarget_drtn_hr_cnt\tremain_drtn_hr_cnt\tstatus_code\n%R\t1\tPour\tTT_Task\t8\t4\tTK_NotStart\n%R\t2\tEffort\tTT_LOE\n%R\t3\tSummary\tTT_WBS\n%R\t4\tDone\tTT_FinMile\t0\t0\tTK_NotStart\n",
        "%T\tRSRCRATE\n%F\trsrc_rate_id\trsrc_id\tmax_qty_per_hr\tcost_per_qty\tstart_date\n%R\t1\t7\t0.25\t10\t2026-02-01 00:00\n%R\t2\t7\t0.75\t15.25\t2026-03-03 08:00\n%R\t3\t7\t1\t20\t2026-03-05 08:00\n",
        "%T\tRSRC\n%F\trsrc_id\trsrc_name\trsrc_type\n%R\t7\tCrew\tRT_Labor\n%R\t8\tConcrete\tRT_Mat\n%E"
    );
    let doc = read_xer_with_warnings(format!("{HEADER}{rows}").as_bytes(), now()).unwrap();
    assert!(doc.warnings.contains(&XerWarning::UnsupportedResource { id: 8 }));
    assert!(doc.warnings.contains(&XerWarning::SkippedLink {
        predecessor: 2,
        successor: 1
    }));
    assert!(doc.warnings.contains(&XerWarning::SkippedAssignment { id: 10 }));
    let p = doc.project;
    assert_eq!((p.tasks.len(), p.resources.len(), p.assignments.len()), (2, 1, 1));
    let task = p.tasks.at(0).unwrap();
    assert_eq!(task.progress.percent_complete, Percent::ZERO);
    assert_eq!(task.progress.actual_start, None);
    let text = write_xer(&p).unwrap();
    assert!(text.contains("\tTT_Task\tTK_NotStart\t8\t4\t0\t"));
    assert!(text.contains("\tTT_FinMile\tTK_NotStart"));
    let copy = read_xer(text.as_bytes(), now()).unwrap();
    let crew = copy.resources.at(0).unwrap();
    assert_eq!((crew.max_units.get(), crew.standard_rate.amount.get()), (7500, 1525));
}

#[test]
fn explicit_actual_dates_drive_export_status_over_zero_duration_percent() {
    let mut p = project();
    let mut t = Task::new(TaskUid::new(1), "Build".into(), &p.options);
    t.progress.actual_start = Some(now());
    p.tasks.push(t).unwrap();
    assert!(write_xer(&p).unwrap().contains("\tTK_Active\t"));
    p.tasks.get_mut(TaskUid::new(1)).unwrap().progress.actual_finish = Some("2026-03-02T17:00".parse().unwrap());
    assert!(write_xer(&p).unwrap().contains("\tTK_Complete\t8\t0\t100\t"));
}

#[test]
fn windows_1252_and_del_separated_weekly_shifts_are_respected() {
    let mut input=format!("{HEADER}%T\tCALENDAR\n%F\tclndr_id\tclndr_name\tclndr_data\t\n%R\t77\tCustom\t(0||CalendarData()((0||DaysOfWeek()((0||1()())\x7f\x7f  (0||2()((0||0(s|10:00|f|15:00)())))(0||3()())(0||4()())(0||5()())(0||6()())(0||7()())))(0||Exceptions()())))\t\n%T\tTASK\n%F\ttask_id\tclndr_id\ttask_name\ttarget_drtn_hr_cnt\n%R\t1\t77\tCaf").into_bytes();
    input.extend_from_slice(b"\xe9\t5\n%E");
    let doc = read_xer_with_warnings(&input, now()).unwrap();
    assert_eq!(doc.warnings, [XerWarning::Windows1252]);
    let p = doc.project;
    assert_eq!(p.tasks.at(0).unwrap().name, "Café");
    let finish: Moment = "2026-03-02T15:00".parse().unwrap();
    assert_eq!(schedule(&p).project_finish, finish);
    let restored = read_xer(write_xer(&p).unwrap().as_bytes(), now()).unwrap();
    assert_eq!(schedule(&restored).project_finish, finish);
}
