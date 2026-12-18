use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Board, BoardColumnAxis, Issue, IssueProjectPlacement, IssueType, OrgRole, OrganizationHierarchyLevel,
    OrganizationMember, Priority, Project, ProjectRole, ProjectRoleAssignment, SavedFilter, Status, StatusCategory,
    SubjectType, User,
};
use laravel::model::create;
use laravel::testing::prelude::*;

async fn setup_two_projects(app: &Application) -> laravel::Result<(User, User, Project, Project, u64)> {
    let owner = User::factory().create().await?;
    let outsider_in_b = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Hierarchy MultiBoard Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: outsider_in_b.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key": "HOME", "name": "Home Project", "template": "kanban"}))
        .await
        .assert_redirect();
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key": "DEST", "name": "Destination Board Project", "template": "kanban"}))
        .await
        .assert_redirect();

    let home = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("HOME"))
        .await?
        .unwrap();
    let dest = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("DEST"))
        .await?
        .unwrap();

    // Give outsider_in_b access ONLY to DEST (NOT to HOME!)
    let dev_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: dest.id,
        project_role_id: dev_role.id,
        subject_type: SubjectType::User,
        subject_id: outsider_in_b.id,
    })
    .await?;

    Ok((owner, outsider_in_b, home, dest, org.id))
}

#[laravel::test]
async fn n_level_hierarchy_cross_project_parent_cycle_guard_and_server_rollup_work(
    app: Application,
) -> laravel::Result<()> {
    let (owner, _outsider, home, dest, org_id) = setup_two_projects(&app).await?;

    // Create custom hierarchy levels 3 (Feature) and 4 (Initiative)
    app.post("/organizations/hierarchy-levels")
        .acting_as(&owner)
        .json(json!({"level": 3, "name": "Feature", "color": "#10B981"}))
        .await
        .assert_created();
    app.post("/organizations/hierarchy-levels")
        .acting_as(&owner)
        .json(json!({"level": 4, "name": "Initiative", "color": "#F59E0B"}))
        .await
        .assert_created();

    let levels = OrganizationHierarchyLevel::query()
        .filter(OrganizationHierarchyLevel::organization_id.eq(org_id))
        .order_by(OrganizationHierarchyLevel::level.asc())
        .get()
        .await?;
    assert!(levels.len() >= 5);

    // Create IssueTypes at level 4 and level 3
    app.post("/organizations/issue-types")
        .acting_as(&owner)
        .form([
            ("name", "Initiative"),
            ("hierarchy_level", "4"),
            ("is_subtask", "false"),
        ])
        .await
        .assert_redirect();
    app.post("/organizations/issue-types")
        .acting_as(&owner)
        .form([("name", "Feature"), ("hierarchy_level", "3"), ("is_subtask", "false")])
        .await
        .assert_redirect();

    let init_type = IssueType::first_where(IssueType::organization_id.eq(org_id) & IssueType::hierarchy_level.eq(4))
        .await?
        .unwrap();
    let feat_type = IssueType::first_where(IssueType::organization_id.eq(org_id) & IssueType::hierarchy_level.eq(3))
        .await?
        .unwrap();
    let epic_type = IssueType::first_where(IssueType::organization_id.eq(org_id) & IssueType::hierarchy_level.eq(2))
        .await?
        .unwrap();
    let story_type = IssueType::first_where(
        IssueType::organization_id.eq(org_id) & IssueType::hierarchy_level.eq(1) & IssueType::is_subtask.eq(false),
    )
    .await?
    .unwrap();

    // 4-level chain spanning HOME -> DEST -> HOME -> HOME:
    // Initiative (HOME) -> Feature (DEST, cross-project!) -> Epic (HOME) -> Story (HOME)
    let init_json = app
        .post(format!("/projects/{}/issues", home.id))
        .acting_as(&owner)
        .json(json!({"issue_type_id": init_type.id, "summary": "2026 Platform"}))
        .await
        .assert_created()
        .json();
    let init_id = init_json["id"].as_u64().unwrap();

    let feat_json = app
        .post(format!("/projects/{}/issues", dest.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": feat_type.id,
            "summary": "Scheduling Engine",
            "parent_id": init_id,
        }))
        .await
        .assert_created()
        .json();
    let feat_id = feat_json["id"].as_u64().unwrap();

    let epic_json = app
        .post(format!("/projects/{}/issues", home.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": epic_type.id,
            "summary": "CPM UI",
            "parent_id": feat_id,
        }))
        .await
        .assert_created()
        .json();
    let epic_id = epic_json["id"].as_u64().unwrap();

    let story1_json = app
        .post(format!("/projects/{}/issues", home.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": story_type.id,
            "summary": "Story 1",
            "parent_id": epic_id,
            "start_date": "2026-06-01",
            "due_date": "2026-06-05",
            "original_estimate_minutes": 120,
        }))
        .await
        .assert_created()
        .json();
    let story1_id = story1_json["id"].as_u64().unwrap();

    let done_status =
        Status::first_where(Status::organization_id.eq(org_id) & Status::category.eq(StatusCategory::Done))
            .await?
            .unwrap();
    app.post(format!("/projects/{}/issues", home.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": story_type.id,
            "summary": "Story 2 Done",
            "parent_id": epic_id,
            "status_id": done_status.id,
            "start_date": "2026-06-03",
            "due_date": "2026-06-10",
            "original_estimate_minutes": 360,
        }))
        .await
        .assert_created();

    // Verify server-side rollup propagated all the way up to Initiative!
    let epic = Issue::find(epic_id).await?.unwrap();
    assert_eq!(epic.rollup_children_total, 2);
    assert_eq!(epic.rollup_children_done, 1);
    assert_eq!(epic.rolled_up_estimate_minutes, Some(480));
    assert_eq!(epic.rolled_up_percent_done, Some(75)); // 360 / 480 = 75% weighted!
    assert_eq!(epic.rolled_up_start_date.unwrap().to_string(), "2026-06-01");
    assert_eq!(epic.rolled_up_due_date.unwrap().to_string(), "2026-06-10");

    let init = Issue::find(init_id).await?.unwrap();
    assert_eq!(init.rollup_children_total, 4); // feat + epic + story1 + story2
    assert_eq!(init.rolled_up_estimate_minutes, Some(480));

    // Switch Epic to average mode -> 1/2 = 50%
    app.patch(format!("/issues/{}", epic_id))
        .acting_as(&owner)
        .json(json!({"rollup_progress_mode": "average"}))
        .await
        .assert_ok();
    let epic_avg = Issue::find(epic_id).await?.unwrap();
    assert_eq!(epic_avg.rolled_up_percent_done, Some(50));

    // Cycle check: attaching Initiative under Story must be rejected (422)
    app.patch(format!("/issues/{}", init_id))
        .acting_as(&owner)
        .json(json!({"parent_id": story1_id}))
        .await
        .assert_unprocessable();

    Ok(())
}

#[laravel::test]
async fn multi_homing_placements_enforce_home_project_authorization_strictly(app: Application) -> laravel::Result<()> {
    let (owner, outsider_in_dest, home, dest, org_id) = setup_two_projects(&app).await?;
    let story_type = IssueType::first_where(
        IssueType::organization_id.eq(org_id) & IssueType::hierarchy_level.eq(1) & IssueType::is_subtask.eq(false),
    )
    .await?
    .unwrap();

    // Create secret issue in HOME
    let created = app
        .post(format!("/projects/{}/issues", home.id))
        .acting_as(&owner)
        .json(json!({"issue_type_id": story_type.id, "summary": "Secret Home Issue"}))
        .await
        .assert_created()
        .json();
    let issue_id = created["id"].as_u64().unwrap();

    // Multi-home it into DEST
    app.post(format!("/issues/{}/placements", issue_id))
        .acting_as(&owner)
        .json(json!({"project_id": dest.id}))
        .await
        .assert_created();
    assert!(
        IssueProjectPlacement::first_where(
            IssueProjectPlacement::issue_id.eq(issue_id) & IssueProjectPlacement::project_id.eq(dest.id)
        )
        .await?
        .is_some()
    );

    // Owner (has access to both HOME and DEST) sees placed issue in DEST table-data!
    let owner_rows = app
        .get(format!("/projects/{}/issues/table-data", dest.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        owner_rows["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"].as_u64() == Some(issue_id))
    );

    // Outsider (has BrowseProjects on DEST, NOT on HOME!) MUST NOT see placed issue in DEST!
    let outsider_rows = app
        .get(format!("/projects/{}/issues/table-data", dest.id))
        .acting_as(&outsider_in_dest)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        !outsider_rows["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"].as_u64() == Some(issue_id))
    );

    // Removing placement works
    app.delete(format!("/issues/{}/placements/{}", issue_id, dest.id))
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_ok();
    assert!(
        IssueProjectPlacement::first_where(
            IssueProjectPlacement::issue_id.eq(issue_id) & IssueProjectPlacement::project_id.eq(dest.id)
        )
        .await?
        .is_none()
    );

    Ok(())
}

#[laravel::test]
async fn multi_boards_cross_project_boards_and_action_board_axis_moves_work(app: Application) -> laravel::Result<()> {
    let (owner, outsider_in_dest, home, dest, org_id) = setup_two_projects(&app).await?;
    let story_type = IssueType::first_where(
        IssueType::organization_id.eq(org_id) & IssueType::hierarchy_level.eq(1) & IssueType::is_subtask.eq(false),
    )
    .await?
    .unwrap();

    // Create a second board in HOME with Priority column axis
    let board2 = app
        .post(format!("/projects/{}/boards", home.id))
        .acting_as(&owner)
        .json(json!({
            "name": "Priority Triage Board",
            "board_type": "kanban",
            "column_axis": "priority",
        }))
        .await
        .assert_created()
        .json();
    let board2_id = board2["id"].as_u64().unwrap();
    assert_eq!(board2["column_axis"], "priority");

    let list = app
        .get(format!("/projects/{}/boards", home.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(list["boards"].as_array().unwrap().len(), 2);

    // Create issue in HOME and move it via Action Board axis-move (priority + assignee)
    let created = app
        .post(format!("/projects/{}/issues", home.id))
        .acting_as(&owner)
        .json(json!({"issue_type_id": story_type.id, "summary": "Action Board Card"}))
        .await
        .assert_created()
        .json();
    let issue_id = created["id"].as_u64().unwrap();

    let high_priority = Priority::query()
        .filter(Priority::organization_id.eq(org_id))
        .order_by(Priority::rank.asc())
        .first()
        .await?
        .unwrap();

    app.post(format!("/boards/{}/cards/{}/axis-move", board2_id, issue_id))
        .acting_as(&owner)
        .json(json!({"axis": "priority", "target_id": high_priority.id}))
        .await
        .assert_ok();
    app.post(format!("/boards/{}/cards/{}/axis-move", board2_id, issue_id))
        .acting_as(&owner)
        .json(json!({"axis": "assignee", "target_id": owner.id}))
        .await
        .assert_ok();

    let moved = Issue::find(issue_id).await?.unwrap();
    assert_eq!(moved.priority_id, high_priority.id);
    assert_eq!(moved.assignee_id, Some(owner.id));

    // Create a SavedFilter & Cross-Project Board spanning HOME + DEST
    let sf = create!(SavedFilter {
        organization_id: org_id,
        owner_id: owner.id,
        name: "All Org Issues",
        jql: "summary ~ \"Action\"",
    })
    .await?;
    let cross = app
        .post("/boards")
        .acting_as(&owner)
        .json(json!({
            "name": "Cross-Team Exec Board",
            "saved_filter_id": sf.id,
            "column_axis": "status",
        }))
        .await
        .assert_created()
        .json();
    let cross_id = cross["id"].as_u64().unwrap();
    let cross_board = Board::find(cross_id).await?.unwrap();
    assert_eq!(cross_board.project_id, None);
    assert_eq!(cross_board.column_axis, BoardColumnAxis::Status);

    let cross_view = app
        .get(format!("/boards/{}", cross_id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(cross_view["issues"].as_array().unwrap().len(), 1);
    assert!(!cross_view["statuses"].as_array().unwrap().is_empty());
    assert!(!cross_view["priorities"].as_array().unwrap().is_empty());
    assert!(!cross_view["members"].as_array().unwrap().is_empty());
    assert_eq!(cross_view["canEdit"], true);
    assert_eq!(cross_view["canDelete"], true);

    // JSON GET /boards preserves { boards: [...] }
    let org_boards_json = app
        .get("/boards")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(org_boards_json["boards"].as_array().unwrap().len(), 1);
    assert_eq!(org_boards_json["boards"][0]["id"], cross_id);

    // Inertia GET /boards renders Boards/Index with organization, enriched boards, and policy-filtered savedFilters
    let org_boards_inertia = app.get("/boards").acting_as(&owner).await.assert_ok().assert_inertia();
    assert_eq!(org_boards_inertia.page().component, "Boards/Index");
    assert_eq!(org_boards_inertia.page().props["organization"]["id"], org_id);
    assert_eq!(org_boards_inertia.page().props["boards"][0]["columns_count"], 3);
    assert_eq!(
        org_boards_inertia.page().props["boards"][0]["saved_filter_name"],
        "All Org Issues"
    );
    assert_eq!(org_boards_inertia.page().props["boards"][0]["can_delete"], true);
    assert!(
        org_boards_inertia.page().props["savedFilters"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["id"] == sf.id)
    );

    let outsider_boards_inertia = app
        .get("/boards")
        .acting_as(&outsider_in_dest)
        .await
        .assert_ok()
        .assert_inertia();
    assert_eq!(outsider_boards_inertia.page().component, "Boards/Index");
    assert_eq!(outsider_boards_inertia.page().props["boards"][0]["can_delete"], false);
    assert!(
        !outsider_boards_inertia.page().props["savedFilters"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["id"] == sf.id)
    );

    // Inertia GET /boards/{id} renders Boards/CrossProject with boardData metadata
    let cross_inertia = app
        .get(format!("/boards/{}", cross_id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia();
    cross_inertia.component("Boards/CrossProject");
    assert_eq!(cross_inertia.page().props["boardData"]["canDelete"], true);
    assert_eq!(cross_inertia.page().props["boardData"]["canEdit"], true);

    // Outsider viewing cross-project board must NOT see HOME's private issue!
    let outsider_cross = app
        .get(format!("/boards/{}", cross_id))
        .acting_as(&outsider_in_dest)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(outsider_cross["issues"].as_array().unwrap().len(), 0);
    assert_eq!(outsider_cross["canDelete"], false);

    // Deleting second board works, deleting last remaining board fails (422)
    app.delete(format!("/projects/{}/boards/{}", home.id, board2_id))
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_ok();
    let remaining = Board::first_where(Board::project_id.eq(home.id)).await?.unwrap();
    app.delete(format!("/projects/{}/boards/{}", home.id, remaining.id))
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_unprocessable();

    let _ = dest;
    Ok(())
}
