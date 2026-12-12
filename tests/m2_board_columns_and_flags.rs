use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Board, BoardColumn, Issue, IssueActivity, IssueStatusHistory, IssueType, OrgRole, OrganizationMember, Project,
    ProjectRole, ProjectRoleAssignment, Status, StatusCategory, SubjectType, User, WorkflowTransition,
};
use laravel::model::{create, update};
use laravel::testing::prelude::*;

struct Fixture {
    owner: User,
    dev: User,
    project: Project,
    board: Board,
    issue_id: u64,
}

async fn fixture(app: &Application, key: &str) -> laravel::Result<Fixture> {
    let owner = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let org =
        create_organization_with_defaults(&owner, "Columns Org", Some(&format!("{}-org", key.to_lowercase()))).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: dev.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": key, "name": "Columns Project", "template": "kanban" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq(key))
        .await?
        .unwrap();
    let board = Board::first_where(Board::project_id.eq(project.id)).await?.unwrap();

    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: devs_role.id,
        subject_type: SubjectType::User,
        subject_id: dev.id,
    })
    .await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let issue_id = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({ "issue_type_id": task_type.id, "summary": "Card on the board" }))
        .await
        .assert_created()
        .json()["id"]
        .as_u64()
        .unwrap();

    Ok(Fixture {
        owner,
        dev,
        project,
        board,
        issue_id,
    })
}

async fn board_columns(board: &Board) -> laravel::Result<Vec<BoardColumn>> {
    BoardColumn::query()
        .filter(BoardColumn::board_id.eq(board.id))
        .order_by(BoardColumn::position.asc())
        .get()
        .await
}

#[laravel::test]
async fn adding_a_column_creates_a_status_wired_into_the_workflow(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, "COLA").await?;
    let url = format!("/projects/{}/board/columns", f.project.id);
    let before = board_columns(&f.board).await?.len();

    app.post(&url)
        .acting_as(&f.dev)
        .json(json!({ "name": "Blocked" }))
        .await
        .assert_status(403);
    assert_eq!(board_columns(&f.board).await?.len(), before);

    let created = app
        .post(&url)
        .acting_as(&f.owner)
        .json(json!({ "name": "Blocked" }))
        .await
        .assert_created()
        .json();
    assert_eq!(created["name"], "Blocked");

    let columns = board_columns(&f.board).await?;
    assert_eq!(columns.len(), before + 1);
    let last = columns.last().unwrap();
    assert_eq!(last.id, created["id"].as_u64().unwrap());
    assert_eq!(last.position as usize, before);

    let status =
        Status::first_where(Status::organization_id.eq(f.project.organization_id) & Status::slug.eq("blocked"))
            .await?
            .expect("status created");
    assert_eq!(status.category, StatusCategory::InProgress);
    assert_eq!(last.status_ids, json!([status.id]));

    assert!(
        WorkflowTransition::query()
            .filter(
                WorkflowTransition::to_status_id.eq(status.id)
                    & WorkflowTransition::from_status_id.is_null()
                    & WorkflowTransition::name.eq("Blocked"),
            )
            .exists()
            .await?
    );

    let transitions = app
        .get(format!("/issues/{}/transitions", f.issue_id))
        .acting_as(&f.owner)
        .await
        .assert_ok()
        .json();
    assert!(
        transitions["transitions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["to_status_id"].as_u64() == Some(status.id)),
        "new status should be reachable from the issue's current status: {transitions}"
    );

    app.post(&url)
        .acting_as(&f.owner)
        .json(json!({ "name": "Shipped", "category": "done" }))
        .await
        .assert_created();
    let shipped =
        Status::first_where(Status::organization_id.eq(f.project.organization_id) & Status::slug.eq("shipped"))
            .await?
            .unwrap();
    assert_eq!(shipped.category, StatusCategory::Done);

    // Duplicate column name, and an existing status that is already mapped to a column.
    app.post(&url)
        .acting_as(&f.owner)
        .json(json!({ "name": "blocked" }))
        .await
        .assert_unprocessable();
    app.post(&url)
        .acting_as(&f.owner)
        .json(json!({ "name": "to-do" }))
        .await
        .assert_unprocessable();
    assert_eq!(board_columns(&f.board).await?.len(), before + 2);

    Ok(())
}

#[laravel::test]
async fn columns_can_be_renamed_limited_and_deleted_with_work_items_moved(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, "COLB").await?;
    let other = fixture(&app, "COLC").await?;
    let columns = board_columns(&f.board).await?;
    let issue = Issue::find_or_fail(f.issue_id).await?;
    let holding = columns
        .iter()
        .find(|c| {
            c.status_ids
                .as_array()
                .unwrap()
                .iter()
                .any(|id| id.as_u64() == Some(issue.status_id))
        })
        .expect("a column holds the issue's status")
        .clone();
    let target = columns.iter().find(|c| c.id != holding.id).unwrap().clone();
    let column_url = |id: u64| format!("/projects/{}/board/columns/{id}", f.project.id);

    app.patch(column_url(holding.id))
        .acting_as(&f.dev)
        .json(json!({ "name": "Nope" }))
        .await
        .assert_status(403);

    app.patch(column_url(holding.id))
        .acting_as(&f.owner)
        .json(json!({ "name": "Backlog", "min_wip": 1, "max_wip": 4 }))
        .await
        .assert_ok();
    let renamed = BoardColumn::find_or_fail(holding.id).await?;
    assert_eq!(renamed.name, "Backlog");
    assert_eq!((renamed.min_wip, renamed.max_wip), (Some(1), Some(4)));

    for body in [
        json!({ "min_wip": 5, "max_wip": 2 }),
        json!({ "max_wip": -1 }),
        json!({ "name": target.name.to_uppercase() }),
    ] {
        app.patch(column_url(holding.id))
            .acting_as(&f.owner)
            .json(body)
            .await
            .assert_unprocessable();
    }
    assert_eq!(BoardColumn::find_or_fail(holding.id).await?.max_wip, Some(4));

    // A column from another project's board is not addressable through this project.
    let foreign = board_columns(&other.board).await?.remove(0);
    app.patch(column_url(foreign.id))
        .acting_as(&f.owner)
        .json(json!({ "name": "Hijack" }))
        .await
        .assert_status(404);

    app.delete(column_url(holding.id))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_status(403);
    app.delete(column_url(holding.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_unprocessable();
    assert!(BoardColumn::find(holding.id).await?.is_some());

    app.delete(format!("{}?move_to_column_id={}", column_url(holding.id), target.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("deleted", true);
    assert!(BoardColumn::find(holding.id).await?.is_none());
    let merged = BoardColumn::find_or_fail(target.id).await?;
    assert!(
        merged
            .status_ids
            .as_array()
            .unwrap()
            .iter()
            .any(|id| id.as_u64() == Some(issue.status_id))
    );
    let remaining = board_columns(&f.board).await?;
    assert_eq!(
        remaining.iter().map(|c| c.position).collect::<Vec<_>>(),
        (0..remaining.len() as i32).collect::<Vec<_>>()
    );

    // Whittle down to a single column; the last one cannot be removed.
    for column in &remaining[..remaining.len() - 1] {
        app.delete(format!(
            "{}?move_to_column_id={}",
            column_url(column.id),
            remaining.last().unwrap().id
        ))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();
    }
    let last = board_columns(&f.board).await?;
    assert_eq!(last.len(), 1);
    assert_eq!(last[0].position, 0);
    app.delete(column_url(last[0].id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_unprocessable();

    Ok(())
}

#[laravel::test]
async fn issues_can_be_flagged_and_deleted_over_json(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, "FLG").await?;
    let flag_url = format!("/issues/{}/flag", f.issue_id);

    app.post(&flag_url)
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("is_flagged", true);
    assert!(Issue::find_or_fail(f.issue_id).await?.is_flagged);

    let activities = IssueActivity::query()
        .filter(IssueActivity::issue_id.eq(f.issue_id) & IssueActivity::field_name.eq("flagged"))
        .get()
        .await?;
    assert_eq!(activities.len(), 1);
    assert_eq!(activities[0].new_display.as_deref(), Some("Yes"));

    app.get(format!("/projects/{}/board", f.project.id))
        .acting_as(&f.owner)
        .await
        .assert_inertia()
        .component("Projects/Board")
        .first("issues", |iss| iss.equals("is_flagged", true).etc());

    app.delete(&flag_url)
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("is_flagged", false);
    assert!(!Issue::find_or_fail(f.issue_id).await?.is_flagged);
    assert_eq!(
        IssueActivity::query()
            .filter(IssueActivity::issue_id.eq(f.issue_id) & IssueActivity::field_name.eq("flagged"))
            .count()
            .await?,
        2
    );

    let outsider = User::factory().create().await?;
    app.post(&flag_url)
        .acting_as(&outsider)
        .header("accept", "application/json")
        .await
        .assert_status(404);
    assert!(!Issue::find_or_fail(f.issue_id).await?.is_flagged);

    let key = Issue::find_or_fail(f.issue_id).await?.key;
    app.delete(format!("/issues/{}", f.issue_id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("deleted", true)
        .assert_json_path("id", f.issue_id)
        .assert_json_path("key", key.as_str());
    assert!(
        Issue::find(f.issue_id)
            .await?
            .is_some_and(|iss| iss.deleted_at.is_some())
    );

    Ok(())
}

async fn add_column(app: &Application, f: &Fixture, name: &str) -> laravel::Result<(u64, Status)> {
    let column_id = app
        .post(format!("/projects/{}/board/columns", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "name": name }))
        .await
        .assert_created()
        .json()["id"]
        .as_u64()
        .unwrap();
    let column = BoardColumn::find_or_fail(column_id).await?;
    let status = Status::find_or_fail(column.status_ids[0].as_u64().unwrap()).await?;
    Ok((column_id, status))
}

async fn rename_column(app: &Application, f: &Fixture, column_id: u64, name: &str) {
    app.patch(format!("/projects/{}/board/columns/{column_id}", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "name": name }))
        .await
        .assert_ok();
}

async fn delete_column(app: &Application, f: &Fixture, column_id: u64, status: u16) {
    app.delete(format!("/projects/{}/board/columns/{column_id}", f.project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_status(status);
}

async fn status_exists(status_id: u64) -> laravel::Result<bool> {
    Ok(Status::find(status_id).await?.is_some())
}

#[laravel::test]
async fn renaming_a_column_renames_the_status_it_owns(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, "COLR").await?;
    let org_id = f.project.organization_id;
    let (column_id, status) = add_column(&app, &f, "Review").await?;
    assert_eq!(status.slug, "review");

    rename_column(&app, &f, column_id, "Code Review").await;

    let renamed = Status::find_or_fail(status.id).await?;
    assert_eq!(
        (renamed.name.as_str(), renamed.slug.as_str()),
        ("Code Review", "code-review")
    );
    assert!(
        !Status::query()
            .filter(Status::organization_id.eq(org_id) & Status::slug.eq("review"))
            .exists()
            .await?
    );
    assert!(
        WorkflowTransition::query()
            .filter(
                WorkflowTransition::to_status_id.eq(status.id)
                    & WorkflowTransition::from_status_id.is_null()
                    & WorkflowTransition::name.eq("Code Review"),
            )
            .exists()
            .await?
    );
    assert!(
        !WorkflowTransition::query()
            .filter(WorkflowTransition::to_status_id.eq(status.id) & WorkflowTransition::name.eq("Review"))
            .exists()
            .await?
    );

    // Changing only the WIP limits leaves the status alone.
    app.patch(format!("/projects/{}/board/columns/{column_id}", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "max_wip": 3 }))
        .await
        .assert_ok();
    assert_eq!(Status::find_or_fail(status.id).await?.name, "Code Review");

    Ok(())
}

#[laravel::test]
async fn renaming_a_column_keeps_system_shared_or_conflicting_statuses(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, "COLS").await?;
    let org_id = f.project.organization_id;

    let (system_column, mut system_status) = add_column(&app, &f, "Audit").await?;
    update!(system_status { is_system: true }).await?;
    rename_column(&app, &f, system_column, "Audited").await;
    assert_eq!(Status::find_or_fail(system_status.id).await?.name, "Audit");
    assert_eq!(BoardColumn::find_or_fail(system_column).await?.name, "Audited");

    let (shared_column, shared_status) = add_column(&app, &f, "Triage").await?;
    let mut other = BoardColumn::find_or_fail(system_column).await?;
    let shared_ids = json!([system_status.id, shared_status.id]);
    update!(other { status_ids: shared_ids }).await?;
    rename_column(&app, &f, shared_column, "Intake").await;
    assert_eq!(Status::find_or_fail(shared_status.id).await?.name, "Triage");

    let (taken_column, taken_status) = add_column(&app, &f, "Parked").await?;
    create!(Status {
        organization_id: org_id,
        name: "On Hold",
        slug: "on-hold",
        category: StatusCategory::InProgress,
        is_system: false,
    })
    .await?;
    rename_column(&app, &f, taken_column, "On Hold").await;
    assert_eq!(BoardColumn::find_or_fail(taken_column).await?.name, "On Hold");
    let unchanged = Status::find_or_fail(taken_status.id).await?;
    assert_eq!((unchanged.name.as_str(), unchanged.slug.as_str()), ("Parked", "parked"));

    Ok(())
}

#[laravel::test]
async fn deleting_an_empty_column_removes_the_status_it_owns(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, "COLD").await?;
    let (column_id, status) = add_column(&app, &f, "Scratch").await?;
    let before = board_columns(&f.board).await?.len();

    delete_column(&app, &f, column_id, 200).await;

    assert!(BoardColumn::find(column_id).await?.is_none());
    assert_eq!(board_columns(&f.board).await?.len(), before - 1);
    assert!(!status_exists(status.id).await?);
    assert!(
        !WorkflowTransition::query()
            .filter(WorkflowTransition::to_status_id.eq(status.id))
            .exists()
            .await?
    );

    // The name and slug are free again, so the same column can be added back.
    let (_, readded) = add_column(&app, &f, "Scratch").await?;
    assert_eq!(readded.slug, "scratch");

    Ok(())
}

#[laravel::test]
async fn deleting_a_column_keeps_statuses_that_are_system_shared_or_used(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, "COLK").await?;

    let (system_column, mut system_status) = add_column(&app, &f, "Archive").await?;
    update!(system_status { is_system: true }).await?;
    delete_column(&app, &f, system_column, 200).await;
    assert!(BoardColumn::find(system_column).await?.is_none());
    assert!(status_exists(system_status.id).await?);

    let (shared_holder, shared_status) = add_column(&app, &f, "Holder").await?;
    let (shared_column, mapped_status) = add_column(&app, &f, "Mirror").await?;
    let mut holder = BoardColumn::find_or_fail(shared_holder).await?;
    let both = json!([shared_status.id, mapped_status.id]);
    update!(holder { status_ids: both }).await?;
    delete_column(&app, &f, shared_column, 200).await;
    assert!(status_exists(mapped_status.id).await?);

    let (merged_column, merged_status) = add_column(&app, &f, "Merged").await?;
    let target = board_columns(&f.board).await?.remove(0);
    app.delete(format!(
        "/projects/{}/board/columns/{merged_column}?move_to_column_id={}",
        f.project.id, target.id
    ))
    .acting_as(&f.owner)
    .header("accept", "application/json")
    .await
    .assert_ok();
    assert!(status_exists(merged_status.id).await?);
    assert!(
        BoardColumn::find_or_fail(target.id)
            .await?
            .status_ids
            .as_array()
            .unwrap()
            .iter()
            .any(|id| id.as_u64() == Some(merged_status.id))
    );

    Ok(())
}

#[laravel::test]
async fn deleting_a_column_keeps_a_status_with_issues_or_history(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, "COLI").await?;
    let original_status_id = Issue::find_or_fail(f.issue_id).await?.status_id;

    let (used_column, used_status) = add_column(&app, &f, "Active").await?;
    let mut issue = Issue::find_or_fail(f.issue_id).await?;
    update!(issue {
        status_id: used_status.id
    })
    .await?;
    delete_column(&app, &f, used_column, 422).await;
    assert!(BoardColumn::find(used_column).await?.is_some());
    assert!(status_exists(used_status.id).await?);

    // With the issue moved away, only the status-history row keeps the status alive.
    let mut issue = Issue::find_or_fail(f.issue_id).await?;
    update!(issue {
        status_id: original_status_id
    })
    .await?;
    create!(IssueStatusHistory {
        issue_id: f.issue_id,
        to_status_id: used_status.id,
    })
    .await?;
    delete_column(&app, &f, used_column, 200).await;
    assert!(BoardColumn::find(used_column).await?.is_none());
    assert!(status_exists(used_status.id).await?);
    assert_eq!(
        IssueStatusHistory::query()
            .filter(IssueStatusHistory::to_status_id.eq(used_status.id))
            .count()
            .await?,
        1
    );

    Ok(())
}
