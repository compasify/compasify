use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::projects::create::{CreateProjectParams, create_project};
use app::models::{
    DefaultAssignee, DiscoveryIdea, DiscoveryIdeaStatus, IntakeStatus, Issue, IssueSecurityLevel, IssueSecurityScheme,
    IssueType, OrgRole, Organization, OrganizationMember, Project, ProjectRole, ProjectRoleAssignment, ProjectTemplate,
    Status, StatusCategory, SubjectType, User,
};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

async fn setup_org_and_users() -> laravel::Result<(User, User, u64)> {
    let admin = User::factory().create().await?;
    let contrib = User::factory().create().await?;
    let org = create_organization_with_defaults(&admin, "Discovery & Public Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: contrib.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    Ok((admin, contrib, org.id))
}

async fn make_project(org_id: u64, key: &str, name: &str, creator: &User) -> laravel::Result<Project> {
    let org = Organization::find_or_fail(org_id).await?;
    create_project(CreateProjectParams {
        organization: &org,
        creator,
        key,
        name,
        description: None,
        template: ProjectTemplate::Scrum,
        lead_id: Some(creator.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
    })
    .await
}

#[laravel::test(app = app::testing::create)]
async fn discovery_rice_arr_contributor_promote_and_close_the_loop_work(app: Application) -> laravel::Result<()> {
    let (admin, contrib, org_id) = setup_org_and_users().await?;
    let project = make_project(org_id, "DSC", "Product Discovery", &admin).await?;

    // Assign lightweight "Discovery Contributor" system role to `contrib`
    let contrib_role = ProjectRole::first_where(
        ProjectRole::organization_id.eq(org_id) & ProjectRole::name.eq("Discovery Contributor"),
    )
    .await?
    .expect("Discovery Contributor system role should be seeded");
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: contrib_role.id,
        subject_type: SubjectType::User,
        subject_id: contrib.id,
    })
    .await?;

    // 1. Create 2 Customer Accounts with ARR (M14 CRM-ready)
    let a1 = app
        .post("/customer-accounts")
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "name": "Acme Corp", "domain": "acme.com", "tier": "enterprise", "arr_cents": 12_000_000 }))
        .await;
    a1.assert_status(201);
    let a1_id = a1.json()["account"]["id"].as_u64().unwrap();

    let a2 = app
        .post("/customer-accounts")
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "name": "Beta LLC", "domain": "beta.io", "tier": "growth", "arr_cents": 3_500_000 }))
        .await;
    a2.assert_status(201);
    let a2_id = a2.json()["account"]["id"].as_u64().unwrap();

    // 2. Discovery Contributor creates an idea (RICE: reach=100 * impact=3 * confidence=0.8 / effort=2 = 120) & votes!
    let idea_res = app
        .post(&format!("/projects/{}/discovery", project.id))
        .acting_as(&contrib)
        .header("Accept", "application/json")
        .json(json!({
            "title": "SSO SCIM 2.0 Provisioning",
            "scoring_model": "rice",
            "reach": 100.0,
            "impact": 3.0,
            "confidence": 0.8,
            "effort": 2.0,
        }))
        .await;
    idea_res.assert_status(201);
    let idea_id = idea_res.json()["idea"]["id"].as_u64().unwrap();
    assert_eq!(idea_res.json()["idea"]["computed_score"].as_f64().unwrap(), 120.0);

    app.post(&format!("/projects/{}/discovery/{}/vote", project.id, idea_id))
        .acting_as(&contrib)
        .header("Accept", "application/json")
        .json(json!({}))
        .await
        .assert_ok();

    // 3. Contributor logs 2 Customer Requests linked to both accounts -> aggregates total_linked_arr_cents = 15,500,000!
    for (acc_id, summary) in [(a1_id, "Needed for Q4 SOC2"), (a2_id, "Requested by IT Admin")] {
        app.post(&format!("/projects/{}/discovery/requests", project.id))
            .acting_as(&contrib)
            .header("Accept", "application/json")
            .json(json!({
                "customer_account_id": acc_id,
                "discovery_idea_id": idea_id,
                "source": "deal",
                "summary": summary,
            }))
            .await
            .assert_status(201);
    }

    // 4. Admin 1-click promotes Idea -> live Epic; verify ARR & delivery progress in Discovery index
    let promote_res = app
        .post(&format!("/projects/{}/discovery/{}/promote", project.id, idea_id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({}))
        .await;
    promote_res.assert_status(201);
    let epic_id = promote_res.json()["issue"]["id"].as_u64().unwrap();

    let idx_before = app
        .get(&format!("/projects/{}/discovery", project.id))
        .acting_as(&contrib)
        .header("Accept", "application/json")
        .await;
    idx_before.assert_ok();
    let idea_row = &idx_before.json()["ideas"][0];
    assert_eq!(idea_row["impact_count"], 2);
    assert_eq!(idea_row["total_linked_arr_cents"], 15_500_000);
    assert_eq!(idea_row["votes_count"], 1);
    assert_eq!(idea_row["delivery_percent"], 0);

    // 5. Transition Epic to Done -> Bi-Directional delivery reaches 100%, Idea -> Shipped, Close-the-Loop notifies both customer requests!
    let done_status = Status::query()
        .filter(Status::organization_id.eq(org_id) & Status::category.eq(StatusCategory::Done))
        .first()
        .await?
        .unwrap();
    app.post(&format!("/issues/{epic_id}/transitions"))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "to_status_id": done_status.id }))
        .await
        .assert_ok();

    let idea_after = DiscoveryIdea::find_or_fail(idea_id).await?;
    assert_eq!(idea_after.status, DiscoveryIdeaStatus::Shipped);

    let cl_res = app
        .get(&format!("/projects/{}/discovery/close-loop", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .await;
    cl_res.assert_ok();
    assert_eq!(cl_res.json()["notified_count"], 2);
    assert_eq!(cl_res.json()["pending_count"], 0);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn health_pulse_hill_charts_checkins_mission_control_and_public_board_security_work(
    app: Application,
) -> laravel::Result<()> {
    let (admin, _contrib, org_id) = setup_org_and_users().await?;
    let project = make_project(org_id, "PUB", "Public Product", &admin).await?;

    // 1. Health Pulse update + Shape Up Hill Chart scope & snapshot + Async Check-in + Mission Control
    app.post(&format!("/projects/{}/health", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "status": "at_risk",
            "summary": "Waiting on external payment gateway sandbox approval",
            "risks": "Sandbox delay could slip launch by 3 days",
            "update_cadence_days": 7,
        }))
        .await
        .assert_status(201);

    let scope_res = app
        .post(&format!("/projects/{}/hill-chart/scopes", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "name": "Checkout API", "position": 35 }))
        .await;
    scope_res.assert_status(201);
    let scope_id = scope_res.json()["scope"]["id"].as_u64().unwrap();

    // Push dot over the hilltop (35 -> 72 Downhill) and take historical snapshot
    app.patch(&format!("/projects/{}/hill-chart/scopes/{}", project.id, scope_id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "position": 72 }))
        .await
        .assert_ok();

    app.post(&format!("/projects/{}/hill-chart/snapshots", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "label": "Week 3 Snapshot" }))
        .await
        .assert_status(201);

    let ci_res = app
        .post(&format!("/projects/{}/checkins", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "title": "Daily Standup", "prompt": "What shipped & what is blocked?", "cadence": "daily" }))
        .await;
    ci_res.assert_status(201);
    let ci_id = ci_res.json()["checkin"]["id"].as_u64().unwrap();
    app.post(&format!("/projects/{}/checkins/{}/responses", project.id, ci_id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "body": "Hill chart API shipped!", "mood": "great" }))
        .await
        .assert_status(201);

    let mc_res = app
        .get("/mission-control")
        .acting_as(&admin)
        .header("Accept", "application/json")
        .await;
    mc_res.assert_ok();
    let mc_projects = mc_res.json()["projects"].as_array().cloned().unwrap();
    assert_eq!(mc_projects.len(), 1);
    assert_eq!(mc_projects[0]["latest_update"]["status"], "at_risk");
    assert_eq!(mc_projects[0]["update_missing"], false);
    assert_eq!(mc_projects[0]["hill_avg_position"], 72);

    // 2. Public Roadmap / DeployBoard with Password + STRICT Issue Security Isolation + Public Intake -> Inbox!
    let task_type = IssueType::query()
        .filter(IssueType::organization_id.eq(org_id) & IssueType::is_subtask.eq(false))
        .first()
        .await?
        .unwrap();

    // Public-safe issue
    let pub_issue_res = app
        .post(&format!("/projects/{}/issues", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "issue_type_id": task_type.id, "summary": "Dark Mode 2.0" }))
        .await;
    pub_issue_res.assert_status(201);
    let pj = pub_issue_res.json();
    let pub_issue_id = pj["id"].as_u64().or_else(|| pj["issue"]["id"].as_u64()).unwrap();

    // Security-restricted issue (MUST NEVER leak onto Public Board!)
    let sec_scheme = create!(IssueSecurityScheme {
        organization_id: org_id,
        name: "Confidential Scheme",
    })
    .await?;
    let sec_level = create!(IssueSecurityLevel {
        issue_security_scheme_id: sec_scheme.id,
        name: "Exec Only",
    })
    .await?;
    let secret_issue_res = app
        .post(&format!("/projects/{}/issues", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "issue_type_id": task_type.id, "summary": "TOP SECRET M&A Deal" }))
        .await;
    secret_issue_res.assert_status(201);
    let sj = secret_issue_res.json();
    let secret_issue_id = sj["id"].as_u64().or_else(|| sj["issue"]["id"].as_u64()).unwrap();
    let mut secret_issue = Issue::find_or_fail(secret_issue_id).await?;
    update!(secret_issue {
        security_level_id: Some(sec_level.id),
    })
    .await?;

    // Publish password-protected Public Board
    let pb_res = app
        .post(&format!("/projects/{}/public-boards", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "slug": "pub-roadmap-2026",
            "title": "Public Product Roadmap",
            "password": "letmein-roadmap",
            "allow_upvotes": true,
            "allow_comments": true,
            "allow_intake": true,
        }))
        .await;
    pb_res.assert_status(201);

    // Without password -> 403 locked
    let locked = app
        .get("/public/boards/pub-roadmap-2026")
        .header("Accept", "application/json")
        .await;
    locked.assert_status(403);
    assert_eq!(locked.json()["locked"], true);

    // With password -> returns ONLY public issue ("Dark Mode 2.0"), NEVER "TOP SECRET M&A Deal"!
    let unlocked = app
        .get("/public/boards/pub-roadmap-2026")
        .header("Accept", "application/json")
        .header("X-Public-Board-Password", "letmein-roadmap")
        .await;
    unlocked.assert_ok();
    let body: Value = unlocked.json();
    let pub_list = body["issues"].as_array().unwrap();
    assert_eq!(pub_list.len(), 1);
    assert_eq!(pub_list[0]["summary"], "Dark Mode 2.0");

    // Unauthenticated upvote on public issue succeeds; attempting to upvote restricted issue returns 404!
    app.post("/public/boards/pub-roadmap-2026/interact")
        .header("Accept", "application/json")
        .header("X-Public-Board-Password", "letmein-roadmap")
        .json(json!({ "issue_id": pub_issue_id, "kind": "upvote" }))
        .await
        .assert_status(201);

    app.post("/public/boards/pub-roadmap-2026/interact")
        .header("Accept", "application/json")
        .header("X-Public-Board-Password", "letmein-roadmap")
        .json(json!({ "issue_id": secret_issue_id, "kind": "upvote" }))
        .await
        .assert_status(404);

    // Unauthenticated Public Intake ("Submit Idea") flows directly into Project Inbox (`intake_status = Pending`)!
    let intake_res = app
        .post("/public/boards/pub-roadmap-2026/intake")
        .header("Accept", "application/json")
        .header("X-Public-Board-Password", "letmein-roadmap")
        .json(json!({
            "summary": "Public visitor idea: Mobile offline mode",
            "author_name": "Jane Customer",
            "author_email": "jane@example.com",
        }))
        .await;
    intake_res.assert_status(201);
    let intake_issue_id = intake_res.json()["issue_id"].as_u64().unwrap();
    let intake_issue = Issue::find_or_fail(intake_issue_id).await?;
    assert_eq!(intake_issue.intake_status, Some(IntakeStatus::Pending));
    assert_eq!(intake_issue.intake_source.as_deref(), Some("public_board"));

    Ok(())
}
