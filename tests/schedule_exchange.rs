use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    CapacityRate, Issue, IssueSecurityLevel, IssueSecurityLevelMember, IssueSecurityScheme, IssueType, OrgRole,
    OrganizationMember, PersonalApiToken, Project, ProjectRole, ProjectRoleAssignment, SecurityMemberType, Status,
    StatusCategory, SubjectType, Team, User, Worklog,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use laravel::db::Json as DbJson;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use sha2::{Digest, Sha256};

async fn create_scoped_token(user: &User, name: &str, scopes: Vec<&str>) -> laravel::Result<String> {
    let raw = format!("jc_evm_{}", laravel::str::random(28));
    let hash = hex::encode(Sha256::digest(raw.as_bytes()));
    let prefix = raw[..12].to_owned();
    create!(PersonalApiToken {
        user_id: user.id,
        name,
        token_prefix: &prefix,
        token_hash: &hash,
        scopes: DbJson(scopes.into_iter().map(str::to_owned).collect()),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    Ok(raw)
}

#[laravel::test]
async fn exchange_reconstructs_an_isolated_schedule_and_limits_access_and_work(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let reader = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Schedule Exchange", Some("exchange-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: reader.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"EXCH", "name":"Delivery", "template":"kanban"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("EXCH"))
        .await?
        .unwrap();
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
        .await?
        .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: role.id,
        subject_type: SubjectType::User,
        subject_id: reader.id,
    })
    .await?;

    let url = format!("/projects/{}/schedule-exchange", project.id);
    let xer = concat!(
        "ERMHDR\t20.12\n%T\tPROJECT\n%F\tproj_id\tproj_short_name\tplan_start_date\n%R\t1\tDelivery\t2026-03-02 08:00\n",
        "%T\tTASK\n%F\ttask_id\ttask_name\ttarget_drtn_hr_cnt\ttask_type\n",
        "%R\t11\tSurvey\t4\tTT_Task\n%R\t12\tLevel of effort\t4\tTT_LOE\n%E\n"
    );
    let upload = json!({"operation":"import", "format":"xer", "document":STANDARD.encode(xer)});
    app.post(&url)
        .acting_as(&reader)
        .json(upload.clone())
        .await
        .assert_forbidden();
    let before = Issue::query().filter(Issue::project_id.eq(project.id)).count().await?;
    let preview = app.post(&url).acting_as(&owner).json(upload).await.assert_ok().json();
    assert_eq!(preview["rows"][0]["name"], "Survey");
    assert_eq!(preview["warnings"][0]["code"], "skipped_activity");
    assert_eq!(preview["warnings"][0]["id"], 12);
    assert!(preview["rows"][0]["finish"].is_string());
    // Skipped activities must consume the parser budget even though the resulting plan has only one task.
    let mut batch = xer.trim_end_matches("%E\n").to_owned();
    for id in 13..=2010 {
        batch.push_str(&format!("%R\t{id}\tLevel of effort\t4\tTT_LOE\n"));
    }
    let at_limit = app
        .post(&url)
        .acting_as(&owner)
        .json(json!({"operation":"import", "format":"xer", "document":STANDARD.encode(format!("{batch}%E\n"))}))
        .await
        .assert_ok()
        .json();
    assert_eq!(at_limit["warning_count"], 1999);
    assert_eq!(at_limit["warnings"].as_array().unwrap().len(), 50);
    let oversized = format!("{batch}%R\t2011\tLevel of effort\t4\tTT_LOE\n%E\n");
    app.post(&url)
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({"operation":"import", "format":"xer", "document":STANDARD.encode(oversized)}))
        .await
        .assert_unprocessable();
    assert_eq!(
        Issue::query().filter(Issue::project_id.eq(project.id)).count().await?,
        before
    );

    let document = &preview["document"];
    // Analysis is only meaningful on the analysis endpoint or inside an executive report.
    let unrelated = |format: &str| {
        json!({"operation":"export", "format":format, "document":document,
        "postings":"invalid", "estimates":"invalid", "trials":1001})
    };
    app.post(&url)
        .acting_as(&reader)
        .json(unrelated("svg"))
        .await
        .assert_ok()
        .assert_header_contains("content-disposition", "schedule.svg");
    app.post(&url)
        .acting_as(&reader)
        .header("accept", "application/json")
        .json(unrelated("html"))
        .await
        .assert_unprocessable();
    app.post(&url)
        .acting_as(&reader)
        .json(json!({"operation":"export", "document":document, "format":"html"}))
        .await
        .assert_ok()
        .assert_header_contains("content-disposition", "attachment; filename=\"schedule.html\"")
        .assert_header_contains("content-security-policy", "sandbox")
        .assert_header("x-content-type-options", "nosniff");
    let mut analysis = json!({
        "operation":"analyze", "document":document, "status":"2026-03-02", "trials":20,
        "postings":json!([{"date":"2026-03-02", "planned":500, "earned":400, "actual":200}]).to_string(),
        "estimates":json!([{"uid":11, "optimistic":1200, "likely":2400, "pessimistic":3600}]).to_string()
    });
    let report = app
        .post(&url)
        .acting_as(&reader)
        .json(analysis.clone())
        .await
        .assert_ok()
        .json();
    assert_eq!(report["evm"]["cpi"], 2.0);
    assert_eq!(report["risk"]["trials"], 20);
    assert_eq!(report["risk"]["tornado"][0]["uid"], 11);
    analysis["trials"] = json!(1001);
    app.post(&url)
        .acting_as(&reader)
        .header("accept", "application/json")
        .json(analysis)
        .await
        .assert_unprocessable();
    Ok(())
}

#[laravel::test]
async fn mspdi_preserves_extensions_by_default_and_strict_mode_fails_closed(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "MSPDI", Some("xml-org")).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"MSPD", "name":"MSPDI", "template":"kanban"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("MSPD"))
        .await?
        .unwrap();
    let url = format!("/projects/{}/schedule-exchange", project.id);
    let xml = concat!(
        r#"<Project xmlns="http://schemas.microsoft.com/project"><SaveVersion>14</SaveVersion>"#,
        "<Name>Delivery</Name><StartDate>2026-03-02T08:00:00</StartDate><Tasks><Task><UID>1</UID><Name>Survey</Name>",
        "<PartnerRef>abc-372</PartnerRef></Task></Tasks></Project>"
    );
    let upload = |xml: &str, strict: bool| {
        json!({
            "operation":"import", "format":"xml", "strict":strict, "document":STANDARD.encode(xml),
            "xsd":"<schema/>", "schema_path":"request-provided.xsd"
        })
    };
    let preview = app
        .post(&url)
        .acting_as(&owner)
        .json(upload(xml, false))
        .await
        .assert_ok()
        .json();
    assert_eq!(preview["xsd_validated"], false);
    let invalid_duration = xml.replace("</Task>", "<Duration>private-invalid-duration</Duration></Task>");
    let diagnostic = app
        .post(&url)
        .acting_as(&owner)
        .json(upload(&invalid_duration, false))
        .await
        .assert_ok()
        .json();
    let warnings = diagnostic["warnings"].as_array().unwrap();
    assert!(
        warnings
            .iter()
            .any(|item| item["code"] == "mspdi.invalid_value" && item["field"].as_str().unwrap().ends_with("Duration"))
    );
    assert!(!diagnostic["warnings"].to_string().contains("private-invalid-duration"));
    let export = |doc: &serde_json::Value, strict: bool| {
        json!({
            "operation":"export", "format":"xml", "strict":strict, "document":doc
        })
    };
    app.post(&url)
        .acting_as(&owner)
        .json(export(&preview["document"], false))
        .await
        .assert_ok()
        .assert_see("<PartnerRef>abc-372</PartnerRef>");
    let original: serde_json::Value = serde_json::from_str(preview["document"].as_str().unwrap()).unwrap();
    let mut bad_extra = original.clone();
    bad_extra["tasks"][0]["extras"] = json!([{"origin":"mspdi", "key":"Hyperlink", "payload":"<Wrong/>"}]);
    let mut long_title = original;
    long_title["info"]["name"] = json!("x".repeat(300));
    for (doc, message) in [(bad_extra, "cannot write an extension"), (long_title, "truncate text")] {
        app.post(&url)
            .acting_as(&owner)
            .header("accept", "application/json")
            .json(export(&json!(doc.to_string()), false))
            .await
            .assert_unprocessable()
            .assert_see(message);
    }
    for request in [upload(xml, true), export(&preview["document"], true)] {
        let response = app
            .post(&url)
            .acting_as(&owner)
            .header("accept", "application/json")
            .json(request)
            .await;
        response.assert_unprocessable();
        assert!(!response.text().contains("request-provided.xsd"));
        if let Some(path) = std::env::var_os("PLANNING_MSPDI_XSD").filter(|p| !p.is_empty()) {
            assert!(!response.text().contains(path.to_string_lossy().as_ref()));
        } else {
            assert!(response.text().contains("PLANNING_MSPDI_XSD"));
        }
    }
    let dtd = r#"<!DOCTYPE Project SYSTEM "file:///never-read.dtd"><Project/>"#;
    app.post(&url)
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(upload(dtd, true))
        .await
        .assert_unprocessable()
        .assert_see("DTDs");

    // With the licensed Project SDK schema installed, exercise the complete strict path as well.
    if std::env::var_os("PLANNING_MSPDI_XSD").is_some_and(|p| !p.is_empty()) {
        let plain = xml.replace("<PartnerRef>abc-372</PartnerRef>", "");
        let input = app
            .post(&url)
            .acting_as(&owner)
            .json(upload(&plain, false))
            .await
            .assert_ok()
            .json();
        let output = app
            .post(&url)
            .acting_as(&owner)
            .json(export(&input["document"], true))
            .await;
        output
            .assert_ok()
            .assert_header_contains("content-disposition", "schedule.xml");
        let checked = app
            .post(&url)
            .acting_as(&owner)
            .json(upload(&output.text(), true))
            .await
            .assert_ok()
            .json();
        assert_eq!(checked["xsd_validated"], true);
        assert_eq!(checked["rows"][0]["name"], "Survey");
    }
    Ok(())
}

#[laravel::test]
async fn project_evm_computes_ansi_eia_748_metrics_with_fallbacks_and_security_guards(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let admin_without_clearance = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Project EVM Org", Some("evm-org")).await?;
    for (user, role) in [(&admin_without_clearance, OrgRole::Member), (&viewer, OrgRole::Member)] {
        create!(OrganizationMember {
            organization_id: org.id,
            user_id: user.id,
            role,
            joined_at: laravel::now(),
        })
        .await?;
    }

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"EVM", "name":"EVM Delivery", "template":"scrum", "access_level":"open"}))
        .await
        .assert_redirect();
    let mut project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("EVM"))
        .await?
        .unwrap();

    let dev_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    let admin_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Administrators"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: dev_role.id,
        subject_type: SubjectType::User,
        subject_id: viewer.id,
    })
    .await?;
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: admin_role.id,
        subject_type: SubjectType::User,
        subject_id: admin_without_clearance.id,
    })
    .await?;

    let team = create!(Team {
        organization_id: org.id,
        name: "Core Team",
        handle: "core-team",
    })
    .await?;
    app.post(format!("/projects/{}/teams", project.id))
        .acting_as(&owner)
        .json(json!({"team_id": team.id}))
        .await
        .assert_created();

    let epic_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("epic"))
        .await?
        .unwrap();
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let done_status =
        Status::first_where(Status::organization_id.eq(org.id) & Status::category.eq(StatusCategory::Done))
            .await?
            .unwrap();
    let in_progress_status =
        Status::first_where(Status::organization_id.eq(org.id) & Status::category.eq(StatusCategory::InProgress))
            .await?
            .unwrap();

    // Unpriced check first: project with no rates/estimates degrades cleanly with evm: null.
    let unpriced_check = app
        .post(format!("/projects/{}/schedule-exchange", project.id))
        .acting_as(&owner)
        .json(json!({"operation":"project_evm", "baseline_slot": 0, "status":"2026-03-03", "document":""}))
        .await
        .assert_ok()
        .json();
    assert_eq!(unpriced_check["evm"], serde_json::Value::Null);
    assert_eq!(unpriced_check["diagnostics"]["leaf_count"], 0);

    // Rates: member:<owner> = $100/h (10_000 cents), team:<team> = $50/h (5_000 cents).
    create!(CapacityRate {
        project_id: project.id,
        resource: format!("member:{}", owner.id),
        effective_from: "2026-03-01".parse::<laravel::time::civil::Date>().unwrap(),
        minutes: 480,
        points: 5,
        hourly_cents: Some(10_000),
    })
    .await?;
    create!(CapacityRate {
        project_id: project.id,
        resource: format!("team:{}", team.id),
        effective_from: "2026-03-01".parse::<laravel::time::civil::Date>().unwrap(),
        minutes: 480,
        points: 5,
        hourly_cents: Some(5_000),
    })
    .await?;

    let project_id = project.id;
    let create_issue = |payload: serde_json::Value| async {
        let body = app
            .post(format!("/projects/{project_id}/issues"))
            .acting_as(&owner)
            .json(payload)
            .await
            .assert_created()
            .json();
        Issue::find_or_fail(body["id"].as_u64().unwrap()).await
    };

    // Summary epic must be excluded from leaf budgets so child budgets are never double-counted.
    let mut epic = create_issue(json!({
        "issue_type_id": epic_type.id,
        "summary": "Release Epic",
        "start_date": "2026-03-02",
        "due_date": "2026-03-05",
    }))
    .await?;
    update!(epic {
        assignee_id: Some(owner.id),
        original_estimate_minutes: Some(600),
    })
    .await?;

    // Leaf 1 (baselined in slot 1): 2026-03-02..2026-03-04 (3 weekdays), 8h * $100 = 80_000 cents BAC.
    let mut leaf_done = create_issue(json!({
        "issue_type_id": task_type.id,
        "summary": "Design Architecture",
        "start_date": "2026-03-02",
        "due_date": "2026-03-04",
    }))
    .await?;
    update!(leaf_done {
        epic_id: Some(epic.id),
        assignee_id: Some(owner.id),
        original_estimate_minutes: Some(480),
    })
    .await?;

    // Capture baseline slot 1 before moving leaf_done's current dates and adding new issues.
    app.post(format!("/projects/{}/baselines", project.id))
        .acting_as(&owner)
        .json(json!({"slot": 1}))
        .await
        .assert_redirect();

    // Move leaf_done dates forward; PV must still use captured baseline slot 1 (03-02..03-04).
    update!(leaf_done {
        start_date: Some("2026-03-10".parse::<laravel::time::civil::Date>().unwrap()),
        due_date: Some("2026-03-12".parse::<laravel::time::civil::Date>().unwrap()),
        status_id: done_status.id,
        resolved_at: Some("2026-03-03T12:00:00Z".parse::<laravel::time::Timestamp>().unwrap()),
    })
    .await?;
    create!(Worklog {
        issue_id: leaf_done.id,
        author_id: owner.id,
        time_spent_minutes: 300, // 5h * $100 = 50_000 AC
        started_at: "2026-03-03T09:00:00Z".parse::<laravel::time::Timestamp>().unwrap(),
        description: Some("Completed ahead of budget"),
    })
    .await?;

    // Leaf 2 (unbaselined in slot 1, falls back to issue dates 03-02..03-05 = 4 weekdays, team rate $50/h => 40_000 BAC).
    let mut leaf_in_progress = create_issue(json!({
        "issue_type_id": task_type.id,
        "summary": "Implement Module",
        "start_date": "2026-03-02",
        "due_date": "2026-03-05",
    }))
    .await?;
    update!(leaf_in_progress {
        epic_id: Some(epic.id),
        team_id: Some(team.id),
        status_id: in_progress_status.id,
        original_estimate_minutes: Some(480),
    })
    .await?;
    create!(Worklog {
        issue_id: leaf_in_progress.id,
        author_id: viewer.id,    // falls back to leaf team:<team> rate = 5_000 cents/h
        time_spent_minutes: 240, // 4h => 20_000 AC, 50% of 40_000 => 20_000 EV
        started_at: "2026-03-03T10:00:00Z".parse::<laravel::time::Timestamp>().unwrap(),
        description: Some("Halfway done"),
    })
    .await?;

    // Leaf 3 (unpriced: no original estimate -> 0 budget, increments unpriced_count).
    let _leaf_unpriced = create_issue(json!({
        "issue_type_id": task_type.id,
        "summary": "Unpriced Documentation",
        "start_date": "2026-03-02",
        "due_date": "2026-03-02",
    }))
    .await?;

    // Trashed & archived issues must be excluded completely.
    let mut trashed = create_issue(json!({
        "issue_type_id": task_type.id,
        "summary": "Trashed Task",
        "start_date": "2026-03-02",
        "due_date": "2026-03-02",
    }))
    .await?;
    update!(trashed {
        assignee_id: Some(owner.id),
        original_estimate_minutes: Some(600),
        deleted_at: Some(laravel::now()),
    })
    .await?;

    let mut archived = create_issue(json!({
        "issue_type_id": task_type.id,
        "summary": "Archived Task",
        "start_date": "2026-03-02",
        "due_date": "2026-03-02",
    }))
    .await?;
    update!(archived {
        assignee_id: Some(owner.id),
        original_estimate_minutes: Some(600),
        archived_at: Some(laravel::now()),
    })
    .await?;

    // Secret issue: visible to owner, hidden from admin_without_clearance via IssueSecurityService.
    let scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "EVM Security",
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Owner Clearance",
        is_default: false,
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: level.id,
        member_type: SecurityMemberType::User,
        member_id: Some(owner.id),
    })
    .await?;
    update!(project {
        issue_security_scheme_id: Some(scheme.id),
    })
    .await?;
    let mut secret_leaf = create_issue(json!({
        "issue_type_id": task_type.id,
        "summary": "Secret Audit Task",
        "start_date": "2026-03-02",
        "due_date": "2026-03-02",
    }))
    .await?;
    update!(secret_leaf {
        security_level_id: Some(level.id),
        assignee_id: Some(owner.id),
        original_estimate_minutes: Some(60), // 1h * $100 = 10_000 cents
    })
    .await?;

    // Non-admin viewer cannot view cost analysis flag or invoke project_evm (403).
    app.get(format!("/projects/{}/timeline", project.id))
        .acting_as(&viewer)
        .await
        .assert_inertia()
        .equals("schedule.canAnalyzeCosts", false);
    app.get(format!("/projects/{}/timeline", project.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("schedule.canAnalyzeCosts", true);

    let exchange_url = format!("/projects/{}/schedule-exchange", project.id);
    app.post(&exchange_url)
        .acting_as(&viewer)
        .json(json!({"operation":"project_evm", "baseline_slot": 1, "status": "2026-03-03", "document": ""}))
        .await
        .assert_forbidden();

    // Admin without security clearance sees exact ANSI/EIA-748 metrics over visible leaves only (BAC = 120_000).
    let restricted_res = app
        .post(&exchange_url)
        .acting_as(&admin_without_clearance)
        .json(json!({"operation":"project_evm", "baseline_slot": 1, "status": "2026-03-03"}))
        .await
        .assert_ok()
        .json();
    assert_eq!(
        restricted_res["diagnostics"],
        json!({
            "baseline_slot": 1,
            "status_date": "2026-03-03",
            "leaf_count": 3,
            "baselined_count": 1,
            "unbaselined_count": 2,
            "priced_count": 2,
            "unpriced_count": 1,
            "excluded_summary_count": 1,
        })
    );
    let evm = &restricted_res["evm"];
    assert_eq!(evm["bac"], 120_000);
    assert_eq!(evm["pv"], 73_333);
    assert_eq!(evm["ev"], 100_000);
    assert_eq!(evm["ac"], 70_000);
    assert_eq!(evm["sv"], 26_667);
    assert_eq!(evm["cv"], 30_000);
    assert_eq!(evm["eac"], 84_000);
    assert_eq!(evm["etc"], 14_000);
    assert_eq!(evm["vac"], 36_000);
    assert!((evm["spi"].as_f64().unwrap() - (100_000.0 / 73_333.0)).abs() < 1e-6);
    assert!((evm["cpi"].as_f64().unwrap() - (100_000.0 / 70_000.0)).abs() < 1e-6);
    assert!((evm["tcpi_bac"].as_f64().unwrap() - 0.4).abs() < 1e-6);
    let curve = evm["curve"].as_array().unwrap();
    assert_eq!(curve.len(), 4);
    assert_eq!(curve.last().unwrap()["pv"], 120_000);
    assert_eq!(curve.last().unwrap()["ev"], serde_json::Value::Null);
    assert_eq!(curve.last().unwrap()["ac"], serde_json::Value::Null);

    // Owner with security clearance includes secret_leaf (+10_000 BAC/PV => 130_000 BAC, 83_333 PV).
    let owner_res = app
        .post(&exchange_url)
        .acting_as(&owner)
        .json(json!({"operation":"project_evm", "baseline_slot": 1, "status": "2026-03-03"}))
        .await
        .assert_ok()
        .json();
    assert_eq!(owner_res["diagnostics"]["leaf_count"], 4);
    assert_eq!(owner_res["diagnostics"]["priced_count"], 3);
    assert_eq!(owner_res["evm"]["bac"], 130_000);
    assert_eq!(owner_res["evm"]["pv"], 83_333);

    // API v1 parity + token scope + admin enforcement.
    let viewer_token = create_scoped_token(&viewer, "Viewer Read", vec!["read:projects"]).await?;
    let admin_token = create_scoped_token(&admin_without_clearance, "Admin Read", vec!["read:projects"]).await?;
    let wrong_scope_token = create_scoped_token(&admin_without_clearance, "Issues Only", vec!["read:issues"]).await?;

    let api_url = format!("/api/v1/projects/{}/schedule/evm", project.id);
    app.get(format!("{api_url}?baseline_slot=1&status=2026-03-03"))
        .header("authorization", format!("Bearer {wrong_scope_token}"))
        .await
        .assert_forbidden();
    app.get(format!("{api_url}?baseline_slot=1&status=2026-03-03"))
        .header("authorization", format!("Bearer {viewer_token}"))
        .await
        .assert_forbidden();
    let api_get = app
        .get(format!("{api_url}?baseline_slot=1&status=2026-03-03"))
        .header("authorization", format!("Bearer {admin_token}"))
        .await
        .assert_ok()
        .json();
    assert_eq!(api_get, restricted_res);
    let api_post = app
        .post(&api_url)
        .header("authorization", format!("Bearer {admin_token}"))
        .json(json!({"baseline_slot": 1, "status": "2026-03-03"}))
        .await
        .assert_ok()
        .json();
    assert_eq!(api_post, restricted_res);

    Ok(())
}
