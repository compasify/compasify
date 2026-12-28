use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Attachment, AuditLog, Comment, ImportJob, ImportJobStatus, Issue, IssueLink, IssueSecurityLevel,
    IssueSecurityLevelMember, IssueSecurityScheme, IssueType, OrgRole, OrganizationMember, PersonalApiToken, Project,
    ProjectRole, ProjectRoleAssignment, SecurityMemberType, SubjectType, SystemSetting, User, Webhook, WebhookDelivery,
};
use hmac::{Hmac, KeyInit, Mac};
use laravel::http::Method;
use laravel::http::client;
use laravel::model::{create, update};
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::json;
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

fn verify_hmac(secret: &str, body: &[u8], header_sig: &str) -> bool {
    let Some(hex_sig) = header_sig.strip_prefix("sha256=") else {
        return false;
    };
    let Ok(sig_bytes) = hex::decode(hex_sig) else {
        return false;
    };
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(body);
    mac.verify_slice(&sig_bytes).is_ok()
}

async fn enable_sync_jira(owner: &User, org_id: u64) -> laravel::Result<()> {
    let org = org_id as i64;
    for change in [
        json!({"action":"install"}),
        json!({"action":"configure","settings":{"grants":["sync:read"],"config":{"source_verified":true},"secrets":{},"activate_required":false}}),
        json!({"action":"enable"}),
    ] {
        let mut command = laravel::db::query!(
            "SELECT jsonb_build_object('organization_id',{org}::bigint,'project_id',NULL::bigint,
            'app',p.app,'catalog_revision',p.revision,'org_revision',COALESCE(r.revision,0),'revision',COALESCE(r.revision,0))
            FROM app_products p LEFT JOIN app_scopes r ON r.app=p.app AND r.org={org} AND r.scope=0 WHERE p.app='sync-jira'"
        )
        .scalar::<serde_json::Value>()
        .await?
        .or_abort(404)?;
        command["change"] = change;
        Box::pin(app::actions::apps::catalog::tenant(
            owner,
            org_id,
            serde_json::from_value(command).unwrap(),
        ))
        .await?;
    }
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn jira_imports_keep_rows_and_report_workflow_fallbacks(app: Application) -> laravel::Result<()> {
    use app::models::{Status, StatusCategory, Workflow, WorkflowTransition};
    use laravel::model::update;
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Import checks", Some("import-checks")).await?;
    enable_sync_jira(&owner, org.id).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"IMP","name":"Import","template":"scrum"}))
        .await
        .assert_redirect();
    let wf = Workflow::first_where(Workflow::organization_id.eq(org.id) & Workflow::is_default.eq(true))
        .await?
        .unwrap();
    let done = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("done"))
        .await?
        .unwrap();
    let todo = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("to-do"))
        .await?
        .unwrap();
    let progress = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("in-progress"))
        .await?
        .unwrap();
    for mut edge in WorkflowTransition::query()
        .filter(WorkflowTransition::workflow_id.eq(wf.id) & WorkflowTransition::to_status_id.eq(done.id))
        .get()
        .await?
    {
        update!(edge {
            validators: json!([{"type":"handoff","version":1,"outputs":["spec"]}])
        })
        .await?;
    }
    create!(Status {
        organization_id: org.id,
        name: "Outside",
        slug: "outside",
        category: StatusCategory::Done,
        is_system: false
    })
    .await?;
    let json_payload = json!({"projects":[{"key":"IMP","issues":[
        {"key":"OLD-1","summary":"Custom","status":{"name":"Legacy QA"}},
        {"key":"OLD-2","summary":"Gated","status":"Done"},
        {"key":"OLD-3","summary":"Allowed","status":"In Progress"},
        {"key":"OLD-4","summary":"Other workflow","status":"Outside"}
    ]}]})
    .to_string();
    let csv = "Issue key,Project key,Summary,Status\nOLD-1,IMP,Custom,Legacy QA\nOLD-2,IMP,Gated,Done\nOLD-3,IMP,Allowed,In Progress\nOLD-4,IMP,Other workflow,Outside\n";
    for (source, payload) in [("jira_json", json_payload.as_str()), ("jira_csv", csv)] {
        app.post("/admin/importer")
            .acting_as(&owner)
            .json(json!({"source_type":source,"payload":payload}))
            .await
            .assert_created();
        let job = ImportJob::query()
            .filter(ImportJob::organization_id.eq(org.id))
            .order_by(ImportJob::id.desc())
            .first()
            .await?
            .unwrap();
        assert_eq!(job.status, ImportJobStatus::Completed);
        assert_eq!(job.summary["issues_imported"], 4);
        let warnings = job.error_log.as_array().unwrap();
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        for (key, status, original) in [
            ("OLD-1", todo.id, "Legacy QA"),
            ("OLD-2", todo.id, "Done"),
            ("OLD-3", progress.id, ""),
            ("OLD-4", todo.id, "Outside"),
        ] {
            let new_key = job.summary["key_map"][key].as_str().unwrap();
            let row = Issue::first_where(Issue::organization_id.eq(org.id) & Issue::key.eq(new_key))
                .await?
                .unwrap();
            assert_eq!(row.status_id, status);
            if !original.is_empty() {
                assert!(warnings.iter().filter_map(|v| v.as_str()).any(|s| s.contains(key)
                    && s.contains(new_key)
                    && s.contains(original)
                    && s.contains("initial status")));
            }
        }
    }
    assert!(
        Status::first_where(Status::organization_id.eq(org.id) & Status::name.eq("Legacy QA"))
            .await?
            .is_none()
    );
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn jira_json_and_csv_importer_creates_projects_users_issues_comments_links_attachments(
    app: Application,
) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let s3_disk = storage::fake("s3")?;
    let mut settings = SystemSetting::current().await?;
    update!(settings { storage_driver: "s3" }).await?;
    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Migration Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    // Unauthorized member gets 403
    app.post("/admin/importer")
        .acting_as(&member)
        .json(json!({ "source_type": "jira_json", "payload": "{}" }))
        .await
        .assert_forbidden();

    // Owner also gets 403 until sync-jira app is installed and enabled
    app.post("/admin/importer")
        .acting_as(&owner)
        .json(json!({ "source_type": "jira_json", "payload": "{}" }))
        .await
        .assert_forbidden();

    enable_sync_jira(&owner, org.id).await?;

    let jira_json_payload = json!({
        "users": [
            { "email": "migrated.alice@example.com", "displayName": "Migrated Alice" },
            { "email": "migrated.bob@example.com", "displayName": "Migrated Bob" }
        ],
        "projects": [
            {
                "key": "MIG",
                "name": "Migrated Legacy",
                "template": "scrum",
                "issues": [
                    {
                        "key": "OLD-10",
                        "summary": "Migrated Epic Story",
                        "description": "Imported from Jira Cloud",
                        "issueType": "Story",
                        "status": "In Progress",
                        "priority": "High",
                        "reporter": "migrated.alice@example.com",
                        "assignee": "migrated.bob@example.com",
                        "labels": ["imported", "cloud"],
                        "comments": [
                            { "author": "migrated.bob@example.com", "body": "Working on this migration." }
                        ],
                        "attachments": [
                            { "filename": "spec.txt", "mimeType": "text/plain", "content": "hello-jira-attachment" }
                        ]
                    },
                    {
                        "key": "OLD-11",
                        "summary": "Blocked Followup Bug",
                        "issueType": "Bug",
                        "status": "To Do",
                        "priority": "Medium",
                        "reporter": "migrated.alice@example.com",
                        "links": [
                            { "type": "blocks", "targetKey": "OLD-10" }
                        ]
                    }
                ]
            }
        ]
    });

    app.post("/admin/importer")
        .acting_as(&owner)
        .json(json!({
            "source_type": "jira_json",
            "payload": jira_json_payload.to_string(),
        }))
        .await
        .assert_status(201);

    let json_job = ImportJob::query()
        .filter(ImportJob::organization_id.eq(org.id))
        .order_by(ImportJob::id.desc())
        .first()
        .await?
        .expect("import job created");
    assert_eq!(json_job.status, ImportJobStatus::Completed);
    assert_eq!(json_job.progress_percent, 100);
    let archive = json_job
        .file_path
        .strip_prefix("s3:")
        .expect("the worker reads the archive from the bucket");
    s3_disk.assert_exists(archive).await;

    // Status polling JSON endpoint
    app.get(format!("/admin/importer/{}", json_job.id))
        .acting_as(&owner)
        .await
        .assert_ok();

    let mig_project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("MIG"))
        .await?
        .expect("MIG project created");
    let imported_issues = Issue::query()
        .filter(Issue::project_id.eq(mig_project.id))
        .order_by(Issue::id.asc())
        .get()
        .await?;
    assert_eq!(imported_issues.len(), 2);

    let first_issue = &imported_issues[0];
    let comments = Comment::query()
        .filter(Comment::issue_id.eq(first_issue.id))
        .get()
        .await?;
    assert_eq!(comments.len(), 1);
    assert!(comments[0].body_text.contains("Working on this migration"));

    let attachments = Attachment::query()
        .filter(Attachment::issue_id.eq(first_issue.id))
        .get()
        .await?;
    assert_eq!(attachments.len(), 1);
    assert_eq!(attachments[0].filename, "spec.txt");
    assert_eq!(attachments[0].storage_disk, "s3");
    s3_disk.assert_exists(&attachments[0].storage_path).await;

    let links = IssueLink::query()
        .filter(IssueLink::source_issue_id.eq(imported_issues[1].id))
        .get()
        .await?;
    assert_eq!(links.len(), 1);

    // Now test Jira CSV import
    let csv_payload = "\
Issue key,Project key,Summary,Issue Type,Status,Priority,Reporter,Assignee,Comment,Outward issue link (Blocks)
CSV-1,CSVIMP,Imported CSV Bug,Bug,To Do,High,migrated.alice@example.com,migrated.bob@example.com,First CSV comment,CSV-2
CSV-2,CSVIMP,Target CSV Task,Task,Done,Low,migrated.alice@example.com,,,
";

    app.post("/admin/importer")
        .acting_as(&owner)
        .json(json!({
            "source_type": "jira_csv",
            "payload": csv_payload,
        }))
        .await
        .assert_status(201);

    let csv_project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("CSVIMP"))
        .await?
        .expect("CSVIMP project created");
    let csv_issues = Issue::query()
        .filter(Issue::project_id.eq(csv_project.id))
        .get()
        .await?;
    assert_eq!(csv_issues.len(), 2);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn global_audit_log_and_outbound_webhooks_with_hmac(app: Application) -> laravel::Result<()> {
    let http = client::fake().with("receiver.example.test/*", json!({ "accepted": true }));

    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Audit Webhook Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    // Member gets 403 on Audit Log and Webhooks
    app.get("/admin/audit-log").acting_as(&member).await.assert_forbidden();
    app.post("/admin/webhooks")
        .acting_as(&member)
        .json(json!({ "name": "Nope", "url": "https://receiver.example.test/hook", "secret": "s" }))
        .await
        .assert_forbidden();

    // Admin creates permission scheme -> must appear in Global Audit Log
    app.post("/organizations/permission-schemes")
        .acting_as(&owner)
        .json(json!({ "name": "Audited Scheme", "description": "Testing audit trail" }))
        .await
        .assert_redirect();

    // SSRF protection rejects localhost / private / metadata webhook URLs
    for bad_url in [
        "http://127.0.0.1:8080/hook",
        "http://169.254.169.254/latest/meta-data",
        "http://localhost:5432/leak",
        "http://redis:6379/",
    ] {
        app.post("/admin/webhooks")
            .acting_as(&owner)
            .json(json!({
                "name": "Blocked SSRF",
                "url": bad_url,
                "secret": "s"
            }))
            .await
            .assert_status(422);
    }

    // Admin creates outbound webhook with HMAC secret
    app.post("/admin/webhooks")
        .acting_as(&owner)
        .json(json!({
            "name": "Events Receiver",
            "url": "https://receiver.example.test/events",
            "secret": "wh-hmac-secret-99",
            "events": ["issue.created", "issue.updated", "issue.commented"],
            "is_active": true
        }))
        .await
        .assert_status(201);

    let hook = Webhook::first_where(Webhook::organization_id.eq(org.id) & Webhook::name.eq("Events Receiver"))
        .await?
        .unwrap();

    // Create project & issue -> fires webhook with HMAC-SHA256 signature
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "AUD", "name": "Audit Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("AUD"))
        .await?
        .unwrap();
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();

    let _issue = create_issue(CreateIssueParams {
        project,
        reporter: owner.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "Webhook Trigger Issue".to_owned(),
        description_json: None,
        assignee_id: None,
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: None,
        original_estimate_minutes: None,
        start_date: None,
        due_date: None,
        labels: vec![],
        component_ids: vec![],
        fix_version_ids: vec![],
        affects_version_ids: vec![],
        automation_depth: 0,
    })
    .await?;

    http.assert_sent(|req| {
        req.method() == Method::POST
            && req.url() == "https://receiver.example.test/events"
            && req.header("X-Compasify-Event") == Some("issue.created")
            && req
                .header("X-Compasify-Signature")
                .is_some_and(|sig| verify_hmac("wh-hmac-secret-99", req.body(), sig))
    });

    let deliveries = WebhookDelivery::query()
        .filter(WebhookDelivery::webhook_id.eq(hook.id))
        .get()
        .await?;
    assert_eq!(deliveries.len(), 1);
    assert_eq!(deliveries[0].response_status, Some(200));

    let audit_count = AuditLog::query()
        .filter(AuditLog::organization_id.eq(org.id))
        .count()
        .await?;
    assert!(
        audit_count >= 3,
        "audit log must capture permission scheme, webhook, and project mutations"
    );

    app.get("/admin/audit-log?category=permissions")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Admin/AuditLog")
        .has("logs");

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn openapi_spec_docs_and_rest_api_v1_end_to_end(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "API v1 Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    // OpenAPI 3.1 JSON + Interactive docs
    let spec: serde_json::Value = app.get("/api/v1/openapi.json").await.assert_ok().json();
    assert_eq!(spec["openapi"], "3.1.0");
    assert!(spec["servers"][0]["url"].as_str().unwrap_or("").ends_with("/api/v1"));
    assert!(spec["paths"]["/issues/search"].is_object());
    assert!(spec["paths"]["/projects"].is_object());

    let docs_html = app.get("/api/v1/docs").await.assert_ok().text().to_owned();
    assert!(docs_html.contains("/api/v1/openapi.json"));

    // Unauthenticated API v1 request returns 401
    app.get("/api/v1/me").await.assert_unauthorized();

    // Create Personal API tokens for owner & member
    let owner_raw = "jc_test_owner_token_123456";
    let member_raw = "jc_test_member_token_654321";
    create!(PersonalApiToken {
        user_id: owner.id,
        name: "Owner CLI Token",
        token_prefix: "jc_test_owne",
        token_hash: &hex::encode(Sha256::digest(owner_raw.as_bytes())),
        scopes: laravel::db::Json(vec!["read".to_owned(), "write".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    create!(PersonalApiToken {
        user_id: member.id,
        name: "Member CLI Token",
        token_prefix: "jc_test_memb",
        token_hash: &hex::encode(Sha256::digest(member_raw.as_bytes())),
        scopes: laravel::db::Json(vec!["read".to_owned(), "write".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;

    let owner_auth = format!("Bearer {owner_raw}");
    let member_auth = format!("Bearer {member_raw}");

    let me: serde_json::Value = app
        .get("/api/v1/me")
        .header("Authorization", &owner_auth)
        .await
        .assert_ok()
        .json();
    assert_eq!(me["active_organization"]["id"], org.id);

    // Member without org admin permission gets 403 creating org webhooks via API v1
    app.post("/api/v1/webhooks")
        .header("Authorization", &member_auth)
        .json(json!({ "name": "Blocked", "url": "https://receiver.example.test/blocked", "secret": "s" }))
        .await
        .assert_forbidden();

    app.post("/api/v1/projects")
        .header("Authorization", &member_auth)
        .json(json!({ "key": "DENY", "name": "Blocked project", "template": "scrum" }))
        .await
        .assert_forbidden();

    // Owner creates project via API v1
    let proj_json: serde_json::Value = app
        .post("/api/v1/projects")
        .header("Authorization", &owner_auth)
        .json(json!({ "key": "API", "name": "API Project", "template": "scrum" }))
        .await
        .assert_status(201)
        .json();
    let project_id = proj_json["id"].as_u64().unwrap();

    // Member without a role on the project gets 403 updating or deleting it
    app.patch(format!("/api/v1/projects/{project_id}"))
        .header("Authorization", &member_auth)
        .json(json!({ "name": "Hijacked" }))
        .await
        .assert_forbidden();

    // Grant member Developers role so member can work in project
    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id,
        project_role_id: devs_role.id,
        subject_type: SubjectType::User,
        subject_id: member.id,
    })
    .await?;

    // List & update project
    let listed_projs: serde_json::Value = app
        .get("/api/v1/projects")
        .header("Authorization", &owner_auth)
        .await
        .assert_ok()
        .json();
    assert!(listed_projs.as_array().unwrap().iter().any(|p| p["key"] == "API"));

    app.patch(format!("/api/v1/projects/{project_id}"))
        .header("Authorization", &owner_auth)
        .json(json!({ "name": "API Project Updated" }))
        .await
        .assert_ok();

    // Create issue via API v1, search via CQL, update, transition, comment, worklog
    let created_issue: serde_json::Value = app
        .post("/api/v1/issues")
        .header("Authorization", &owner_auth)
        .json(json!({
            "project_id": project_id,
            "summary": "Build REST client SDK",
            "description": "Support Bearer tokens"
        }))
        .await
        .assert_status(201)
        .json();
    let issue_key = created_issue["key"].as_str().unwrap().to_owned();

    let search_res: serde_json::Value = app
        .get("/api/v1/issues/search?cql=project%20%3D%20API")
        .header("Authorization", &owner_auth)
        .await
        .assert_ok()
        .json();
    assert_eq!(search_res["total"], 1);

    app.patch(format!("/api/v1/issues/{issue_key}"))
        .header("Authorization", &owner_auth)
        .json(json!({ "summary": "Build REST client SDK v2" }))
        .await
        .assert_ok();

    app.post(format!("/api/v1/issues/{issue_key}/transitions"))
        .header("Authorization", &owner_auth)
        .json(json!({ "status_name": "In Progress" }))
        .await
        .assert_ok();

    app.post(format!("/api/v1/issues/{issue_key}/comments"))
        .header("Authorization", &owner_auth)
        .json(json!({ "body": "Shipped endpoint coverage" }))
        .await
        .assert_status(201);

    app.post(format!("/api/v1/issues/{issue_key}/worklogs"))
        .header("Authorization", &owner_auth)
        .json(json!({ "time_spent": "1h 30m", "description": "API implementation" }))
        .await
        .assert_status(201);

    let fetched: serde_json::Value = app
        .get(format!("/api/v1/issues/{issue_key}"))
        .header("Authorization", &owner_auth)
        .await
        .assert_ok()
        .json();
    assert_eq!(fetched["summary"], "Build REST client SDK v2");

    let comments_list: serde_json::Value = app
        .get(format!("/api/v1/issues/{issue_key}/comments"))
        .header("Authorization", &owner_auth)
        .await
        .assert_ok()
        .json();
    assert_eq!(comments_list.as_array().unwrap().len(), 1);

    let worklogs_list: serde_json::Value = app
        .get(format!("/api/v1/issues/{issue_key}/worklogs"))
        .header("Authorization", &owner_auth)
        .await
        .assert_ok()
        .json();
    assert_eq!(worklogs_list.as_array().unwrap().len(), 1);

    // Sprints, Boards, Filters, Dashboards, Webhooks via API v1
    app.post(format!("/api/v1/projects/{project_id}/sprints"))
        .header("Authorization", &owner_auth)
        .json(json!({
            "name": "Reversed dates", "start_date": "2026-12-12T00:00:00Z", "end_date": "2026-12-10T00:00:00Z",
        }))
        .await
        .assert_unprocessable();
    app.post(format!("/api/v1/projects/{project_id}/sprints"))
        .header("Authorization", &owner_auth)
        .json(json!({ "name": "API Sprint 1", "goal": "Ship v1" }))
        .await
        .assert_status(201);

    let sprints: serde_json::Value = app
        .get(format!("/api/v1/projects/{project_id}/sprints"))
        .header("Authorization", &owner_auth)
        .await
        .assert_ok()
        .json();
    assert_eq!(sprints.as_array().unwrap().len(), 1);

    app.post("/api/v1/filters")
        .header("Authorization", &owner_auth)
        .json(json!({ "name": "API Open", "cql": "project = API" }))
        .await
        .assert_status(201);
    app.get("/api/v1/filters")
        .header("Authorization", &owner_auth)
        .await
        .assert_ok();

    app.post("/api/v1/dashboards")
        .header("Authorization", &owner_auth)
        .json(json!({ "name": "API Ops Board" }))
        .await
        .assert_status(201);
    app.get("/api/v1/dashboards")
        .header("Authorization", &owner_auth)
        .await
        .assert_ok();

    let created_wh: serde_json::Value = app
        .post("/api/v1/webhooks")
        .header("Authorization", &owner_auth)
        .json(json!({
            "name": "API Hook",
            "url": "https://receiver.example.test/api-hook",
            "secret": "sec",
            "events": ["issue.created"]
        }))
        .await
        .assert_status(201)
        .json();
    let wh_id = created_wh["id"].as_u64().unwrap();

    app.get("/api/v1/webhooks")
        .header("Authorization", &owner_auth)
        .await
        .assert_ok();
    app.delete(format!("/api/v1/webhooks/{wh_id}"))
        .header("Authorization", &owner_auth)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn webhooks_receive_restricted_issues_only_when_their_creator_may_view_them(
    app: Application,
) -> laravel::Result<()> {
    let _http = client::fake().with("receiver.example.test/*", json!({ "accepted": true }));

    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Restricted Webhook Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Admin,
        joined_at: laravel::now(),
    })
    .await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "RST", "name": "Restricted Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let mut project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("RST"))
        .await?
        .unwrap();
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();

    let mut hooks = Vec::new();
    for creator in [&owner, &member] {
        hooks.push(
            create!(Webhook {
                organization_id: org.id,
                project_id: None,
                name: format!("Hook of {}", creator.id),
                url: "https://receiver.example.test/events",
                secret: "wh-restricted",
                events: json!(["issue.created", "issue.updated", "issue.commented"]),
                is_active: true,
                created_by: creator.id,
            })
            .await?,
        );
    }
    let new_issue = async |project: &Project, summary: &str| {
        app.post(format!("/projects/{}/issues", project.id))
            .acting_as(&owner)
            .header("accept", "application/json")
            .json(json!({ "summary": summary, "issue_type_id": task_type.id }))
            .await;
        Issue::first_where(Issue::project_id.eq(project.id) & Issue::summary.eq(summary)).await
    };
    let received = async |hook: &Webhook| {
        WebhookDelivery::query()
            .filter(WebhookDelivery::webhook_id.eq(hook.id))
            .count()
            .await
    };

    new_issue(&project, "Open issue").await?.unwrap();
    assert_eq!(received(&hooks[0]).await?, 1);
    assert_eq!(
        received(&hooks[1]).await?,
        1,
        "issues without a level reach every webhook"
    );

    let scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Owner only",
        description: None,
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Owner only",
        description: None,
        is_default: true,
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: level.id,
        member_type: SecurityMemberType::User,
        member_id: Some(owner.id),
    })
    .await?;
    update!(project {
        issue_security_scheme_id: Some(scheme.id)
    })
    .await?;

    let secret = new_issue(&project, "Secret issue").await?.unwrap();
    assert_eq!(secret.security_level_id, Some(level.id));
    app.patch(format!("/issues/{}", secret.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({ "summary": "Secret issue, renamed" }))
        .await
        .assert_ok();
    app.post(format!("/issues/{}/comments", secret.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({ "body_text": "Secret comment" }))
        .await
        .assert_successful();

    assert_eq!(received(&hooks[0]).await?, 4, "created, updated and commented");
    assert_eq!(received(&hooks[1]).await?, 1, "nothing about the restricted issue");
    Ok(())
}
