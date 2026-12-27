use std::collections::HashSet;

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Board, BoardQuickFilter, CustomField, CustomFieldContext, CustomFieldType, Issue, IssueCustomFieldValue, IssueLink,
    IssueLinkType, IssueSecurityLevel, IssueSecurityLevelMember, IssueSecurityScheme, IssueType, IssueWebLink, OrgRole,
    Organization, OrganizationMember, Priority, Project, ProjectRole, ProjectRoleAssignment, SecurityMemberType,
    Sprint, SprintState, Status, StatusCategory, SubjectType, TableView, Team, User, Workflow, WorkflowTransition,
};
use laravel::db::{self, AssertSqlSafe, Value as DbValue};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::json;

struct TableLensFixture {
    org: Organization,
    owner: User,
    dev: User,
    viewer: User,
    outsider_in_org: User,
    stranger: User,
    project: Project,
    other_project: Project,
    epic_type: IssueType,
    task_type: IssueType,
    subtask_type: IssueType,
    todo_status: Status,
    in_progress_status: Status,
    done_status: Status,
    high_priority: Priority,
    low_priority: Priority,
}

#[laravel::test]
async fn release_and_component_links_keep_project_list_scoped(app: Application) -> laravel::Result<()> {
    let f = setup_fixture(&app).await?;
    let project_url = format!("/projects/{}", f.project.id);
    let release = app
        .post(format!("{project_url}/releases"))
        .acting_as(&f.owner)
        .json(json!({ "name": "1.0", "lead_id": f.owner.id }))
        .await
        .assert_created()
        .json();
    let component = app
        .post(format!("{project_url}/components"))
        .acting_as(&f.owner)
        .json(json!({ "name": "Mobile", "lead_id": f.dev.id, "default_assignee_type": "component_lead" }))
        .await
        .assert_created()
        .json();
    let release_id = release["id"].as_u64().unwrap();
    let component_id = component["id"].as_u64().unwrap();

    let releases = app
        .get(format!("{project_url}/releases"))
        .acting_as(&f.viewer)
        .await
        .assert_inertia();
    assert_eq!(
        releases.page().props["versions"][0]["lead"],
        json!({ "id": f.owner.id, "name": f.owner.name })
    );
    assert_eq!(releases.page().props["users"], json!([]));
    let components = app
        .get(format!("{project_url}/components"))
        .acting_as(&f.viewer)
        .await
        .assert_inertia();
    assert_eq!(
        components.page().props["components"][0]["lead"],
        json!({ "id": f.dev.id, "name": f.dev.name })
    );
    assert_eq!(components.page().props["users"], json!([]));
    for tab in ["components", "releases"] {
        let admin = app
            .get(format!("{project_url}/{tab}"))
            .acting_as(&f.owner)
            .await
            .assert_inertia();
        let admin = admin.page();
        let users = admin.props["users"].as_array().unwrap();
        assert!(users.contains(&json!({ "id": f.dev.id, "name": f.dev.name })));
        assert!(users.iter().all(|user| user.as_object().unwrap().len() == 2));
    }
    app.patch(format!("{project_url}/releases/{release_id}"))
        .acting_as(&f.owner)
        .json(json!({ "name": "Rollback", "lead_id": f.stranger.id }))
        .await
        .assert_unprocessable();
    let release_page = app
        .get(format!("{project_url}/releases/{release_id}"))
        .acting_as(&f.owner)
        .await
        .assert_inertia();
    assert_eq!(release_page.page().props["version"]["name"], "1.0");

    app.post(format!("{project_url}/issues"))
        .acting_as(&f.owner)
        .json(json!({ "summary": "Linked work", "issue_type_id": f.task_type.id,
            "component_ids": [component_id], "fix_version_ids": [release_id] }))
        .await
        .assert_created();
    app.post(format!("{project_url}/issues"))
        .acting_as(&f.owner)
        .json(json!({ "summary": "Unlinked work", "issue_type_id": f.task_type.id }))
        .await
        .assert_created();

    for filter in [
        format!("component_id={component_id}"),
        format!("fix_version_id={release_id}"),
    ] {
        let page = app
            .get(format!("{project_url}/issues?{filter}"))
            .acting_as(&f.viewer)
            .await
            .assert_inertia();
        assert_eq!(page.page().props["totalCount"], 1);
        assert_eq!(page.page().props["issues"][0]["summary"], "Linked work");
        let data = app
            .get(format!("{project_url}/issues/table-data?{filter}&limit=1&offset=1"))
            .acting_as(&f.viewer)
            .header("Accept", "application/json")
            .await
            .assert_ok()
            .json();
        assert_eq!(data["total"], 1);
        assert_eq!(data["rows"], json!([]));
    }
    Ok(())
}

async fn add_org_member(org_id: u64, user_id: u64, role: OrgRole) -> laravel::Result<()> {
    create!(OrganizationMember {
        organization_id: org_id,
        user_id,
        role,
        joined_at: laravel::now(),
    })
    .await?;
    Ok(())
}

async fn assign_project_role(org_id: u64, project_id: u64, user_id: u64, role_name: &str) -> laravel::Result<()> {
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org_id) & ProjectRole::name.eq(role_name))
        .await?
        .expect("project role exists");
    create!(ProjectRoleAssignment {
        project_id,
        project_role_id: role.id,
        subject_type: SubjectType::User,
        subject_id: user_id,
    })
    .await?;
    Ok(())
}

async fn setup_fixture(app: &Application) -> laravel::Result<TableLensFixture> {
    let owner = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let outsider_in_org = User::factory().create().await?;
    let stranger = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Table Lens Org", Some("table-lens-org")).await?;
    create_organization_with_defaults(&stranger, "Stranger Org", Some("stranger-tl-org")).await?;

    for u in [&dev, &viewer, &outsider_in_org] {
        add_org_member(org.id, u.id, OrgRole::Member).await?;
    }

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({
            "key": "TBL",
            "name": "Table Project",
            "template": "scrum",
            "access_level": "private",
        }))
        .await
        .assert_redirect();

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({
            "key": "OTH",
            "name": "Other Project",
            "template": "kanban",
            "access_level": "open",
        }))
        .await
        .assert_redirect();

    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("TBL"))
        .await?
        .unwrap();
    let other_project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("OTH"))
        .await?
        .unwrap();

    assign_project_role(org.id, project.id, dev.id, "Developers").await?;
    assign_project_role(org.id, project.id, viewer.id, "Viewers").await?;
    // outsider_in_org has NO project role on private project TBL

    let epic_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("epic"))
        .await?
        .unwrap();
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let subtask_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("sub-task"))
        .await?
        .unwrap();

    let statuses = Status::query()
        .filter(Status::organization_id.eq(org.id))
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
        .filter(Priority::organization_id.eq(org.id))
        .order_by(Priority::rank)
        .get()
        .await?;
    let high_priority = priorities[0].clone();
    let low_priority = priorities.last().unwrap().clone();

    Ok(TableLensFixture {
        org,
        owner,
        dev,
        viewer,
        outsider_in_org,
        stranger,
        project,
        other_project,
        epic_type,
        task_type,
        subtask_type,
        todo_status,
        in_progress_status,
        done_status,
        high_priority,
        low_priority,
    })
}

#[laravel::test]
async fn table_data_handles_10k_plus_issues_with_security_and_pagination(app: Application) -> laravel::Result<()> {
    let mut f = setup_fixture(&app).await?;

    // Security level restricting confidential rows to owner only
    let sec_scheme = create!(IssueSecurityScheme {
        organization_id: f.org.id,
        name: "Table Sec Scheme",
    })
    .await?;
    let exec_level = create!(IssueSecurityLevel {
        issue_security_scheme_id: sec_scheme.id,
        name: "Exec Only",
        is_default: false,
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: exec_level.id,
        member_type: SecurityMemberType::User,
        member_id: Some(f.owner.id),
    })
    .await?;
    update!(f.project {
        issue_security_scheme_id: Some(sec_scheme.id),
    })
    .await?;

    // Seed 10,050 active issues (25 confidential) + 10 archived issues via fast SQL insert
    let conn = db::default_connection()?;
    conn.query(AssertSqlSafe(
        "INSERT INTO issues (
            organization_id, project_id, issue_type_id, status_id, priority_id,
            key, issue_number, summary, description_text, description_version,
            assignee_id, reporter_id, security_level_id, rank, story_points,
            time_spent_minutes, custom_fields, archived_at, created_at, updated_at
        )
        SELECT
            $1, $2, $3,
            CASE WHEN gs % 3 = 0 THEN $4 WHEN gs % 3 = 1 THEN $5 ELSE $6 END,
            CASE WHEN gs % 2 = 0 THEN $7 ELSE $8 END,
            'TBL-' || gs::text,
            gs,
            CASE
                WHEN gs <= 25 THEN 'Confidential Secret Row #' || gs::text
                WHEN gs <= 50 THEN 'Latency Spike Row #' || gs::text
                ELSE 'Scale Table Row #' || gs::text
            END,
            'Heavy description excluded from table lens payload',
            1,
            CASE WHEN gs % 4 = 0 THEN $9 ELSE $10 END,
            $10,
            CASE WHEN gs <= 25 THEN $11 ELSE NULL END,
            'a' || lpad(gs::text, 6, '0'),
            (gs % 13)::double precision,
            0,
            '{}'::jsonb,
            CASE WHEN gs > 10050 THEN NOW() ELSE NULL END,
            NOW(),
            NOW()
        FROM generate_series(1, 10060) AS gs",
    ))
    .bind(DbValue::UnsignedInteger(Some(f.org.id)))
    .bind(DbValue::UnsignedInteger(Some(f.project.id)))
    .bind(DbValue::UnsignedInteger(Some(f.task_type.id)))
    .bind(DbValue::UnsignedInteger(Some(f.todo_status.id)))
    .bind(DbValue::UnsignedInteger(Some(f.in_progress_status.id)))
    .bind(DbValue::UnsignedInteger(Some(f.done_status.id)))
    .bind(DbValue::UnsignedInteger(Some(f.high_priority.id)))
    .bind(DbValue::UnsignedInteger(Some(f.low_priority.id)))
    .bind(DbValue::UnsignedInteger(Some(f.dev.id)))
    .bind(DbValue::UnsignedInteger(Some(f.owner.id)))
    .bind(DbValue::UnsignedInteger(Some(exec_level.id)))
    .insert()
    .await?;

    update!(f.project { issue_counter: 10060 }).await?;

    // 1. Initial Inertia page caps at 2,000 rows while reporting exact totalCount & hasMore
    let owner_page = app
        .get(format!("/projects/{}/issues", f.project.id))
        .acting_as(&f.owner)
        .await
        .assert_inertia();
    owner_page
        .component("Projects/Issues")
        .equals("totalCount", 10_050)
        .equals("hasMore", true)
        .has("savedTableViews")
        .has("customFields")
        .has("teams")
        .has("sprints")
        .has("labels")
        .has("epics");
    assert_eq!(owner_page.page().props["issues"].as_array().unwrap().len(), 2_000);

    // Dev sees 10,025 (25 confidential + 10 archived excluded)
    let dev_page = app
        .get(format!("/projects/{}/issues", f.project.id))
        .acting_as(&f.dev)
        .await
        .assert_inertia();
    dev_page.equals("totalCount", 10_025).equals("hasMore", true);

    // 2. Progressive /full table-data endpoint returns remaining rows & filters security accurately
    let chunk_owner = app
        .get(format!(
            "/projects/{}/issues/table-data?offset=2000&limit=15000",
            f.project.id
        ))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(chunk_owner["total"], 10_050);
    assert_eq!(chunk_owner["offset"], 2_000);
    assert_eq!(chunk_owner["has_more"], false);
    assert_eq!(chunk_owner["rows"].as_array().unwrap().len(), 8_050);

    // Full fetch for dev returns 10,025 rows and ZERO confidential issues
    let full_dev = app
        .get(format!(
            "/projects/{}/issues/table-data?offset=0&limit=15000",
            f.project.id
        ))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(full_dev["total"], 10_025);
    assert_eq!(full_dev["has_more"], false);
    let dev_rows = full_dev["rows"].as_array().unwrap();
    assert_eq!(dev_rows.len(), 10_025);
    assert!(
        !dev_rows
            .iter()
            .any(|r| r["summary"].as_str().unwrap_or("").contains("Confidential Secret")),
        "restricted security-level rows leaked to dev"
    );
    // Ensure description bloat is excluded
    assert!(dev_rows[0].get("description_json").is_none());
    assert!(dev_rows[0].get("description_text").is_none());

    // Search query `q` filters on server accurately
    let filtered = app
        .get(format!(
            "/projects/{}/issues/table-data?q=Latency%20Spike",
            f.project.id
        ))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(filtered["total"], 25);
    assert_eq!(filtered["rows"].as_array().unwrap().len(), 25);

    // Ensure unique IDs across chunks (no off-by-one overlap/gap)
    let p1 = app
        .get(format!(
            "/projects/{}/issues/table-data?offset=0&limit=5000",
            f.project.id
        ))
        .acting_as(&f.dev)
        .await
        .assert_ok()
        .json();
    let p2 = app
        .get(format!(
            "/projects/{}/issues/table-data?offset=5000&limit=6000",
            f.project.id
        ))
        .acting_as(&f.dev)
        .await
        .assert_ok()
        .json();
    let mut ids = HashSet::new();
    for r in p1["rows"]
        .as_array()
        .unwrap()
        .iter()
        .chain(p2["rows"].as_array().unwrap())
    {
        ids.insert(r["id"].as_u64().unwrap());
    }
    assert_eq!(ids.len(), 10_025);

    // 3. Access control: unauthenticated -> redirect, stranger -> 404, non-project org member -> 403
    app.get(format!("/projects/{}/issues/table-data", f.project.id))
        .await
        .assert_redirect();
    app.get(format!("/projects/{}/issues/table-data", f.project.id))
        .acting_as(&f.stranger)
        .header("Accept", "application/json")
        .await
        .assert_not_found();
    app.get(format!("/projects/{}/issues/table-data", f.project.id))
        .acting_as(&f.outsider_in_org)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn project_issue_preview_respects_project_and_edit_permissions(app: Application) -> laravel::Result<()> {
    let f = setup_fixture(&app).await?;
    let issue = app
        .post(format!("/projects/{}/issues", f.project.id))
        .acting_as(&f.owner)
        .json(json!({"issue_type_id": f.task_type.id, "summary": "Preview permissions"}))
        .await
        .assert_created()
        .json();
    let id = issue["id"].as_u64().unwrap();
    let url = format!("/projects/{}/issues/{id}/preview", f.project.id);
    let preview = app.get(&url).acting_as(&f.viewer).await.assert_ok().json();
    assert_eq!(preview["issue"]["id"], id);
    assert_eq!(preview["permissions"]["canEdit"], false);
    let activity_url = format!("/issues/{id}/activity");
    let activity = app.get(&activity_url).acting_as(&f.viewer).await.assert_ok().json();
    assert!(activity["activities"].is_array());
    assert_eq!(activity["canAttach"], false);
    app.get(&activity_url).acting_as(&f.stranger).await.assert_not_found();
    app.get(format!("/projects/{}/issues/{id}/preview", f.other_project.id))
        .acting_as(&f.owner)
        .await
        .assert_not_found();
    app.get(&url).acting_as(&f.stranger).await.assert_not_found();
    Ok(())
}

#[laravel::test]
async fn project_preferences_are_private_and_merge_by_field(app: Application) -> laravel::Result<()> {
    let f = setup_fixture(&app).await?;
    let url = format!("/projects/{}/preferences", f.project.id);
    for patch in [
        json!({"filters":{"assigneeIds":["none"]}}),
        json!({"issueMode":"modal"}),
    ] {
        app.patch(&url)
            .acting_as(&f.viewer)
            .json(json!({"settings":patch}))
            .await
            .assert_ok();
    }
    app.patch(&url)
        .acting_as(&f.viewer)
        .json(json!({"settings":{"filters":{"statusIds":[-1]}}}))
        .await
        .assert_unprocessable();
    let saved = app.get(&url).acting_as(&f.viewer).await.assert_ok().json();
    assert_eq!(
        saved,
        json!({"filters":{"assigneeIds":["none"]},"issueMode":"modal","_revision":2})
    );
    assert_eq!(
        app.get(&url).acting_as(&f.dev).await.assert_ok().json(),
        json!({"_revision":0})
    );
    app.patch(&url)
        .acting_as(&f.stranger)
        .json(json!({"settings":{"weekends":true}}))
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn personal_pinned_views_keep_separate_settings(app: Application) -> laravel::Result<()> {
    let f = setup_fixture(&app).await?;
    let url = format!("/projects/{}/preferences", f.project.id);
    let first = "01000000000000000000000000000000";
    let second = "02000000000000000000000000000000";
    let pins = json!([
        {"id": first, "kind": "calendar", "name": "Sprint dates"},
        {"id": second, "kind": "calendar", "name": "Release dates"},
    ]);
    for (revision, settings) in [
        json!({"summaryWidgets":["weekly"]}),
        json!({"pinnedViews":pins, "viewSettings":{(first):{"weekends":true}}}),
        json!({"viewSettings":{(first):{"showKey":false}}}),
        json!({"viewSettings":{(second):{"calendarMode":"week"}}}),
    ]
    .into_iter()
    .enumerate()
    {
        app.patch(&url)
            .acting_as(&f.viewer)
            .json(json!({"settings":settings,"expected_revision":revision}))
            .await
            .assert_ok();
    }
    let saved = app.get(&url).acting_as(&f.viewer).await.assert_ok().json();
    assert_eq!(saved["pinnedViews"], pins);
    assert_eq!(saved["viewSettings"][first], json!({"weekends":true,"showKey":false}));
    assert_eq!(saved["viewSettings"][second], json!({"calendarMode":"week"}));
    assert_eq!(saved["summaryWidgets"], json!(["weekly"]));
    assert_eq!(
        app.get(&url).acting_as(&f.dev).await.assert_ok().json(),
        json!({"_revision":0})
    );

    app.patch(&url)
        .acting_as(&f.viewer)
        .json(json!({"expected_revision":saved["_revision"],"settings":{"pinnedViews":[pins[1]]}}))
        .await
        .assert_ok();
    app.patch(&url)
        .acting_as(&f.viewer)
        .json(json!({"settings":{"viewSettings":{(first):{"weekends":false}}}}))
        .await
        .assert_unprocessable();
    let after = app.get(&url).acting_as(&f.viewer).await.assert_ok().json();
    assert!(after["viewSettings"].get(first).is_none());
    assert_eq!(after["viewSettings"][second], saved["viewSettings"][second]);
    Ok(())
}

#[laravel::test]
async fn stale_pin_replacement_cannot_drop_another_clients_pin_or_config(app: Application) -> laravel::Result<()> {
    let f = setup_fixture(&app).await?;
    let url = format!("/projects/{}/preferences", f.project.id);
    let a = app.get(&url).acting_as(&f.viewer).await.assert_ok().json();
    let b = app.get(&url).acting_as(&f.viewer).await.assert_ok().json();
    assert_eq!(a["_revision"], b["_revision"]);
    let first = "01000000000000000000000000000000";
    let second = "02000000000000000000000000000000";
    let pin_a = json!({"id":first,"kind":"calendar","name":"From A"});
    let pin_b = json!({"id":second,"kind":"calendar","name":"From B"});
    let config_b = json!({"weekends":false});
    app.patch(&url)
        .acting_as(&f.viewer)
        .json(json!({"settings":{"pinnedViews":[]}}))
        .await
        .assert_unprocessable();
    app.patch(&url)
        .acting_as(&f.viewer)
        .json(json!({"expected_revision":a["_revision"],"settings":{
            "pinnedViews":[pin_a],"viewSettings":{(first):{"weekends":true}}
        }}))
        .await
        .assert_ok();
    app.patch(&url)
        .acting_as(&f.viewer)
        .json(json!({"expected_revision":b["_revision"],"settings":{
            "pinnedViews":[pin_b],"viewSettings":{(second):config_b}
        }}))
        .await
        .assert_status(409);
    let latest = app.get(&url).acting_as(&f.viewer).await.assert_ok().json();
    assert_eq!(latest["_revision"], 1);
    assert_eq!(latest["pinnedViews"], json!([pin_a]));
    assert_eq!(latest["viewSettings"], json!({(first):{"weekends":true}}));
    let saved = app
        .patch(&url)
        .acting_as(&f.viewer)
        .json(json!({"expected_revision":latest["_revision"],"settings":{
            "pinnedViews":[pin_a,pin_b],"viewSettings":{(second):config_b}
        }}))
        .await
        .assert_ok()
        .json();
    assert_eq!(saved["_revision"], 2);
    assert_eq!(saved["pinnedViews"], json!([pin_a, pin_b]));
    assert_eq!(
        saved["viewSettings"],
        json!({(first):{"weekends":true},(second):config_b})
    );

    app.patch(&url)
        .acting_as(&f.viewer)
        .json(json!({"settings":{"viewSettings":{(second):{"showKey":false}}}}))
        .await
        .assert_ok();
    app.patch(&url)
        .acting_as(&f.viewer)
        .json(json!({"expected_revision":saved["_revision"],"settings":{"pinnedViews":[pin_a]}}))
        .await
        .assert_status(409);
    let current = app.get(&url).acting_as(&f.viewer).await.assert_ok().json();
    assert_eq!(current["pinnedViews"], json!([pin_a, pin_b]));
    assert_eq!(
        current["viewSettings"][second],
        json!({"weekends":false,"showKey":false})
    );
    Ok(())
}

#[laravel::test]
async fn pinned_board_restores_personal_query_and_honors_explicit_clear(app: Application) -> laravel::Result<()> {
    let f = setup_fixture(&app).await?;
    let base = format!("/projects/{}", f.project.id);
    let url = format!("{base}/preferences");
    let pin = "01000000000000000000000000000000";
    let board = Board::first_where(Board::project_id.eq(f.project.id)).await?.unwrap();
    let quick = create!(BoardQuickFilter {
        board_id: board.id,
        name: "Mine",
        filter_spec: json!({}),
        position: 99,
    })
    .await?;
    let cql = "summary ~ \"release\"";
    let filters = json!({
        "text":"release", "assigneeIds":[], "epicIds":[], "statusIds":[], "typeIds":[],
        "labelIds":[], "priorityIds":[], "teamIds":["none"], "parentIds":[123],
        "flagged":"flagged", "blocked":"unblocked", "subtasks":"has_subtasks", "due":"due_soon"
    });
    let snapshot = json!({"filters":filters,"quickFilterIds":[quick.id],"cql":cql,"search":"legacy"});
    let updated = app
        .patch(&url)
        .acting_as(&f.viewer)
        .json(json!({"expected_revision":0,"settings":{
            "pinnedViews":[{"id":pin,"kind":"board","name":"Release"}],
            "viewSettings":{(pin):{"boardFilters":snapshot}}
        }}))
        .await
        .assert_ok()
        .json();
    assert_eq!(updated["viewSettings"][pin]["boardFilters"], snapshot);
    assert_eq!(updated["_revision"], 1);
    let next = app
        .patch(&url)
        .acting_as(&f.viewer)
        .json(json!({"settings":{"issueMode":"modal"}}))
        .await
        .assert_ok()
        .json();
    assert_eq!(next["_revision"], 2);
    let restored = app
        .get(format!("{base}/board?pinned={pin}"))
        .acting_as(&f.viewer)
        .await
        .assert_inertia();
    assert_eq!(restored.page().props["activeQuickFilterIds"], json!([quick.id]));
    assert_eq!(restored.page().props["cqlQuery"], cql);
    assert_eq!(restored.page().props["searchQuery"], "legacy");
    for (user, query) in [(&f.viewer, "&board_query=1"), (&f.dev, "")] {
        let page = app
            .get(format!("{base}/board?pinned={pin}{query}"))
            .acting_as(user)
            .await
            .assert_inertia();
        assert_eq!(page.page().props["activeQuickFilterIds"], json!([]));
        assert_eq!(page.page().props["cqlQuery"], "");
        assert_eq!(page.page().props["searchQuery"], "");
    }
    Ok(())
}

#[laravel::test]
async fn project_shared_filter_follows_project_browse_access(app: Application) -> laravel::Result<()> {
    let f = setup_fixture(&app).await?;
    let admin = User::factory().create().await?;
    add_org_member(f.org.id, admin.id, OrgRole::Admin).await?;
    let saved = app
        .post("/filters")
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .json(json!({"name":"Private project audience", "cql":"ORDER BY updated DESC",
            "share_scope":"project", "share_target_id":f.project.id}))
        .await
        .assert_created()
        .json();
    let url = format!("/filters/{}", saved["id"]);
    let favorite = format!("{url}/favorite");
    app.post(&favorite)
        .acting_as(&f.outsider_in_org)
        .header("Accept", "application/json")
        .await
        .assert_not_found();
    app.patch(&url)
        .acting_as(&f.outsider_in_org)
        .header("Accept", "application/json")
        .json(json!({"name":"Denied"}))
        .await
        .assert_not_found();
    app.post(&favorite)
        .acting_as(&f.viewer)
        .header("Accept", "application/json")
        .await
        .assert_ok();
    // ProjectPolicy explicitly grants project browse to organization administrators.
    app.post(&favorite)
        .acting_as(&admin)
        .header("Accept", "application/json")
        .await
        .assert_ok();
    app.patch(&url)
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .json(json!({"name":"Owner managed"}))
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test]
async fn project_widget_layouts_preserve_order_and_reject_invalid_widgets(app: Application) -> laravel::Result<()> {
    let f = setup_fixture(&app).await?;
    let url = format!("/projects/{}/preferences", f.project.id);
    for settings in [
        json!({"summaryWidgets":["weekly","activity","metrics"]}),
        json!({"reportWidgets":[]}),
    ] {
        app.patch(&url)
            .acting_as(&f.viewer)
            .json(json!({"settings":settings}))
            .await
            .assert_ok();
    }
    for settings in [
        json!({"summaryWidgets":["weekly","weekly"]}),
        json!({"reportWidgets":["status"]}),
    ] {
        app.patch(&url)
            .acting_as(&f.viewer)
            .json(json!({"settings":settings}))
            .await
            .assert_unprocessable();
    }
    let saved = app.get(&url).acting_as(&f.viewer).await.assert_ok().json();
    assert_eq!(
        saved,
        json!({"summaryWidgets":["weekly","activity","metrics"],"reportWidgets":[],"_revision":2})
    );
    assert_eq!(
        app.get(&url).acting_as(&f.dev).await.assert_ok().json(),
        json!({"_revision":0})
    );
    Ok(())
}

#[laravel::test]
async fn table_views_crud_validation_and_policy_work(app: Application) -> laravel::Result<()> {
    let f = setup_fixture(&app).await?;

    // Create shared view as dev
    let create_res = app
        .post(format!("/projects/{}/table-views", f.project.id))
        .acting_as(&f.dev)
        .json(json!({
            "name": "Sprint Capacity Sheet",
            "is_shared": true,
            "is_default": false,
            "columns_config": [
                { "key": "key", "visible": true, "width": 110, "pinned": "left", "order": 0 },
                { "key": "summary", "visible": true, "width": 320, "pinned": null, "order": 1 }
            ],
            "formula_columns": [
                {
                    "id": "f1",
                    "key": "hours_per_pt",
                    "name": "Hours / Pt",
                    "expression": "IF({story_points} > 0, ROUND({original_estimate_minutes} / 60 / {story_points}, 1), 0)",
                    "format": "number"
                }
            ],
            "rollup_columns": [
                {
                    "id": "r1",
                    "key": "child_done_pct",
                    "name": "Child % Done",
                    "source_field": "status",
                    "aggregation": "percent_done",
                    "scope": "direct",
                    "format": "percent"
                }
            ],
            "group_by": "status",
            "sort_config": [{ "id": "story_points", "desc": true }],
            "conditional_rules": [
                {
                    "id": "c1",
                    "name": "Overdue Danger",
                    "enabled": true,
                    "priority": 1,
                    "field": "due_date",
                    "operator": "is_overdue",
                    "target": "row",
                    "tone": "danger"
                }
            ],
            "filters_config": { "q": "api" }
        }))
        .await
        .assert_created()
        .json();

    let shared_view_id = create_res["id"].as_u64().unwrap();
    assert_eq!(create_res["name"], "Sprint Capacity Sheet");
    assert_eq!(create_res["group_by"], "status");

    // Non-admin cannot create default view (403)
    app.post(format!("/projects/{}/table-views", f.project.id))
        .acting_as(&f.dev)
        .json(json!({
            "name": "Illegal Default",
            "is_shared": true,
            "is_default": true
        }))
        .await
        .assert_forbidden();

    // Private view created by dev is hidden from viewer
    let priv_res = app
        .post(format!("/projects/{}/table-views", f.project.id))
        .acting_as(&f.dev)
        .json(json!({
            "name": "Dev Private Sheet",
            "is_shared": false
        }))
        .await
        .assert_created()
        .json();
    let priv_id = priv_res["id"].as_u64().unwrap();

    let viewer_list = app
        .get(format!("/projects/{}/table-views", f.project.id))
        .acting_as(&f.viewer)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    let viewer_views = viewer_list.as_array().unwrap();
    assert!(viewer_views.iter().any(|v| v["id"] == shared_view_id));
    assert!(!viewer_views.iter().any(|v| v["id"] == priv_id));

    let preferences = format!("/projects/{}/preferences", f.project.id);
    for invalid in [json!([priv_id]), json!([shared_view_id, shared_view_id])] {
        app.patch(&preferences)
            .acting_as(&f.viewer)
            .json(json!({"expected_revision":0,"settings":{"pinnedLists":invalid}}))
            .await
            .assert_unprocessable();
    }
    app.patch(&preferences)
        .acting_as(&f.viewer)
        .json(json!({"expected_revision":0,"settings":{"pinnedLists":[shared_view_id]}}))
        .await
        .assert_ok();
    let saved = app.get(&preferences).acting_as(&f.viewer).await.assert_ok().json();
    assert_eq!(saved["pinnedLists"][0]["name"], create_res["name"]);

    // Viewer cannot update dev's shared view (403) or private view (404)
    app.patch(format!("/projects/{}/table-views/{}", f.project.id, shared_view_id))
        .acting_as(&f.viewer)
        .json(json!({ "name": "Hijacked" }))
        .await
        .assert_forbidden();
    app.patch(format!("/projects/{}/table-views/{}", f.project.id, priv_id))
        .acting_as(&f.viewer)
        .json(json!({ "name": "Hijacked" }))
        .await
        .assert_not_found();

    // Cross-project mismatch returns 404
    app.patch(format!(
        "/projects/{}/table-views/{}",
        f.other_project.id, shared_view_id
    ))
    .acting_as(&f.owner)
    .json(json!({ "name": "Cross Project" }))
    .await
    .assert_not_found();

    // Cross-org stranger gets 404
    app.get(format!("/projects/{}/table-views", f.project.id))
        .acting_as(&f.stranger)
        .header("Accept", "application/json")
        .await
        .assert_not_found();

    // Validation errors (422): > 500 char formula, invalid rollup aggregation, invalid conditional operator
    let long_expr = "1 + ".repeat(140) + "1";
    app.post(format!("/projects/{}/table-views", f.project.id))
        .acting_as(&f.owner)
        .json(json!({
            "name": "Bad Formula",
            "formula_columns": [{
                "id": "f_bad",
                "key": "bad",
                "name": "Bad",
                "expression": long_expr,
                "format": "number"
            }]
        }))
        .await
        .assert_unprocessable();

    app.post(format!("/projects/{}/table-views", f.project.id))
        .acting_as(&f.owner)
        .json(json!({
            "name": "Bad Rollup",
            "rollup_columns": [{
                "id": "r_bad",
                "key": "bad_r",
                "name": "Bad Rollup",
                "source_field": "story_points",
                "aggregation": "median",
                "scope": "direct"
            }]
        }))
        .await
        .assert_unprocessable();

    app.post(format!("/projects/{}/table-views", f.project.id))
        .acting_as(&f.owner)
        .json(json!({
            "name": "Bad Rule",
            "conditional_rules": [{
                "id": "c_bad",
                "enabled": true,
                "priority": 1,
                "field": "summary",
                "operator": "eval_js",
                "target": "row",
                "tone": "danger"
            }]
        }))
        .await
        .assert_unprocessable();

    // Owner (project admin) can update shared view & mark default, and delete it
    let updated = app
        .patch(format!("/projects/{}/table-views/{}", f.project.id, shared_view_id))
        .acting_as(&f.owner)
        .json(json!({
            "name": "Sprint Capacity Sheet v2",
            "is_default": true,
            "group_by": "priority"
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(updated["name"], "Sprint Capacity Sheet v2");
    assert_eq!(updated["is_default"], true);
    assert_eq!(updated["group_by"], "priority");

    app.delete(format!("/projects/{}/table-views/{}", f.project.id, shared_view_id))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_successful();
    assert!(TableView::find(shared_view_id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn inline_cell_editing_persists_standard_custom_fields_and_transitions(app: Application) -> laravel::Result<()> {
    let f = setup_fixture(&app).await?;

    let sprint = create!(Sprint {
        project_id: f.project.id,
        name: "Sprint Table 1",
        state: SprintState::Active,
        position: 1,
    })
    .await?;

    let team = create!(Team {
        organization_id: f.org.id,
        name: "Table Squad",
        handle: "table-squad",
        avatar_color: "#0C66E4",
    })
    .await?;

    let cf_score = create!(CustomField {
        organization_id: f.org.id,
        name: "Impact Score",
        field_key: "impact_score",
        field_type: CustomFieldType::Number,
        options: json!([]),
    })
    .await?;
    create!(CustomFieldContext {
        custom_field_id: cf_score.id,
        project_ids: Some(json!([f.project.id])),
        issue_type_ids: Some(json!([f.task_type.id])),
        is_required: false,
    })
    .await?;

    let epic_res = app
        .post(format!("/projects/{}/issues", f.project.id))
        .acting_as(&f.owner)
        .json(json!({
            "issue_type_id": f.epic_type.id,
            "summary": "Parent Epic",
        }))
        .await
        .assert_created()
        .json();
    let epic_id = epic_res["id"].as_u64().unwrap();

    let issue_res = app
        .post(format!("/projects/{}/issues", f.project.id))
        .acting_as(&f.owner)
        .json(json!({
            "issue_type_id": f.task_type.id,
            "summary": "Initial Cell Summary",
            "epic_id": epic_id,
            "priority_id": f.low_priority.id,
        }))
        .await
        .assert_created()
        .json();
    let issue_id = issue_res["id"].as_u64().unwrap();

    // Viewer cannot inline-edit (403); stranger gets 404
    app.patch(format!("/issues/{issue_id}"))
        .acting_as(&f.viewer)
        .json(json!({ "summary": "Blocked Edit" }))
        .await
        .assert_forbidden();
    app.patch(format!("/issues/{issue_id}"))
        .acting_as(&f.stranger)
        .json(json!({ "summary": "Stranger Edit" }))
        .await
        .assert_not_found();

    // Dev inline-edits summary, priority, assignee, story_points, dates, sprint, team, labels, and custom_fields
    let cf_key = format!("cf_{}", cf_score.id);
    app.patch(format!("/issues/{issue_id}"))
        .acting_as(&f.dev)
        .json(json!({
            "summary": "Edited Inline Summary",
            "priority_id": f.high_priority.id,
            "assignee_id": f.dev.id,
            "story_points": 5.5,
            "start_date": "2026-12-15",
            "due_date": "2026-12-22",
            "sprint_id": sprint.id,
            "team_id": team.id,
            "labels": ["table-lens", "urgent"],
            "custom_fields": {
                cf_key.clone(): 88.5
            }
        }))
        .await
        .assert_ok();

    let saved = Issue::find_or_fail(issue_id).await?;
    assert_eq!(saved.summary, "Edited Inline Summary");
    assert_eq!(saved.priority_id, f.high_priority.id);
    assert_eq!(saved.assignee_id, Some(f.dev.id));
    assert_eq!(saved.story_points, Some(5.5));
    assert_eq!(saved.sprint_id, Some(sprint.id));
    assert_eq!(saved.team_id, Some(team.id));
    assert_eq!(saved.start_date.map(|d| d.to_string()).as_deref(), Some("2026-12-15"));
    assert_eq!(saved.due_date.map(|d| d.to_string()).as_deref(), Some("2026-12-22"));
    assert_eq!(saved.custom_fields[&cf_key], json!(88.5));

    let cf_val = IssueCustomFieldValue::first_where(
        IssueCustomFieldValue::issue_id.eq(issue_id) & IssueCustomFieldValue::custom_field_id.eq(cf_score.id),
    )
    .await?
    .expect("dual-storage custom field row persisted");
    assert_eq!(cf_val.value_number, Some(88.5));

    // Create subtask for parent/subtask rollup visibility in table-data
    app.post(format!("/projects/{}/issues", f.project.id))
        .acting_as(&f.dev)
        .json(json!({
            "issue_type_id": f.subtask_type.id,
            "summary": "Subtask Row",
            "parent_id": issue_id,
            "story_points": 2.0,
        }))
        .await
        .assert_created();

    // Workflow-aware inline status transition via /issues/{issue}/transitions
    let wf = Workflow::first_where(Workflow::organization_id.eq(f.org.id))
        .await?
        .unwrap();
    let transitions = WorkflowTransition::query()
        .filter(WorkflowTransition::workflow_id.eq(wf.id))
        .get()
        .await?;
    let to_done = transitions
        .iter()
        .find(|t| {
            t.to_status_id == f.done_status.id
                && (t.from_status_id.is_none() || t.from_status_id == Some(saved.status_id))
        })
        .expect("done transition exists");

    app.post(format!("/issues/{issue_id}/transitions"))
        .acting_as(&f.dev)
        .json(json!({ "transition_id": to_done.id }))
        .await
        .assert_ok();

    let after_transition = Issue::find_or_fail(issue_id).await?;
    assert_eq!(after_transition.status_id, f.done_status.id);

    // Verify table-data returns updated row with hydrated labels, team, sprint, custom_fields, parent_id, epic_id
    let td = app
        .get(format!("/projects/{}/issues/table-data", f.project.id))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    let rows = td["rows"].as_array().unwrap();
    let task_row = rows.iter().find(|r| r["id"] == issue_id).expect("task row present");
    assert_eq!(task_row["summary"], "Edited Inline Summary");
    assert_eq!(task_row["status_id"], f.done_status.id);
    assert_eq!(task_row["epic_id"], epic_id);
    assert_eq!(task_row["team"]["id"], team.id);
    assert_eq!(task_row["sprint"]["id"], sprint.id);
    assert_eq!(task_row["custom_fields"][&cf_key], json!(88.5));
    assert_eq!(task_row["labels"].as_array().unwrap().len(), 2);

    Ok(())
}

#[laravel::test]
async fn p0_p1_filter_shares_view_settings_preview_and_release_notes(app: Application) -> laravel::Result<()> {
    let f = setup_fixture(&app).await?;

    // 1. Saved filter multi-share with view/edit permissions + /filters/list
    let created = app
        .post("/filters")
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Sprint Triage",
            "cql": format!("project = {}", f.project.key),
            "share_scope": "private",
            "shares": [
                { "share_type": "user", "target_id": f.dev.id, "permission": "edit" },
                { "share_type": "user", "target_id": f.viewer.id, "permission": "view" }
            ]
        }))
        .await
        .assert_created()
        .json();
    let filter_id = created["id"].as_u64().unwrap();

    // Viewer can list & favorite, but cannot edit or delete
    let viewer_list = app
        .get("/filters/list")
        .acting_as(&f.viewer)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    let viewer_filter = viewer_list["filters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == filter_id)
        .expect("viewer sees shared filter");
    assert_eq!(viewer_filter["can_edit"], false);

    app.patch(format!("/filters/{filter_id}"))
        .acting_as(&f.viewer)
        .header("Accept", "application/json")
        .json(json!({ "name": "Viewer Hack" }))
        .await
        .assert_forbidden();

    // Dev (edit share) can edit name/CQL, but cannot change sharing or delete
    app.patch(format!("/filters/{filter_id}"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({ "name": "Sprint Triage Edited" }))
        .await
        .assert_ok();
    app.patch(format!("/filters/{filter_id}"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({ "share_scope": "organization" }))
        .await
        .assert_forbidden();
    app.delete(format!("/filters/{filter_id}"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();

    // Stranger cannot see the filter (404)
    app.patch(format!("/filters/{filter_id}"))
        .acting_as(&f.stranger)
        .header("Accept", "application/json")
        .json(json!({ "name": "Stranger" }))
        .await
        .assert_not_found();

    // 2. Project preferences: timelineColor, timelineWeekends, compactCards
    let prefs_url = format!("/projects/{}/preferences", f.project.id);
    app.patch(&prefs_url)
        .acting_as(&f.dev)
        .json(json!({
            "settings": {
                "viewSettings": {
                    "board": { "compactCards": true },
                    "timeline": { "timelineColor": "status", "timelineWeekends": false }
                }
            }
        }))
        .await
        .assert_unprocessable(); // only 1 viewSettings entry allowed per PATCH

    app.patch(&prefs_url)
        .acting_as(&f.dev)
        .json(json!({
            "settings": {
                "viewSettings": {
                    "board": { "compactCards": true }
                }
            }
        }))
        .await
        .assert_ok();
    app.patch(&prefs_url)
        .acting_as(&f.dev)
        .json(json!({
            "settings": {
                "viewSettings": {
                    "timeline": { "timelineColor": "status", "timelineWeekends": false }
                }
            }
        }))
        .await
        .assert_ok();
    let prefs = app.get(&prefs_url).acting_as(&f.dev).await.assert_ok().json();
    assert_eq!(prefs["viewSettings"]["board"]["compactCards"], true);
    assert_eq!(prefs["viewSettings"]["timeline"]["timelineColor"], "status");
    assert_eq!(prefs["viewSettings"]["timeline"]["timelineWeekends"], false);

    // 3. Issue preview returns labels & linkedDocs; /issues/{id}/activity returns worklogs
    let issue_id = app
        .post(format!("/projects/{}/issues", f.project.id))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({
            "issue_type_id": f.task_type.id,
            "summary": "Preview parity issue"
        }))
        .await
        .assert_created()
        .json()["id"]
        .as_u64()
        .unwrap();

    let preview = app
        .get(format!("/projects/{}/issues/{issue_id}/preview", f.project.id))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(preview["linkedDocs"].is_array());
    assert!(preview["metadata"]["labels"].is_array());

    let activity = app
        .get(format!("/issues/{issue_id}/activity"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(activity["worklogs"].is_array());

    // 4. Release notes save & persist
    let release = app
        .post(format!("/projects/{}/releases", f.project.id))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .json(json!({ "name": "v2.0" }))
        .await
        .assert_created()
        .json();
    let version_id = release["id"].as_u64().unwrap();
    let updated_release = app
        .patch(format!("/projects/{}/releases/{version_id}", f.project.id))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .json(json!({ "release_notes": "## Highlights\n- Shipped v2.0" }))
        .await
        .assert_ok()
        .json();
    assert_eq!(updated_release["release_notes"], "## Highlights\n- Shipped v2.0");

    Ok(())
}

#[laravel::test]
async fn issue_row_actions_clone_web_links_rank_and_flags(app: Application) -> laravel::Result<()> {
    let f = setup_fixture(&app).await?;
    let issues_url = format!("/projects/{}/issues", f.project.id);

    let alpha = app
        .post(&issues_url)
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({
            "issue_type_id": f.task_type.id,
            "summary": "Alpha",
            "priority_id": f.high_priority.id,
        }))
        .await
        .assert_created()
        .json();
    let beta = app
        .post(&issues_url)
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({ "issue_type_id": f.task_type.id, "summary": "Beta" }))
        .await
        .assert_created()
        .json();
    let gamma = app
        .post(&issues_url)
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({ "issue_type_id": f.task_type.id, "summary": "Gamma" }))
        .await
        .assert_created()
        .json();
    let alpha_id = alpha["id"].as_u64().unwrap();
    let alpha_key = alpha["key"].as_str().unwrap().to_owned();
    let beta_id = beta["id"].as_u64().unwrap();
    let gamma_id = gamma["id"].as_u64().unwrap();

    // Direct subtask under Alpha
    app.post(&issues_url)
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({
            "issue_type_id": f.subtask_type.id,
            "parent_id": alpha_id,
            "summary": "Alpha Subtask",
        }))
        .await
        .assert_created();

    // Move Alpha away from initial status so we verify clone resets to default initial status
    let mut alpha_model = Issue::find_or_fail(alpha_id).await?;
    update!(alpha_model {
        status_id: f.done_status.id
    })
    .await?;

    // 1. Web links: validation, authorization, Inertia show props, and scoped delete
    for bad_url in [
        "javascript:alert(1)",
        "data:text/html,hi",
        "https://exa mple.com",
        "ftp://example.com",
    ] {
        app.post(format!("/issues/{alpha_id}/web-links"))
            .acting_as(&f.dev)
            .header("Accept", "application/json")
            .json(json!({ "url": bad_url }))
            .await
            .assert_unprocessable();
    }
    app.post(format!("/issues/{alpha_id}/web-links"))
        .acting_as(&f.viewer)
        .header("Accept", "application/json")
        .json(json!({ "url": "https://example.com/denied" }))
        .await
        .assert_forbidden();

    let wl1 = app
        .post(format!("/issues/{alpha_id}/web-links"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({ "url": "https://example.com/spec" }))
        .await
        .assert_created()
        .json();
    assert_eq!(wl1["title"], "https://example.com/spec");
    let wl1_id = wl1["id"].as_u64().unwrap();

    let wl2 = app
        .post(format!("/issues/{alpha_id}/web-links"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({ "url": "http://docs.example.com/a", "title": "Spec Doc" }))
        .await
        .assert_created()
        .json();
    assert_eq!(wl2["title"], "Spec Doc");

    let show_page = app
        .get(format!("/browse/{alpha_key}"))
        .acting_as(&f.dev)
        .await
        .assert_inertia();
    let web_links_prop = show_page.page().props["webLinks"].as_array().unwrap();
    assert_eq!(web_links_prop.len(), 2);

    // Cross-issue delete must return 404
    app.delete(format!("/issues/{beta_id}/web-links/{wl1_id}"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_not_found();

    let deleted_wl = app
        .delete(format!("/issues/{alpha_id}/web-links/{wl1_id}"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(deleted_wl["deleted"], true);

    // 2. Clone: authorization, validation, default vs full options, non-Epic parent_id
    app.post(format!("/issues/{alpha_id}/links"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({ "target_issue_id": beta_id, "link_type": "blocks" }))
        .await
        .assert_created();

    app.post(format!("/issues/{alpha_id}/clone"))
        .acting_as(&f.viewer)
        .header("Accept", "application/json")
        .json(json!({}))
        .await
        .assert_forbidden();

    app.post(format!("/issues/{alpha_id}/clone"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({ "summary": "x".repeat(501) }))
        .await
        .assert_unprocessable();

    // Whitespace-only summary is normalized to None by input trimming and falls back to default prefix
    let clone_blank = app
        .post(format!("/issues/{alpha_id}/clone"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({ "summary": "   ", "link_to_source": false }))
        .await
        .assert_created()
        .json();
    assert_eq!(clone_blank["summary"], "CLONE - Alpha");

    let clone_default = app
        .post(format!("/issues/{alpha_id}/clone"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({}))
        .await
        .assert_created()
        .json();
    let clone1_id = clone_default["id"].as_u64().unwrap();
    assert_eq!(clone_default["summary"], "CLONE - Alpha");
    assert_eq!(clone_default["subtasks_cloned"], 0);
    let clone1 = Issue::find_or_fail(clone1_id).await?;
    assert_eq!(clone1.status_id, f.todo_status.id);
    assert_eq!(clone1.priority_id, f.high_priority.id);
    assert!(
        IssueLink::query()
            .filter(
                IssueLink::source_issue_id.eq(clone1_id)
                    & IssueLink::target_issue_id.eq(alpha_id)
                    & IssueLink::link_type.eq(IssueLinkType::Clones)
            )
            .exists()
            .await?
    );
    assert_eq!(
        IssueWebLink::query()
            .filter(IssueWebLink::issue_id.eq(clone1_id))
            .count()
            .await?,
        0
    );

    let clone_full = app
        .post(format!("/issues/{alpha_id}/clone"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({
            "summary": "Alpha Copy",
            "include_links": true,
            "include_subtasks": true,
            "link_to_source": true,
        }))
        .await
        .assert_created()
        .json();
    let clone2_id = clone_full["id"].as_u64().unwrap();
    assert_eq!(clone_full["summary"], "Alpha Copy");
    assert_eq!(clone_full["subtasks_cloned"], 1);
    assert!(
        IssueLink::query()
            .filter(
                IssueLink::source_issue_id.eq(clone2_id)
                    & IssueLink::target_issue_id.eq(beta_id)
                    & IssueLink::link_type.eq(IssueLinkType::Blocks)
            )
            .exists()
            .await?
    );
    let clone2_web_links = IssueWebLink::query()
        .filter(IssueWebLink::issue_id.eq(clone2_id))
        .get()
        .await?;
    assert_eq!(clone2_web_links.len(), 1);
    assert_eq!(clone2_web_links[0].title, "Spec Doc");
    let clone2_subtasks = Issue::query().filter(Issue::parent_id.eq(clone2_id)).get().await?;
    assert_eq!(clone2_subtasks.len(), 1);
    assert_eq!(clone2_subtasks[0].summary, "Alpha Subtask");

    // Standard issue with non-Epic parent_id (e.g., imported from Redmine) clones cleanly without parent_id
    let imported_child = app
        .post(&issues_url)
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({ "issue_type_id": f.task_type.id, "summary": "Imported Child" }))
        .await
        .assert_created()
        .json();
    let imported_child_id = imported_child["id"].as_u64().unwrap();
    let mut imported_child_model = Issue::find_or_fail(imported_child_id).await?;
    update!(imported_child_model {
        parent_id: Some(beta_id)
    })
    .await?;
    let cloned_imported = app
        .post(format!("/issues/{imported_child_id}/clone"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({}))
        .await
        .assert_created()
        .json();
    let cloned_imported_model = Issue::find_or_fail(cloned_imported["id"].as_u64().unwrap()).await?;
    assert_eq!(cloned_imported_model.parent_id, None);

    // 3. Rank position top / bottom
    app.patch(format!("/issues/{gamma_id}/rank"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({ "position": "middle" }))
        .await
        .assert_unprocessable();
    app.patch(format!("/issues/{gamma_id}/rank"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({ "position": "top", "prev_issue_id": alpha_id }))
        .await
        .assert_unprocessable();

    app.patch(format!("/issues/{gamma_id}/rank"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({ "position": "top" }))
        .await
        .assert_ok();
    let gamma_top = Issue::find_or_fail(gamma_id).await?.rank;
    let others = Issue::query()
        .filter(Issue::project_id.eq(f.project.id) & Issue::id.ne(gamma_id) & Issue::deleted_at.is_null())
        .get()
        .await?;
    assert!(others.iter().all(|o| gamma_top < o.rank), "gamma_top={gamma_top}");

    app.patch(format!("/issues/{gamma_id}/rank"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({ "position": "bottom" }))
        .await
        .assert_ok();
    let gamma_bottom = Issue::find_or_fail(gamma_id).await?.rank;
    let others_after = Issue::query()
        .filter(Issue::project_id.eq(f.project.id) & Issue::id.ne(gamma_id) & Issue::deleted_at.is_null())
        .get()
        .await?;
    assert!(
        others_after.iter().all(|o| gamma_bottom > o.rank),
        "gamma_bottom={gamma_bottom}"
    );

    // 4. Table rows & index permissions (is_watching, has_voted, rank, canLink/canComment/canWork)
    app.post(format!("/issues/{alpha_id}/watchers"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({}))
        .await;
    app.delete(format!("/issues/{beta_id}/watchers"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await;
    app.delete(format!("/issues/{alpha_id}/votes"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await;
    app.post(format!("/issues/{beta_id}/votes"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({}))
        .await;

    let dev_index = app.get(&issues_url).acting_as(&f.dev).await.assert_inertia();
    assert_eq!(dev_index.page().props["canLink"], true);
    assert_eq!(dev_index.page().props["canComment"], true);
    assert_eq!(dev_index.page().props["canWork"], true);

    let viewer_index = app.get(&issues_url).acting_as(&f.viewer).await.assert_inertia();
    assert_eq!(viewer_index.page().props["canLink"], false);
    assert_eq!(viewer_index.page().props["canWork"], false);

    let td = app
        .get(format!("{issues_url}/table-data"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    let rows = td["rows"].as_array().unwrap();
    let alpha_row = rows.iter().find(|r| r["id"] == alpha_id).unwrap();
    let beta_row = rows.iter().find(|r| r["id"] == beta_id).unwrap();
    assert_eq!(alpha_row["is_watching"], true);
    assert_eq!(alpha_row["has_voted"], false);
    assert!(!alpha_row["rank"].as_str().unwrap().is_empty());
    assert_eq!(beta_row["is_watching"], false);
    assert_eq!(beta_row["has_voted"], true);
    assert!(!beta_row["rank"].as_str().unwrap().is_empty());

    // 5. AI rewrite validation, project authorization, disabled 503, and issue show props
    assert_eq!(show_page.page().props["aiEnabled"], false);
    assert_eq!(show_page.page().props["issue"]["is_flagged"], false);
    assert_eq!(show_page.page().props["permissions"]["canCreate"], true);

    app.post("/docs/ai/rewrite")
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({ "text": "   ", "action": "improve_formatting", "project_id": f.project.id }))
        .await
        .assert_unprocessable();
    app.post("/docs/ai/rewrite")
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({ "text": "Hello", "action": "bogus", "project_id": f.project.id }))
        .await
        .assert_unprocessable();
    app.post("/docs/ai/rewrite")
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({ "text": "Hello", "action": "change_tone", "tone": "sarcastic", "project_id": f.project.id }))
        .await
        .assert_unprocessable();
    app.post("/docs/ai/rewrite")
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({ "text": "Hello", "action": "translate", "language": "klingon", "project_id": f.project.id }))
        .await
        .assert_unprocessable();
    app.post("/docs/ai/rewrite")
        .acting_as(&f.stranger)
        .header("Accept", "application/json")
        .json(json!({ "text": "Hello", "action": "fix_spelling", "project_id": f.project.id }))
        .await
        .assert_not_found();
    app.post("/docs/ai/rewrite")
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({ "text": "Hello world", "action": "improve_formatting", "project_id": f.project.id }))
        .await
        .assert_status(503);

    // 6. Export Excel CSV (UTF-8 BOM), column selection/dedup/fallback, statusCategory != "Done", and flag toggle
    app.post(&issues_url)
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .json(json!({
            "issue_type_id": f.task_type.id,
            "summary": "Kiểm thử xuất Excel",
            "start_date": "2026-12-20",
        }))
        .await
        .assert_created();

    let pid = f.project.id;
    let excel_res = app
        .get(format!("/issues/export?cql=project%20%3D%20{pid}&format=excel_csv"))
        .acting_as(&f.dev)
        .await;
    excel_res.assert_ok();
    let excel_text = excel_res.text();
    assert!(
        excel_text.as_bytes().starts_with(b"\xEF\xBB\xBF"),
        "excel_csv must begin with UTF-8 BOM"
    );
    assert!(excel_text.contains("Kiểm thử xuất Excel"));
    let excel_header = excel_text.trim_start_matches('\u{FEFF}').lines().next().unwrap_or("");
    assert!(
        excel_header.starts_with("Key,Project,Issue Type,Summary,Status,"),
        "unexpected excel_csv header: {excel_header}"
    );

    let plain_res = app
        .get(format!("/issues/export?cql=project%20%3D%20{pid}&format=csv"))
        .acting_as(&f.dev)
        .await;
    plain_res.assert_ok();
    let plain_csv = plain_res.text();
    assert!(
        !plain_csv.as_bytes().starts_with(b"\xEF\xBB\xBF"),
        "plain csv must not include UTF-8 BOM"
    );

    let filtered_res = app
        .get(format!(
            "/issues/export?cql=project%20%3D%20{pid}&format=excel_csv&columns=key,summary,status_id,status,start_date,unknown_col,summary"
        ))
        .acting_as(&f.dev)
        .await;
    filtered_res.assert_ok();
    let filtered_cols = filtered_res.text();
    assert!(filtered_cols.as_bytes().starts_with(b"\xEF\xBB\xBF"));
    let filtered_header = filtered_cols
        .trim_start_matches('\u{FEFF}')
        .lines()
        .next()
        .unwrap_or("");
    assert_eq!(filtered_header, "Key,Summary,Status,Start Date");
    assert!(filtered_cols.contains("2026-12-20"));

    let fallback_res = app
        .get(format!(
            "/issues/export?cql=project%20%3D%20{pid}&format=csv&columns=bogus_only"
        ))
        .acting_as(&f.dev)
        .await;
    fallback_res.assert_ok();
    let fallback_cols = fallback_res.text();
    let fallback_header = fallback_cols.lines().next().unwrap_or("");
    assert!(
        fallback_header.starts_with("Key,Project,Issue Type,Summary,"),
        "unknown-only columns should fall back to default headers: {fallback_header}"
    );

    let open_json = app
        .get(format!(
            "/issues/export?cql=project%20%3D%20{pid}%20AND%20statusCategory%20!%3D%20%22Done%22&format=json"
        ))
        .acting_as(&f.dev)
        .await
        .assert_ok()
        .json();
    let open_ids: Vec<u64> = open_json
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["id"].as_u64())
        .collect();
    assert!(!open_ids.contains(&alpha_id), "done issue alpha must be excluded");
    assert!(open_ids.contains(&beta_id), "open issue beta must be included");

    app.post(format!("/issues/{beta_id}/flag"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_ok();
    assert!(Issue::find_or_fail(beta_id).await?.is_flagged);
    app.delete(format!("/issues/{beta_id}/flag"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_ok();
    assert!(!Issue::find_or_fail(beta_id).await?.is_flagged);

    Ok(())
}
