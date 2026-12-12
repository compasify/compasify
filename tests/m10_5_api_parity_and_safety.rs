use app::actions::issues::create::{CreateIssueParams, create_issue_with_options};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    AuditLog, AutomationRule, AutomationRuleRun, AutomationRunStatus, Issue, IssueSecurityLevel,
    IssueSecurityLevelMember, IssueSecurityScheme, IssueType, OrgRole, OrganizationMember, PersonalApiToken, Project,
    ProjectRole, ProjectRoleAssignment, SecurityMemberType, SubjectType, User,
};
use app::support::provenance::{self, ActorType};
use laravel::db::Json as DbJson;
use laravel::http::client::Attachment;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use pm_sched::core::{
    Duration as SchedDuration, DurationUnit, Link, Minutes, Moment, ProjectInit, ScheduleAnchor, Task, TaskUid,
    TimeBasis,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

async fn create_api_token(user: &User, name: &str) -> laravel::Result<String> {
    let raw = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(raw.as_bytes()));
    let prefix = raw[..12].to_owned();
    create!(PersonalApiToken {
        user_id: user.id,
        name,
        token_prefix: &prefix,
        token_hash: &hash,
        scopes: DbJson(vec!["read".to_owned(), "write".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    Ok(raw)
}

async fn setup_workspace(
    app: &Application,
) -> laravel::Result<(
    User,
    User,
    User,
    app::models::Organization,
    Project,
    String,
    String,
    String,
)> {
    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let outsider = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "API Parity Org", None).await?;
    let _other_org = create_organization_with_defaults(&outsider, "Outsider Org", None).await?;

    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "API", "name": "API Parity Project", "template": "scrum" }))
        .await
        .assert_redirect();

    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("API"))
        .await?
        .expect("project created");

    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .expect("developers role");
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: devs_role.id,
        subject_type: SubjectType::User,
        subject_id: member.id,
    })
    .await?;

    let owner_token = create_api_token(&owner, "Owner Token").await?;
    let member_token = create_api_token(&member, "Member Token").await?;
    let outsider_token = create_api_token(&outsider, "Outsider Token").await?;

    Ok((
        owner,
        member,
        outsider,
        org,
        project,
        owner_token,
        member_token,
        outsider_token,
    ))
}

fn build_sched_project(duration_hours: i64) -> pm_sched::Project {
    let start: Moment = "2027-01-04T08:00".parse().unwrap();
    let mut project = pm_sched::Project::new(ProjectInit {
        name: "API Schedule".into(),
        anchor: ScheduleAnchor::FromStart(start),
        current_date: start,
        calendar_names: Default::default(),
    });
    let mut t1 = Task::new(TaskUid::new(1), "Design".into(), &project.options);
    t1.duration = SchedDuration::new(
        Minutes::new(duration_hours * 60),
        DurationUnit::Hour,
        TimeBasis::Working,
        false,
    )
    .unwrap();
    let mut t2 = Task::new(TaskUid::new(2), "Build".into(), &project.options);
    t2.duration = SchedDuration::new(Minutes::new(8 * 60), DurationUnit::Hour, TimeBasis::Working, false).unwrap();
    t2.predecessors.push(Link::finish_to_start(TaskUid::new(1)));
    project.tasks.push(t1).unwrap();
    project.tasks.push(t2).unwrap();
    project
}

#[laravel::test(app = app::testing::create)]
async fn rest_api_v1_parity_covers_issue_extras_docs_goals_forms_calendar_planning_and_openapi(
    app: Application,
) -> laravel::Result<()> {
    let (owner, member, _outsider, org, mut project, owner_tok, member_tok, outsider_tok) = setup_workspace(&app).await?;
    let auth_owner = format!("Bearer {owner_tok}");
    let auth_member = format!("Bearer {member_tok}");
    let auth_outsider = format!("Bearer {outsider_tok}");

    // 1. OpenAPI 3.1 spec documents new M8/M9/M10 + Issue extras + safety headers
    let spec: Value = app.get("/api/v1/openapi.json").await.assert_ok().json();
    assert_eq!(spec["openapi"], "3.1.0");
    let paths = spec["paths"].as_object().expect("paths object");
    for expected in [
        "/issues/{key}/transitions",
        "/issues/{key}/attachments",
        "/issues/{key}/links",
        "/issues/{key}/watchers",
        "/issues/{key}/subtasks",
        "/docs/{page}",
        "/docs/{page}/versions",
        "/docs/{page}/comments",
        "/docs/{page}/links",
        "/goals",
        "/goals/{goal}/key-results",
        "/projects/{project}/forms",
        "/projects/{project}/calendar",
        "/projects/{project}/plans",
        "/projects/{project}/baselines",
        "/projects/{project}/capacity",
        "/projects/{project}/schedule/what-if",
        "/projects/{project}/schedule/explain-date",
    ] {
        assert!(paths.contains_key(expected), "OpenAPI missing path {expected}");
    }
    assert!(spec["components"]["parameters"]["IdempotencyKey"].is_object());
    assert!(spec["components"]["headers"]["X-RateLimit-Limit"].is_object());

    // 2. Issue Extras: transitions metadata, watchers, subtasks, links (with cycle rejection), attachments
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();

    let issue1: Value = app
        .post("/api/v1/issues")
        .header("authorization", &auth_owner)
        .json(json!({
            "project_id": project.id,
            "issue_type_id": task_type.id,
            "summary": "Parent API Issue",
            "start_date": "2027-01-05",
            "due_date": "2027-01-12"
        }))
        .await
        .assert_status(201)
        .json();
    let key1 = issue1["key"].as_str().unwrap().to_owned();

    let issue2: Value = app
        .post("/api/v1/issues")
        .header("authorization", &auth_owner)
        .json(json!({
            "project_id": project.id,
            "issue_type_id": task_type.id,
            "summary": "Linked Target Issue"
        }))
        .await
        .assert_status(201)
        .json();
    let key2 = issue2["key"].as_str().unwrap().to_owned();

    // Transitions metadata
    let transitions: Value = app
        .get(format!("/api/v1/issues/{key1}/transitions"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert!(transitions["transitions"].is_array());
    assert!(!transitions["transitions"].as_array().unwrap().is_empty());

    // Watchers
    app.post(format!("/api/v1/issues/{key1}/watchers"))
        .header("authorization", &auth_member)
        .json(json!({}))
        .await
        .assert_ok();
    let watchers: Value = app
        .get(format!("/api/v1/issues/{key1}/watchers"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert!(watchers["count"].as_u64().unwrap() >= 2);
    app.delete(format!("/api/v1/issues/{key1}/watchers"))
        .header("authorization", &auth_member)
        .await
        .assert_ok();

    // Sub-tasks
    let subtask: Value = app
        .post(format!("/api/v1/issues/{key1}/subtasks"))
        .header("authorization", &auth_owner)
        .json(json!({ "summary": "API Created Subtask" }))
        .await
        .assert_status(201)
        .json();
    assert_eq!(subtask["parent_id"], issue1["id"]);
    let subtasks: Value = app
        .get(format!("/api/v1/issues/{key1}/subtasks"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(subtasks.as_array().unwrap().len(), 1);

    // Issue Links + cycle guard
    let link: Value = app
        .post(format!("/api/v1/issues/{key1}/links"))
        .header("authorization", &auth_owner)
        .json(json!({ "target_key": &key2, "link_type": "blocks" }))
        .await
        .assert_status(201)
        .json();
    let link_id = link["id"].as_u64().unwrap();

    // Reverse blocks link closes a cycle -> 422
    app.post(format!("/api/v1/issues/{key2}/links"))
        .header("authorization", &auth_owner)
        .json(json!({ "target_key": &key1, "link_type": "blocks" }))
        .await
        .assert_status(422);

    let links: Value = app
        .get(format!("/api/v1/issues/{key1}/links"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(links["outward"].as_array().unwrap().len(), 1);
    app.delete(format!("/api/v1/issues/{key1}/links/{link_id}"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok();

    // Attachments (multipart upload, list, download, delete)
    let uploaded: Value = app
        .post(format!("/api/v1/issues/{key1}/attachments"))
        .header("authorization", &auth_owner)
        .attach(
            "file",
            Attachment::from_data(b"hello api attachment".as_slice(), "spec.txt"),
        )
        .await
        .assert_status(201)
        .json();
    let att_id = uploaded["id"].as_u64().unwrap();
    let att_list: Value = app
        .get(format!("/api/v1/issues/{key1}/attachments"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(att_list.as_array().unwrap().len(), 1);
    app.get(format!("/api/v1/issues/{key1}/attachments/{att_id}"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok();
    app.delete(format!("/api/v1/issues/{key1}/attachments/{att_id}"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok();

    // 3. M8 Native Docs: pages, versions, comments, issue links
    let page: Value = app
        .post(format!("/api/v1/projects/{}/docs", project.id))
        .header("authorization", &auth_owner)
        .json(json!({ "title": "API Architecture Doc", "content_text": "Initial version body" }))
        .await
        .assert_status(201)
        .json();
    let page_id = page["id"].as_u64().unwrap();

    // Update with content + optimistic lock conflict check
    let updated_page: Value = app
        .patch(format!("/api/v1/docs/{page_id}"))
        .header("authorization", &auth_owner)
        .json(json!({
            "title": "API Architecture Doc v2",
            "content_text": "Updated body content",
            "expected_version": page["content_version"]
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(updated_page["title"], "API Architecture Doc v2");

    // Stale expected_version -> 409 Conflict
    app.patch(format!("/api/v1/docs/{page_id}"))
        .header("authorization", &auth_owner)
        .json(json!({
            "content_text": "Stale overwrite",
            "expected_version": 0
        }))
        .await
        .assert_status(409);

    // Versions snapshot, show, restore
    let snap: Value = app
        .post(format!("/api/v1/docs/{page_id}/versions"))
        .header("authorization", &auth_owner)
        .json(json!({}))
        .await
        .assert_status(201)
        .json();
    let version_id = snap["version"]["id"].as_u64().unwrap();
    let versions: Value = app
        .get(format!("/api/v1/docs/{page_id}/versions"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert!(versions["versions"].as_array().unwrap().len() >= 2);
    app.get(format!("/api/v1/docs/{page_id}/versions/{version_id}"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok();
    app.post(format!("/api/v1/docs/{page_id}/versions/{version_id}/restore"))
        .header("authorization", &auth_owner)
        .json(json!({}))
        .await
        .assert_ok();

    // Page Comments
    let p_comment: Value = app
        .post(format!("/api/v1/docs/{page_id}/comments"))
        .header("authorization", &auth_owner)
        .json(json!({ "body_text": "Looks solid via API" }))
        .await
        .assert_status(201)
        .json();
    let p_comment_id = p_comment["id"].as_u64().unwrap();
    app.patch(format!("/api/v1/docs/{page_id}/comments/{p_comment_id}"))
        .header("authorization", &auth_owner)
        .json(json!({ "body_text": "Edited via API" }))
        .await
        .assert_ok();
    let p_comments: Value = app
        .get(format!("/api/v1/docs/{page_id}/comments"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(p_comments["comments"].as_array().unwrap().len(), 1);
    app.delete(format!("/api/v1/docs/{page_id}/comments/{p_comment_id}"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok();

    // Convert doc section to issue & check page links
    let converted: Value = app
        .post(format!("/api/v1/docs/{page_id}/convert-to-issue"))
        .header("authorization", &auth_owner)
        .json(json!({ "project_id": project.id, "summary": "From Doc Action Item" }))
        .await
        .assert_status(201)
        .json();
    assert!(converted["issue_key"].as_str().unwrap().starts_with("API-"));
    let doc_links: Value = app
        .get(format!("/api/v1/docs/{page_id}/links"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(doc_links["issues"].as_array().unwrap().len(), 1);

    // 4. M9 Goals, Key Results, Forms & Calendar
    let goal: Value = app
        .post("/api/v1/goals")
        .header("authorization", &auth_owner)
        .json(json!({
            "title": "Ship API Parity",
            "timeframe": "Q1 2027",
            "project_id": project.id
        }))
        .await
        .assert_status(201)
        .json();
    let goal_id = goal["id"].as_u64().unwrap();

    let kr: Value = app
        .post(format!("/api/v1/goals/{goal_id}/key-results"))
        .header("authorization", &auth_owner)
        .json(json!({
            "title": "100% OpenAPI coverage",
            "target_value": 100.0,
            "current_value": 50.0,
            "auto_calculate": false
        }))
        .await
        .assert_status(201)
        .json();
    let kr_id = kr["id"].as_u64().unwrap();
    app.patch(format!("/api/v1/goals/{goal_id}/key-results/{kr_id}"))
        .header("authorization", &auth_owner)
        .json(json!({ "current_value": 80.0 }))
        .await
        .assert_ok();
    let goal_show: Value = app
        .get(format!("/api/v1/goals/{goal_id}"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(goal_show["key_results"].as_array().unwrap().len(), 1);

    // Forms CRUD + Internal Submit
    let form_rec: Value = app
        .post(format!("/api/v1/projects/{}/forms", project.id))
        .header("authorization", &auth_owner)
        .json(json!({
            "title": "Bug Intake API",
            "issue_type_id": task_type.id,
            "fields_config": [
                { "field_key": "summary", "label": "Summary", "source": "standard", "required": true }
            ]
        }))
        .await
        .assert_status(201)
        .json();
    let form_id = form_rec["id"].as_u64().unwrap();
    let submitted: Value = app
        .post(format!("/api/v1/projects/{}/forms/{form_id}/submit", project.id))
        .header("authorization", &auth_member)
        .json(json!({ "summary": "Submitted through API Form" }))
        .await
        .assert_status(201)
        .json();
    assert!(submitted["issue"]["key"].as_str().unwrap().starts_with("API-"));

    // Calendar
    let cal: Value = app
        .get(format!("/api/v1/projects/{}/calendar?view=month&date=2027-01-10", project.id))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(cal["view"], "month");
    assert!(!cal["issues"].as_array().unwrap().is_empty());

    // 5. M10 Planning: Plans, Baselines, Capacity (with hourly_cents redaction), What-If, Explain-Date
    let plan: Value = app
        .post(format!("/api/v1/projects/{}/plans", project.id))
        .header("authorization", &auth_owner)
        .json(json!({ "name": "Q1 Delivery Plan" }))
        .await
        .assert_status(201)
        .json();
    let plan_id = plan["id"].as_u64().unwrap();
    app.patch(format!("/api/v1/projects/{}/plans/{plan_id}", project.id))
        .header("authorization", &auth_owner)
        .json(json!({ "shared": true }))
        .await
        .assert_ok();
    let plan_show: Value = app
        .get(format!("/api/v1/projects/{}/plans/{plan_id}", project.id))
        .header("authorization", &auth_member)
        .await
        .assert_ok()
        .json();
    assert_eq!(plan_show["plan"]["name"], "Q1 Delivery Plan");

    // Baselines
    app.post(format!("/api/v1/projects/{}/baselines", project.id))
        .header("authorization", &auth_member)
        .json(json!({ "slot": 1 }))
        .await
        .assert_forbidden();
    app.post(format!("/api/v1/projects/{}/baselines", project.id))
        .header("authorization", &auth_owner)
        .json(json!({ "slot": 1 }))
        .await
        .assert_status(201);
    let baselines: Value = app
        .get(format!("/api/v1/projects/{}/baselines", project.id))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(baselines["baselines"].as_array().unwrap().len(), 1);

    // Capacity rates & admin-only hourly_cents redaction
    app.post(format!("/api/v1/projects/{}/capacity/rates", project.id))
        .header("authorization", &auth_member)
        .json(json!({
            "resource": format!("member:{}", member.id),
            "effective_from": "2027-01-01",
            "minutes": 480,
            "points": 8,
            "hourly_cents": 12500
        }))
        .await
        .assert_forbidden();
    app.post(format!("/api/v1/projects/{}/capacity/rates", project.id))
        .header("authorization", &auth_owner)
        .json(json!({
            "resource": format!("member:{}", member.id),
            "effective_from": "2027-01-01",
            "minutes": 480,
            "points": 8,
            "hourly_cents": 12500
        }))
        .await
        .assert_status(201);

    let owner_cap: Value = app
        .get(format!("/api/v1/projects/{}/capacity", project.id))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(owner_cap["rates"][0]["hourly_cents"], 12500);
    let member_cap: Value = app
        .get(format!("/api/v1/projects/{}/capacity", project.id))
        .header("authorization", &auth_member)
        .await
        .assert_ok()
        .json();
    assert!(member_cap["rates"][0]["hourly_cents"].is_null());

    // Schedule What-If & Explain-Date
    let doc_a = build_sched_project(8);
    let doc_b = build_sched_project(16);
    let what_if_res: Value = app
        .post(format!("/api/v1/projects/{}/schedule/what-if", project.id))
        .header("authorization", &auth_owner)
        .json(json!({ "document": doc_a, "candidate": doc_b }))
        .await
        .assert_ok()
        .json();
    assert!(what_if_res.is_object());

    let explain_res: Value = app
        .post(format!("/api/v1/projects/{}/schedule/explain-date", project.id))
        .header("authorization", &auth_owner)
        .json(json!({ "document": build_sched_project(8), "task": 2 }))
        .await
        .assert_ok()
        .json();
    assert!(explain_res.is_object());

    // 6. Permission & Issue Security Isolation
    // Outsider in another org gets 404/403 across all new resources
    app.get(format!("/api/v1/docs/{page_id}"))
        .header("authorization", &auth_outsider)
        .await
        .assert_not_found();
    app.get(format!("/api/v1/goals/{goal_id}"))
        .header("authorization", &auth_outsider)
        .await
        .assert_not_found();
    app.get(format!("/api/v1/projects/{}/calendar", project.id))
        .header("authorization", &auth_outsider)
        .await
        .assert_not_found();
    app.get(format!("/api/v1/projects/{}/plans", project.id))
        .header("authorization", &auth_outsider)
        .await
        .assert_not_found();

    // Configure an issue security scheme with an Owner-Only level and verify restricted issue never leaks
    let sec_scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Restricted Scheme",
        description: None,
    })
    .await?;
    let sec_level = create!(IssueSecurityLevel {
        issue_security_scheme_id: sec_scheme.id,
        name: "Owner Only",
        description: None,
        is_default: false,
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: sec_level.id,
        member_type: SecurityMemberType::User,
        member_id: Some(owner.id),
    })
    .await?;
    update!(project {
        issue_security_scheme_id: Some(sec_scheme.id),
    })
    .await?;

    let secret_issue = create_issue_with_options(
        CreateIssueParams {
            project: project.clone(),
            reporter: owner.clone(),
            issue_type_id: task_type.id,
            status_id: None,
            priority_id: None,
            summary: "Top Secret Issue".to_owned(),
            description_json: None,
            assignee_id: None,
            team_id: None,
            parent_id: None,
            epic_id: None,
            story_points: None,
            original_estimate_minutes: None,
            start_date: Some("2027-01-06".parse().unwrap()),
            due_date: Some("2027-01-09".parse().unwrap()),
            labels: Vec::new(),
            component_ids: Vec::new(),
            fix_version_ids: Vec::new(),
            affects_version_ids: Vec::new(),
            automation_depth: 0,
        },
        None,
        serde_json::Map::new(),
        Some(sec_level.id),
    )
    .await?;

    // Recapture baseline 2 containing secret issue
    app.post(format!("/api/v1/projects/{}/baselines", project.id))
        .header("authorization", &auth_owner)
        .json(json!({ "slot": 2 }))
        .await
        .assert_status(201);

    // Member cannot see secret issue in Calendar or Baselines
    let member_cal: Value = app
        .get(format!("/api/v1/projects/{}/calendar?view=month&date=2027-01-10", project.id))
        .header("authorization", &auth_member)
        .await
        .assert_ok()
        .json();
    assert!(
        !member_cal["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["id"] == secret_issue.id),
        "restricted issue must not leak in calendar API"
    );

    let member_baselines: Value = app
        .get(format!("/api/v1/projects/{}/baselines", project.id))
        .header("authorization", &auth_member)
        .await
        .assert_ok()
        .json();
    for b in member_baselines["baselines"].as_array().unwrap() {
        assert!(
            !b["dates"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["id"] == secret_issue.id),
            "restricted issue must not leak in baselines API"
        );
    }

    // Cleanup checks
    app.delete(format!("/api/v1/projects/{}/plans/{plan_id}", project.id))
        .header("authorization", &auth_owner)
        .await
        .assert_ok();
    app.delete(format!("/api/v1/projects/{}/forms/{form_id}", project.id))
        .header("authorization", &auth_owner)
        .await
        .assert_ok();
    app.delete(format!("/api/v1/goals/{goal_id}/key-results/{kr_id}"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok();
    app.delete(format!("/api/v1/goals/{goal_id}"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok();
    app.delete(format!("/api/v1/docs/{page_id}"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn project_tokens_must_cover_every_plan_source_and_link_endpoint(app: Application) -> laravel::Result<()> {
    let (owner, _, _, org, project, raw, _, _) = setup_workspace(&app).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"SECOND", "name":"Second source", "template":"scrum"}))
        .await
        .assert_redirect();
    let mut other = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("SECOND"))
        .await?
        .unwrap();
    let mut token = PersonalApiToken::first_where(PersonalApiToken::user_id.eq(owner.id))
        .await?
        .unwrap();
    update!(token {
        project_ids: Some(DbJson(vec![project.id]))
    })
    .await?;
    let scoped = format!("Bearer {raw}");
    let full = format!("Bearer {}", create_api_token(&owner, "All projects").await?);

    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let mut issues = Vec::new();
    for project_id in [project.id, other.id, project.id] {
        let issue = app
            .post("/api/v1/issues")
            .header("authorization", &full)
            .json(json!({"project_id": project_id, "issue_type_id": task.id, "summary": "Dependency"}))
            .await
            .assert_created()
            .json();
        issues.push(issue);
    }
    let local = issues[0]["key"].as_str().unwrap();
    let remote = issues[1]["key"].as_str().unwrap();
    let links = format!("/api/v1/issues/{local}/links");
    let link = app
        .post(&links)
        .header("authorization", &scoped)
        .json(json!({"target_key": issues[2]["key"], "link_type": "blocks"}))
        .await
        .assert_created()
        .json();
    let listed = app.get(&links).header("authorization", &scoped).await.assert_ok().json();
    assert_eq!(listed["outward"][0]["id"], link["id"]);
    assert_eq!(listed["outward"][0]["target_key"], issues[2]["key"]);
    app.delete(format!("{links}/{}", link["id"]))
        .header("authorization", &scoped)
        .await
        .assert_ok();

    for body in [
        json!({"target_key": remote, "link_type": "blocks"}),
        json!({"target_issue_id": issues[1]["id"], "link_type": "blocks"}),
    ] {
        app.post(&links)
            .header("authorization", &scoped)
            .json(body)
            .await
            .assert_unprocessable();
    }
    for (source, target, direction) in [(local, remote, "outward"), (remote, local, "inward")] {
        let link = app
            .post(format!("/api/v1/issues/{source}/links"))
            .header("authorization", &full)
            .json(json!({"target_key": target, "link_type": "blocks"}))
            .await
            .assert_created()
            .json();
        app.get(&links)
            .header("authorization", &scoped)
            .await
            .assert_ok()
            .assert_json_path(direction, json!([]));
        let edge = format!("{links}/{}", link["id"]);
        app.delete(&edge)
            .header("authorization", &scoped)
            .await
            .assert_not_found();
        app.delete(&edge).header("authorization", &full).await.assert_ok();
    }

    let base = format!("/api/v1/projects/{}/plans", project.id);
    let plan = app
        .post(format!("/api/v1/projects/{}/plans", other.id))
        .header("authorization", &full)
        .json(json!({"name":"Cross-project"}))
        .await
        .assert_created()
        .json();
    let id = plan["id"].as_u64().unwrap();
    let url = format!("{base}/{id}");
    app.post(&base)
        .header("authorization", &scoped)
        .json(json!({"plan_id":id}))
        .await
        .assert_not_found();
    app.post(&base)
        .header("authorization", &full)
        .json(json!({"plan_id":id}))
        .await
        .assert_created();
    app.get(&base)
        .header("authorization", &scoped)
        .await
        .assert_ok()
        .assert_json_path("plans", json!([]));
    app.get(&url).header("authorization", &scoped).await.assert_not_found();
    app.patch(&url)
        .header("authorization", &scoped)
        .json(json!({"shared":true}))
        .await
        .assert_not_found();
    app.get(&url).header("authorization", &full).await.assert_ok();
    update!(other {
        archived_at: Some(laravel::now())
    })
    .await?;
    app.delete(&url)
        .header("authorization", &scoped)
        .await
        .assert_not_found();
    app.delete(&url).header("authorization", &full).await.assert_ok();
    let local_plan = app
        .post(&base)
        .header("authorization", &scoped)
        .json(json!({"name":"Local plan"}))
        .await
        .assert_created()
        .json();
    app.get(format!("{base}/{}", local_plan["id"]))
        .header("authorization", &scoped)
        .await
        .assert_ok()
        .assert_json_path("plan.name", "Local plan");
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn idempotency_key_replays_mutations_and_rejects_payload_conflicts(app: Application) -> laravel::Result<()> {
    let (_owner, _member, _outsider, _org, project, owner_tok, member_tok, _outsider_tok) =
        setup_workspace(&app).await?;
    let auth_owner = format!("Bearer {owner_tok}");
    let auth_member = format!("Bearer {member_tok}");

    let payload = json!({
        "project_id": project.id,
        "summary": "Idempotent Issue"
    });

    // First POST creates the issue and marks Idempotency-Replayed: false
    let res1 = app
        .post("/api/v1/issues")
        .header("authorization", &auth_owner)
        .header("idempotency-key", "idem-issue-create-001")
        .json(payload.clone())
        .await;
    res1.assert_status(201)
        .assert_header("idempotency-key", "idem-issue-create-001")
        .assert_header("idempotency-replayed", "false");
    let body1: Value = res1.json();

    // Second POST with same key + same payload replays identical 201 response without duplicating DB rows
    let res2 = app
        .post("/api/v1/issues")
        .header("authorization", &auth_owner)
        .header("idempotency-key", "idem-issue-create-001")
        .json(payload)
        .await;
    res2.assert_status(201)
        .assert_header("idempotency-key", "idem-issue-create-001")
        .assert_header("idempotency-replayed", "true");
    let body2: Value = res2.json();
    assert_eq!(body1["id"], body2["id"]);
    assert_eq!(body1["key"], body2["key"]);

    let count = Issue::query().filter(Issue::project_id.eq(project.id)).count().await?;
    assert_eq!(count, 1, "idempotent replay must not create duplicate issues");

    // Reusing same key with a DIFFERENT payload returns 409 Conflict
    app.post("/api/v1/issues")
        .header("authorization", &auth_owner)
        .header("idempotency-key", "idem-issue-create-001")
        .json(json!({
            "project_id": project.id,
            "summary": "Different Payload Summary"
        }))
        .await
        .assert_status(409);

    // Different actor using the same Idempotency-Key is isolated and succeeds
    let res_other = app
        .post("/api/v1/issues")
        .header("authorization", &auth_member)
        .header("idempotency-key", "idem-issue-create-001")
        .json(json!({
            "project_id": project.id,
            "summary": "Member Independent Issue"
        }))
        .await;
    res_other
        .assert_status(201)
        .assert_header("idempotency-replayed", "false");

    // PATCH with Idempotency-Key also replays cleanly and detects conflicts
    let issue_key = body1["key"].as_str().unwrap();
    let patch1 = app
        .patch(format!("/api/v1/issues/{issue_key}"))
        .header("authorization", &auth_owner)
        .header("idempotency-key", "idem-patch-001")
        .json(json!({ "summary": "Patched Once" }))
        .await;
    patch1
        .assert_ok()
        .assert_header("idempotency-replayed", "false");

    let patch2 = app
        .patch(format!("/api/v1/issues/{issue_key}"))
        .header("authorization", &auth_owner)
        .header("idempotency-key", "idem-patch-001")
        .json(json!({ "summary": "Patched Once" }))
        .await;
    patch2
        .assert_ok()
        .assert_header("idempotency-replayed", "true");

    app.patch(format!("/api/v1/issues/{issue_key}"))
        .header("authorization", &auth_owner)
        .header("idempotency-key", "idem-patch-001")
        .json(json!({ "summary": "Patched Different" }))
        .await
        .assert_status(409);

    Ok(())
}

fn app_with_tight_rate_limit() -> Application {
    app::testing::configure()
        .with_env("API_RATE_LIMIT_PER_MINUTE", "3")
        .with_env("API_WRITE_RATE_LIMIT_PER_MINUTE", "2")
        .create()
}

#[laravel::test(app = app_with_tight_rate_limit)]
async fn api_rate_limiting_returns_headers_and_429_per_token(app: Application) -> laravel::Result<()> {
    let (_owner, _member, _outsider, _org, _project, owner_tok, member_tok, _outsider_tok) =
        setup_workspace(&app).await?;
    let auth_owner = format!("Bearer {owner_tok}");
    let auth_member = format!("Bearer {member_tok}");

    // 3 GET requests succeed with standard rate-limit headers
    for expected_rem in ["2", "1", "0"] {
        app.get("/api/v1/me")
            .header("authorization", &auth_owner)
            .await
            .assert_ok()
            .assert_header("x-ratelimit-limit", "3")
            .assert_header("x-ratelimit-remaining", expected_rem);
    }

    // 4th GET request hits 429 Too Many Requests
    let throttled = app
        .get("/api/v1/me")
        .header("authorization", &auth_owner)
        .await;
    throttled
        .assert_status(429)
        .assert_header("x-ratelimit-remaining", "0");
    assert!(
        throttled.header("retry-after").is_some(),
        "429 response must include Retry-After header"
    );

    // Separate token has its own independent rate-limit bucket
    app.get("/api/v1/me")
        .header("authorization", &auth_member)
        .await
        .assert_ok()
        .assert_header("x-ratelimit-limit", "3")
        .assert_header("x-ratelimit-remaining", "2");

    // Time travel restores quota cleanly
    app.travel(2.minutes());
    app.get("/api/v1/me")
        .header("authorization", &auth_owner)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn provenance_headers_and_actor_type_anti_loop_guard(app: Application) -> laravel::Result<()> {
    let (owner, _member, _outsider, org, project, owner_tok, _member_tok, _outsider_tok) =
        setup_workspace(&app).await?;
    let auth_owner = format!("Bearer {owner_tok}");

    // 1. API request with X-Actor-Type & X-Correlation-Id records provenance on AuditLog
    let create_proj = app
        .post("/api/v1/projects")
        .header("authorization", &auth_owner)
        .header("x-actor-type", "agent")
        .header("x-correlation-id", "corr-agent-trace-42")
        .json(json!({ "key": "AGT", "name": "Agent Created Project", "template": "kanban" }))
        .await;
    create_proj
        .assert_status(201)
        .assert_header("x-actor-type", "agent")
        .assert_header("x-correlation-id", "corr-agent-trace-42");

    let audit = AuditLog::first_where(
        AuditLog::organization_id.eq(org.id) & AuditLog::correlation_id.eq("corr-agent-trace-42"),
    )
    .await?
    .expect("audit log recorded with correlation_id");
    assert_eq!(audit.actor_type, ActorType::Agent);

    // 2. Sync actor provenance must NOT trigger automation rules by default (anti-loop)
    let sync_rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Sync Anti-Loop Rule",
        description: None,
        is_enabled: true,
        trigger_type: "issue_created",
        trigger_config: json!({}),
        rule_tree: json!({
            "conditions": [],
            "branches": [],
            "actions": [
                { "type": "add_comment", "body": "Should not fire on sync" }
            ]
        }),
        webhook_token: None,
        actor_user_id: owner.id,
        last_triggered_at: None,
    })
    .await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();

    let sync_issue = provenance::with_provenance(
        ActorType::Sync,
        Some("corr-sync-import-1".to_owned()),
        None,
        async {
            create_issue_with_options(
                CreateIssueParams {
                    project: project.clone(),
                    reporter: owner.clone(),
                    issue_type_id: task_type.id,
                    status_id: None,
                    priority_id: None,
                    summary: "Synced from External System".to_owned(),
                    description_json: None,
                    assignee_id: None,
                    team_id: None,
                    parent_id: None,
                    epic_id: None,
                    story_points: None,
                    original_estimate_minutes: None,
                    start_date: None,
                    due_date: None,
                    labels: Vec::new(),
                    component_ids: Vec::new(),
                    fix_version_ids: Vec::new(),
                    affects_version_ids: Vec::new(),
                    automation_depth: 0,
                },
                None,
                serde_json::Map::new(),
                None,
            )
            .await
        },
    )
    .await?;

    let sync_runs = AutomationRuleRun::query()
        .filter(
            AutomationRuleRun::automation_rule_id.eq(sync_rule.id)
                & AutomationRuleRun::trigger_issue_id.eq(sync_issue.id),
        )
        .get()
        .await?;
    assert_eq!(sync_runs.len(), 1);
    assert_eq!(sync_runs[0].status, AutomationRunStatus::SkippedCycleGuard);
    assert_eq!(sync_runs[0].actor_type, ActorType::Sync);
    assert_eq!(sync_runs[0].correlation_id.as_deref(), Some("corr-sync-import-1"));

    // Disable sync rule before testing automation self-loop
    let mut sync_rule_mut = sync_rule;
    update!(sync_rule_mut { is_enabled: false }).await?;

    // 3. Automation self-loop halts immediately on re-entry via Automation provenance + origin_rule_id
    let self_loop_rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Immediate Self-Loop Stop",
        description: None,
        is_enabled: true,
        trigger_type: "field_value_changed",
        trigger_config: json!({}),
        rule_tree: json!({
            "conditions": [],
            "branches": [],
            "actions": [
                { "type": "edit_issue", "fields": { "summary": "Loop {{issue.summary}}" } }
            ]
        }),
        webhook_token: None,
        actor_user_id: owner.id,
        last_triggered_at: None,
    })
    .await?;

    app.patch(format!("/api/v1/issues/{}", sync_issue.key))
        .header("authorization", &auth_owner)
        .header("x-correlation-id", "corr-human-loop-test")
        .json(json!({ "summary": "Trigger Self Loop" }))
        .await
        .assert_ok();

    let loop_runs = AutomationRuleRun::query()
        .filter(AutomationRuleRun::automation_rule_id.eq(self_loop_rule.id))
        .order_by(AutomationRuleRun::id.asc())
        .get()
        .await?;
    assert_eq!(
        loop_runs.len(),
        2,
        "rule should execute once for human edit and immediately skip self-reentry on automation edit"
    );
    assert_eq!(loop_runs[0].status, AutomationRunStatus::Success);
    assert_eq!(loop_runs[0].actor_type, ActorType::Human);
    assert_eq!(loop_runs[1].status, AutomationRunStatus::SkippedCycleGuard);
    assert_eq!(loop_runs[1].actor_type, ActorType::Automation);
    assert_eq!(
        loop_runs[0].correlation_id.as_deref(),
        Some("corr-human-loop-test")
    );
    assert_eq!(
        loop_runs[1].correlation_id.as_deref(),
        Some("corr-human-loop-test")
    );

    Ok(())
}
