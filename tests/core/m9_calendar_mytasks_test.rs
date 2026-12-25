use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    DefaultAssignee, GranteeType, Issue, IssueSecurityLevel, IssueSecurityLevelMember, IssueSecurityScheme, IssueType,
    OrgRole, Organization, OrganizationMember, PermissionScheme, PermissionSchemeGrant, Priority, Project,
    ProjectPermission, ProjectRole, ProjectRoleAssignment, ProjectTemplate, SecurityMemberType, Sprint, SprintState,
    Status, StatusCategory, SubjectType, User, Version, VersionStatus, Workflow, WorkflowTransition,
};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::json;

struct CalendarFixture {
    org_a: Organization,
    org_b: Organization,
    org_c: Organization,
    owner: User,
    dev: User,
    viewer: User,
    stranger: User,
    proj_a1: Project,
    proj_a2: Project,
    proj_a_locked: Project,
    proj_b1: Project,
    proj_c1: Project,
    epic_type: IssueType,
    task_type: IssueType,
    bug_type: IssueType,
    #[allow(dead_code)]
    todo_status: Status,
    in_progress_status: Status,
    done_status: Status,
    high_priority: Priority,
    low_priority: Priority,
}

async fn add_member(org_id: u64, user_id: u64, role: OrgRole) -> laravel::Result<()> {
    create!(OrganizationMember {
        organization_id: org_id,
        user_id,
        role,
        joined_at: laravel::now(),
    })
    .await?;
    Ok(())
}

async fn assign_role(org_id: u64, project_id: u64, user_id: u64, role_name: &str) -> laravel::Result<()> {
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org_id) & ProjectRole::name.eq(role_name))
        .await?
        .expect("role exists");
    create!(ProjectRoleAssignment {
        project_id,
        project_role_id: role.id,
        subject_type: SubjectType::User,
        subject_id: user_id,
    })
    .await?;
    Ok(())
}

async fn setup_calendar_fixture(app: &Application) -> laravel::Result<CalendarFixture> {
    let mut owner = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let stranger = User::factory().create().await?;

    let org_a = create_organization_with_defaults(&owner, "Cal Org A", Some("cal-org-a")).await?;
    let org_b = create_organization_with_defaults(&owner, "Cal Org B", Some("cal-org-b")).await?;
    let org_c = create_organization_with_defaults(&stranger, "Cal Org C", Some("cal-org-c")).await?;

    add_member(org_a.id, dev.id, OrgRole::Member).await?;
    add_member(org_a.id, viewer.id, OrgRole::Member).await?;
    add_member(org_b.id, dev.id, OrgRole::Member).await?;

    // Switch org A & create two projects + one locked private project
    app.post(format!("/organizations/switch/{}", org_a.id))
        .acting_as(&owner)
        .await
        .assert_redirect();
    owner = User::find_or_fail(owner.id).await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "CAL1", "name": "Calendar One", "template": "scrum", "access_level": "private" }))
        .await
        .assert_redirect();
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "CAL2", "name": "Calendar Two", "template": "kanban", "access_level": "open" }))
        .await
        .assert_redirect();

    let proj_a1 = Project::first_where(Project::organization_id.eq(org_a.id) & Project::key.eq("CAL1"))
        .await?
        .unwrap();
    let proj_a2 = Project::first_where(Project::organization_id.eq(org_a.id) & Project::key.eq("CAL2"))
        .await?
        .unwrap();

    // Locked project in Org A where dev has NO BrowseProjects permission
    let locked_scheme = create!(PermissionScheme {
        organization_id: org_a.id,
        name: "Owner Only Browse",
        is_default: false,
    })
    .await?;
    let admin_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org_a.id) & ProjectRole::name.eq("Administrators"))
            .await?
            .unwrap();
    create!(PermissionSchemeGrant {
        permission_scheme_id: locked_scheme.id,
        permission: ProjectPermission::BrowseProjects,
        grantee_type: GranteeType::ProjectRole,
        grantee_id: Some(admin_role.id),
    })
    .await?;
    let proj_a_locked = create!(Project {
        organization_id: org_a.id,
        key: "LOCK",
        name: "Locked Cal",
        template: ProjectTemplate::Kanban,
        lead_id: Some(owner.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: "#FF5630",
        permission_scheme_id: locked_scheme.id,
    })
    .await?;

    assign_role(org_a.id, proj_a1.id, dev.id, "Developers").await?;
    assign_role(org_a.id, proj_a1.id, viewer.id, "Viewers").await?;
    assign_role(org_a.id, proj_a2.id, dev.id, "Developers").await?;

    // Org B project
    app.post(format!("/organizations/switch/{}", org_b.id))
        .acting_as(&owner)
        .await
        .assert_redirect();
    owner = User::find_or_fail(owner.id).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "ORGB", "name": "Org B Project", "template": "kanban", "access_level": "open" }))
        .await
        .assert_redirect();
    let proj_b1 = Project::first_where(Project::organization_id.eq(org_b.id) & Project::key.eq("ORGB"))
        .await?
        .unwrap();
    assign_role(org_b.id, proj_b1.id, dev.id, "Developers").await?;

    // Org C project (stranger's org)
    app.post("/projects")
        .acting_as(&stranger)
        .json(json!({ "key": "ORGC", "name": "Org C Project", "template": "kanban" }))
        .await
        .assert_redirect();
    let proj_c1 = Project::first_where(Project::organization_id.eq(org_c.id) & Project::key.eq("ORGC"))
        .await?
        .unwrap();

    // Switch owner back to org_a
    app.post(format!("/organizations/switch/{}", org_a.id))
        .acting_as(&owner)
        .await
        .assert_redirect();
    owner = User::find_or_fail(owner.id).await?;

    let epic_type = IssueType::first_where(IssueType::organization_id.eq(org_a.id) & IssueType::slug.eq("epic"))
        .await?
        .unwrap();
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org_a.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let bug_type = IssueType::first_where(IssueType::organization_id.eq(org_a.id) & IssueType::slug.eq("bug"))
        .await?
        .unwrap();

    let statuses = Status::query()
        .filter(Status::organization_id.eq(org_a.id))
        .order_by(Status::id)
        .get()
        .await?;
    let todo_status = statuses
        .iter()
        .find(|s| s.category == StatusCategory::ToDo)
        .unwrap()
        .clone();
    let in_progress_status = statuses
        .iter()
        .find(|s| s.category == StatusCategory::InProgress)
        .unwrap_or(&todo_status)
        .clone();
    let done_status = statuses
        .iter()
        .find(|s| s.category == StatusCategory::Done)
        .unwrap_or(&todo_status)
        .clone();

    let priorities = Priority::query()
        .filter(Priority::organization_id.eq(org_a.id))
        .order_by(Priority::rank)
        .get()
        .await?;
    let high_priority = priorities[0].clone();
    let low_priority = priorities.last().unwrap().clone();

    Ok(CalendarFixture {
        org_a,
        org_b,
        org_c,
        owner,
        dev,
        viewer,
        stranger,
        proj_a1,
        proj_a2,
        proj_a_locked,
        proj_b1,
        proj_c1,
        epic_type,
        task_type,
        bug_type,
        todo_status,
        in_progress_status,
        done_status,
        high_priority,
        low_priority,
    })
}

#[laravel::test]
async fn calendar_restores_the_saved_mode_for_its_scope_unless_the_url_overrides_it(
    app: Application,
) -> laravel::Result<()> {
    let f = setup_calendar_fixture(&app).await?;
    let preferences_url = format!("/projects/{}/preferences", f.proj_a1.id);
    let calendar_url = format!("/projects/{}/calendar?date=2026-12-14", f.proj_a1.id);
    let monthly_pin = "01000000000000000000000000000000";
    let weekly_pin = "02000000000000000000000000000000";
    let board_pin = "03000000000000000000000000000000";

    app.patch(&preferences_url)
        .acting_as(&f.dev)
        .json(json!({
            "expected_revision": 0,
            "settings": {
                "pinnedViews": [
                    {"id": monthly_pin, "kind": "calendar", "name": "Monthly"},
                    {"id": weekly_pin, "kind": "calendar", "name": "Weekly"},
                    {"id": board_pin, "kind": "board", "name": "Board"},
                ],
                "viewSettings": {(monthly_pin): {"calendarMode": "month"}},
            },
        }))
        .await
        .assert_ok();
    for scope in ["calendar", weekly_pin] {
        app.patch(&preferences_url)
            .acting_as(&f.dev)
            .json(json!({"settings": {"viewSettings": {(scope): {"calendarMode": "week"}}}}))
            .await
            .assert_ok();
    }

    for (query, expected_mode, expected_start, expected_end) in [
        (String::new(), "week", "2026-12-14", "2026-12-20"),
        ("&view=month".to_owned(), "month", "2026-11-30", "2027-01-03"),
        (format!("&pinned={monthly_pin}"), "month", "2026-11-30", "2027-01-03"),
        (
            format!("&pinned={monthly_pin}&view=week"),
            "week",
            "2026-12-14",
            "2026-12-20",
        ),
        (format!("&pinned={weekly_pin}"), "week", "2026-12-14", "2026-12-20"),
        (
            format!("&pinned={weekly_pin}&view=month"),
            "month",
            "2026-11-30",
            "2027-01-03",
        ),
        (format!("&pinned={board_pin}"), "month", "2026-11-30", "2027-01-03"),
        ("&pinned=invalid".to_owned(), "month", "2026-11-30", "2027-01-03"),
    ] {
        app.get(format!("{calendar_url}{query}"))
            .acting_as(&f.dev)
            .await
            .assert_inertia()
            .component("Projects/Calendar")
            .equals("view", expected_mode)
            .equals("rangeStart", expected_start)
            .equals("rangeEnd", expected_end);
    }

    app.get(&calendar_url)
        .acting_as(&f.viewer)
        .await
        .assert_inertia()
        .equals("view", "month");

    let other_calendar = format!("/projects/{}/calendar?date=2026-12-14", f.proj_a2.id);
    for url in [other_calendar.clone(), format!("{other_calendar}&pinned={weekly_pin}")] {
        app.get(url)
            .acting_as(&f.dev)
            .await
            .assert_inertia()
            .equals("view", "month");
    }

    Ok(())
}

#[laravel::test]
async fn enabled_views_toggles_calendar_goals_forms_tabs(app: Application) -> laravel::Result<()> {
    let f = setup_calendar_fixture(&app).await?;

    // Enable calendar, goals, and forms via PATCH /projects/{project}/views
    let res = app
        .patch(format!("/projects/{}/views", f.proj_a1.id))
        .acting_as(&f.owner)
        .json(json!({
            "enabled_views": ["board", "issues", "calendar", "goals", "forms"],
            "view_config": {
                "tab_order": ["board", "issues", "calendar", "goals", "forms"]
            }
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(
        res["enabled_views"],
        json!(["board", "issues", "calendar", "goals", "forms"])
    );

    // Reload project page and verify project prop persists enabled_views
    let board_page = app
        .get(format!("/projects/{}/board", f.proj_a1.id))
        .acting_as(&f.dev)
        .await
        .assert_inertia();
    assert_eq!(
        board_page.page().props["project"]["enabled_views"],
        json!(["board", "issues", "calendar", "goals", "forms"])
    );

    // Non-admin dev cannot toggle views (403)
    app.patch(format!("/projects/{}/views", f.proj_a1.id))
        .acting_as(&f.dev)
        .json(json!({ "enabled_views": ["board"] }))
        .await
        .assert_forbidden();

    // Remove calendar/forms again
    app.patch(format!("/projects/{}/views", f.proj_a1.id))
        .acting_as(&f.owner)
        .json(json!({ "enabled_views": ["board", "issues", "goals"] }))
        .await
        .assert_ok();

    let reloaded = Project::find_or_fail(f.proj_a1.id).await?;
    assert_eq!(reloaded.enabled_views, json!(["board", "issues", "goals"]));

    Ok(())
}

#[laravel::test]
async fn project_calendar_renders_issues_sprints_releases_filters_and_updates_dates(
    app: Application,
) -> laravel::Result<()> {
    let mut f = setup_calendar_fixture(&app).await?;

    // Security level for confidential issue
    let scheme = create!(IssueSecurityScheme {
        organization_id: f.org_a.id,
        name: "Cal Sec",
    })
    .await?;
    let owner_only = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Owner Only",
        is_default: false,
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: owner_only.id,
        member_type: SecurityMemberType::User,
        member_id: Some(f.owner.id),
    })
    .await?;
    update!(f.proj_a1 {
        issue_security_scheme_id: Some(scheme.id),
    })
    .await?;

    // Seed Epic, Sprint, Release (Version), and Issues
    let epic = app
        .post(format!("/projects/{}/issues", f.proj_a1.id))
        .acting_as(&f.owner)
        .json(json!({
            "issue_type_id": f.epic_type.id,
            "summary": "Calendar Epic",
        }))
        .await
        .assert_created()
        .json();
    let epic_id = epic["id"].as_u64().unwrap();

    let sprint_start: Timestamp = "2026-12-14T00:00:00Z".parse().unwrap();
    let sprint_end: Timestamp = "2026-12-28T23:59:59Z".parse().unwrap();
    let sprint = create!(Sprint {
        project_id: f.proj_a1.id,
        name: "Cal Sprint 12",
        state: SprintState::Active,
        position: 1,
        start_date: Some(sprint_start),
        end_date: Some(sprint_end),
    })
    .await?;

    let rel_start: Date = "2026-12-01".parse().unwrap();
    let rel_date: Date = "2026-12-20".parse().unwrap();
    let release = create!(Version {
        project_id: f.proj_a1.id,
        name: "v2.4.0",
        status: VersionStatus::Unreleased,
        start_date: Some(rel_start),
        release_date: Some(rel_date),
    })
    .await?;

    // Visible Task spanning Dec 15..Dec 17 (within week of Dec 14)
    let task_res = app
        .post(format!("/projects/{}/issues", f.proj_a1.id))
        .acting_as(&f.owner)
        .json(json!({
            "issue_type_id": f.task_type.id,
            "priority_id": f.high_priority.id,
            "summary": "Deploy Calendar Grid",
            "assignee_id": f.dev.id,
            "epic_id": epic_id,
            "labels": ["frontend"],
            "start_date": "2026-12-15",
            "due_date": "2026-12-17",
        }))
        .await
        .assert_created()
        .json();
    let task_id = task_res["id"].as_u64().unwrap();

    // Visible Bug on Dec 24 (outside week of Dec 14, inside month Dec 2026)
    let bug_res = app
        .post(format!("/projects/{}/issues", f.proj_a1.id))
        .acting_as(&f.owner)
        .json(json!({
            "issue_type_id": f.bug_type.id,
            "priority_id": f.low_priority.id,
            "summary": "Fix Holiday Timezone",
            "assignee_id": f.owner.id,
            "labels": ["backend"],
            "due_date": "2026-12-24",
        }))
        .await
        .assert_created()
        .json();
    let bug_id = bug_res["id"].as_u64().unwrap();

    // Confidential issue (hidden from dev)
    let secret_res = app
        .post(format!("/projects/{}/issues", f.proj_a1.id))
        .acting_as(&f.owner)
        .json(json!({
            "issue_type_id": f.task_type.id,
            "summary": "Secret Audit Task",
            "security_level_id": owner_only.id,
            "due_date": "2026-12-16",
        }))
        .await
        .assert_created()
        .json();
    let secret_id = secret_res["id"].as_u64().unwrap();

    // Archived issue (hidden from everyone)
    let archived_res = app
        .post(format!("/projects/{}/issues", f.proj_a1.id))
        .acting_as(&f.owner)
        .json(json!({
            "issue_type_id": f.task_type.id,
            "summary": "Archived Calendar Task",
            "due_date": "2026-12-16",
        }))
        .await
        .assert_created()
        .json();
    let archived_id = archived_res["id"].as_u64().unwrap();
    app.post(format!("/issues/{archived_id}/archive"))
        .acting_as(&f.owner)
        .await
        .assert_redirect();

    // 1. Month view via Inertia
    let month_page = app
        .get(format!(
            "/projects/{}/calendar?view=month&date=2026-12-14",
            f.proj_a1.id
        ))
        .acting_as(&f.dev)
        .await
        .assert_inertia();
    month_page
        .component("Projects/Calendar")
        .equals("view", "month")
        .equals("anchorDate", "2026-12-14")
        .has("rangeStart")
        .has("rangeEnd")
        .has("sprints")
        .has("releases")
        .has("metadata")
        .has("permissions");

    // Month JSON for dev: sees task & bug, sprint & release; does NOT see secret or archived
    let month_json = app
        .get(format!(
            "/projects/{}/calendar?view=month&date=2026-12-14",
            f.proj_a1.id
        ))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    let cal_issues = month_json["issues"].as_array().unwrap();
    assert!(cal_issues.iter().any(|i| i["id"] == task_id));
    assert!(cal_issues.iter().any(|i| i["id"] == bug_id));
    // The issue menu needs these to offer only what the person may do.
    let task_row = cal_issues.iter().find(|i| i["id"] == task_id).unwrap();
    assert_eq!(task_row["is_flagged"], false);
    assert!(task_row.get("sprint_id").is_some());
    for permission in [
        "canTransition",
        "canAssign",
        "canDelete",
        "canLink",
        "canComment",
        "canWork",
    ] {
        assert!(month_json["permissions"][permission].is_boolean(), "{permission}");
    }
    assert!(month_json["metadata"]["resolutions"].is_array());
    assert!(month_json["metadata"]["teams"].is_array());
    assert!(!cal_issues.iter().any(|i| i["id"] == secret_id));
    assert!(!cal_issues.iter().any(|i| i["id"] == archived_id));
    assert!(
        month_json["sprints"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["id"] == sprint.id)
    );
    assert!(
        month_json["releases"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == release.id)
    );

    // Owner DOES see secret issue
    let owner_month = app
        .get(format!(
            "/projects/{}/calendar?view=month&date=2026-12-14",
            f.proj_a1.id
        ))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        owner_month["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["id"] == secret_id)
    );

    // 2. Week view + project filter synchronization (q, assignee, type, priority, label, epic, status)
    let week_filtered = app
        .get(format!(
            "/projects/{}/calendar?view=week&date=2026-12-14&q=Deploy&assignee={}&type={}&priority={}&epic={}",
            f.proj_a1.id, f.dev.id, f.task_type.id, f.high_priority.id, epic_id
        ))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(week_filtered["view"], "week");
    let wf_issues = week_filtered["issues"].as_array().unwrap();
    assert_eq!(wf_issues.len(), 1);
    assert_eq!(wf_issues[0]["id"], task_id);

    // 3. Drag-and-drop date update (PATCH /issues/{issue}) persists start_date & due_date
    app.patch(format!("/issues/{task_id}"))
        .acting_as(&f.dev)
        .json(json!({
            "start_date": "2026-12-18",
            "due_date": "2026-12-20",
        }))
        .await
        .assert_ok();
    let moved_task = Issue::find_or_fail(task_id).await?;
    assert_eq!(
        moved_task.start_date.map(|d| d.to_string()).as_deref(),
        Some("2026-12-18")
    );
    assert_eq!(
        moved_task.due_date.map(|d| d.to_string()).as_deref(),
        Some("2026-12-20")
    );

    // Viewer cannot drag-drop dates (403)
    app.patch(format!("/issues/{task_id}"))
        .acting_as(&f.viewer)
        .json(json!({ "due_date": "2026-12-21" }))
        .await
        .assert_forbidden();

    // 4. Quick Issue creation on day cell (POST /projects/{project}/issues)
    let quick_res = app
        .post(format!("/projects/{}/issues", f.proj_a1.id))
        .acting_as(&f.dev)
        .json(json!({
            "issue_type_id": f.task_type.id,
            "summary": "Quick Day Cell Task",
            "start_date": "2026-12-16",
            "due_date": "2026-12-16",
        }))
        .await
        .assert_created()
        .json();
    let quick_id = quick_res["id"].as_u64().unwrap();

    let after_quick = app
        .get(format!(
            "/projects/{}/calendar?view=month&date=2026-12-14",
            f.proj_a1.id
        ))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        after_quick["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["id"] == quick_id)
    );

    // 5. Access control: stranger -> 404, unauthenticated -> redirect
    app.get(format!("/projects/{}/calendar", f.proj_a1.id))
        .acting_as(&f.stranger)
        .header("Accept", "application/json")
        .await
        .assert_not_found();
    app.get(format!("/projects/{}/calendar", f.proj_a1.id))
        .await
        .assert_redirect();

    Ok(())
}

#[laravel::test]
async fn my_tasks_aggregates_cross_project_cross_org_with_grouping_and_isolation(
    app: Application,
) -> laravel::Result<()> {
    let mut f = setup_calendar_fixture(&app).await?;

    // Travel to Monday 2026-12-14T10:00:00Z so due buckets are completely unambiguous
    let monday: Timestamp = "2026-12-14T10:00:00Z".parse().unwrap();
    app.travel_to(monday);

    // Org B metadata for creating an issue in proj_b1
    let task_type_b = IssueType::first_where(IssueType::organization_id.eq(f.org_b.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let task_type_c = IssueType::first_where(IssueType::organization_id.eq(f.org_c.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();

    // Issue 1 (Org A, proj_a1): overdue (2026-12-13), status = To Do
    let overdue_res = app
        .post(format!("/projects/{}/issues", f.proj_a1.id))
        .acting_as(&f.owner)
        .json(json!({
            "issue_type_id": f.task_type.id,
            "summary": "My Overdue Task",
            "assignee_id": f.dev.id,
            "due_date": "2026-12-13",
        }))
        .await
        .assert_created()
        .json();
    let overdue_id = overdue_res["id"].as_u64().unwrap();

    // Issue 2 (Org A, proj_a2): today (2026-12-14), status = In Progress
    let today_res = app
        .post(format!("/projects/{}/issues", f.proj_a2.id))
        .acting_as(&f.owner)
        .json(json!({
            "issue_type_id": f.task_type.id,
            "status_id": f.in_progress_status.id,
            "summary": "My Today Task",
            "assignee_id": f.dev.id,
            "due_date": "2026-12-14",
        }))
        .await
        .assert_created()
        .json();
    let today_id = today_res["id"].as_u64().unwrap();

    // Issue 3 (Org B, proj_b1): this_week (2026-12-16 Wednesday)
    let week_res = app
        .post(format!("/projects/{}/issues", f.proj_b1.id))
        .acting_as(&f.owner)
        .json(json!({
            "issue_type_id": task_type_b.id,
            "summary": "Org B This Week Task",
            "assignee_id": f.dev.id,
            "due_date": "2026-12-16",
        }))
        .await
        .assert_created()
        .json();
    let week_id = week_res["id"].as_u64().unwrap();

    // Issue 4 (Org A, proj_a1): later (2027-01-20)
    let later_res = app
        .post(format!("/projects/{}/issues", f.proj_a1.id))
        .acting_as(&f.owner)
        .json(json!({
            "issue_type_id": f.task_type.id,
            "summary": "My Later Task",
            "assignee_id": f.dev.id,
            "due_date": "2027-01-20",
        }))
        .await
        .assert_created()
        .json();
    let later_id = later_res["id"].as_u64().unwrap();

    // Issue 5 (Org A, proj_a1): no_due_date
    let nodate_res = app
        .post(format!("/projects/{}/issues", f.proj_a1.id))
        .acting_as(&f.owner)
        .json(json!({
            "issue_type_id": f.task_type.id,
            "summary": "My Unscheduled Task",
            "assignee_id": f.dev.id,
        }))
        .await
        .assert_created()
        .json();
    let nodate_id = nodate_res["id"].as_u64().unwrap();

    // Excluded Issue A: assigned to owner (not dev)
    let other_assignee = app
        .post(format!("/projects/{}/issues", f.proj_a1.id))
        .acting_as(&f.owner)
        .json(json!({
            "issue_type_id": f.task_type.id,
            "summary": "Owner Only Task",
            "assignee_id": f.owner.id,
            "due_date": "2026-12-14",
        }))
        .await
        .assert_created()
        .json();
    let other_assignee_id = other_assignee["id"].as_u64().unwrap();

    // Excluded Issue B: assigned to dev in proj_a_locked (dev lacks BrowseProjects)
    let locked_issue = app
        .post(format!("/projects/{}/issues", f.proj_a_locked.id))
        .acting_as(&f.owner)
        .json(json!({
            "issue_type_id": f.task_type.id,
            "summary": "Locked Project Task Assigned To Dev",
            "assignee_id": f.dev.id,
            "due_date": "2026-12-14",
        }))
        .await
        .assert_created()
        .json();
    let locked_issue_id = locked_issue["id"].as_u64().unwrap();

    // Excluded Issue C: assigned to dev on proj_a1 but blocked by IssueSecurityLevel
    let scheme = create!(IssueSecurityScheme {
        organization_id: f.org_a.id,
        name: "MT Sec",
    })
    .await?;
    let sec_level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Owner Secret",
        is_default: false,
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: sec_level.id,
        member_type: SecurityMemberType::User,
        member_id: Some(f.owner.id),
    })
    .await?;
    update!(f.proj_a1 {
        issue_security_scheme_id: Some(scheme.id),
    })
    .await?;
    let sec_issue = app
        .post(format!("/projects/{}/issues", f.proj_a1.id))
        .acting_as(&f.owner)
        .json(json!({
            "issue_type_id": f.task_type.id,
            "summary": "Security Blocked Task",
            "assignee_id": f.dev.id,
            "security_level_id": sec_level.id,
            "due_date": "2026-12-14",
        }))
        .await
        .assert_created()
        .json();
    let sec_issue_id = sec_issue["id"].as_u64().unwrap();

    // Excluded Issue D: archived issue
    let arch_issue = app
        .post(format!("/projects/{}/issues", f.proj_a1.id))
        .acting_as(&f.owner)
        .json(json!({
            "issue_type_id": f.task_type.id,
            "summary": "Archived Dev Task",
            "assignee_id": f.dev.id,
            "due_date": "2026-12-14",
        }))
        .await
        .assert_created()
        .json();
    let arch_issue_id = arch_issue["id"].as_u64().unwrap();
    app.post(format!("/issues/{arch_issue_id}/archive"))
        .acting_as(&f.owner)
        .await
        .assert_redirect();

    // Excluded Issue E: Org C task (stranger's org)
    let orgc_issue = app
        .post(format!("/projects/{}/issues", f.proj_c1.id))
        .acting_as(&f.stranger)
        .json(json!({
            "issue_type_id": task_type_c.id,
            "summary": "Stranger Org Task",
            "assignee_id": f.stranger.id,
            "due_date": "2026-12-14",
        }))
        .await
        .assert_created()
        .json();
    let orgc_issue_id = orgc_issue["id"].as_u64().unwrap();

    // 1. Group by due_date (Inertia + JSON)
    app.get("/my-tasks?group_by=due_date")
        .acting_as(&f.dev)
        .await
        .assert_inertia()
        .component("MyTasks/Index")
        .equals("groupBy", "due_date")
        .has("groups")
        .has("tasks")
        .has("organizations")
        .has("projects");

    let by_due = app
        .get("/my-tasks?group_by=due_date")
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    let tasks = by_due["tasks"].as_array().unwrap();
    let task_ids: Vec<u64> = tasks.iter().map(|t| t["id"].as_u64().unwrap()).collect();

    assert_eq!(task_ids.len(), 5);
    assert!(task_ids.contains(&overdue_id));
    assert!(task_ids.contains(&today_id));
    assert!(task_ids.contains(&week_id));
    assert!(task_ids.contains(&later_id));
    assert!(task_ids.contains(&nodate_id));

    // Strict security isolation: none of the excluded issues appear
    assert!(!task_ids.contains(&other_assignee_id));
    assert!(!task_ids.contains(&locked_issue_id));
    assert!(!task_ids.contains(&sec_issue_id));
    assert!(!task_ids.contains(&arch_issue_id));
    assert!(!task_ids.contains(&orgc_issue_id));

    let groups = by_due["groups"].as_array().unwrap();
    let find_group = |key: &str| {
        groups
            .iter()
            .find(|g| g["key"] == key)
            .unwrap_or_else(|| panic!("missing group {key}"))
    };
    assert_eq!(find_group("overdue")["items"][0]["id"], overdue_id);
    assert_eq!(find_group("today")["items"][0]["id"], today_id);
    assert_eq!(find_group("this_week")["items"][0]["id"], week_id);
    assert_eq!(find_group("later")["items"][0]["id"], later_id);
    assert_eq!(find_group("no_due_date")["items"][0]["id"], nodate_id);

    // 2. Group by status
    let by_status = app
        .get("/my-tasks?group_by=status")
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(by_status["groupBy"], "status");
    assert!(
        by_status["groups"].as_array().unwrap().iter().any(|g| g["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|it| it["id"] == today_id))
    );

    // 3. Filter by org_id (Org B only) and q
    let org_b_only = app
        .get(format!("/my-tasks?org_id={}", f.org_b.id))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    let org_b_tasks = org_b_only["tasks"].as_array().unwrap();
    assert_eq!(org_b_tasks.len(), 1);
    assert_eq!(org_b_tasks[0]["id"], week_id);

    // Requesting org_id that user is NOT a member of returns empty / 403/404 without leaking Org C tasks
    let unauthorized_org = app
        .get(format!("/my-tasks?org_id={}", f.org_c.id))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await;
    if unauthorized_org.status().is_success() {
        let j = unauthorized_org.json();
        assert!(j["tasks"].as_array().unwrap().is_empty());
    }

    // 4. Inline due_date edit + status transition from My Tasks
    app.patch(format!("/issues/{nodate_id}"))
        .acting_as(&f.dev)
        .json(json!({ "due_date": "2026-12-14" }))
        .await
        .assert_ok();

    let wf = Workflow::first_where(Workflow::organization_id.eq(f.org_a.id))
        .await?
        .unwrap();
    let tr = WorkflowTransition::query()
        .filter(WorkflowTransition::workflow_id.eq(wf.id))
        .get()
        .await?
        .into_iter()
        .find(|t| t.to_status_id == f.done_status.id)
        .unwrap();
    app.post(format!("/issues/{overdue_id}/transitions"))
        .acting_as(&f.dev)
        .json(json!({ "transition_id": tr.id }))
        .await
        .assert_ok();
    assert_eq!(Issue::find_or_fail(overdue_id).await?.status_id, f.done_status.id);

    // Unauthenticated redirects to login
    app.get("/my-tasks").await.assert_redirect();

    Ok(())
}
