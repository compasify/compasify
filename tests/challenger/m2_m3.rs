use std::collections::HashSet;

use app::actions::issues::create::{CreateIssueParams, create_issue_with_options};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    CustomField, CustomFieldType, Dashboard, DashboardGadget, DashboardLayout, DashboardShareScope, GadgetType,
    GranteeType, Group, GroupMember, Issue, IssueSecurityLevel, IssueSecurityLevelMember, IssueSecurityScheme,
    IssueType, OrgRole, OrganizationMember, PermissionScheme, PermissionSchemeGrant, PersonalApiToken, Project,
    ProjectPermission, ProjectRole, ProjectRoleAssignment, Resolution, SecurityMemberType, Sprint, SprintState, Status,
    SubjectType, User, WorkflowSchemeEntry,
};
use app::support::lexorank;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Map, json};
use sha2::{Digest, Sha256};

async fn create_api_token(user: &User, raw: &str) -> laravel::Result<String> {
    create!(PersonalApiToken {
        user_id: user.id,
        name: "Challenger Token",
        token_prefix: &raw.chars().take(12).collect::<String>(),
        token_hash: &hex::encode(Sha256::digest(raw.as_bytes())),
        scopes: laravel::db::Json(vec!["read".to_owned(), "write".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    Ok(format!("Bearer {raw}"))
}

fn url_enc(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 3);
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

async fn setup_strict_workflow_fixture(
    app: &Application,
) -> laravel::Result<(User, User, Project, Issue, Status, Status, Status, Resolution)> {
    let owner = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Strict WF Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: dev.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "WFB", "name": "WF Bypass Probe", "template": "scrum" }))
        .await
        .assert_redirect();
    let mut project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("WFB"))
        .await?
        .unwrap();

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

    let todo = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("to-do"))
        .await?
        .unwrap();
    let in_prog = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("in-progress"))
        .await?
        .unwrap();
    let done = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("done"))
        .await?
        .unwrap();
    let done_res = Resolution::first_where(Resolution::organization_id.eq(org.id) & Resolution::slug.eq("done"))
        .await?
        .unwrap();
    let story_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("story"))
        .await?
        .unwrap();

    // Strict workflow:
    // - To Do -> In Progress: condition `only_assignee` (dev is NOT assignee)
    // - In Progress -> Done: validator `required_comment` + transition field `resolution_id`
    // - NO direct transition from To Do -> Done
    let wf_res = app
        .post("/organizations/workflows")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Strict Gate Workflow",
            "statuses": [
                { "status_id": todo.id, "pos_x": 0, "pos_y": 0, "is_initial": true },
                { "status_id": in_prog.id, "pos_x": 200, "pos_y": 0, "is_initial": false },
                { "status_id": done.id, "pos_x": 400, "pos_y": 0, "is_initial": false }
            ],
            "transitions": [
                {
                    "name": "Start Work",
                    "from_status_id": todo.id,
                    "to_status_id": in_prog.id,
                    "conditions": [{ "type": "only_assignee" }],
                    "validators": [],
                    "transition_fields": [],
                    "post_functions": []
                },
                {
                    "name": "Complete Work",
                    "from_status_id": in_prog.id,
                    "to_status_id": done.id,
                    "conditions": [],
                    "validators": [{ "type": "required_comment" }],
                    "transition_fields": [{ "field": "resolution_id", "required": true }],
                    "post_functions": []
                }
            ]
        }))
        .await
        .assert_created()
        .json();
    let wf_id = wf_res["id"].as_u64().unwrap();

    let scheme_res = app
        .post("/organizations/workflow-schemes")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Strict Gate Scheme",
            "entries": [{ "issue_type_id": null, "workflow_id": wf_id }]
        }))
        .await
        .assert_created()
        .json();
    let scheme_id = scheme_res["id"].as_u64().unwrap();

    update!(project {
        workflow_scheme_id: Some(scheme_id)
    })
    .await?;

    assert!(
        WorkflowSchemeEntry::query()
            .filter(WorkflowSchemeEntry::workflow_scheme_id.eq(scheme_id))
            .exists()
            .await?
    );

    let issue = create_issue_with_options(
        CreateIssueParams {
            project: project.clone(),
            reporter: owner.clone(),
            issue_type_id: story_type.id,
            status_id: Some(todo.id),
            priority_id: None,
            summary: "Strict workflow guarded issue".to_owned(),
            description_json: None,
            assignee_id: Some(owner.id),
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
        Map::new(),
        None,
    )
    .await?;

    Ok((owner, dev, project, issue, todo, in_prog, done, done_res))
}

#[laravel::test(app = app::testing::create)]
async fn probe_1a_patch_issues_id_must_not_bypass_workflow(app: Application) -> laravel::Result<()> {
    let (_owner, dev, _project, issue, todo, in_prog, done, _res) = setup_strict_workflow_fixture(&app).await?;

    let resp_jump = app
        .patch(format!("/issues/{}", issue.id))
        .acting_as(&dev)
        .header("Accept", "application/json")
        .json(json!({ "status_id": done.id }))
        .await;
    let status_jump = resp_jump.status();
    let after_jump = Issue::find_or_fail(issue.id).await?;
    assert_eq!(
        after_jump.status_id, todo.id,
        "WORKFLOW BYPASS via PATCH /issues/{{id}}: jumped from To Do ({}) directly to Done ({}) with no valid transition! HTTP status={}",
        todo.id, after_jump.status_id, status_jump
    );

    let resp_cond = app
        .patch(format!("/issues/{}", issue.id))
        .acting_as(&dev)
        .header("Accept", "application/json")
        .json(json!({ "status_id": in_prog.id }))
        .await;
    let status_cond = resp_cond.status();
    let after_cond = Issue::find_or_fail(issue.id).await?;
    assert_eq!(
        after_cond.status_id, todo.id,
        "WORKFLOW BYPASS via PATCH /issues/{{id}}: bypassed `only_assignee` condition to status {}! HTTP status={}",
        after_cond.status_id, status_cond
    );

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_1b_patch_api_v1_issues_key_must_not_bypass_workflow(app: Application) -> laravel::Result<()> {
    let (_owner, dev, _project, issue, todo, in_prog, done, _res) = setup_strict_workflow_fixture(&app).await?;
    let dev_auth = create_api_token(&dev, "jc_challenger_dev_token_123").await?;

    let resp_jump = app
        .patch(format!("/api/v1/issues/{}", issue.key))
        .header("Authorization", &dev_auth)
        .json(json!({ "status_id": done.id }))
        .await;
    let status_jump = resp_jump.status();
    let after_jump = Issue::find_or_fail(issue.id).await?;
    assert_eq!(
        after_jump.status_id, todo.id,
        "WORKFLOW BYPASS via PATCH /api/v1/issues/{{key}}: jumped from To Do ({}) directly to Done ({}) with no valid transition! HTTP status={}",
        todo.id, after_jump.status_id, status_jump
    );

    let resp_cond = app
        .patch(format!("/api/v1/issues/{}", issue.key))
        .header("Authorization", &dev_auth)
        .json(json!({ "status_id": in_prog.id }))
        .await;
    let status_cond = resp_cond.status();
    let after_cond = Issue::find_or_fail(issue.id).await?;
    assert_eq!(
        after_cond.status_id, todo.id,
        "WORKFLOW BYPASS via PATCH /api/v1/issues/{{key}}: bypassed `only_assignee` condition to status {}! HTTP status={}",
        after_cond.status_id, status_cond
    );

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_1c_bulk_ops_and_rank_enforce_workflow(app: Application) -> laravel::Result<()> {
    let (owner, dev, _project, issue, todo, in_prog, done, _res) = setup_strict_workflow_fixture(&app).await?;

    // 1) Bulk edit attempting to pass `status_id` must not mutate status
    app.post("/issues/bulk")
        .acting_as(&dev)
        .header("Accept", "application/json")
        .json(json!({
            "operation": "edit",
            "issue_ids": [issue.id],
            "edit": { "status_id": done.id, "story_points": 3.0 }
        }))
        .await
        .assert_ok();
    let refreshed = Issue::find_or_fail(issue.id).await?;
    assert_eq!(refreshed.status_id, todo.id, "Bulk edit must not change status_id");

    // 2) Bulk transition with failing `only_assignee` condition must fail
    let bulk_tr_cond: serde_json::Value = app
        .post("/issues/bulk")
        .acting_as(&dev)
        .header("Accept", "application/json")
        .json(json!({
            "operation": "transition",
            "issue_ids": [issue.id],
            "transition": { "to_status_id": in_prog.id }
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(bulk_tr_cond["succeeded_ids"].as_array().unwrap().len(), 0);
    assert_eq!(bulk_tr_cond["failed"].as_array().unwrap().len(), 1);
    assert_eq!(Issue::find_or_fail(issue.id).await?.status_id, todo.id);

    // 3) Owner executes valid To Do -> In Progress, then tries In Progress -> Done without comment/screen
    app.post(format!("/issues/{}/transitions", issue.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "to_status_id": in_prog.id }))
        .await
        .assert_ok();
    assert_eq!(Issue::find_or_fail(issue.id).await?.status_id, in_prog.id);

    let bulk_tr_val: serde_json::Value = app
        .post("/issues/bulk")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "operation": "transition",
            "issue_ids": [issue.id],
            "transition": { "to_status_id": done.id }
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(bulk_tr_val["succeeded_ids"].as_array().unwrap().len(), 0);
    assert_eq!(bulk_tr_val["failed"].as_array().unwrap().len(), 1);
    assert_eq!(Issue::find_or_fail(issue.id).await?.status_id, in_prog.id);

    // 4) Rank endpoint with target_status_id also goes through WorkflowEngine (missing comment+resolution -> 422)
    app.patch(format!("/issues/{}/rank", issue.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "target_status_id": done.id }))
        .await
        .assert_status(422);
    assert_eq!(Issue::find_or_fail(issue.id).await?.status_id, in_prog.id);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_2_lexorank_200_plus_sequential_midpoint_splits_at_same_boundary(
    app: Application,
) -> laravel::Result<()> {
    // Part A: Pure lexorank::between 200 sequential splits squeezing same upper boundary
    let mut low = lexorank::INITIAL_RANK.to_owned();
    let high = lexorank::after(&low);
    assert!(low < high);
    for step in 0..200 {
        let mid = lexorank::between(Some(&low), Some(&high));
        assert!(low < mid, "step {step}: expected {low} < {mid}");
        assert!(mid < high, "step {step}: expected {mid} < {high}");
        assert!(!mid.ends_with("a:"), "step {step}: rank must not end with 'a': {mid}");
        low = mid;
    }

    // Pure lexorank::between 200 sequential splits squeezing same lower boundary
    let low_fixed = lexorank::INITIAL_RANK.to_owned();
    let mut high_moving = lexorank::after(&low_fixed);
    for step in 0..200 {
        let mid = lexorank::between(Some(&low_fixed), Some(&high_moving));
        assert!(low_fixed < mid, "lower-bound step {step}: expected {low_fixed} < {mid}");
        assert!(
            mid < high_moving,
            "lower-bound step {step}: expected {mid} < {high_moving}"
        );
        assert!(
            !mid.ends_with("a:"),
            "lower-bound step {step}: rank must not end with 'a': {mid}"
        );
        high_moving = mid;
    }

    // Part B: End-to-end DB + /issues/{id}/rank 260 sequential midpoint splits at the same boundary
    // (260 > ~236 steps needed to cross MAX_RANK_BODY_LEN=64 and trigger automatic project rebalance)
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "LexoRank Stress Org", None).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "LEX", "name": "LexoRank Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("LEX"))
        .await?
        .unwrap();
    let story_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("story"))
        .await?
        .unwrap();

    let mut ids = Vec::new();
    for idx in 1..=3 {
        let iss = create_issue_with_options(
            CreateIssueParams {
                project: project.clone(),
                reporter: owner.clone(),
                issue_type_id: story_type.id,
                status_id: None,
                priority_id: None,
                summary: format!("Lexo Issue {idx}"),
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
            Map::new(),
            None,
        )
        .await?;
        ids.push(iss.id);
    }

    let anchor_id = ids[0];
    let mut right_id = ids[1];
    let mut mover_id = ids[2];
    let mut rebalance_count = 0usize;

    for step in 0..260 {
        let prev_before = Issue::find_or_fail(anchor_id).await?.rank;
        let next_before = Issue::find_or_fail(right_id).await?.rank;

        let res: serde_json::Value = app
            .patch(format!("/issues/{mover_id}/rank"))
            .acting_as(&owner)
            .header("Accept", "application/json")
            .json(json!({
                "prev_issue_id": anchor_id,
                "next_issue_id": right_id,
            }))
            .await
            .assert_ok()
            .json();

        let moved_rank = res["rank"].as_str().unwrap().to_owned();
        let anchor_after = Issue::find_or_fail(anchor_id).await?.rank;
        let right_after = Issue::find_or_fail(right_id).await?.rank;

        if anchor_after != prev_before || right_after != next_before {
            rebalance_count += 1;
        }
        assert!(
            anchor_after < moved_rank && moved_rank < right_after,
            "step {step}: strict ordering violated: anchor={anchor_after}, moved={moved_rank}, right={right_after}"
        );
        assert!(
            moved_rank.len() <= lexorank::MAX_RANK_BODY_LEN + 4,
            "step {step}: rank length exceeded bound: len={} ({moved_rank})",
            moved_rank.len()
        );

        std::mem::swap(&mut right_id, &mut mover_id);
    }

    assert!(
        rebalance_count >= 1,
        "Expected at least one automatic rebalance during 260 midpoint splits at the same boundary"
    );

    let final_issues = Issue::query()
        .filter(Issue::project_id.eq(project.id))
        .order_by(Issue::rank.asc())
        .get()
        .await?;
    assert_eq!(final_issues.len(), 3);
    assert!(final_issues[0].rank < final_issues[1].rank);
    assert!(final_issues[1].rank < final_issues[2].rank);
    for iss in &final_issues {
        assert!(!lexorank::needs_rebalance(&iss.rank));
    }

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_3a_cql_adversarial_and_differential_probes(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let alice = User::factory().create().await?;
    let bob = User::factory().create().await?;
    let charlie = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "CQL Adversarial Org", None).await?;
    for u in [&alice, &bob, &charlie] {
        create!(OrganizationMember {
            organization_id: org.id,
            user_id: u.id,
            role: OrgRole::Member,
            joined_at: laravel::now(),
        })
        .await?;
    }

    let grp_a = create!(Group {
        organization_id: org.id,
        name: "group-alpha",
        slug: "group-alpha",
        is_system: false,
    })
    .await?;
    let grp_b = create!(Group {
        organization_id: org.id,
        name: "group-beta",
        slug: "group-beta",
        is_system: false,
    })
    .await?;
    let _grp_empty = create!(Group {
        organization_id: org.id,
        name: "group-empty",
        slug: "group-empty",
        is_system: false,
    })
    .await?;
    create!(GroupMember {
        group_id: grp_a.id,
        user_id: alice.id,
        created_at: laravel::now(),
    })
    .await?;
    create!(GroupMember {
        group_id: grp_b.id,
        user_id: bob.id,
        created_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "ADV", "name": "Adversarial CQL", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("ADV"))
        .await?
        .unwrap();

    let story_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("story"))
        .await?
        .unwrap();
    let todo = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("to-do"))
        .await?
        .unwrap();
    let in_prog = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("in-progress"))
        .await?
        .unwrap();

    let num_cf = create!(CustomField {
        organization_id: org.id,
        name: "Score",
        field_key: "score",
        field_type: CustomFieldType::Number,
        options: json!([]),
    })
    .await?;

    let mk_issue = |summary: &str, assignee: Option<u64>, cfs: Map<String, serde_json::Value>| {
        let project = project.clone();
        let owner = owner.clone();
        let summary = summary.to_owned();
        async move {
            create_issue_with_options(
                CreateIssueParams {
                    project,
                    reporter: owner,
                    issue_type_id: story_type.id,
                    status_id: Some(todo.id),
                    priority_id: None,
                    summary,
                    description_json: None,
                    assignee_id: assignee,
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
                cfs,
                None,
            )
            .await
        }
    };

    let mut cf1 = Map::new();
    cf1.insert(format!("cf_{}", num_cf.id), json!(10));
    let i_pct = mk_issue("100% pass rate", Some(alice.id), cf1).await?;

    let mut cf2 = Map::new();
    cf2.insert(format!("cf_{}", num_cf.id), json!(20));
    let i_non_pct = mk_issue("100x pass rate", Some(bob.id), cf2).await?;

    let i_under = mk_issue("foo_bar baz", Some(charlie.id), Map::new()).await?;
    let _i_non_under = mk_issue("fooxbar baz", None, Map::new()).await?;
    let i_slash = mk_issue(r"path\to\file", None, Map::new()).await?;

    // Transition ONLY i_non_pct from To Do -> In Progress
    app.post(format!("/issues/{}/transitions", i_non_pct.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "to_status_id": in_prog.id }))
        .await
        .assert_ok();

    let run_cql = |cql: &str| {
        let app = &app;
        let owner = &owner;
        let url = format!("/issues?cql={}&per_page=100", url_enc(cql));
        async move {
            let res = app.get(url).acting_as(owner).header("Accept", "application/json").await;
            let status = res.status();
            let body = res.json();
            (status, body)
        }
    };

    // 1) Deeply nested parentheses (60 and 150 levels) and NOT chains (even vs odd)
    let deep_even = format!(
        "{} {}key = \"{}\"{}",
        "NOT ".repeat(16),
        "(".repeat(60),
        i_pct.key,
        ")".repeat(60)
    );
    let (st_even, body_even) = run_cql(&deep_even).await;
    assert_eq!(st_even, 200, "deep even NOT + 60 parens failed: {body_even}");
    let items_even = body_even["results"]["data"].as_array().unwrap();
    assert_eq!(items_even.len(), 1);
    assert_eq!(items_even[0]["id"], i_pct.id);

    let deep_odd = format!(
        "{} {}key = \"{}\"{}",
        "NOT ".repeat(15),
        "(".repeat(60),
        i_pct.key,
        ")".repeat(60)
    );
    let (st_odd, body_odd) = run_cql(&deep_odd).await;
    assert_eq!(st_odd, 200, "deep odd NOT + 60 parens failed: {body_odd}");
    let ids_odd: HashSet<u64> = body_odd["results"]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_u64().unwrap())
        .collect();
    assert!(!ids_odd.contains(&i_pct.id));
    assert_eq!(ids_odd.len(), 4);

    // Depth > 128 must be safely rejected with 422 (never stack overflow)
    let over_depth = format!("{}key = \"{}\"{}", "(".repeat(150), i_pct.key, ")".repeat(150));
    let (st_over, body_over) = run_cql(&over_depth).await;
    assert_eq!(st_over, 422, "depth > 128 should fail cleanly with 422: {body_over}");

    // 2) ILIKE wildcard injection (%, _, \)
    let (_, pct_res) = run_cql(r#"project = ADV AND summary ~ "%""#).await;
    let pct_ids: Vec<u64> = pct_res["results"]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_u64().unwrap())
        .collect();
    assert_eq!(pct_ids, vec![i_pct.id], "summary ~ '%' must not act as wildcard");

    let (_, fts_pct_res) = run_cql(r#"project = ADV AND text ~ "%""#).await;
    let fts_pct_ids: Vec<u64> = fts_pct_res["results"]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_u64().unwrap())
        .collect();
    assert_eq!(fts_pct_ids, vec![i_pct.id], "text ~ '%' must not act as wildcard");

    let (_, under_res) = run_cql(r#"project = ADV AND summary ~ "_""#).await;
    let under_ids: Vec<u64> = under_res["results"]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_u64().unwrap())
        .collect();
    assert_eq!(under_ids, vec![i_under.id], "summary ~ '_' must not act as wildcard");

    let (_, slash_res) = run_cql(r#"project = ADV AND summary ~ "\\""#).await;
    let slash_ids: Vec<u64> = slash_res["results"]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_u64().unwrap())
        .collect();
    assert_eq!(
        slash_ids,
        vec![i_slash.id],
        "summary ~ '\\\\' must match literal backslash"
    );

    // 3) SQLi strings inside quoted literals and identifiers
    for sqli_literal in [
        r#"summary ~ "'; DROP TABLE issues; --""#,
        r#"status = "' OR '1'='1""#,
        r#"project = "ADV' UNION SELECT 1--""#,
        r#"assignee = "admin'--""#,
        r#"text ~ "\" OR 1=1--""#,
    ] {
        let (st, body) = run_cql(sqli_literal).await;
        assert_eq!(
            st, 200,
            "SQLi literal query failed unexpectedly ({sqli_literal}): {body}"
        );
        assert_eq!(body["results"]["total"], 0);
    }
    for sqli_ident in [
        r#""status'; DROP TABLE issues; --" = "To Do""#,
        r#"ORDER BY "id; DROP TABLE issues;--""#,
    ] {
        let (st, _) = run_cql(sqli_ident).await;
        assert_eq!(
            st, 422,
            "Unknown injected identifier should fail safely with 422: {sqli_ident}"
        );
    }
    assert_eq!(
        Issue::query().filter(Issue::project_id.eq(project.id)).count().await?,
        5
    );

    // 4) membersOf() with multiple groups
    let (st_multi_grp, body_multi_grp) =
        run_cql(r#"assignee IN (membersOf("group-alpha"), membersOf("group-beta"))"#).await;
    assert_eq!(st_multi_grp, 200);
    let grp_ids: HashSet<u64> = body_multi_grp["results"]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_u64().unwrap())
        .collect();
    assert_eq!(grp_ids, HashSet::from([i_pct.id, i_non_pct.id]));

    let (st_empty_union, body_empty_union) =
        run_cql(r#"assignee IN (membersOf("group-empty"), membersOf("group-alpha"))"#).await;
    assert_eq!(st_empty_union, 200);
    let empty_union_ids: HashSet<u64> = body_empty_union["results"]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_u64().unwrap())
        .collect();
    assert_eq!(empty_union_ids, HashSet::from([i_pct.id]));

    // 5) WAS / CHANGED differential on newly created vs transitioned issues
    let (_, was_todo) = run_cql(r#"project = ADV AND status WAS "To Do""#).await;
    assert_eq!(
        was_todo["results"]["total"], 5,
        "All 5 issues (4 new + 1 transitioned) were To Do"
    );

    let (_, changed_status) = run_cql(r#"project = ADV AND status CHANGED"#).await;
    let changed_ids: Vec<u64> = changed_status["results"]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_u64().unwrap())
        .collect();
    assert_eq!(
        changed_ids,
        vec![i_non_pct.id],
        "Only transitioned issue matches status CHANGED"
    );

    let (_, changed_from_to) = run_cql(r#"project = ADV AND status CHANGED FROM "To Do" TO "In Progress""#).await;
    let changed_ft_ids: Vec<u64> = changed_from_to["results"]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_u64().unwrap())
        .collect();
    assert_eq!(changed_ft_ids, vec![i_non_pct.id]);

    // 6) cf[id] numeric bounds and ordering
    let (_, cf_num_lte) = run_cql(&format!("project = ADV AND cf[{}] <= 10", num_cf.id)).await;
    let cf_num_ids: Vec<u64> = cf_num_lte["results"]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_u64().unwrap())
        .collect();
    assert_eq!(cf_num_ids, vec![i_pct.id]);

    let (_, cf_num_gt) = run_cql(&format!("project = ADV AND cf[{}] > 10", num_cf.id)).await;
    let cf_num_gt_ids: Vec<u64> = cf_num_gt["results"]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_u64().unwrap())
        .collect();
    assert_eq!(cf_num_gt_ids, vec![i_non_pct.id]);

    let (_, cf_num_order) = run_cql(&format!("project = ADV ORDER BY cf[{}] DESC", num_cf.id)).await;
    let ordered_ids: Vec<u64> = cf_num_order["results"]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_u64().unwrap())
        .collect();
    assert_eq!(ordered_ids[0], i_non_pct.id);
    assert_eq!(ordered_ids[1], i_pct.id);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_3a_cql_cf_datetime_day_bounds_differential(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "CQL CF Date Org", None).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "CFD", "name": "CF Date Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("CFD"))
        .await?
        .unwrap();
    let story_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("story"))
        .await?
        .unwrap();
    let dt_cf = create!(CustomField {
        organization_id: org.id,
        name: "Target Timestamp",
        field_key: "target_ts",
        field_type: CustomFieldType::Datetime,
        options: json!([]),
    })
    .await?;

    let mut cfs = Map::new();
    cfs.insert(format!("cf_{}", dt_cf.id), json!("2026-12-10T15:00:00Z"));
    let issue = create_issue_with_options(
        CreateIssueParams {
            project,
            reporter: owner.clone(),
            issue_type_id: story_type.id,
            status_id: None,
            priority_id: None,
            summary: "Datetime CF boundary issue".to_owned(),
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
        cfs,
        None,
    )
    .await?;

    let lte_res: serde_json::Value = app
        .get(format!(
            "/issues?cql={}",
            url_enc(&format!(r#"project = CFD AND cf[{}] <= "2026-12-10""#, dt_cf.id))
        ))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    let lte_ids: Vec<u64> = lte_res["results"]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_u64().unwrap())
        .collect();
    assert_eq!(
        lte_ids,
        vec![issue.id],
        "CQL custom field datetime bound bug: `cf[{}] <= \"2026-12-10\"` missed issue with 2026-12-10T15:00:00Z",
        dt_cf.id
    );

    Ok(())
}

async fn setup_security_leak_fixture(
    app: &Application,
) -> laravel::Result<(User, User, Project, Sprint, Issue, Issue)> {
    let owner = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Sec Leak Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: dev.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    let sec_scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Restricted Scheme",
    })
    .await?;
    let secret_level = create!(IssueSecurityLevel {
        issue_security_scheme_id: sec_scheme.id,
        name: "Executive Eyes Only",
        is_default: false,
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: secret_level.id,
        member_type: SecurityMemberType::User,
        member_id: Some(owner.id),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "SEC", "name": "Security Audit Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let mut project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("SEC"))
        .await?
        .unwrap();
    update!(project {
        issue_security_scheme_id: Some(sec_scheme.id),
    })
    .await?;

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

    let sprint = create!(Sprint {
        project_id: project.id,
        name: "Sec Sprint 1",
        state: SprintState::Active,
        position: 1,
        started_at: Some(laravel::now()),
    })
    .await?;
    let story_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("story"))
        .await?
        .unwrap();

    let public_issue = create_issue_with_options(
        CreateIssueParams {
            project: project.clone(),
            reporter: owner.clone(),
            issue_type_id: story_type.id,
            status_id: None,
            priority_id: None,
            summary: "Public Visible Issue".to_owned(),
            description_json: None,
            assignee_id: Some(dev.id),
            team_id: None,
            parent_id: None,
            epic_id: None,
            story_points: Some(3.0),
            original_estimate_minutes: None,
            start_date: None,
            due_date: None,
            labels: Vec::new(),
            component_ids: Vec::new(),
            fix_version_ids: Vec::new(),
            affects_version_ids: Vec::new(),
            automation_depth: 0,
        },
        Some(sprint.id),
        Map::new(),
        None,
    )
    .await?;

    let secret_issue = create_issue_with_options(
        CreateIssueParams {
            project: project.clone(),
            reporter: owner.clone(),
            issue_type_id: story_type.id,
            status_id: None,
            priority_id: None,
            summary: "TOPSECRET_CONFIDENTIAL_PAYLOAD".to_owned(),
            description_json: None,
            assignee_id: Some(owner.id),
            team_id: None,
            parent_id: None,
            epic_id: None,
            story_points: Some(13.0),
            original_estimate_minutes: None,
            start_date: None,
            due_date: None,
            labels: Vec::new(),
            component_ids: Vec::new(),
            fix_version_ids: Vec::new(),
            affects_version_ids: Vec::new(),
            automation_depth: 0,
        },
        Some(sprint.id),
        Map::new(),
        Some(secret_level.id),
    )
    .await?;

    Ok((owner, dev, project, sprint, public_issue, secret_issue))
}

#[laravel::test(app = app::testing::create)]
async fn probe_3b_security_level_isolated_on_cql_export_board_backlog_quicksearch_and_cql_gadgets(
    app: Application,
) -> laravel::Result<()> {
    let (owner, dev, project, sprint, public_issue, secret_issue) = setup_security_leak_fixture(&app).await?;
    let dev_auth = create_api_token(&dev, "jc_sec_probe_dev_token").await?;

    // 1) CQL Navigator
    let nav: serde_json::Value = app
        .get(format!("/issues?cql={}", url_enc("project = SEC")))
        .acting_as(&dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    let nav_keys: Vec<&str> = nav["results"]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["key"].as_str().unwrap())
        .collect();
    assert_eq!(nav_keys, vec![public_issue.key.as_str()]);

    // 2) API v1 CQL Search
    let api_search: serde_json::Value = app
        .get("/api/v1/issues/search?cql=project%20%3D%20SEC")
        .header("Authorization", &dev_auth)
        .await
        .assert_ok()
        .json();
    assert_eq!(api_search["total"], 1);
    assert!(!api_search.to_string().contains(&secret_issue.key));
    assert!(!api_search.to_string().contains("TOPSECRET_CONFIDENTIAL_PAYLOAD"));

    // 3) CSV & JSON Export
    let csv_body = app
        .get(format!("/issues/export?cql={}&format=csv", url_enc("project = SEC")))
        .acting_as(&dev)
        .await
        .assert_ok()
        .text();
    assert!(csv_body.contains(&public_issue.key));
    assert!(!csv_body.contains(&secret_issue.key));
    assert!(!csv_body.contains("TOPSECRET_CONFIDENTIAL_PAYLOAD"));

    let json_body = app
        .get(format!("/issues/export?cql={}&format=json", url_enc("project = SEC")))
        .acting_as(&dev)
        .await
        .assert_ok()
        .text();
    assert!(json_body.contains(&public_issue.key));
    assert!(!json_body.contains(&secret_issue.key));
    assert!(!json_body.contains("TOPSECRET_CONFIDENTIAL_PAYLOAD"));

    // 4) Board & Backlog
    let board_res = app
        .get(format!("/projects/{}/board", project.id))
        .acting_as(&dev)
        .await
        .assert_ok()
        .text();
    assert!(board_res.contains(&public_issue.key));
    assert!(!board_res.contains(&secret_issue.key));
    assert!(!board_res.contains("TOPSECRET_CONFIDENTIAL_PAYLOAD"));

    let backlog_res = app
        .get(format!("/projects/{}/backlog", project.id))
        .acting_as(&dev)
        .await
        .assert_ok()
        .text();
    assert!(backlog_res.contains(&public_issue.key));
    assert!(!backlog_res.contains(&secret_issue.key));
    assert!(!backlog_res.contains("TOPSECRET_CONFIDENTIAL_PAYLOAD"));

    // 5) QuickSearch
    let qs_res: serde_json::Value = app
        .get("/search/quick?q=TOPSECRET")
        .acting_as(&dev)
        .await
        .assert_ok()
        .json();
    assert_eq!(qs_res["issues"].as_array().unwrap().len(), 0);
    let qs_key: serde_json::Value = app
        .get(format!("/search/quick?q={}", url_enc(&secret_issue.key)))
        .acting_as(&dev)
        .await
        .assert_ok()
        .json();
    assert_eq!(qs_key["issues"].as_array().unwrap().len(), 0);

    // 6) Dashboards Gadgets (excluding SprintBurndown which is probed separately)
    let dash = create!(Dashboard {
        organization_id: project.organization_id,
        owner_id: owner.id,
        name: "Org Shared Security Check",
        layout: DashboardLayout::Col2,
        share_scope: DashboardShareScope::Organization,
    })
    .await?;

    let gadget_specs = [
        (GadgetType::AssignedToMe, json!({ "cql": "project = SEC" })),
        (GadgetType::FilterResults, json!({ "cql": "project = SEC" })),
        (
            GadgetType::PieChart,
            json!({ "cql": "project = SEC", "group_by": "status" }),
        ),
        (
            GadgetType::TwoDimensional,
            json!({ "cql": "project = SEC", "x_field": "status", "y_field": "priority" }),
        ),
        (GadgetType::CreatedVsResolved, json!({ "project_id": project.id })),
        (
            GadgetType::SprintHealth,
            json!({ "project_id": project.id, "sprint_id": sprint.id }),
        ),
        (GadgetType::ActivityStream, json!({ "limit": 20 })),
    ];
    for (idx, (gtype, cfg)) in gadget_specs.into_iter().enumerate() {
        create!(DashboardGadget {
            dashboard_id: dash.id,
            column_index: 0,
            position: idx as i32,
            gadget_type: gtype,
            title: format!("Gadget {idx}"),
            config: cfg,
        })
        .await?;
    }

    let dash_json: serde_json::Value = app
        .get(format!("/dashboards/{}", dash.id))
        .acting_as(&dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    for g in dash_json["gadgets"].as_array().unwrap() {
        let g_str = g.to_string();
        assert!(
            !g_str.contains(&secret_issue.key) && !g_str.contains("TOPSECRET_CONFIDENTIAL_PAYLOAD"),
            "SECURITY LEVEL LEAK in Dashboard gadget {:?}: {}",
            g["gadget_type"],
            g_str
        );
    }

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_3b_sprint_burndown_gadget_and_reports_must_not_leak_security_level_issues(
    app: Application,
) -> laravel::Result<()> {
    let (owner, dev, project, sprint, _public_issue, secret_issue) = setup_security_leak_fixture(&app).await?;

    let dash = create!(Dashboard {
        organization_id: project.organization_id,
        owner_id: owner.id,
        name: "Burndown Security Leak Probe",
        layout: DashboardLayout::Col1,
        share_scope: DashboardShareScope::Organization,
    })
    .await?;
    create!(DashboardGadget {
        dashboard_id: dash.id,
        column_index: 0,
        position: 0,
        gadget_type: GadgetType::SprintBurndown,
        title: "Burndown".to_owned(),
        config: json!({ "project_id": project.id, "sprint_id": sprint.id }),
    })
    .await?;

    let dash_json: serde_json::Value = app
        .get(format!("/dashboards/{}", dash.id))
        .acting_as(&dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    let burndown_gadget = &dash_json["gadgets"][0];
    let init_scope = burndown_gadget["data"]["initial_scope"].as_f64().unwrap_or(0.0);
    assert!(
        (init_scope - 3.0).abs() < 0.01,
        "SECURITY LEVEL LEAK in SprintBurndown gadget: expected initial_scope=3.0 (only public issue), got {init_scope} (leaked secret 13.0pt issue {})",
        secret_issue.key
    );

    let report_json: serde_json::Value = app
        .get(format!("/projects/{}/reports/created-vs-resolved", project.id))
        .acting_as(&dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(
        report_json["total_created"].as_u64().unwrap(),
        1,
        "SECURITY LEVEL LEAK in /reports/created-vs-resolved: counted restricted issue!"
    );
    let breakdown: serde_json::Value = app
        .get(format!("/projects/{}/reports/breakdown", project.id))
        .acting_as(&dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(breakdown["total"], 1, "breakdown counted a restricted issue");
    for report in ["aging", "explore?measure=age"] {
        let body = app
            .get(format!("/projects/{}/reports/{report}", project.id))
            .acting_as(&dev)
            .header("Accept", "application/json")
            .await
            .assert_ok()
            .json();
        assert!(
            !body.to_string().contains(&secret_issue.key),
            "{report} listed a restricted issue"
        );
    }
    let workload = app
        .get(format!("/projects/{}/reports/workload", project.id))
        .acting_as(&dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(
        workload["people"][0]["points"], 3.0,
        "workload counted a restricted issue"
    );

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_3c_bulk_ops_100_issues_partial_permissions(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Bulk 100 Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: dev.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "BLKA", "name": "Bulk Alpha", "template": "scrum" }))
        .await
        .assert_redirect();
    let proj_a = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("BLKA"))
        .await?
        .unwrap();

    let ro_scheme = create!(PermissionScheme {
        organization_id: org.id,
        name: "Read Only Scheme",
        is_default: false,
    })
    .await?;
    create!(PermissionSchemeGrant {
        permission_scheme_id: ro_scheme.id,
        permission: ProjectPermission::BrowseProjects,
        grantee_type: GranteeType::AnyLoggedIn,
        grantee_id: None,
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "BLKB", "name": "Bulk Beta", "template": "scrum" }))
        .await
        .assert_redirect();
    let mut proj_b = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("BLKB"))
        .await?
        .unwrap();
    update!(proj_b {
        permission_scheme_id: ro_scheme.id,
    })
    .await?;

    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: proj_a.id,
        project_role_id: devs_role.id,
        subject_type: SubjectType::User,
        subject_id: dev.id,
    })
    .await?;

    let story_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("story"))
        .await?
        .unwrap();
    let in_prog = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("in-progress"))
        .await?
        .unwrap();

    let mut a_ids = Vec::with_capacity(99);
    for idx in 1..=99 {
        let iss = create_issue_with_options(
            CreateIssueParams {
                project: proj_a.clone(),
                reporter: owner.clone(),
                issue_type_id: story_type.id,
                status_id: None,
                priority_id: None,
                summary: format!("Bulk A {idx}"),
                description_json: None,
                assignee_id: None,
                team_id: None,
                parent_id: None,
                epic_id: None,
                story_points: Some(1.0),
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
            Map::new(),
            None,
        )
        .await?;
        a_ids.push(iss.id);
    }

    let b_issue = create_issue_with_options(
        CreateIssueParams {
            project: proj_b.clone(),
            reporter: owner.clone(),
            issue_type_id: story_type.id,
            status_id: None,
            priority_id: None,
            summary: "Bulk B Forbidden".to_owned(),
            description_json: None,
            assignee_id: None,
            team_id: None,
            parent_id: None,
            epic_id: None,
            story_points: Some(1.0),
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
        Map::new(),
        None,
    )
    .await?;

    let mut mixed_100 = a_ids.clone();
    mixed_100.push(b_issue.id);

    // 1) Partial-permission Bulk Edit (99 allowed + 1 forbidden) -> 403 and 0 issues mutated
    app.post("/issues/bulk")
        .acting_as(&dev)
        .header("Accept", "application/json")
        .json(json!({
            "operation": "edit",
            "issue_ids": mixed_100,
            "edit": { "story_points": 5.0 }
        }))
        .await
        .assert_forbidden();
    let changed_cnt = Issue::query()
        .filter(Issue::project_id.eq(proj_a.id) & Issue::story_points.eq(5.0))
        .count()
        .await?;
    assert_eq!(
        changed_cnt, 0,
        "Zero issues may be mutated when bulk edit has 1 forbidden issue"
    );

    // 2) Partial-permission Bulk Transition -> 403 and 0 issues transitioned
    app.post("/issues/bulk")
        .acting_as(&dev)
        .header("Accept", "application/json")
        .json(json!({
            "operation": "transition",
            "issue_ids": mixed_100,
            "transition": { "to_status_id": in_prog.id }
        }))
        .await
        .assert_forbidden();
    let tr_cnt = Issue::query()
        .filter(Issue::project_id.eq(proj_a.id) & Issue::status_id.eq(in_prog.id))
        .count()
        .await?;
    assert_eq!(tr_cnt, 0);

    // 3) Partial-permission Bulk Delete -> 403 and 0 issues deleted
    app.post("/issues/bulk")
        .acting_as(&dev)
        .header("Accept", "application/json")
        .json(json!({
            "operation": "delete",
            "issue_ids": mixed_100
        }))
        .await
        .assert_forbidden();
    assert_eq!(
        Issue::query().filter(Issue::project_id.eq(proj_a.id)).count().await?,
        99
    );
    assert_eq!(Issue::query().filter(Issue::project_id.eq(proj_b.id)).count().await?, 1);

    // 4) Authorized 100th issue in Project A: 100-issue Bulk Edit succeeds on all 100
    let a_100th = create_issue_with_options(
        CreateIssueParams {
            project: proj_a.clone(),
            reporter: owner.clone(),
            issue_type_id: story_type.id,
            status_id: None,
            priority_id: None,
            summary: "Bulk A 100".to_owned(),
            description_json: None,
            assignee_id: None,
            team_id: None,
            parent_id: None,
            epic_id: None,
            story_points: Some(1.0),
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
        Map::new(),
        None,
    )
    .await?;
    let mut allowed_100 = a_ids;
    allowed_100.push(a_100th.id);

    let ok_edit: serde_json::Value = app
        .post("/issues/bulk")
        .acting_as(&dev)
        .header("Accept", "application/json")
        .json(json!({
            "operation": "edit",
            "issue_ids": allowed_100,
            "edit": { "story_points": 8.0 }
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(ok_edit["succeeded_ids"].as_array().unwrap().len(), 100);
    assert_eq!(
        Issue::query()
            .filter(Issue::project_id.eq(proj_a.id) & Issue::story_points.eq(8.0))
            .count()
            .await?,
        100
    );

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn post_fix_recheck_was_empty_manage_sprints_and_burndown_report_security(
    app: Application,
) -> laravel::Result<()> {
    // 1) WAS EMPTY on newly created assigned vs unassigned issues
    let owner = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "PostFix Recheck Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: dev.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    // Permission scheme: dev has BrowseProjects + EditIssues, but NOT ManageSprints
    let no_sprint_scheme = create!(PermissionScheme {
        organization_id: org.id,
        name: "No Sprint Scheme",
        is_default: false,
    })
    .await?;
    for perm in [ProjectPermission::BrowseProjects, ProjectPermission::EditIssues] {
        create!(PermissionSchemeGrant {
            permission_scheme_id: no_sprint_scheme.id,
            permission: perm,
            grantee_type: GranteeType::AnyLoggedIn,
            grantee_id: None,
        })
        .await?;
    }

    let sec_scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Report Sec Scheme",
    })
    .await?;
    let secret_level = create!(IssueSecurityLevel {
        issue_security_scheme_id: sec_scheme.id,
        name: "Owner Only",
        is_default: false,
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: secret_level.id,
        member_type: SecurityMemberType::User,
        member_id: Some(owner.id),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "PFX", "name": "PostFix Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let mut project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("PFX"))
        .await?
        .unwrap();
    update!(project {
        permission_scheme_id: no_sprint_scheme.id,
        issue_security_scheme_id: Some(sec_scheme.id),
    })
    .await?;

    let sprint = create!(Sprint {
        project_id: project.id,
        name: "PFX Sprint 1",
        state: SprintState::Active,
        position: 1,
        started_at: Some(laravel::now()),
    })
    .await?;
    let story_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("story"))
        .await?
        .unwrap();

    // Issue 1: newly created WITH assignee (should NOT match `assignee WAS EMPTY`)
    let assigned_issue = create_issue_with_options(
        CreateIssueParams {
            project: project.clone(),
            reporter: owner.clone(),
            issue_type_id: story_type.id,
            status_id: None,
            priority_id: None,
            summary: "Assigned at birth".to_owned(),
            description_json: None,
            assignee_id: Some(owner.id),
            team_id: None,
            parent_id: None,
            epic_id: None,
            story_points: Some(5.0),
            original_estimate_minutes: None,
            start_date: None,
            due_date: None,
            labels: Vec::new(),
            component_ids: Vec::new(),
            fix_version_ids: Vec::new(),
            affects_version_ids: Vec::new(),
            automation_depth: 0,
        },
        Some(sprint.id),
        Map::new(),
        None,
    )
    .await?;

    // Issue 2: newly created WITHOUT assignee + security-restricted (should match `assignee WAS EMPTY` for owner)
    let unassigned_secret = create_issue_with_options(
        CreateIssueParams {
            project: project.clone(),
            reporter: owner.clone(),
            issue_type_id: story_type.id,
            status_id: None,
            priority_id: None,
            summary: "Unassigned secret".to_owned(),
            description_json: None,
            assignee_id: None,
            team_id: None,
            parent_id: None,
            epic_id: None,
            story_points: Some(8.0),
            original_estimate_minutes: None,
            start_date: None,
            due_date: None,
            labels: Vec::new(),
            component_ids: Vec::new(),
            fix_version_ids: Vec::new(),
            affects_version_ids: Vec::new(),
            automation_depth: 0,
        },
        Some(sprint.id),
        Map::new(),
        Some(secret_level.id),
    )
    .await?;

    let was_empty_res: serde_json::Value = app
        .get(format!(
            "/issues?cql={}",
            url_enc("project = PFX AND assignee WAS EMPTY")
        ))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    let was_empty_ids: Vec<u64> = was_empty_res["results"]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_u64().unwrap())
        .collect();
    assert_eq!(
        was_empty_ids,
        vec![unassigned_secret.id],
        "assignee WAS EMPTY must NOT match newly created assigned issue {}",
        assigned_issue.key
    );

    // Also verify status WAS EMPTY matches nothing
    let status_was_empty: serde_json::Value = app
        .get(format!("/issues?cql={}", url_enc("project = PFX AND status WAS EMPTY")))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(status_was_empty["results"]["total"], 0);

    // 2) ManageSprints enforced on PATCH /issues/{id}
    let another_sprint = create!(Sprint {
        project_id: project.id,
        name: "PFX Sprint 2",
        state: SprintState::Future,
        position: 2,
    })
    .await?;
    app.patch(format!("/issues/{}", assigned_issue.id))
        .acting_as(&dev)
        .header("Accept", "application/json")
        .json(json!({ "sprint_id": another_sprint.id }))
        .await
        .assert_forbidden();
    assert_eq!(Issue::find_or_fail(assigned_issue.id).await?.sprint_id, Some(sprint.id));

    app.patch(format!("/issues/{}", assigned_issue.id))
        .acting_as(&dev)
        .header("Accept", "application/json")
        .json(json!({ "sprint_id": null }))
        .await
        .assert_forbidden();
    assert_eq!(Issue::find_or_fail(assigned_issue.id).await?.sprint_id, Some(sprint.id));

    // 3) IssueSecurity enforced on /projects/{id}/reports/burndown
    let dev_burndown: serde_json::Value = app
        .get(format!("/projects/{}/reports/burndown", project.id))
        .acting_as(&dev)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        (dev_burndown["initial_scope"].as_f64().unwrap_or(-1.0) - 5.0).abs() < 0.01,
        "Expected dev burndown initial_scope=5.0 (only public issue), got {}",
        dev_burndown["initial_scope"]
    );
    assert!(
        !dev_burndown.to_string().contains(&unassigned_secret.key),
        "Restricted issue key {} leaked in dev /reports/burndown!",
        unassigned_secret.key
    );

    let owner_burndown: serde_json::Value = app
        .get(format!("/projects/{}/reports/burndown", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        (owner_burndown["initial_scope"].as_f64().unwrap_or(-1.0) - 13.0).abs() < 0.01,
        "Expected owner burndown initial_scope=13.0 (5.0 + 8.0), got {}",
        owner_burndown["initial_scope"]
    );

    Ok(())
}
