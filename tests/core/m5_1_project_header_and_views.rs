use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Attachment, AuditLog, AutomationRule, AutomationRuleRun, AutomationRunStatus, Board, DevIntegration, DevLinkKind,
    DevProvider, Group, GroupMember, Issue, IssueDevLink, IssueSecurityLevel, IssueSecurityLevelMember,
    IssueSecurityScheme, IssueType, OrgRole, OrganizationMember, PortfolioPlan, Project, ProjectAccessLevel,
    ProjectFavorite, ProjectFeedback, ProjectRole, ProjectRoleAssignment, ProjectShortcut, ProjectTeam,
    ScheduleBaseline, SecurityMemberType, Status, SubjectType, Team, TeamMember, TeamRole, User,
};
use app::services::jql_executor::JqlExecutor;
use app::services::permissions::PermissionService;
use laravel::model::{create, update};
use laravel::storage;
use laravel::testing::prelude::*;

struct ProjectFixture {
    owner: User,
    member: User,
    org_id: u64,
    other_org_id: u64,
    project: Project,
    devs_role_id: u64,
}

async fn setup_project_fixture(app: &Application, key: &str) -> laravel::Result<ProjectFixture> {
    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let other_owner = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, &format!("{key} Org"), None).await?;
    let other_org = create_organization_with_defaults(&other_owner, &format!("{key} Other Org"), None).await?;

    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    let users_group = Group::first_where(Group::organization_id.eq(org.id) & Group::slug.eq("users"))
        .await?
        .expect("default users group");
    create!(GroupMember {
        group_id: users_group.id,
        user_id: member.id,
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({
            "key": key,
            "name": format!("{key} Project"),
            "template": "scrum",
            "access_level": "open"
        }))
        .await
        .assert_redirect();

    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq(key))
        .await?
        .expect("project created");

    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .expect("Developers role");

    Ok(ProjectFixture {
        owner,
        member,
        org_id: org.id,
        other_org_id: other_org.id,
        project,
        devs_role_id: devs_role.id,
    })
}

#[laravel::test]
async fn contributing_teams_star_background_share_and_roles_work(app: Application) -> laravel::Result<()> {
    let f = setup_project_fixture(&app, "HDR").await?;

    let team_a = create!(Team {
        organization_id: f.org_id,
        name: "Platform Core",
        handle: "platform-core",
        avatar_color: "#0C66E4",
    })
    .await?;
    create!(TeamMember {
        team_id: team_a.id,
        user_id: f.owner.id,
        role: TeamRole::Lead,
    })
    .await?;

    let other_team = create!(Team {
        organization_id: f.other_org_id,
        name: "External Team",
        handle: "external-team",
        avatar_color: "#FF5630",
    })
    .await?;

    // 1. Contributing teams: non-admin rejected (403), cross-org rejected (422), admin link/list/Inertia/unlink
    app.post(format!("/projects/{}/teams", f.project.id))
        .acting_as(&f.member)
        .json(json!({ "team_id": team_a.id }))
        .await
        .assert_forbidden();

    app.post(format!("/projects/{}/teams", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "team_id": other_team.id }))
        .await
        .assert_unprocessable();

    app.post(format!("/projects/{}/teams", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "team_id": team_a.id }))
        .await
        .assert_created()
        .assert_json_path("linked", true);

    let teams_json = app
        .get(format!("/projects/{}/teams", f.project.id))
        .acting_as(&f.member)
        .await
        .assert_ok()
        .json();
    assert_eq!(teams_json["contributingTeams"].as_array().unwrap().len(), 1);
    assert_eq!(teams_json["contributingTeams"][0]["id"], team_a.id);

    // Inertia shared projectContext includes linked contributing team
    let board_page = app
        .get(format!("/projects/{}/board", f.project.id))
        .acting_as(&f.owner)
        .await
        .assert_inertia();
    let ctx = &board_page.page().props["projectContext"];
    assert_eq!(ctx["projectId"], f.project.id);
    assert_eq!(ctx["canAdminister"], true);
    assert_eq!(ctx["contributingTeams"].as_array().unwrap().len(), 1);
    assert_eq!(ctx["contributingTeams"][0]["name"], "Platform Core");

    // Non-admin cannot unlink (403); cross-org team unlink returns 404; admin unlink succeeds
    app.delete(format!("/projects/{}/teams/{}", f.project.id, team_a.id))
        .acting_as(&f.member)
        .await
        .assert_forbidden();

    app.delete(format!("/projects/{}/teams/{}", f.project.id, other_team.id))
        .acting_as(&f.owner)
        .await
        .assert_not_found();

    app.delete(format!("/projects/{}/teams/{}", f.project.id, team_a.id))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("unlinked", true);

    assert!(
        !ProjectTeam::query()
            .filter(ProjectTeam::project_id.eq(f.project.id) & ProjectTeam::team_id.eq(team_a.id))
            .exists()
            .await?
    );

    // 2. Star project: per-user isolation & starredProjectIds
    app.post(format!("/projects/{}/favorite", f.project.id))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("starred", true);

    assert_eq!(
        ProjectFavorite::user_starred_project_ids(f.owner.id).await?,
        vec![f.project.id]
    );
    assert!(ProjectFavorite::user_starred_project_ids(f.member.id).await?.is_empty());

    let owner_board = app
        .get(format!("/projects/{}/board", f.project.id))
        .acting_as(&f.owner)
        .await
        .assert_inertia();
    assert_eq!(owner_board.page().props["starredProjectIds"], json!([f.project.id]));
    assert_eq!(owner_board.page().props["projectContext"]["isStarred"], true);

    let member_board = app
        .get(format!("/projects/{}/board", f.project.id))
        .acting_as(&f.member)
        .await
        .assert_inertia();
    assert_eq!(member_board.page().props["starredProjectIds"], json!([]));
    assert_eq!(member_board.page().props["projectContext"]["isStarred"], false);

    app.delete(format!("/projects/{}/favorite", f.project.id))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("starred", false);
    assert!(ProjectFavorite::user_starred_project_ids(f.owner.id).await?.is_empty());

    // 3. Background settings: valid preset & hex vs 422 CSS injection
    app.patch(format!("/projects/{}/settings", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "background": "ocean" }))
        .await
        .assert_redirect();
    assert_eq!(
        Project::find_or_fail(f.project.id).await?.background.as_deref(),
        Some("ocean")
    );

    app.patch(format!("/projects/{}/settings", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "background": "#1E293B" }))
        .await
        .assert_redirect();
    assert_eq!(
        Project::find_or_fail(f.project.id).await?.background.as_deref(),
        Some("#1E293B")
    );

    app.patch(format!("/projects/{}/settings", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "background": "url(https://evil.test/x.png); background: red" }))
        .await
        .assert_unprocessable();

    // 4. Share access & Add people (roles JSON)
    let share_initial = app
        .get(format!("/projects/{}/share", f.project.id))
        .acting_as(&f.owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(share_initial["access_level"], "open");

    // Toggle Open -> Limited -> Private -> Open idempotently
    app.patch(format!("/projects/{}/share/access", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "access_level": "limited" }))
        .await
        .assert_ok()
        .assert_json_path("access_level", "limited");

    // Member can still browse Limited project
    let browsable_limited = PermissionService::browsable_projects(&f.member, f.org_id).await?;
    assert!(browsable_limited.iter().any(|p| p.id == f.project.id));

    // Toggle to Private -> unassigned member cannot browse
    app.patch(format!("/projects/{}/share/access", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "access_level": "private" }))
        .await
        .assert_ok()
        .assert_json_path("access_level", "private");

    let updated_proj = Project::find_or_fail(f.project.id).await?;
    assert_eq!(updated_proj.access_level, ProjectAccessLevel::Private);

    let browsable_private = PermissionService::browsable_projects(&f.member, f.org_id).await?;
    assert!(!browsable_private.iter().any(|p| p.id == f.project.id));

    app.get(format!("/projects/{}/board", f.project.id))
        .acting_as(&f.member)
        .await
        .assert_forbidden();

    // Assign role directly to member via POST /projects/{id}/roles JSON -> member regains browse access
    let role_res = app
        .post(format!("/projects/{}/roles", f.project.id))
        .acting_as(&f.owner)
        .json(json!({
            "project_role_id": f.devs_role_id,
            "subject_type": "user",
            "subject_id": f.member.id,
        }))
        .await
        .assert_created()
        .json();
    assert_eq!(role_res["subject_id"], f.member.id);

    let browsable_after_assign = PermissionService::browsable_projects(&f.member, f.org_id).await?;
    assert!(browsable_after_assign.iter().any(|p| p.id == f.project.id));

    // Toggle Private -> Open -> Limited -> Open idempotently (no duplicate group assignments)
    app.patch(format!("/projects/{}/share/access", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "access_level": "open" }))
        .await
        .assert_ok();
    app.patch(format!("/projects/{}/share/access", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "access_level": "open" }))
        .await
        .assert_ok();

    let users_group_assignments = ProjectRoleAssignment::query()
        .filter(
            ProjectRoleAssignment::project_id.eq(f.project.id)
                & ProjectRoleAssignment::subject_type.eq(SubjectType::Group),
        )
        .count()
        .await?;
    assert_eq!(users_group_assignments, 1);

    Ok(())
}

#[laravel::test]
async fn feedback_automation_audit_log_and_permanent_delete_project_work(app: Application) -> laravel::Result<()> {
    let f = setup_project_fixture(&app, "DEL").await?;
    let _disk = storage::fake("local")?;

    // 1. Feedback
    let fb_res = app
        .post(format!("/projects/{}/feedback", f.project.id))
        .acting_as(&f.member)
        .json(json!({
            "category": "improvement",
            "rating": 5,
            "message": "Love the new views!",
            "page_url": format!("/projects/{}/board", f.project.id),
        }))
        .await
        .assert_created()
        .json();
    let fb_id = fb_res["id"].as_u64().unwrap();
    assert!(ProjectFeedback::find(fb_id).await?.is_some());
    assert!(
        AuditLog::query()
            .filter(
                AuditLog::organization_id.eq(f.org_id)
                    & AuditLog::action.eq("project.feedback_submitted")
                    & AuditLog::target_id.eq(fb_id as i64)
            )
            .exists()
            .await?
    );

    // 2. Automation audit log: non-admin 403, admin receives project rule runs
    let rule = create!(AutomationRule {
        organization_id: f.org_id,
        project_id: Some(f.project.id),
        name: "Auto Assign High",
        is_enabled: true,
        trigger_type: "issue_created",
        trigger_config: json!({}),
        rule_tree: json!({ "conditions": [], "branches": [], "actions": [] }),
        actor_user_id: f.owner.id,
    })
    .await?;
    create!(AutomationRuleRun {
        automation_rule_id: rule.id,
        status: AutomationRunStatus::Success,
        duration_ms: Some(12),
        attempts: 1,
        steps_log: json!([{ "step": "assign", "ok": true }]),
        started_at: laravel::now(),
        finished_at: Some(laravel::now()),
    })
    .await?;

    app.get(format!("/projects/{}/automation/audit-log", f.project.id))
        .acting_as(&f.member)
        .await
        .assert_forbidden();

    let audit_json = app
        .get(format!("/projects/{}/automation/audit-log", f.project.id))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(audit_json["runs"].as_array().unwrap().len(), 1);
    assert_eq!(audit_json["ruleNames"][rule.id.to_string()], "Auto Assign High");

    // 3. Permanent Delete Project
    let task_type = IssueType::first_where(IssueType::organization_id.eq(f.org_id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let issue_json = app
        .post(format!("/projects/{}/issues", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "issue_type_id": task_type.id, "summary": "Will cascade" }))
        .await
        .assert_created()
        .json();
    let issue_id = issue_json["id"].as_u64().unwrap();

    // Non-admin -> 403
    app.delete(format!("/projects/{}", f.project.id))
        .acting_as(&f.member)
        .json(json!({ "confirm_key": "DEL" }))
        .await
        .assert_forbidden();

    // Missing / wrong confirm_key -> 422
    app.delete(format!("/projects/{}", f.project.id))
        .acting_as(&f.owner)
        .json(json!({}))
        .await
        .assert_unprocessable();

    app.delete(format!("/projects/{}", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "confirm_key": "WRONG" }))
        .await
        .assert_unprocessable();

    // Matching confirm_key via JSON body deletes project and cascades issues/boards
    app.delete(format!("/projects/{}", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "confirm_key": "del" }))
        .await
        .assert_ok()
        .assert_json_path("deleted", true);

    assert!(Project::find(f.project.id).await?.is_none());
    assert!(Issue::find(issue_id).await?.is_none());
    assert!(
        !Board::query()
            .filter(Board::project_id.eq(f.project.id))
            .exists()
            .await?
    );
    assert!(
        AuditLog::query()
            .filter(
                AuditLog::organization_id.eq(f.org_id)
                    & AuditLog::action.eq("project.deleted")
                    & AuditLog::target_id.eq(f.project.id as i64)
            )
            .exists()
            .await?
    );

    // Second project deleted via ?confirm_key= query param (Inertia redirect to /projects)
    app.post("/projects")
        .acting_as(&f.owner)
        .json(json!({ "key": "DELQ", "name": "Delete By Query", "template": "kanban" }))
        .await
        .assert_redirect();
    let p2 = Project::first_where(Project::organization_id.eq(f.org_id) & Project::key.eq("DELQ"))
        .await?
        .unwrap();

    app.delete(format!("/projects/{}?confirm_key=DELQ", p2.id))
        .acting_as(&f.owner)
        .await
        .assert_redirect_to("/projects");
    assert!(Project::find(p2.id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn project_views_config_and_r2_guard_work(app: Application) -> laravel::Result<()> {
    let f = setup_project_fixture(&app, "VWS").await?;

    // Non-admin cannot update views
    app.patch(format!("/projects/{}/views", f.project.id))
        .acting_as(&f.member)
        .json(json!({ "enabled_views": ["summary", "board"] }))
        .await
        .assert_forbidden();

    // Plan belongs to the header menu, not the configurable tab list.
    for deferred in ["plan", "unsupported-view"] {
        app.patch(format!("/projects/{}/views", f.project.id))
            .acting_as(&f.owner)
            .json(json!({ "enabled_views": ["board", deferred] }))
            .await
            .assert_unprocessable();
    }

    let views = json!([
        "board",
        "forms",
        "calendar",
        "goals",
        "timeline",
        "capacity",
        "financials",
        "governance",
        "whiteboard"
    ]);
    app.patch(format!("/projects/{}/views", f.project.id))
        .acting_as(&f.owner)
        .json(json!({"enabled_views": views}))
        .await
        .assert_ok();
    assert_eq!(Project::find_or_fail(f.project.id).await?.enabled_views, views);

    // Verify Project Tools Inertia routes return full project + required props
    let fin_page = app
        .get(format!("/projects/{}/financials", f.project.id))
        .acting_as(&f.owner)
        .await
        .assert_ok()
        .assert_inertia();
    fin_page.component("Projects/Financials");
    assert_eq!(fin_page.page().props["project"]["key"], "VWS");
    assert!(fin_page.page().props["project"]["enabled_views"].is_array());
    assert!(
        !fin_page.page().props["financials"]["members"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(fin_page.page().props["financials"]["teams"].is_array());

    let gov_page = app
        .get(format!("/projects/{}/governance", f.project.id))
        .acting_as(&f.owner)
        .await
        .assert_ok()
        .assert_inertia();
    gov_page.component("Projects/Governance");
    assert_eq!(gov_page.page().props["project"]["key"], "VWS");
    assert_eq!(gov_page.page().props["canEdit"], true);
    assert_eq!(gov_page.page().props["canAdminister"], true);
    // Reviewers are searched on demand, so the page no longer carries the member list.
    assert!(gov_page.page().props.get("members").is_none());
    assert!(gov_page.page().props["approvals"].is_array());

    let wb_page = app
        .get(format!("/projects/{}/whiteboards", f.project.id))
        .acting_as(&f.owner)
        .await
        .assert_ok()
        .assert_inertia();
    wb_page.component("Projects/Whiteboard");
    assert_eq!(wb_page.page().props["project"]["key"], "VWS");
    assert_eq!(wb_page.page().props["canEdit"], true);

    // Reject empty enabled_views
    app.patch(format!("/projects/{}/views", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "enabled_views": [] }))
        .await
        .assert_unprocessable();

    // Valid views + custom labels + order + hidden_views persist
    let res = app
        .patch(format!("/projects/{}/views", f.project.id))
        .acting_as(&f.owner)
        .json(json!({
            "enabled_views": ["summary", "board", "attachments", "development", "shortcuts"],
            "view_config": {
                "labels": { "summary": "Overview", "shortcuts": "Quick Links" },
                "hidden_views": ["docs", "deployments"],
                "tab_order": ["summary", "board", "attachments", "development", "shortcuts"]
            }
        }))
        .await
        .assert_ok()
        .json();

    assert_eq!(
        res["enabled_views"],
        json!(["summary", "board", "attachments", "development", "shortcuts"])
    );
    assert_eq!(res["view_config"]["labels"]["summary"], "Overview");
    assert_eq!(res["view_config"]["hidden_views"], json!(["docs", "deployments"]));

    let updated = Project::find_or_fail(f.project.id).await?;
    assert_eq!(
        updated.enabled_views,
        json!(["summary", "board", "attachments", "development", "shortcuts"])
    );
    assert_eq!(updated.view_config["labels"]["shortcuts"], "Quick Links");

    Ok(())
}

#[laravel::test]
async fn planning_private_shared_and_cross_project_access(app: Application) -> laravel::Result<()> {
    let f = setup_project_fixture(&app, "PLNA").await?;
    let base = format!("/projects/{}/plans", f.project.id);
    app.post(&base)
        .acting_as(&f.owner)
        .json(json!({"name":"Launch"}))
        .await
        .assert_redirect();
    let plan = PortfolioPlan::first_where(PortfolioPlan::owner_id.eq(f.owner.id))
        .await?
        .unwrap();
    let url = format!("{base}/{}", plan.id);
    app.get(&url).acting_as(&f.member).await.assert_not_found();
    app.patch(&url)
        .acting_as(&f.owner)
        .json(json!({"shared":true}))
        .await
        .assert_redirect();
    let shared = app
        .get(&url)
        .acting_as(&f.member)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(shared["plan"]["owner"], false);
    app.patch(&url)
        .acting_as(&f.member)
        .json(json!({"shared":false}))
        .await
        .assert_forbidden();
    app.post(&base)
        .acting_as(&f.member)
        .json(json!({"plan_id":plan.id}))
        .await
        .assert_not_found();
    app.post("/projects")
        .acting_as(&f.owner)
        .json(json!({"key":"PLNB","name":"Closed project","template":"scrum","access_level":"private"}))
        .await
        .assert_redirect();
    let mut other = Project::first_where(Project::organization_id.eq(f.org_id) & Project::key.eq("PLNB"))
        .await?
        .unwrap();
    app.post(format!("/projects/{}/plans", other.id))
        .acting_as(&f.owner)
        .json(json!({"plan_id":plan.id}))
        .await
        .assert_redirect();
    let saved = PortfolioPlan::find_or_fail(plan.id).await?;
    assert_eq!(saved.project_ids, json!([f.project.id, other.id]));
    app.get(&url).acting_as(&f.member).await.assert_not_found();
    let owner = app
        .get(&url)
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(owner["plan"]["projects"].as_array().unwrap().len(), 2);
    app.delete(&url).acting_as(&f.member).await.assert_not_found();
    update!(other {
        archived_at: Some(laravel::now())
    })
    .await?;
    app.get(&url).acting_as(&f.owner).await.assert_not_found();
    let blocked = app
        .get(&base)
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(blocked["plans"], json!([]));
    assert_eq!(blocked["recovery"], json!([{"id":plan.id,"canPrune":true}]));
    let prune = format!("{url}/unavailable-sources");
    app.delete(&prune).acting_as(&f.member).await.assert_not_found();
    app.delete(&prune).acting_as(&f.owner).await.assert_redirect();
    let repaired = PortfolioPlan::find_or_fail(plan.id).await?;
    assert_eq!(repaired.project_ids, json!([f.project.id]));
    assert!(!repaired.shared);
    app.get(&url)
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok();
    app.delete(&url).acting_as(&f.owner).await.assert_redirect();
    assert!(PortfolioPlan::find(plan.id).await?.is_none());
    Ok(())
}

#[laravel::test]
async fn planning_recovery_after_access_loss_is_scoped_to_owner_or_org_admin(app: Application) -> laravel::Result<()> {
    let f = setup_project_fixture(&app, "RECOV").await?;
    let base = format!("/projects/{}/plans", f.project.id);
    app.post("/projects")
        .acting_as(&f.owner)
        .json(json!({"key":"HIDN","name":"Restricted source","template":"scrum","access_level":"private"}))
        .await
        .assert_redirect();
    let hidden = Project::first_where(Project::organization_id.eq(f.org_id) & Project::key.eq("HIDN"))
        .await?
        .unwrap();
    let plan = create!(PortfolioPlan {
        organization_id: f.org_id,
        owner_id: f.member.id,
        name: "Sensitive portfolio",
        project_ids: json!([f.project.id, hidden.id]),
        shared: true
    })
    .await?;
    let url = format!("{base}/{}", plan.id);
    app.get(&url).acting_as(&f.member).await.assert_not_found();
    let blocked = app
        .get(&base)
        .acting_as(&f.member)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(blocked["recovery"], json!([{"id":plan.id,"canPrune":true}]));
    assert_eq!(blocked["plans"], json!([]));
    app.post(&base)
        .acting_as(&f.member)
        .json(json!({"plan_id":plan.id}))
        .await
        .assert_not_found();
    app.delete(format!("{url}/unavailable-sources"))
        .acting_as(&f.owner)
        .await
        .assert_redirect();
    assert_eq!(
        PortfolioPlan::find_or_fail(plan.id).await?.project_ids,
        json!([f.project.id])
    );
    app.delete(&url).acting_as(&f.owner).await.assert_not_found();
    app.delete(&url).acting_as(&f.member).await.assert_redirect();
    Ok(())
}

#[laravel::test]
async fn planning_rate_history_and_preview_are_scoped(app: Application) -> laravel::Result<()> {
    let f = setup_project_fixture(&app, "CAPA").await?;
    let base = format!("/projects/{}", f.project.id);
    let url = format!("{base}/capacity/rates");
    let mut rate = json!({"resource":format!("member:{}",f.member.id),"effective_from":"2026-03-10","minutes":480,"points":3,"hourly_cents":1500});
    app.post(&url)
        .acting_as(&f.member)
        .json(rate.clone())
        .await
        .assert_forbidden();
    app.post(&url)
        .acting_as(&f.owner)
        .json(rate.clone())
        .await
        .assert_redirect();
    rate["minutes"] = json!(420);
    app.post(&url)
        .acting_as(&f.owner)
        .json(rate.clone())
        .await
        .assert_redirect();
    rate["effective_from"] = json!("2026-03-11");
    rate["minutes"] = json!(240);
    app.post(&url)
        .acting_as(&f.owner)
        .json(rate.clone())
        .await
        .assert_redirect();
    let outside = User::factory().create().await?;
    create!(OrganizationMember {
        organization_id: f.org_id,
        user_id: outside.id,
        role: OrgRole::Member,
        joined_at: laravel::now()
    })
    .await?;
    rate["resource"] = json!(format!("member:{}", outside.id));
    app.post(&url)
        .acting_as(&f.owner)
        .json(rate.clone())
        .await
        .assert_unprocessable();
    rate["resource"] = json!("team:99999999");
    app.post(&url)
        .acting_as(&f.owner)
        .json(rate)
        .await
        .assert_unprocessable();
    let member = app
        .get(format!("{base}/capacity"))
        .acting_as(&f.member)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(member["resources"].get(format!("member:{}", outside.id)).is_none());
    assert_eq!(member["rates"].as_array().unwrap().len(), 2);
    assert_eq!(member["rates"][0]["minutes"], 420);
    assert_eq!(member["rates"][1]["minutes"], 240);
    assert!(member["rates"][0]["cents"].is_null());
    let mut document = member["engine"]["project"].clone();
    document["tasks"] = json!([member["engine"]["task"]]);
    let preview = format!("{base}/schedule-preview");
    let result = app
        .post(&preview)
        .acting_as(&f.member)
        .json(json!({"operation":"schedule","document":document.to_string()}))
        .await
        .assert_ok()
        .json();
    assert_eq!(result["tasks"]["1"]["status"], "scheduled");
    app.post(&preview)
        .acting_as(&f.member)
        .json(json!({"operation":"schedule","document":"{}"}))
        .await
        .assert_unprocessable();
    app.post(format!("{base}/baselines"))
        .acting_as(&f.owner)
        .json(json!({"slot":11}))
        .await
        .assert_unprocessable();
    for _ in 0..2 {
        app.post(format!("{base}/baselines"))
            .acting_as(&f.owner)
            .json(json!({"slot":0}))
            .await
            .assert_redirect();
    }
    let mut project = f.project;
    update!(project {
        archived_at: Some(laravel::now())
    })
    .await?;
    for (path, input) in [
        ("baselines", json!({"slot":0})),
        ("plans", json!({"name":"Invalid"})),
        (
            "capacity/rates",
            json!({"resource":format!("member:{}",f.member.id),"effective_from":"2026-03-10","minutes":60,"points":1}),
        ),
    ] {
        app.post(format!("{base}/{path}"))
            .acting_as(&f.owner)
            .json(input)
            .await
            .assert_forbidden();
    }
    Ok(())
}

#[laravel::test]
async fn summary_attachments_development_and_shortcuts_views_work(app: Application) -> laravel::Result<()> {
    let mut f = setup_project_fixture(&app, "VIEWS").await?;

    // Configure Issue Security Level restricting confidential issue to owner only
    let scheme = create!(IssueSecurityScheme {
        organization_id: f.org_id,
        name: "Restricted Scheme",
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Owner Only",
        is_default: false,
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: level.id,
        member_type: SecurityMemberType::User,
        member_id: Some(f.owner.id),
    })
    .await?;
    update!(f.project {
        issue_security_scheme_id: Some(scheme.id),
    })
    .await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(f.org_id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let done_status = Status::first_where(Status::organization_id.eq(f.org_id) & Status::slug.eq("done"))
        .await?
        .unwrap();

    // Visible active issue (Done)
    let vis_json = app
        .post(format!("/projects/{}/issues", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "issue_type_id": task_type.id, "summary": "Visible Done Issue" }))
        .await
        .assert_created()
        .json();
    let mut vis_issue = Issue::find_or_fail(vis_json["id"].as_u64().unwrap()).await?;
    update!(vis_issue {
        status_id: done_status.id
    })
    .await?;

    // Restricted issue (hidden from member via security level)
    let sec_json = app
        .post(format!("/projects/{}/issues", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "issue_type_id": task_type.id, "summary": "Secret Issue" }))
        .await
        .assert_created()
        .json();
    let mut sec_issue = Issue::find_or_fail(sec_json["id"].as_u64().unwrap()).await?;
    update!(sec_issue {
        security_level_id: Some(level.id)
    })
    .await?;

    // Archived issue (hidden from summary, attachments, development)
    let arch_json = app
        .post(format!("/projects/{}/issues", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "issue_type_id": task_type.id, "summary": "Archived Issue" }))
        .await
        .assert_created()
        .json();
    let mut arch_issue = Issue::find_or_fail(arch_json["id"].as_u64().unwrap()).await?;
    update!(arch_issue {
        archived_at: Some(laravel::now()),
        archived_by: Some(f.owner.id),
    })
    .await?;

    // Attachments on visible, secret, and archived issues
    create!(Attachment {
        issue_id: vis_issue.id,
        uploader_id: f.owner.id,
        filename: "diagram.png",
        storage_disk: "local",
        storage_path: "attachments/diagram.png",
        mime_type: "image/png",
        size_bytes: 1024,
    })
    .await?;
    create!(Attachment {
        issue_id: sec_issue.id,
        uploader_id: f.owner.id,
        filename: "secret.pdf",
        storage_disk: "local",
        storage_path: "attachments/secret.pdf",
        mime_type: "application/pdf",
        size_bytes: 2048,
    })
    .await?;
    create!(Attachment {
        issue_id: arch_issue.id,
        uploader_id: f.owner.id,
        filename: "archived.txt",
        storage_disk: "local",
        storage_path: "attachments/archived.txt",
        mime_type: "text/plain",
        size_bytes: 128,
    })
    .await?;

    // Dev integration + dev links on visible, secret, and archived issues
    let dev_int = create!(DevIntegration {
        organization_id: f.org_id,
        provider: DevProvider::Github,
        name: "GitHub",
        webhook_secret: "secret",
        is_active: true,
    })
    .await?;
    create!(IssueDevLink {
        issue_id: vis_issue.id,
        dev_integration_id: dev_int.id,
        kind: DevLinkKind::PullRequest,
        external_id: "pr-1",
        title: "feat: visible PR",
        url: "https://github.com/acme/repo/pull/1",
        repo_name: "acme/repo",
        branch_name: Some("feat/visible"),
        status: "open",
        author_name: Some("Alice"),
        occurred_at: laravel::now(),
    })
    .await?;
    create!(IssueDevLink {
        issue_id: sec_issue.id,
        dev_integration_id: dev_int.id,
        kind: DevLinkKind::Branch,
        external_id: "br-secret",
        title: "secret branch",
        url: "https://github.com/acme/repo/tree/secret",
        repo_name: "acme/repo",
        branch_name: Some("secret"),
        status: "active",
        author_name: Some("Alice"),
        occurred_at: laravel::now(),
    })
    .await?;
    create!(IssueDevLink {
        issue_id: arch_issue.id,
        dev_integration_id: dev_int.id,
        kind: DevLinkKind::Commit,
        external_id: "abc1234",
        title: "archived commit",
        url: "https://github.com/acme/repo/commit/abc1234",
        repo_name: "acme/repo",
        branch_name: None,
        status: "committed",
        author_name: Some("Alice"),
        occurred_at: laravel::now(),
    })
    .await?;

    app.post(format!("/projects/{}/baselines", f.project.id))
        .acting_as(&f.owner)
        .json(json!({"slot":10}))
        .await
        .assert_redirect();
    for view in ["timeline", "capacity"] {
        let data = app
            .get(format!("/projects/{}/{view}", f.project.id))
            .acting_as(&f.member)
            .header("Accept", "application/json")
            .await
            .assert_ok()
            .json();
        assert_eq!(data["tasks"].as_array().unwrap().len(), 1);
        assert_eq!(data["tasks"][0]["id"], vis_issue.id);
        if view == "timeline" {
            assert_eq!(data["baselines"].as_array().unwrap().len(), 1);
            assert_eq!(data["baselines"][0]["id"], vis_issue.id);
        }
    }

    // 1. Summary: owner sees 2 non-archived issues (1 done, 1 open), member sees 1 (1 done, 0 open)
    let owner_summary = app
        .get(format!("/projects/{}/summary", f.project.id))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(owner_summary["stats"]["total"], 2);
    assert_eq!(owner_summary["stats"]["completed"], 1);
    assert_eq!(owner_summary["stats"]["open"], 1);

    let member_summary = app
        .get(format!("/projects/{}/summary", f.project.id))
        .acting_as(&f.member)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(member_summary["stats"]["total"], 1);
    assert_eq!(member_summary["stats"]["completed"], 1);
    assert_eq!(member_summary["stats"]["open"], 0);

    // 2. Attachments: member only sees diagram.png (not secret.pdf or archived.txt)
    let member_att = app
        .get(format!("/projects/{}/attachments", f.project.id))
        .acting_as(&f.member)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(member_att["attachments"].as_array().unwrap().len(), 1);
    assert_eq!(member_att["attachments"][0]["filename"], "diagram.png");

    // Owner sees 2 (vis + secret, excluding archived)
    let owner_att = app
        .get(format!("/projects/{}/attachments", f.project.id))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(owner_att["attachments"].as_array().unwrap().len(), 2);

    // 3. Development: member only sees visible PR, owner sees 2 (excluding archived)
    let member_dev = app
        .get(format!("/projects/{}/development", f.project.id))
        .acting_as(&f.member)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(member_dev["devLinks"].as_array().unwrap().len(), 1);
    assert_eq!(member_dev["devLinks"][0]["external_id"], "pr-1");

    let owner_dev = app
        .get(format!("/projects/{}/development", f.project.id))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(owner_dev["devLinks"].as_array().unwrap().len(), 2);

    // 4. Shortcuts: validates URLs, rejects javascript:, enforces ProjectPolicy::administer
    app.post(format!("/projects/{}/shortcuts", f.project.id))
        .acting_as(&f.member)
        .json(json!({ "name": "Runbook", "url": "https://docs.example.com" }))
        .await
        .assert_forbidden();

    app.post(format!("/projects/{}/shortcuts", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "name": "XSS", "url": "javascript:alert(1)" }))
        .await
        .assert_unprocessable();

    let sc = app
        .post(format!("/projects/{}/shortcuts", f.project.id))
        .acting_as(&f.owner)
        .json(json!({
            "name": "Architecture Docs",
            "url": "https://docs.example.com/arch",
            "description": "System overview"
        }))
        .await
        .assert_created()
        .json();
    let sc_id = sc["id"].as_u64().unwrap();

    let sc_list = app
        .get(format!("/projects/{}/shortcuts", f.project.id))
        .acting_as(&f.member)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(sc_list["shortcuts"].as_array().unwrap().len(), 1);
    assert_eq!(sc_list["canAdminister"], false);

    app.patch(format!("/projects/{}/shortcuts/{}", f.project.id, sc_id))
        .acting_as(&f.owner)
        .json(json!({ "name": "Updated Docs", "url": "/projects/1/docs" }))
        .await
        .assert_ok()
        .assert_json_path("name", "Updated Docs");

    app.delete(format!("/projects/{}/shortcuts/{}", f.project.id, sc_id))
        .acting_as(&f.member)
        .await
        .assert_forbidden();

    app.delete(format!("/projects/{}/shortcuts/{}", f.project.id, sc_id))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("deleted", true);
    assert!(ProjectShortcut::find(sc_id).await?.is_none());

    update!(vis_issue {
        deleted_at: Some(laravel::now())
    })
    .await?;
    for view in ["timeline", "capacity"] {
        app.get(format!("/projects/{}/{view}", f.project.id))
            .acting_as(&f.member)
            .header("Accept", "application/json")
            .await
            .assert_ok()
            .assert_json_path("tasks", json!([]));
    }
    app.post(format!("/projects/{}/baselines", f.project.id))
        .acting_as(&f.owner)
        .json(json!({"slot":10}))
        .await
        .assert_redirect();
    let snapshot = ScheduleBaseline::first_where(ScheduleBaseline::project_id.eq(f.project.id))
        .await?
        .unwrap();
    let dates = snapshot.dates.as_array().unwrap();
    assert_eq!(dates.len(), 1);
    assert_eq!(dates[0]["id"], sec_issue.id);

    Ok(())
}

#[laravel::test]
async fn archiving_and_restoring_work_items_isolates_active_surfaces(app: Application) -> laravel::Result<()> {
    let f = setup_project_fixture(&app, "ARC").await?;

    // Ensure Kanban project or create one, OR use Scrum with an active sprint + backlog issue
    let task_type = IssueType::first_where(IssueType::organization_id.eq(f.org_id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();

    // Create a sprint and start it so board shows sprint issues
    let sprint_json = app
        .post(format!("/projects/{}/sprints", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "name": "Sprint 1" }))
        .await
        .assert_created()
        .json();
    let sprint_id = sprint_json["id"].as_u64().unwrap();
    app.post(format!("/sprints/{}/start", sprint_id))
        .acting_as(&f.owner)
        .json(json!({}))
        .await
        .assert_ok();

    let active_json = app
        .post(format!("/projects/{}/issues", f.project.id))
        .acting_as(&f.owner)
        .json(json!({
            "issue_type_id": task_type.id,
            "summary": "Keep Active Task",
            "sprint_id": sprint_id,
        }))
        .await
        .assert_created()
        .json();
    let target_json = app
        .post(format!("/projects/{}/issues", f.project.id))
        .acting_as(&f.owner)
        .json(json!({
            "issue_type_id": task_type.id,
            "summary": "Archive Target Task",
            "sprint_id": sprint_id,
        }))
        .await
        .assert_created()
        .json();

    let active_id = active_json["id"].as_u64().unwrap();
    let target_id = target_json["id"].as_u64().unwrap();
    let target_key = target_json["key"].as_str().unwrap().to_owned();

    // Archive target issue
    app.post(format!("/issues/{}/archive", target_id))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("archived", true);

    // 1. Hidden from board
    let board_page = app
        .get(format!("/projects/{}/board", f.project.id))
        .acting_as(&f.owner)
        .await
        .assert_inertia();
    let board_issues = board_page.page().props["issues"].as_array().unwrap();
    assert_eq!(board_issues.len(), 1);
    assert_eq!(board_issues[0]["id"], active_id);

    // 2. Hidden from backlog
    let backlog_page = app
        .get(format!("/projects/{}/backlog", f.project.id))
        .acting_as(&f.owner)
        .await
        .assert_inertia();
    let backlog_issues = backlog_page.page().props["issues"].as_array().unwrap();
    assert_eq!(backlog_issues.len(), 1);
    assert_eq!(backlog_issues[0]["id"], active_id);

    // 3. Hidden from project issues list
    let list_page = app
        .get(format!("/projects/{}/issues", f.project.id))
        .acting_as(&f.owner)
        .await
        .assert_inertia();
    let list_issues = list_page.page().props["issues"].as_array().unwrap();
    assert_eq!(list_issues.len(), 1);
    assert_eq!(list_issues[0]["id"], active_id);

    // 4. Hidden from /search/quick
    let quick = app
        .get("/search/quick?q=Archive%20Target")
        .acting_as(&f.owner)
        .await
        .assert_ok()
        .json();
    assert!(quick["issues"].as_array().unwrap().is_empty());

    // 5. Hidden from JqlExecutor
    let (jql_ids, _) = JqlExecutor::search_ids(&f.owner, f.org_id, Some(&[f.project.id]), "project = ARC", 50, 0, true)
        .await
        .expect("jql search");
    assert_eq!(jql_ids, vec![active_id]);

    // 6. Appears on /projects/{id}/archived
    let archived_json = app
        .get(format!("/projects/{}/archived", f.project.id))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    let archived_rows = archived_json["issues"].as_array().unwrap();
    assert_eq!(archived_rows.len(), 1);
    assert_eq!(archived_rows[0]["id"], target_id);
    assert_eq!(archived_rows[0]["can_restore"], true);

    // 7. Remains viewable at /browse/{key} with archived_at populated
    let browse_page = app
        .get(format!("/browse/{}", target_key))
        .acting_as(&f.owner)
        .await
        .assert_inertia();
    assert!(browse_page.page().props["issue"]["archived_at"].is_string());
    assert_eq!(browse_page.page().props["issue"]["archived_by"], f.owner.id);

    // 8. Restore via DELETE /issues/{id}/archive -> returns to active surfaces
    app.delete(format!("/issues/{}/archive", target_id))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("archived", false);

    let board_after = app
        .get(format!("/projects/{}/board", f.project.id))
        .acting_as(&f.owner)
        .await
        .assert_inertia();
    assert_eq!(board_after.page().props["issues"].as_array().unwrap().len(), 2);

    let archived_after = app
        .get(format!("/projects/{}/archived", f.project.id))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(archived_after["issues"].as_array().unwrap().is_empty());

    Ok(())
}
