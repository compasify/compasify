use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{Issue, OrgRole, OrganizationMember, Project, ProjectRole, ProjectRoleAssignment, SubjectType, User};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use laravel::model::create;
use laravel::testing::prelude::*;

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
