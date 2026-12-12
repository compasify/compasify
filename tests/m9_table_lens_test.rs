use std::collections::HashSet;

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    CustomField, CustomFieldContext, CustomFieldType, Issue, IssueCustomFieldValue, IssueSecurityLevel,
    IssueSecurityLevelMember, IssueSecurityScheme, IssueType, OrgRole, Organization, OrganizationMember, Priority,
    Project, ProjectRole, ProjectRoleAssignment, SecurityMemberType, Sprint, SprintState, Status, StatusCategory,
    SubjectType, TableView, Team, User, Workflow, WorkflowTransition,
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
        .get(format!("/projects/{}/issues/table-data?offset=2000&limit=15000", f.project.id))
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
        .get(format!("/projects/{}/issues/table-data?offset=0&limit=15000", f.project.id))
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
        .get(format!("/projects/{}/issues/table-data?q=Latency%20Spike", f.project.id))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(filtered["total"], 25);
    assert_eq!(filtered["rows"].as_array().unwrap().len(), 25);

    // Ensure unique IDs across chunks (no off-by-one overlap/gap)
    let p1 = app
        .get(format!("/projects/{}/issues/table-data?offset=0&limit=5000", f.project.id))
        .acting_as(&f.dev)
        .await
        .assert_ok()
        .json();
    let p2 = app
        .get(format!("/projects/{}/issues/table-data?offset=5000&limit=6000", f.project.id))
        .acting_as(&f.dev)
        .await
        .assert_ok()
        .json();
    let mut ids = HashSet::new();
    for r in p1["rows"].as_array().unwrap().iter().chain(p2["rows"].as_array().unwrap()) {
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
    app.patch(format!("/projects/{}/table-views/{}", f.other_project.id, shared_view_id))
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
        .find(|t| t.to_status_id == f.done_status.id && (t.from_status_id.is_none() || t.from_status_id == Some(saved.status_id)))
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
