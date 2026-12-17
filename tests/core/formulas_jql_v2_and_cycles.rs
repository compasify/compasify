use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{Issue, IssueType, Project, Sprint, SprintState, Status, StatusCategory, User, Version};
use app::services::jql_executor::JqlExecutor;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

async fn setup_scrum_project(app: &Application) -> laravel::Result<(User, Project, u64)> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Formulas JQL Cycles Org", None).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key": "LAB", "name": "Velocity Lab", "template": "scrum"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("LAB"))
        .await?
        .unwrap();
    Ok((owner, project, org.id))
}

#[laravel::test(app = app::testing::create)]
async fn server_formula_and_rollup_custom_fields_materialize_and_query_via_jql(
    app: Application,
) -> laravel::Result<()> {
    let (owner, project, org_id) = setup_scrum_project(&app).await?;
    let epic_type = IssueType::first_where(IssueType::organization_id.eq(org_id) & IssueType::slug.eq("epic"))
        .await?
        .unwrap();
    let story_type = IssueType::first_where(IssueType::organization_id.eq(org_id) & IssueType::slug.eq("story"))
        .await?
        .unwrap();

    // 1. Create a Formula custom field (weighted_score = story_points * 10 + 5)
    let formula_cf: serde_json::Value = app
        .post("/admin/custom-fields")
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "name": "Weighted Score",
            "field_key": "weighted_score",
            "field_type": "formula",
            "formula_config": { "expression": "story_points * 10 + 5" }
        }))
        .await
        .assert_created()
        .json();
    let formula_cf_id = formula_cf["id"].as_u64().unwrap();
    assert_eq!(formula_cf["is_computed"], true);

    // 2. Create a Rollup custom field (child_points_sum = sum of children story_points)
    let rollup_cf: serde_json::Value = app
        .post("/admin/custom-fields")
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "name": "Child Points Sum",
            "field_key": "child_points_sum",
            "field_type": "rollup",
            "formula_config": {
                "relation": "children",
                "source_field": "story_points",
                "aggregation": "sum"
            }
        }))
        .await
        .assert_created()
        .json();
    let rollup_cf_id = rollup_cf["id"].as_u64().unwrap();

    // 3. Create Epic + two child Stories with story_points 3 and 8
    let epic_res: serde_json::Value = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "issue_type_id": epic_type.id,
            "summary": "Platform Overhaul",
            "story_points": 2.0
        }))
        .await
        .assert_created()
        .json();
    let epic_id = epic_res["id"].as_u64().unwrap();

    for (summary, pts) in [("Story A", 3.0), ("Story B", 8.0)] {
        app.post(format!("/projects/{}/issues", project.id))
            .acting_as(&owner)
            .header("accept", "application/json")
            .json(json!({
                "issue_type_id": story_type.id,
                "summary": summary,
                "parent_id": epic_id,
                "story_points": pts
            }))
            .await
            .assert_created();
    }

    // 4. Verify materialized formula & rollup values on issues
    let refreshed_epic = Issue::find_or_fail(epic_id).await?;
    assert_eq!(
        refreshed_epic.custom_fields[format!("cf_{formula_cf_id}")].as_f64(),
        Some(25.0)
    );
    assert_eq!(
        refreshed_epic.custom_fields[format!("cf_{rollup_cf_id}")].as_f64(),
        Some(11.0)
    );

    // 5. Query and sort via JQL on computed Formula field (Story B = 85, Story A = 35, Epic = 25)
    let jql = format!("cf[{formula_cf_id}] >= 30 ORDER BY cf[{formula_cf_id}] DESC");
    let page = JqlExecutor::search_paginated(&owner, org_id, &jql, 1, 20)
        .await
        .unwrap();
    let keys: Vec<String> = page.items().iter().map(|i| i.key.clone()).collect();
    assert_eq!(keys, vec!["LAB-3", "LAB-2"]);

    // 6. On-demand project recalculation endpoint works
    let recalc: serde_json::Value = app
        .post(format!("/projects/{}/custom-fields/recalculate", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(recalc["recalculated_issues"], 3);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn jql_v2_custom_field_history_dynamic_sprint_tokens_and_graph_functions_work(
    app: Application,
) -> laravel::Result<()> {
    let (owner, project, org_id) = setup_scrum_project(&app).await?;
    let epic_type = IssueType::first_where(IssueType::organization_id.eq(org_id) & IssueType::slug.eq("epic"))
        .await?
        .unwrap();
    let story_type = IssueType::first_where(IssueType::organization_id.eq(org_id) & IssueType::slug.eq("story"))
        .await?
        .unwrap();
    let subtask_type = IssueType::first_where(IssueType::organization_id.eq(org_id) & IssueType::slug.eq("sub-task"))
        .await?
        .unwrap();

    // Create a SingleSelect custom field "Risk Level"
    let cf: serde_json::Value = app
        .post("/admin/custom-fields")
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "name": "Risk Level",
            "field_key": "risk_level",
            "field_type": "single_select",
            "options": ["Low", "Medium", "High"]
        }))
        .await
        .assert_created()
        .json();
    let risk_cf_id = cf["id"].as_u64().unwrap();

    // Create sprints: Closed (previous), Active (current), Future (next)
    let now = laravel::now();
    let prev_sp = create!(Sprint {
        project_id: project.id,
        name: "Cycle 1",
        state: SprintState::Closed,
        position: 1,
        closed_at: Some(now.clone()),
    })
    .await?;
    let curr_sp = create!(Sprint {
        project_id: project.id,
        name: "Cycle 2",
        state: SprintState::Active,
        position: 2,
        started_at: Some(now.clone()),
    })
    .await?;
    let next_sp = create!(Sprint {
        project_id: project.id,
        name: "Cycle 3",
        state: SprintState::Future,
        position: 3,
    })
    .await?;

    // Create Epic -> Story -> Subtask hierarchy
    let epic_id = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "issue_type_id": epic_type.id,
            "summary": "Root Epic",
            "custom_fields": { format!("cf_{risk_cf_id}"): "Low" }
        }))
        .await
        .assert_created()
        .json()["id"]
        .as_u64()
        .unwrap();

    // Place historical Epic in closed Cycle 1 (simulating a previously closed cycle)
    let mut epic_row = Issue::find_or_fail(epic_id).await?;
    update!(epic_row {
        sprint_id: Some(prev_sp.id),
    })
    .await?;

    let story_id = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "issue_type_id": story_type.id,
            "summary": "Mid Story",
            "parent_id": epic_id,
            "sprint_id": curr_sp.id,
            "custom_fields": { format!("cf_{risk_cf_id}"): "Low" }
        }))
        .await
        .assert_created()
        .json()["id"]
        .as_u64()
        .unwrap();

    let sub_id = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "issue_type_id": subtask_type.id,
            "summary": "Leaf Subtask",
            "parent_id": story_id,
            "sprint_id": next_sp.id
        }))
        .await
        .assert_created()
        .json()["id"]
        .as_u64()
        .unwrap();

    // Update Story Risk Level: Low -> High (records per-CF IssueActivity row)
    app.patch(format!("/issues/{story_id}"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "custom_fields": { format!("cf_{risk_cf_id}"): "High" }
        }))
        .await
        .assert_ok();

    // Link Epic -> Subtask ("relates_to")
    app.post(format!("/issues/{epic_id}/links"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "target_issue_id": sub_id,
            "link_type": "relates_to"
        }))
        .await
        .assert_created();

    // 1. Custom field WAS & CHANGED history queries
    let q_was = format!(r#"cf[{risk_cf_id}] WAS "Low""#);
    let was_res = JqlExecutor::search_paginated(&owner, org_id, &q_was, 1, 20)
        .await
        .unwrap();
    assert_eq!(was_res.total(), 2); // Both LAB-1 and LAB-2 were Low

    let q_changed = format!(r#"cf[{risk_cf_id}] CHANGED FROM "Low" TO "High" BY currentUser()"#);
    let chg_res = JqlExecutor::search_paginated(&owner, org_id, &q_changed, 1, 20)
        .await
        .unwrap();
    assert_eq!(chg_res.items().len(), 1);
    assert_eq!(chg_res.items()[0].id, story_id);

    // 2. Dynamic sprint tokens (@current, @next, @previous)
    let cur_res = JqlExecutor::search_paginated(&owner, org_id, "sprint = @current", 1, 20)
        .await
        .unwrap();
    assert_eq!(cur_res.items().len(), 1);
    assert_eq!(cur_res.items()[0].id, story_id);

    let next_res = JqlExecutor::search_paginated(&owner, org_id, "sprint = @next", 1, 20)
        .await
        .unwrap();
    assert_eq!(next_res.items().len(), 1);
    assert_eq!(next_res.items()[0].id, sub_id);

    let prev_res = JqlExecutor::search_paginated(&owner, org_id, "sprint = @previous", 1, 20)
        .await
        .unwrap();
    assert_eq!(prev_res.items().len(), 1);
    assert_eq!(prev_res.items()[0].id, epic_id);

    // 3. Graph functions: childIssuesOf("LAB-1") returns BOTH Story and nested Subtask!
    let child_res = JqlExecutor::search_paginated(&owner, org_id, r#"issue IN childIssuesOf("LAB-1")"#, 1, 20)
        .await
        .unwrap();
    let child_ids: Vec<u64> = child_res.items().iter().map(|i| i.id).collect();
    assert!(child_ids.contains(&story_id));
    assert!(child_ids.contains(&sub_id));

    // linkedIssues("LAB-1") and linkedIssues("LAB-1", "relates_to") return LAB-3
    let linked_res = JqlExecutor::search_paginated(&owner, org_id, r#"issue IN linkedIssues("LAB-1")"#, 1, 20)
        .await
        .unwrap();
    assert_eq!(linked_res.items().len(), 1);
    assert_eq!(linked_res.items()[0].id, sub_id);

    let typed_linked_res =
        JqlExecutor::search_paginated(&owner, org_id, r#"issue IN linkedIssues("LAB-1", "relates_to")"#, 1, 20)
            .await
            .unwrap();
    assert_eq!(typed_linked_res.items().len(), 1);
    assert_eq!(typed_linked_res.items()[0].id, sub_id);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn automated_cycle_cadences_rollover_and_burnup_release_epic_reports_work(
    app: Application,
) -> laravel::Result<()> {
    let (owner, project, org_id) = setup_scrum_project(&app).await?;
    let epic_type = IssueType::first_where(IssueType::organization_id.eq(org_id) & IssueType::slug.eq("epic"))
        .await?
        .unwrap();
    let story_type = IssueType::first_where(IssueType::organization_id.eq(org_id) & IssueType::slug.eq("story"))
        .await?
        .unwrap();
    let done_status =
        Status::first_where(Status::organization_id.eq(org_id) & Status::category.eq(StatusCategory::Done))
            .await?
            .unwrap();

    // 1. Configure Automated Cycle Cadence: 14-day work cycle + 2-day cooldown + 2 upcoming + auto_rollover
    let setup_res: serde_json::Value = app
        .put(format!("/projects/{}/cycle-cadence", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "enabled": true,
            "duration_days": 14,
            "cooldown_days": 2,
            "upcoming_count": 2,
            "auto_rollover": true,
            "name_prefix": "Cycle"
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(setup_res["cycles_created"], 2);

    // 2. Create an already-expired Active sprint with 1 Done issue and 1 Incomplete issue
    let past_start: laravel::time::Timestamp = laravel::now().checked_sub(15.days()).unwrap().into();
    let past_end: laravel::time::Timestamp = laravel::now().checked_sub(1.days()).unwrap().into();
    let expired_sprint = create!(Sprint {
        project_id: project.id,
        name: "Cycle 0",
        state: SprintState::Active,
        position: 0,
        start_date: Some(past_start),
        end_date: Some(past_end),
        started_at: Some(past_start),
    })
    .await?;

    let release = create!(Version {
        project_id: project.id,
        name: "v2.0",
    })
    .await?;

    let epic_id = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "issue_type_id": epic_type.id,
            "summary": "Release v2 Epic"
        }))
        .await
        .assert_created()
        .json()["id"]
        .as_u64()
        .unwrap();

    let done_issue_id = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "issue_type_id": story_type.id,
            "summary": "Finished Story",
            "parent_id": epic_id,
            "sprint_id": expired_sprint.id,
            "fix_version_ids": [release.id],
            "story_points": 5.0
        }))
        .await
        .assert_created()
        .json()["id"]
        .as_u64()
        .unwrap();

    let mut done_iss = Issue::find_or_fail(done_issue_id).await?;
    update!(done_iss {
        status_id: done_status.id,
        resolved_at: Some(laravel::now()),
    })
    .await?;

    let incomplete_id = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "issue_type_id": story_type.id,
            "summary": "Incomplete Story",
            "parent_id": epic_id,
            "sprint_id": expired_sprint.id,
            "fix_version_ids": [release.id],
            "story_points": 8.0
        }))
        .await
        .assert_created()
        .json()["id"]
        .as_u64()
        .unwrap();

    // 3. Trigger automated cadence tick: closes Cycle 0, rolls over Incomplete Story to next work cycle!
    let tick: serde_json::Value = app
        .post(format!("/projects/{}/cycle-cadence/tick", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(tick["cycles_closed"], 1);
    assert_eq!(tick["issues_rolled_over"], 1);

    let closed = Sprint::find_or_fail(expired_sprint.id).await?;
    assert_eq!(closed.state, SprintState::Closed);
    let rolled = Issue::find_or_fail(incomplete_id).await?;
    assert_ne!(rolled.sprint_id, Some(expired_sprint.id));
    assert!(rolled.sprint_id.is_some());

    // 4. Verify Burnup, Release Burndown, and Epic Burndown JSON reports
    let burnup: serde_json::Value = app
        .get(format!(
            "/projects/{}/reports/burnup?sprint_id={}",
            project.id, expired_sprint.id
        ))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(burnup["series"].as_array().is_some_and(|s| !s.is_empty()));

    let rel_bd: serde_json::Value = app
        .get(format!(
            "/projects/{}/reports/release-burndown?version_id={}",
            project.id, release.id
        ))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(rel_bd["target_kind"], "release");
    assert_eq!(rel_bd["total_scope"], 13.0);
    assert_eq!(rel_bd["completed_scope"], 5.0);
    assert_eq!(rel_bd["remaining_scope"], 8.0);

    let epic_bd: serde_json::Value = app
        .get(format!(
            "/projects/{}/reports/epic-burndown?epic_id={}",
            project.id, epic_id
        ))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(epic_bd["target_kind"], "epic");
    assert_eq!(epic_bd["total_scope"], 13.0);

    Ok(())
}
