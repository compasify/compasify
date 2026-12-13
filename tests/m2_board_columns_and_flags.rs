use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Board, BoardColumn, BoardQuickFilter, Issue, IssueActivity, IssueStatusHistory, IssueType, OrgRole,
    OrganizationMember, Project, ProjectRole, ProjectRoleAssignment, Status, StatusCategory, SubjectType, User,
    Workflow, WorkflowStatus, WorkflowTransition,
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

async fn columns_snapshot(app: &Application, f: &Fixture) -> String {
    app.get(format!("/projects/{}/board", f.project.id))
        .acting_as(&f.owner)
        .await
        .assert_inertia()
        .page()
        .props["columnsFingerprint"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[laravel::test]
async fn stale_full_board_settings_cannot_overwrite_metadata(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, "COLM").await?;
    let url = format!("/projects/{}/board/settings", f.project.id);
    let initial = app.get(&url).acting_as(&f.owner).await.assert_inertia();
    let props = &initial.page().props;
    let metadata = json!({
        "expected_metadata": props["metadataFingerprint"], "name": "Latest board",
        "swimlane_by": "query", "swimlane_queries": [{"name": "Lane"}], "card_layout": {"show_key": false},
    });
    app.patch(&url).acting_as(&f.owner).json(metadata).await.assert_ok();
    app.patch(&url)
        .acting_as(&f.owner)
        .json(json!({
            "expected_metadata": props["metadataFingerprint"], "name": "Stale board",
            "swimlane_by": "none", "swimlane_queries": [], "card_layout": {},
            "expected_columns": props["columnsFingerprint"], "columns": [{"name": "Stale column"}],
            "expected_quick_filters": props["quickFiltersFingerprint"], "quick_filters": [],
        }))
        .await
        .assert_status(409);
    app.patch(&url)
        .acting_as(&f.owner)
        .json(json!({"name": "Missing metadata snapshot"}))
        .await
        .assert_status(409);
    let latest = app.get(&url).acting_as(&f.owner).await.assert_inertia();
    let latest = &latest.page().props;
    assert_eq!(latest["board"]["name"], "Latest board");
    assert_eq!(latest["board"]["swimlane_by"], "query");
    assert_eq!(latest["board"]["swimlane_queries"], json!([{"name": "Lane"}]));
    assert_eq!(latest["board"]["card_layout"], json!({"show_key": false}));
    assert_eq!(latest["columnsFingerprint"], props["columnsFingerprint"]);
    assert_eq!(latest["quickFiltersFingerprint"], props["quickFiltersFingerprint"]);
    Ok(())
}

#[laravel::test]
async fn stale_board_settings_cannot_overwrite_a_new_column_or_mapping(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, "COLC").await?;
    let url = format!("/projects/{}/board/settings", f.project.id);
    let snapshot = app.get(&url).acting_as(&f.owner).await.assert_inertia();
    let props = &snapshot.page().props;
    let (new_column, status) = add_column(&app, &f, "Concurrent column").await?;
    app.patch(&url)
        .acting_as(&f.owner)
        .json(json!({
            "name": "Must not be saved",
            "expected_metadata": props["metadataFingerprint"],
            "expected_columns": props["columnsFingerprint"],
            "columns": props["columns"],
        }))
        .await
        .assert_status(409);
    assert_eq!(Board::find_or_fail(f.board.id).await?.name, f.board.name);
    assert_eq!(
        BoardColumn::find_or_fail(new_column).await?.status_ids,
        json!([status.id])
    );

    let fresh = app.get(&url).acting_as(&f.owner).await.assert_inertia();
    let fingerprint = &fresh.page().props["columnsFingerprint"];
    for columns in [
        json!([{ "name": "Negative", "min_wip": -1 }]),
        json!([{ "name": "One", "status_ids": [status.id] }, { "name": "Two", "status_ids": [status.id] }]),
    ] {
        app.patch(&url)
            .acting_as(&f.owner)
            .json(json!({ "expected_columns": fingerprint, "columns": columns }))
            .await
            .assert_unprocessable();
    }
    app.patch(&url)
        .acting_as(&f.owner)
        .json(json!({ "columns": [{ "name": "Missing snapshot" }] }))
        .await
        .assert_status(409);

    let board_url = format!("/projects/{}/board", f.project.id);
    let board = app.get(&board_url).acting_as(&f.owner).await.assert_inertia();
    let mut columns = board.page().props["columns"].as_array().unwrap().clone();
    columns.reverse();
    app.patch(&url)
        .acting_as(&f.owner)
        .json(json!({
            "expected_columns": board.page().props["columnsFingerprint"], "columns": columns,
        }))
        .await
        .assert_ok();
    assert_eq!(BoardColumn::find_or_fail(new_column).await?.position, 0);

    let before_merge = app.get(&url).acting_as(&f.owner).await.assert_inertia();
    let target = columns[1]["id"].as_u64().unwrap();
    app.delete(format!("{board_url}/columns/{new_column}?move_to_column_id={target}"))
        .acting_as(&f.owner)
        .header(
            "x-board-columns-fingerprint",
            before_merge.page().props["columnsFingerprint"].as_str().unwrap(),
        )
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.patch(&url)
        .acting_as(&f.owner)
        .json(json!({
            "expected_columns": before_merge.page().props["columnsFingerprint"],
            "columns": before_merge.page().props["columns"],
        }))
        .header("x-inertia", "true")
        .await
        .assert_status(409)
        .json();
    assert!(
        BoardColumn::find_or_fail(target)
            .await?
            .status_ids
            .as_array()
            .unwrap()
            .contains(&json!(status.id))
    );
    Ok(())
}

#[laravel::test]
async fn quick_filter_edits_preserve_existing_ids_and_require_a_current_snapshot(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app, "COLF").await?;
    let url = format!("/projects/{}/board/settings", f.project.id);
    let snapshot = app.get(&url).acting_as(&f.owner).await.assert_inertia();
    let props = &snapshot.page().props;
    let ids: Vec<_> = props["quickFilters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|filter| filter["id"].as_u64().unwrap())
        .collect();
    let (&keep, omitted) = ids.split_first().unwrap();
    let pin = "01000000000000000000000000000000";
    app.patch(format!("/projects/{}/preferences", f.project.id))
        .acting_as(&f.dev)
        .json(json!({
            "expected_revision": 0,
            "settings": {
                "pinnedViews": [{"id": pin, "kind": "board", "name": "Pinned board"}],
                "viewSettings": {(pin): {"boardFilters": {
                    "quickFilterIds": [keep], "jql": "", "search": "",
                    "filters": {
                        "text": "", "assigneeIds": [], "epicIds": [], "statusIds": [], "typeIds": [],
                        "labelIds": [], "priorityIds": [], "teamIds": [], "parentIds": [],
                        "flagged": "any", "blocked": "any", "subtasks": "any", "due": "any",
                    },
                }}},
            },
        }))
        .await
        .assert_ok();
    let replacement = json!([
        { "name": "New filter", "jql": "priority = High" },
        { "id": keep, "name": "Renamed pinned filter", "filter_spec": { "text": "Card on the board" }, "jql": null }
    ]);
    app.patch(&url)
        .acting_as(&f.owner)
        .json(json!({
            "expected_quick_filters": props["quickFiltersFingerprint"], "quick_filters": replacement,
        }))
        .await
        .assert_ok();
    let kept = BoardQuickFilter::find_or_fail(keep).await?;
    assert_eq!((kept.name.as_str(), kept.position), ("Renamed pinned filter", 1));
    assert_eq!(kept.filter_spec["text"], "Card on the board");
    assert!(kept.jql.is_none());
    let pinned = app
        .get(format!("/projects/{}/board?pinned={pin}", f.project.id))
        .acting_as(&f.dev)
        .await
        .assert_inertia();
    assert_eq!(pinned.page().props["activeQuickFilterIds"], json!([keep]));
    assert!(
        pinned.page().props["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["id"] == f.issue_id)
    );
    for &id in omitted {
        assert!(BoardQuickFilter::find(id).await?.is_none());
    }
    app.patch(&url)
        .acting_as(&f.owner)
        .json(json!({
            "expected_quick_filters": props["quickFiltersFingerprint"], "quick_filters": [],
        }))
        .await
        .assert_status(409);
    let fresh = app.get(&url).acting_as(&f.owner).await.assert_inertia();
    app.patch(&url)
        .acting_as(&f.owner)
        .json(json!({
            "expected_quick_filters": fresh.page().props["quickFiltersFingerprint"],
            "quick_filters": [{"id": keep, "name": "Must roll back"}, {"id": keep, "name": "Duplicate"}],
        }))
        .await
        .assert_unprocessable();
    assert_eq!(BoardQuickFilter::find_or_fail(keep).await?.name, kept.name);
    assert_eq!(
        BoardQuickFilter::query()
            .filter(BoardQuickFilter::board_id.eq(f.board.id))
            .count()
            .await?,
        2
    );
    Ok(())
}

#[laravel::test]
async fn quick_filter_rename_preserves_omitted_rules_and_new_filters_default_to_empty_rules(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app, "COLQ").await?;
    let url = format!("/projects/{}/board/settings", f.project.id);
    let spec = json!({"priority": "high", "text": "review"});
    let filter = create!(BoardQuickFilter {
        board_id: f.board.id,
        name: "Review",
        filter_spec: spec.clone()
    })
    .await?;
    let snapshot = app.get(&url).acting_as(&f.owner).await.assert_inertia();
    app.patch(&url)
        .acting_as(&f.owner)
        .json(json!({
            "expected_quick_filters": snapshot.page().props["quickFiltersFingerprint"],
            "quick_filters": [{"id": filter.id, "name": "Renamed review"}, {"name": "No rules"}],
        }))
        .await
        .assert_ok();
    let renamed = BoardQuickFilter::find_or_fail(filter.id).await?;
    assert_eq!(renamed.name, "Renamed review");
    assert_eq!(renamed.filter_spec, spec);
    let new_filter = BoardQuickFilter::first_where(
        BoardQuickFilter::board_id.eq(f.board.id) & BoardQuickFilter::name.eq("No rules"),
    )
    .await?
    .unwrap();
    assert_eq!(new_filter.filter_spec, json!({}));

    let snapshot = app.get(&url).acting_as(&f.owner).await.assert_inertia();
    app.patch(&url)
        .acting_as(&f.owner)
        .json(json!({
            "expected_quick_filters": snapshot.page().props["quickFiltersFingerprint"],
            "quick_filters": [{"id": filter.id, "name": "Renamed review", "filter_spec": null}],
        }))
        .await
        .assert_ok();
    assert_eq!(BoardQuickFilter::find_or_fail(filter.id).await?.filter_spec, json!({}));
    Ok(())
}

#[laravel::test]
async fn changing_quick_filter_presets_only_clears_custom_jql_when_requested(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, "COLJ").await?;
    let url = format!("/projects/{}/board/settings", f.project.id);
    let jql = "summary ~ \"Card\"";
    let filter = create!(BoardQuickFilter {
        board_id: f.board.id,
        name: "Custom JQL",
        filter_spec: json!({"preset": "only_my_issues"}),
        jql: Some(jql),
    })
    .await?;
    for (edit, expected_jql) in [
        (json!({ "preset": "recently_updated" }), Some(jql)),
        (json!({ "preset": "blocked", "jql": jql }), Some(jql)),
        (json!({ "preset": "only_my_issues", "jql": null }), None),
    ] {
        let mut row = json!({ "id": filter.id, "name": "Custom JQL", "filter_spec": {"preset": edit["preset"]} });
        if let Some(jql) = edit.get("jql") {
            row["jql"] = jql.clone();
        }
        let snapshot = app.get(&url).acting_as(&f.owner).await.assert_inertia();
        app.patch(&url)
            .acting_as(&f.owner)
            .json(json!({
                "expected_quick_filters": snapshot.page().props["quickFiltersFingerprint"],
                "quick_filters": [row],
            }))
            .await
            .assert_ok();
        let current = BoardQuickFilter::find_or_fail(filter.id).await?;
        assert_eq!(current.filter_spec["preset"], edit["preset"]);
        assert_eq!(current.jql.as_deref(), expected_jql);
    }
    Ok(())
}

#[laravel::test]
async fn columns_on_two_projects_in_one_org_share_a_status_without_overwriting_it(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app, "CORA").await?;
    app.post("/projects")
        .acting_as(&f.owner)
        .json(json!({ "key": "CORB", "name": "Second board", "template": "kanban" }))
        .await
        .assert_redirect();
    let other = Project::first_where(Project::organization_id.eq(f.project.organization_id) & Project::key.eq("CORB"))
        .await?
        .unwrap();
    let first = app
        .post(format!("/projects/{}/board/columns", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "name": "Cross Project Review", "category": "in_progress" }))
        .await
        .assert_created()
        .json();
    let second = app
        .post(format!("/projects/{}/board/columns", other.id))
        .acting_as(&f.owner)
        .json(json!({ "name": "Cross-Project Review", "category": "done" }))
        .await
        .assert_created()
        .json();
    assert_eq!(first["status_ids"], second["status_ids"]);
    let status = Status::find_or_fail(first["status_ids"][0].as_u64().unwrap()).await?;
    assert_eq!(status.name, "Cross Project Review");
    assert_eq!(status.category, StatusCategory::InProgress);
    let memberships = WorkflowStatus::query()
        .filter(WorkflowStatus::status_id.eq(status.id))
        .get()
        .await?;
    assert!(!memberships.is_empty());
    for membership in memberships {
        assert_eq!(
            WorkflowStatus::query()
                .filter(
                    WorkflowStatus::workflow_id.eq(membership.workflow_id) & WorkflowStatus::status_id.eq(status.id)
                )
                .count()
                .await?,
            1
        );
        assert_eq!(
            WorkflowTransition::query()
                .filter(
                    WorkflowTransition::workflow_id.eq(membership.workflow_id)
                        & WorkflowTransition::to_status_id.eq(status.id)
                )
                .count()
                .await?,
            1
        );
    }
    Ok(())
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

    let stale_columns = columns_snapshot(&app, &f).await;
    app.patch(column_url(holding.id))
        .acting_as(&f.owner)
        .header("x-board-columns-fingerprint", &stale_columns)
        .json(json!({ "name": "Backlog", "min_wip": 1, "max_wip": 4 }))
        .await
        .assert_ok();
    let renamed = BoardColumn::find_or_fail(holding.id).await?;
    assert_eq!(renamed.name, "Backlog");
    assert_eq!((renamed.min_wip, renamed.max_wip), (Some(1), Some(4)));
    app.patch(column_url(holding.id))
        .acting_as(&f.owner)
        .header("x-board-columns-fingerprint", &stale_columns)
        .json(json!({"max_wip": 7}))
        .await
        .assert_status(409);
    app.delete(format!("{}?move_to_column_id={}", column_url(holding.id), target.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .header("x-board-columns-fingerprint", &stale_columns)
        .await
        .assert_status(409);

    for body in [
        json!({ "min_wip": 5, "max_wip": 2 }),
        json!({ "max_wip": -1 }),
        json!({ "name": target.name.to_uppercase() }),
    ] {
        app.patch(column_url(holding.id))
            .acting_as(&f.owner)
            .header("x-board-columns-fingerprint", columns_snapshot(&app, &f).await)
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
        .header("x-board-columns-fingerprint", columns_snapshot(&app, &f).await)
        .header("accept", "application/json")
        .await
        .assert_unprocessable();
    assert!(BoardColumn::find(holding.id).await?.is_some());

    app.delete(format!("{}?move_to_column_id={}", column_url(holding.id), target.id))
        .acting_as(&f.owner)
        .header("x-board-columns-fingerprint", columns_snapshot(&app, &f).await)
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
        .header("x-board-columns-fingerprint", columns_snapshot(&app, &f).await)
        .header("accept", "application/json")
        .await
        .assert_ok();
    }
    let last = board_columns(&f.board).await?;
    assert_eq!(last.len(), 1);
    assert_eq!(last[0].position, 0);
    app.delete(column_url(last[0].id))
        .acting_as(&f.owner)
        .header("x-board-columns-fingerprint", columns_snapshot(&app, &f).await)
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
        .header("x-board-columns-fingerprint", columns_snapshot(app, f).await)
        .json(json!({ "name": name }))
        .await
        .assert_ok();
}

async fn delete_column(app: &Application, f: &Fixture, column_id: u64, status: u16) {
    app.delete(format!("/projects/{}/board/columns/{column_id}", f.project.id))
        .acting_as(&f.owner)
        .header("x-board-columns-fingerprint", columns_snapshot(app, f).await)
        .header("accept", "application/json")
        .await
        .assert_status(status);
}

async fn status_exists(status_id: u64) -> laravel::Result<bool> {
    Ok(Status::find(status_id).await?.is_some())
}

#[laravel::test]
async fn project_admin_can_edit_board_mappings_but_cannot_modify_org_workflows(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app, "COLP").await?;
    let admins = ProjectRole::first_where(
        ProjectRole::organization_id.eq(f.project.organization_id) & ProjectRole::name.eq("Administrators"),
    )
    .await?
    .unwrap();
    create!(ProjectRoleAssignment {
        project_id: f.project.id,
        project_role_id: admins.id,
        subject_type: SubjectType::User,
        subject_id: f.dev.id,
    })
    .await?;
    let url = format!("/projects/{}/board/columns", f.project.id);
    let before = board_columns(&f.board).await?.len();
    app.post(&url)
        .acting_as(&f.dev)
        .json(json!({ "name": "Unauthorized" }))
        .await
        .assert_forbidden();
    assert!(
        !Status::query()
            .filter(Status::organization_id.eq(f.project.organization_id) & Status::slug.eq("unauthorized"))
            .exists()
            .await?
    );

    let detached = create!(Status {
        organization_id: f.project.organization_id,
        name: "Detached",
        slug: "detached",
        category: StatusCategory::InProgress,
        is_system: false,
    })
    .await?;
    app.post(&url)
        .acting_as(&f.dev)
        .json(json!({ "name": detached.name }))
        .await
        .assert_forbidden();
    assert_eq!(board_columns(&f.board).await?.len(), before);
    assert!(
        !WorkflowStatus::query()
            .filter(WorkflowStatus::status_id.eq(detached.id))
            .exists()
            .await?
    );
    assert!(
        !WorkflowTransition::query()
            .filter(WorkflowTransition::to_status_id.eq(detached.id))
            .exists()
            .await?
    );

    let (column_id, status) = add_column(&app, &f, "Shared Review").await?;
    let column_url = format!("{url}/{column_id}");
    app.patch(&column_url)
        .acting_as(&f.dev)
        .header("x-board-columns-fingerprint", columns_snapshot(&app, &f).await)
        .json(json!({ "name": "Local Review", "max_wip": 3 }))
        .await
        .assert_ok();
    let column = BoardColumn::find_or_fail(column_id).await?;
    assert_eq!((column.name.as_str(), column.max_wip), ("Local Review", Some(3)));
    assert_eq!(Status::find_or_fail(status.id).await?.name, "Shared Review");
    app.delete(&column_url)
        .acting_as(&f.dev)
        .header("x-board-columns-fingerprint", columns_snapshot(&app, &f).await)
        .header("accept", "application/json")
        .await
        .assert_ok();
    assert!(BoardColumn::find(column_id).await?.is_none());
    assert!(status_exists(status.id).await?);
    assert!(
        WorkflowTransition::query()
            .filter(WorkflowTransition::to_status_id.eq(status.id) & WorkflowTransition::name.eq("Shared Review"))
            .exists()
            .await?
    );
    let remapped = app
        .post(&url)
        .acting_as(&f.dev)
        .json(json!({ "name": "Shared Review" }))
        .await
        .assert_created()
        .json();
    assert_eq!(remapped["status_ids"], json!([status.id]));
    Ok(())
}

#[laravel::test]
async fn renaming_a_column_leaves_the_status_and_transition_unchanged(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, "COLR").await?;
    let (column_id, status) = add_column(&app, &f, "Review").await?;
    assert_eq!(status.slug, "review");

    rename_column(&app, &f, column_id, "Code Review").await;

    assert_eq!(BoardColumn::find_or_fail(column_id).await?.name, "Code Review");
    let unchanged = Status::find_or_fail(status.id).await?;
    assert_eq!((unchanged.name.as_str(), unchanged.slug.as_str()), ("Review", "review"));
    assert!(
        WorkflowTransition::query()
            .filter(
                WorkflowTransition::to_status_id.eq(status.id)
                    & WorkflowTransition::from_status_id.is_null()
                    & WorkflowTransition::name.eq("Review"),
            )
            .exists()
            .await?
    );
    assert!(
        !WorkflowTransition::query()
            .filter(WorkflowTransition::to_status_id.eq(status.id) & WorkflowTransition::name.eq("Code Review"))
            .exists()
            .await?
    );

    // Changing only the WIP limits leaves the status alone.
    app.patch(format!("/projects/{}/board/columns/{column_id}", f.project.id))
        .acting_as(&f.owner)
        .header("x-board-columns-fingerprint", columns_snapshot(&app, &f).await)
        .json(json!({ "max_wip": 3 }))
        .await
        .assert_ok();
    assert_eq!(Status::find_or_fail(status.id).await?.name, "Review");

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
async fn deleting_an_empty_column_preserves_statuses_and_transitions_in_other_workflows(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app, "COLD").await?;
    let (column_id, status) = add_column(&app, &f, "Scratch").await?;
    let before = board_columns(&f.board).await?.len();
    let other = create!(Workflow {
        organization_id: f.project.organization_id,
        name: "Workflow with no board mapping",
    })
    .await?;
    let node = create!(WorkflowStatus {
        workflow_id: other.id,
        status_id: status.id
    })
    .await?;
    let edge = create!(WorkflowTransition {
        workflow_id: other.id,
        to_status_id: status.id,
        name: "Review"
    })
    .await?;

    delete_column(&app, &f, column_id, 200).await;

    assert!(BoardColumn::find(column_id).await?.is_none());
    assert_eq!(board_columns(&f.board).await?.len(), before - 1);
    assert!(status_exists(status.id).await?);
    assert!(WorkflowStatus::find(node.id).await?.is_some());
    assert!(WorkflowTransition::find(edge.id).await?.is_some());

    // Readding the column maps the existing status.
    let (_, readded) = add_column(&app, &f, "Scratch").await?;
    assert_eq!(readded.id, status.id);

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
    .header("x-board-columns-fingerprint", columns_snapshot(&app, &f).await)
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
