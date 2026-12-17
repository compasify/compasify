use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    AuditLog, DependencyKind, Issue, IssueLink, IssueType, LagUnit, OrgRole, OrganizationMember, Project, ProjectRole,
    ProjectRoleAssignment, ScheduleBaseline, ScheduleCommitBatch, ScheduleImportRun, SubjectType, TimeBasis, User,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use laravel::model::create;
use laravel::testing::prelude::*;

async fn setup_planning_project(app: &Application) -> laravel::Result<(User, User, Project, Issue, Issue, Issue)> {
    let owner = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Planning Unlock Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: viewer.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key": "SCHED", "name": "Scheduling Project", "template": "kanban"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("SCHED"))
        .await?
        .unwrap();
    let viewer_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Viewers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: viewer_role.id,
        subject_type: SubjectType::User,
        subject_id: viewer.id,
    })
    .await?;

    let task_type = IssueType::first_where(
        IssueType::organization_id.eq(org.id) & IssueType::hierarchy_level.eq(1) & IssueType::is_subtask.eq(false),
    )
    .await?
    .unwrap();

    for (summary, start, end) in [
        ("Alpha Task", "2026-04-06", "2026-04-08"),
        ("Beta Task", "2026-04-09", "2026-04-13"),
        ("Gamma Task", "2026-04-14", "2026-04-16"),
    ] {
        app.post(format!("/projects/{}/issues", project.id))
            .acting_as(&owner)
            .json(json!({
                "issue_type_id": task_type.id,
                "summary": summary,
                "start_date": start,
                "due_date": end,
                "original_estimate_minutes": 480,
            }))
            .await
            .assert_created();
    }

    let issues = Issue::query()
        .filter(Issue::project_id.eq(project.id))
        .order_by(Issue::id.asc())
        .get()
        .await?;
    assert_eq!(issues.len(), 3);
    Ok((
        owner,
        viewer,
        project,
        issues[0].clone(),
        issues[1].clone(),
        issues[2].clone(),
    ))
}

#[laravel::test]
async fn four_dependency_types_signed_lag_and_cycle_detection_work(app: Application) -> laravel::Result<()> {
    let (owner, _viewer, project, a, b, c) = setup_planning_project(&app).await?;

    // Create SS link with negative lead (-1 day)
    let ss_link = app
        .post(format!("/issues/{}/links", a.id))
        .acting_as(&owner)
        .json(json!({
            "target_issue_id": b.id,
            "link_type": "blocks",
            "dependency_type": "ss",
            "lag_value": -1.0,
            "lag_unit": "day",
            "lag_basis": "working",
        }))
        .await
        .assert_created()
        .json();
    let ss_id = ss_link["id"].as_u64().unwrap();
    assert_eq!(ss_link["dependency_type"], "ss");
    assert_eq!(ss_link["delay_days"], -1);

    // Create FF link with elapsed hours
    let ff_link = app
        .post(format!("/issues/{}/links", b.id))
        .acting_as(&owner)
        .json(json!({
            "target_issue_id": c.id,
            "link_type": "precedes",
            "dependency_type": "ff",
            "lag_value": 4.0,
            "lag_unit": "hour",
            "lag_basis": "elapsed",
        }))
        .await
        .assert_created()
        .json();
    assert_eq!(ff_link["dependency_type"], "ff");
    assert_eq!(ff_link["lag_unit"], "hour");
    assert_eq!(ff_link["lag_basis"], "elapsed");

    // Cycle check: C -> A via FS must be rejected because A -(SS)-> B -(FF)-> C and Finish(C) -> Start(A) closes a cycle!
    app.post(format!("/issues/{}/links", c.id))
        .acting_as(&owner)
        .json(json!({
            "target_issue_id": a.id,
            "link_type": "blocks",
            "dependency_type": "fs",
        }))
        .await
        .assert_unprocessable();

    // Update link inline to SF with 25% lag
    let updated = app
        .patch(format!("/issues/{}/links/{}", a.id, ss_id))
        .acting_as(&owner)
        .json(json!({
            "dependency_type": "sf",
            "lag_value": 25.0,
            "lag_unit": "percent",
            "lag_basis": "working",
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(updated["dependency_type"], "sf");
    assert_eq!(updated["lag_unit"], "percent");

    let stored = IssueLink::find(ss_id).await?.unwrap();
    assert_eq!(stored.dependency_type, DependencyKind::Sf);
    assert_eq!(stored.lag_unit, LagUnit::Percent);
    assert_eq!(stored.lag_basis, TimeBasis::Working);

    // Timeline JSON emits full dependency metadata and validated engine lag
    let timeline = app
        .get(format!("/projects/{}/timeline", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    let links = timeline["links"].as_array().unwrap();
    assert_eq!(links.len(), 2);
    let sf_edge = links.iter().find(|l| l["id"].as_u64() == Some(ss_id)).unwrap();
    assert_eq!(sf_edge["dependencyType"], "sf");
    assert_eq!(sf_edge["engineKind"], "start_to_finish");
    assert_eq!(sf_edge["lag"]["value"]["kind"], "percent");

    Ok(())
}

#[laravel::test]
async fn issue_scheduling_metadata_enriched_baselines_explain_finish_and_journal_snapshot_work(
    app: Application,
) -> laravel::Result<()> {
    let (owner, viewer, project, a, _b, _c) = setup_planning_project(&app).await?;

    // Update issue scheduling fields
    app.patch(format!("/issues/{}", a.id))
        .acting_as(&owner)
        .json(json!({
            "scheduling_mode": "manual",
            "constraint_type": "snet",
            "constraint_date": "2026-04-06",
            "deadline_date": "2026-04-10",
            "task_type": "fixed_duration",
            "effort_driven": true,
            "is_inactive": true,
            "percent_complete_mode": "manual",
            "manual_percent_complete": 45,
            "duration_minutes": 960,
            "duration_unit": "day",
            "duration_basis": "elapsed",
            "is_milestone": false,
            "leveling_delay_minutes": 120,
        }))
        .await
        .assert_ok();

    let reloaded = Issue::find(a.id).await?.unwrap();
    assert!(reloaded.effort_driven);
    assert!(reloaded.is_inactive);
    assert_eq!(reloaded.manual_percent_complete, Some(45));
    assert_eq!(reloaded.duration_minutes, Some(960));
    assert_eq!(reloaded.leveling_delay_minutes, 120);

    // Scheduling config update: viewer denied, owner succeeds
    app.patch(format!("/projects/{}/scheduling-config", project.id))
        .acting_as(&viewer)
        .json(json!({"auto_shift_mode": "strict"}))
        .await
        .assert_forbidden();

    let cfg = app
        .patch(format!("/projects/{}/scheduling-config", project.id))
        .acting_as(&owner)
        .json(json!({
            "auto_shift_mode": "strict",
            "working_days": [1, 2, 3, 4, 5],
            "hours_per_day": 8,
            "holidays": [{"date": "2026-04-30", "name": "Reunification Day"}],
            "advanced_controls_enabled": true,
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(cfg["autoShiftMode"], "strict");
    assert_eq!(cfg["holidays"][0]["date"], "2026-04-30");

    // Capture enriched baseline slot 0
    app.post(format!("/projects/{}/baselines", project.id))
        .acting_as(&owner)
        .json(json!({"slot": 0, "name": "Initial Baseline"}))
        .await
        .assert_redirect();

    let baseline =
        ScheduleBaseline::first_where(ScheduleBaseline::project_id.eq(project.id) & ScheduleBaseline::slot.eq(0))
            .await?
            .unwrap();
    assert_eq!(baseline.name.as_deref(), Some("Initial Baseline"));
    assert_eq!(baseline.captured_by, Some(owner.id));
    let rows = baseline.dates.as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert!(rows[0]["duration_minutes"].is_i64());
    assert!(rows[0]["work_minutes"].is_i64());
    assert!(rows[0]["cost_cents"].is_i64());

    // Capture snapshot timestamp, travel forward, mutate dates, then query journal snapshot
    let snapshot_at = laravel::now();
    app.travel(2.hours());
    app.patch(format!("/issues/{}", a.id))
        .acting_as(&owner)
        .json(json!({
            "start_date": "2026-04-20",
            "due_date": "2026-04-24",
        }))
        .await
        .assert_ok();

    let journal = app
        .get(format!(
            "/projects/{}/timeline/journal-snapshot?at={}",
            project.id,
            url::form_urlencoded::byte_serialize(snapshot_at.to_string().as_bytes()).collect::<String>()
        ))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    let snaps = journal["snapshots"].as_array().unwrap();
    let snap_a = snaps.iter().find(|s| s["id"].as_u64() == Some(a.id)).unwrap();
    assert_eq!(snap_a["existed"], true);
    assert_eq!(snap_a["start"], "2026-04-06");
    assert_eq!(snap_a["end"], "2026-04-08");

    // Verify explain_finish works on /schedule-preview
    let timeline = app
        .get(format!("/projects/{}/timeline", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    let mut engine_project = timeline["engine"]["project"].clone();
    let mut engine_task = timeline["engine"]["task"].clone();
    engine_task["uid"] = json!(1);
    engine_task["name"] = json!("Task 1");
    engine_project["tasks"] = json!([engine_task]);
    let explain = app
        .post(format!("/projects/{}/schedule-preview", project.id))
        .acting_as(&owner)
        .json(json!({
            "operation": "explain_finish",
            "document": engine_project.to_string(),
            "task": 1,
        }))
        .await
        .assert_ok()
        .json();
    assert!(explain["date"].is_string());

    Ok(())
}

#[laravel::test]
async fn schedule_commit_and_one_click_undo_are_transactional_and_authorized(app: Application) -> laravel::Result<()> {
    let (owner, viewer, project, a, b, _c) = setup_planning_project(&app).await?;

    let payload = json!({
        "source_kind": "what_if",
        "summary": "Shift Alpha & Beta by 2 days",
        "changes": [
            {"issue_id": a.id, "start_date": "2026-04-08", "due_date": "2026-04-10"},
            {"issue_id": b.id, "start_date": "2026-04-11", "due_date": "2026-04-15", "leveling_delay_minutes": 60},
        ],
    });

    // Viewer cannot commit schedule changes
    app.post(format!("/projects/{}/schedule-commits", project.id))
        .acting_as(&viewer)
        .json(payload.clone())
        .await
        .assert_forbidden();

    // Owner commits atomically
    let committed = app
        .post(format!("/projects/{}/schedule-commits", project.id))
        .acting_as(&owner)
        .json(payload)
        .await
        .assert_created()
        .json();
    let undo_token = committed["undoToken"].as_str().unwrap().to_owned();
    assert_eq!(committed["appliedCount"], 2);

    let a_after = Issue::find(a.id).await?.unwrap();
    let b_after = Issue::find(b.id).await?.unwrap();
    assert_eq!(a_after.start_date.unwrap().to_string(), "2026-04-08");
    assert_eq!(b_after.due_date.unwrap().to_string(), "2026-04-15");
    assert_eq!(b_after.leveling_delay_minutes, 60);

    // Verify batch + audit log persisted
    assert!(
        ScheduleCommitBatch::first_where(ScheduleCommitBatch::undo_token.eq(&undo_token))
            .await?
            .is_some()
    );
    assert!(
        AuditLog::query()
            .filter(AuditLog::action.eq("schedule_commit.applied"))
            .exists()
            .await?
    );

    // Viewer cannot undo
    app.post(format!("/projects/{}/schedule-commits/{}/undo", project.id, undo_token))
        .acting_as(&viewer)
        .json(json!({}))
        .await
        .assert_forbidden();

    // Owner undoes in 1 click
    let undone = app
        .post(format!("/projects/{}/schedule-commits/{}/undo", project.id, undo_token))
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_ok()
        .json();
    assert_eq!(undone["revertedCount"], 2);
    assert_eq!(undone["undone"], true);

    let a_reverted = Issue::find(a.id).await?.unwrap();
    let b_reverted = Issue::find(b.id).await?.unwrap();
    assert_eq!(a_reverted.start_date.unwrap().to_string(), "2026-04-06");
    assert_eq!(b_reverted.due_date.unwrap().to_string(), "2026-04-13");
    assert_eq!(b_reverted.leveling_delay_minutes, 0);

    // Second undo is rejected (idempotency guard)
    app.post(format!("/projects/{}/schedule-commits/{}/undo", project.id, undo_token))
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_unprocessable();

    Ok(())
}

#[laravel::test]
async fn live_schedule_import_commits_xer_issues_links_and_reconciliation_report(
    app: Application,
) -> laravel::Result<()> {
    let (owner, viewer, project, _a, _b, _c) = setup_planning_project(&app).await?;
    let before_count = Issue::query().filter(Issue::project_id.eq(project.id)).count().await?;

    let xer = concat!(
        "ERMHDR\t20.12\n",
        "%T\tPROJECT\n%F\tproj_id\tproj_short_name\tplan_start_date\n%R\t1\tImportProj\t2026-05-04 08:00\n",
        "%T\tTASK\n%F\ttask_id\ttask_name\ttarget_drtn_hr_cnt\ttask_type\n",
        "%R\t101\tSite Prep\t16\tTT_Task\n",
        "%R\t102\tFoundation Pour\t24\tTT_Task\n",
        "%T\tTASKPRED\n%F\ttask_pred_id\ttask_id\tpred_task_id\tpred_type\tlag_hr_cnt\n",
        "%R\t1\t102\t101\tPR_SS\t8\n",
        "%E\n"
    );
    let body = json!({
        "format": "xer",
        "filename": "construction.xer",
        "document": STANDARD.encode(xer),
        "import_baselines": true,
        "import_calendar": true,
    });

    // Non-admin viewer cannot commit live import
    app.post(format!("/projects/{}/schedule-imports", project.id))
        .acting_as(&viewer)
        .json(body.clone())
        .await
        .assert_forbidden();

    // Admin commits import
    let resp = app
        .post(format!("/projects/{}/schedule-imports", project.id))
        .acting_as(&owner)
        .json(body)
        .await
        .assert_created()
        .json();

    assert_eq!(resp["status"], "completed");
    assert_eq!(resp["report"]["issuesCreated"], 2);
    assert_eq!(resp["report"]["linksCreated"], 1);
    assert_eq!(resp["report"]["filename"], "construction.xer");

    let after_count = Issue::query().filter(Issue::project_id.eq(project.id)).count().await?;
    assert_eq!(after_count, before_count + 2);

    let site_prep = Issue::first_where(Issue::project_id.eq(project.id) & Issue::summary.eq("Site Prep"))
        .await?
        .unwrap();
    let foundation = Issue::first_where(Issue::project_id.eq(project.id) & Issue::summary.eq("Foundation Pour"))
        .await?
        .unwrap();
    let link = IssueLink::first_where(
        IssueLink::source_issue_id.eq(site_prep.id) & IssueLink::target_issue_id.eq(foundation.id),
    )
    .await?
    .unwrap();
    assert_eq!(link.dependency_type, DependencyKind::Ss);

    assert!(
        ScheduleImportRun::first_where(ScheduleImportRun::project_id.eq(project.id))
            .await?
            .is_some()
    );

    Ok(())
}
