use compasify_format::{
    self as format,
    core::*,
    evm::{Measurement, Posting, earned_value, from_baseline},
    risk::{Estimate, monte_carlo},
};

fn now() -> Moment {
    "2026-03-02T08:00".parse().unwrap()
}

fn network() -> Project {
    let mut p = Project::new(ProjectInit {
        name: "Delivery".into(),
        anchor: ScheduleAnchor::FromStart(now()),
        current_date: now(),
        calendar_names: Default::default(),
    });
    for (id, name, days) in [(1, "Survey", 5), (2, "Design", 4), (3, "Acceptance", 3)] {
        let mut task = Task::new(TaskUid::new(id), name.into(), &p.options);
        task.duration = Duration::new(Minutes::new(days * 480), DurationUnit::Day, TimeBasis::Working, false).unwrap();
        if id > 1 {
            task.predecessors.push(Link::finish_to_start(TaskUid::new(id - 1)));
        }
        p.tasks.push(task).unwrap();
    }
    p
}

#[test]
fn xer_reads_out_of_order_tables_and_round_trips_signed_fractional_hours() {
    let input = concat!(
        "ERMHDR\t20.12\n%T\tTASKPRED\n%F\tpred_type\tpred_task_id\ttask_id\tlag_hr_cnt\n%R\tPR_SS\t11\t45\t-0.125\n",
        "%T\tPROJECT\n%F\tproj_short_name\tproj_id\tplan_start_date\n%R\tTower A\t4\t2026-03-02 08:00\n",
        "%T\tTASK\n%F\ttask_id\ttask_name\ttarget_drtn_hr_cnt\twbs_code\n%R\t11\tSurvey\t1.001667\t1.2\n%R\t45\tDesign\t4\t2\n",
        "%T\tRSRC\n%F\trsrc_id\trsrc_name\tmax_qty_per_hr\n%R\t7\tEngineer\t0.75\n",
        "%T\tTASKRSRC\n%F\ttaskrsrc_id\ttask_id\trsrc_id\ttarget_qty_per_hr\ttarget_qty\n%R\t100\t45\t7\t0.5\t2.25\n%E\n"
    );
    let p = format::read_xer(input.as_bytes(), now()).unwrap();
    let text = format::write_xer(&p).unwrap();
    let p = format::read_xer(text.as_bytes(), now()).unwrap();
    assert_eq!(p.info.name, "Tower A");
    let first = p.tasks.get(TaskUid::new(11)).unwrap();
    assert_eq!(first.wbs.as_deref(), Some("1.2"));
    assert_eq!(first.duration.minutes().tenths(), 601);
    let link = p.tasks.get(TaskUid::new(45)).unwrap().predecessors[0];
    assert_eq!(link.kind, LinkType::StartToStart);
    assert_eq!(link.predecessor, TaskUid::new(11));
    assert!(matches!(link.lag.value,LagValue::Time { minutes,.. } if minutes.tenths() == -75));
    assert_eq!(p.resources.get(ResourceUid::new(7)).unwrap().max_units.get(), 7500);
    let assignment = p.assignments.get(AssignmentUid::new(100)).unwrap();
    assert_eq!((assignment.units.get(), assignment.work.milli()), (5000, 135000));
    assert!(format::read_xer(input.replace("PR_SS\t11", "PR_SS\t99").as_bytes(), now()).is_err());
    assert!(format::read_xer(input.replace("1.001667", "NaN").as_bytes(), now()).is_err());
}

#[test]
fn xer_keeps_relationship_types_and_rejects_unresolved_external_links() {
    let mut p = network();
    for kind in [
        LinkType::StartToStart,
        LinkType::FinishToStart,
        LinkType::StartToFinish,
        LinkType::FinishToFinish,
    ] {
        let uid = TaskUid::new(2);
        let task = p.tasks.get_mut(uid).unwrap();
        task.predecessors[0].kind = kind;
        task.constraint = Constraint::StartNoEarlierThan { date: now() };
        task.progress.physical_percent_complete = Percent::new(4125).unwrap();
        let text = format::write_xer(&p).unwrap();
        let decoded = format::read_xer(text.as_bytes(), now()).unwrap();
        let decoded = decoded.tasks.get(uid).unwrap();
        assert_eq!(decoded.predecessors[0].kind, kind);
        assert_eq!(decoded.constraint, Constraint::StartNoEarlierThan { date: now() });
        assert_eq!(decoded.progress.physical_percent_complete.get(), 4125);
        let external = text.replace("%R\t1\t1\t1\t2\t1\tPR_", "%R\t1\t1\t99\t2\t1\tPR_");
        assert!(format::read_xer(external.as_bytes(), now()).is_err());
    }
}

#[test]
fn mspdi_round_trip_keeps_unmodeled_task_data_and_schedule_links() {
    let xml = String::from_utf8(format::write_mspdi(&network()).xml)
        .unwrap()
        .replacen("</Task>", "<PartnerRef>abc-372</PartnerRef></Task>", 1);
    let doc = format::read_mspdi(xml.as_bytes(), now()).unwrap();
    let written = format::round_trip_mspdi(&doc);
    assert!(
        std::str::from_utf8(&written.xml)
            .unwrap()
            .contains("<PartnerRef>abc-372</PartnerRef>")
    );
    let copy = format::read_mspdi(&written.xml, now()).unwrap();
    assert_eq!(
        copy.project.tasks.get(TaskUid::new(3)).unwrap().predecessors[0].predecessor,
        TaskUid::new(2)
    );
    assert!(format::read_mpp(&written.xml, "Not binary", now()).is_err());
}

#[test]
fn checked_mspdi_enforces_supplied_schema_even_on_well_formed_input() {
    let schema = format::MspdiSchema::new(r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema" targetNamespace="http://schemas.microsoft.com/project/2007" elementFormDefault="qualified">
        <xs:element name="Project"><xs:complexType><xs:sequence><xs:element name="SaveVersion" type="xs:int"/></xs:sequence></xs:complexType></xs:element>
    </xs:schema>"#).unwrap();
    let valid = r#"<Project xmlns="http://schemas.microsoft.com/project"><SaveVersion>14</SaveVersion></Project>"#;
    assert!(schema.read(valid.as_bytes(), now()).is_ok());
    let extra = valid.replace("</Project>", "<Name>Not allowed</Name></Project>");
    assert!(matches!(
        schema.read(extra.as_bytes(), now()),
        Err(format::Error::Schema(_))
    ));
    assert!(matches!(schema.write(&network()), Err(format::Error::Schema(_))));
}

#[test]
fn vector_pdf_reconstructs_a_live_schedule_from_printed_rows_and_arrows() {
    let project = network();
    let (bytes, report) = format::write_pdf(&project).unwrap();
    assert!(bytes.starts_with(b"%PDF-") && report.pages > 0);
    let options = format::ImportOptions {
        date_order: Some(format::NumericOrder::MonthDay),
        allow_flat_hierarchy: true,
        ..Default::default()
    };
    let converted = format::read_pdf(&bytes, "Received", now(), &options).unwrap();
    assert_eq!(converted.session.project().tasks.len(), 3);
    assert_eq!(converted.drawn.unwrap().placed, 2);
    assert_eq!(
        converted.session.schedule().project_finish,
        schedule(&project).project_finish
    );
}

#[test]
fn exchange_gantt_includes_rows_beyond_the_renderer_default() {
    let mut p = network();
    for id in 4..=401 {
        let task = Task::new(TaskUid::new(id), format!("Activity {id}"), &p.options);
        p.tasks.push(task).unwrap();
    }
    let (svg, report) = format::write_svg(&p);
    assert_eq!((report.shown, report.hidden), (401, 0));
    assert!(svg.contains("Activity 401"));
    assert!(format::write_html(&p, None, None).contains("Activity 401"));
}

#[test]
fn report_escapes_project_and_activity_markup() {
    let mut p = network();
    p.info.name = "</title><script>alert(1)</script>".into();
    p.tasks.get_mut(TaskUid::new(1)).unwrap().name = "<script>unsafe</script>".into();
    let html = format::write_html(&p, None, None);
    assert!(!html.contains("<script>"));
    assert!(html.contains("&lt;script&gt;") && html.contains("<svg"));
}

#[test]
fn evm_aggregates_postings_at_cutoff_without_fabricating_future_actuals() {
    let status = "2026-03-02".parse().unwrap();
    let mut data = [
        Posting {
            date: "2026-03-10".parse().unwrap(),
            planned: 500,
            earned: 0,
            actual: 0,
        },
        Posting {
            date: status,
            planned: 300,
            earned: 250,
            actual: 300,
        },
        Posting {
            date: status,
            planned: 200,
            earned: 150,
            actual: 200,
        },
    ];
    let result = earned_value(&data, status).unwrap();
    assert_eq!((result.bac, result.sv, result.cv), (1000, -100, -100));
    assert_eq!((result.spi, result.cpi), (Some(0.8), Some(0.8)));
    assert_eq!(
        (result.eac, result.etc, result.vac),
        (Some(1250), Some(750), Some(-250))
    );
    assert_eq!((result.curve[1].pv, result.curve[1].ac), (1000, None));
    assert_eq!(
        earned_value(&data, "2026-02-01".parse().unwrap())
            .unwrap_err()
            .to_string(),
        "earned value or actual cost after status date"
    );
    data[0].actual = 1;
    assert!(earned_value(&data, status).is_err());
}

#[test]
fn baseline_curve_respects_weekends_and_preserves_every_cent() {
    let mut p = network();
    for uid in [1, 2, 3] {
        let task = p.tasks.get_mut(TaskUid::new(uid)).unwrap();
        task.baselines.insert(
            BaselineNumber::new(10).unwrap(),
            TaskBaseline {
                start: Some("2026-03-06T08:00".parse().unwrap()),
                finish: Some("2026-03-09T17:00".parse().unwrap()),
                cost: Some(Money::new(if uid == 1 { 101 } else { 0 }).unwrap()),
                ..Default::default()
            },
        );
    }
    let status = "2026-03-08".parse().unwrap();
    let measurement = Measurement {
        uid: 1,
        date: status,
        earned_bps: 5000,
        actual: 55,
    };
    let ev = from_baseline(&p, 10, &[measurement], status).unwrap();
    assert_eq!((ev.bac, ev.pv, ev.ev, ev.ac), (101, 51, 51, 55));
    assert_eq!(ev.curve.iter().map(|p| p.pv).collect::<Vec<_>>(), [51, 51, 51, 101]);
    assert!(from_baseline(&p, 10, &[measurement; 3], status).is_err());
    assert!(from_baseline(&p, 0, &[], status).is_err());
}

#[test]
fn chacha8_beta_pert_short_activity_golden_quantiles() {
    // A symmetric beta(3,3) wholly within Monday morning, so the elapsed
    // nearest-rank quantiles also pin the random stream and duration rounding.
    let mut p = network();
    p.tasks.remove(TaskUid::new(3)).unwrap();
    p.tasks.remove(TaskUid::new(2)).unwrap();
    let estimate = Estimate {
        uid: 1,
        optimistic: 100,
        likely: 1100,
        pessimistic: 2100,
    };
    let report = monte_carlo(&p, &[estimate], 20, 42).unwrap();
    assert_eq!([report.p10, report.p50, report.p80, report.p90], [578, 896, 1329, 1476]);
}

#[test]
fn seeded_pert_uses_calendar_cpm_and_finds_the_duration_driver() {
    let p = network();
    let before = p.clone();
    let fixed = Estimate {
        uid: 1,
        optimistic: 24000,
        likely: 24000,
        pessimistic: 24000,
    };
    let deterministic = monte_carlo(&p, &[fixed], 2, 15).unwrap();
    assert_eq!(
        deterministic.p50,
        now().minutes_until(schedule(&p).project_finish).tenths()
    );
    assert_eq!(deterministic.histogram.len(), 1);
    let variable = Estimate {
        uid: 2,
        optimistic: 4800,
        likely: 19200,
        pessimistic: 38400,
    };
    let report = monte_carlo(&p, &[fixed, variable], 48, 12).unwrap();
    assert_eq!(report, monte_carlo(&p, &[variable, fixed], 48, 12).unwrap());
    assert!(report.p10 < report.p50 && report.p50 <= report.p80 && report.p80 <= report.p90);
    assert_eq!(report.histogram.iter().map(|b| b.count).sum::<u32>(), 48);
    assert_eq!(report.tornado[0].uid, 2);
    assert!(report.tornado[0].correlation > 0.8);
    assert_eq!(report.tornado[1].correlation, 0.0);
    assert_eq!(p, before);
    assert!(monte_carlo(&p, &[variable, variable], 48, 12).is_err());
}

#[test]
#[ignore = "requires licensed Project SDK mspdi_pj15.xsd via MSPDI_XSD"]
fn project_sdk_schema_accepts_generated_schedule() {
    let xsd = std::fs::read_to_string(std::env::var_os("MSPDI_XSD").unwrap()).unwrap();
    let schema = format::MspdiSchema::new(xsd.trim_start_matches('\u{feff}')).unwrap();
    let written = schema.write(&network()).unwrap();
    let document = schema.read(&written.xml, now()).unwrap();
    assert_eq!(document.project.tasks.len(), 3);
}

#[test]
#[ignore = "requires nonempty MPP14 project and template via MPP_FILE and MPT_FILE"]
fn project_binary_and_template_produce_schedulable_tasks() {
    for key in ["MPP_FILE", "MPT_FILE"] {
        let bytes = std::fs::read(std::env::var_os(key).unwrap()).unwrap();
        let doc = format::read_mpp(&bytes, key, now()).unwrap();
        assert_eq!(doc.source.format.label(), "MPP14");
        assert!(!schedule(&doc.project).order.is_empty());
    }
}
