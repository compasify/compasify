use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::projects::create::{CreateProjectParams, create_project};
use app::models::{
    Attachment, Dashboard, DashboardGadget, DashboardLayout, DashboardShareScope, DefaultAssignee, GadgetType, Issue,
    IssueType, OrgRole, Organization, OrganizationMember, Project, ProjectRole, ProjectRoleAssignment, ProjectTemplate,
    Status, StatusCategory, SubjectType, User,
};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

async fn setup_governance_env() -> laravel::Result<(User, User, Project, Issue, Status)> {
    let admin = User::factory().create().await?;
    let reviewer = User::factory().create().await?;
    let org = create_organization_with_defaults(&admin, "Governance Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: reviewer.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    let org_loaded = Organization::find_or_fail(org.id).await?;
    let project = create_project(CreateProjectParams {
        organization: &org_loaded,
        creator: &admin,
        key: "GOV",
        name: "PMO Governance",
        description: None,
        template: ProjectTemplate::Scrum,
        lead_id: Some(admin.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
    })
    .await?;

    // Reviewers must be able to view what they review.
    let viewers = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Viewers"))
        .await?
        .expect("Viewers role");
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: viewers.id,
        subject_type: SubjectType::User,
        subject_id: reviewer.id,
    })
    .await?;

    let issue_type = IssueType::query()
        .filter(IssueType::organization_id.eq(org.id) & IssueType::is_subtask.eq(false))
        .order_by(IssueType::id.asc())
        .first()
        .await?
        .expect("default issue type");

    let done_status = Status::query()
        .filter(Status::organization_id.eq(org.id) & Status::category.eq(StatusCategory::Done))
        .first()
        .await?
        .expect("done status");

    let issue = create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: admin.clone(),
        issue_type_id: issue_type.id,
        status_id: None,
        priority_id: None,
        summary: "Approve Q3 Architecture Spec".to_owned(),
        description_json: None,
        assignee_id: Some(admin.id),
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: Some(8.0),
        original_estimate_minutes: Some(480),
        start_date: None,
        due_date: None,
        labels: Vec::new(),
        component_ids: Vec::new(),
        fix_version_ids: Vec::new(),
        affects_version_ids: Vec::new(),
        automation_depth: 0,
    })
    .await?;

    Ok((admin, reviewer, project, issue, done_status))
}

#[laravel::test(app = app::testing::create)]
async fn visual_proofing_pin_to_subtask_and_multistage_approval_auto_transition_work(
    app: Application,
) -> laravel::Result<()> {
    let (admin, reviewer, project, issue, done_status) = setup_governance_env().await?;

    // 1. Seed Attachment, add v2 version, drop (x,y,page) annotation pin, and 1-click Pin-to-Subtask
    let attachment = create!(Attachment {
        issue_id: issue.id,
        uploader_id: admin.id,
        filename: "homepage-hero.png",
        storage_disk: "local",
        storage_path: "attachments/demo/homepage-hero.png",
        mime_type: "image/png",
        size_bytes: 20480,
        created_at: laravel::now(),
    })
    .await?;

    let v2 = app
        .post(format!("/attachments/{}/versions", attachment.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "filename": "homepage-hero-v2.png",
            "mime_type": "image/png",
            "storage_path": "attachments/demo/homepage-hero-v2.png",
            "size_bytes": 24000,
            "notes": "Higher contrast CTA"
        }))
        .await;
    v2.assert_status(201);
    assert_eq!(v2.json()["version"]["version_number"], 2);

    let pin = app
        .post(format!("/attachments/{}/annotations", attachment.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "version_number": 2,
            "x_pct": 42.5,
            "y_pct": 68.0,
            "page_number": 1,
            "body": "Increase CTA contrast to meet WCAG AA"
        }))
        .await;
    pin.assert_status(201);
    let annotation_id = pin.json()["annotation"]["id"].as_u64().unwrap();

    let sub = app
        .post(format!("/annotations/{annotation_id}/convert-subtask"))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "assignee_id": admin.id }))
        .await;
    sub.assert_status(201);
    let subtask_id = sub.json()["issue"]["id"].as_u64().unwrap();
    assert_eq!(sub.json()["issue"]["parent_id"], issue.id);
    assert_eq!(sub.json()["annotation"]["converted_issue_id"], subtask_id);

    let resolved = app
        .patch(format!("/annotations/{annotation_id}/resolve"))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({}))
        .await;
    resolved.assert_status(200);
    assert_eq!(resolved.json()["annotation"]["status"], "resolved");

    // 2. Multi-stage Formal Approval (Stage 1: any of [admin, reviewer] -> Stage 2: all [reviewer])
    //    Upon final approval, linked Issue auto-transitions to Done!
    let appr = app
        .post("/approvals")
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "project_id": project.id,
            "entity_type": "issue",
            "entity_id": issue.id,
            "title": "Architecture CAB Sign-Off",
            "auto_transition_status_id": done_status.id,
            "stages": [
                { "name": "Design Review", "rule_mode": "any", "reviewer_ids": [admin.id, reviewer.id] },
                { "name": "Final CAB", "rule_mode": "all", "reviewer_ids": [reviewer.id] }
            ]
        }))
        .await;
    appr.assert_status(201);
    let approval_id = appr.json()["approval"]["id"].as_u64().unwrap();

    // Stage 1 approved by admin -> advances to stage 2
    let d1 = app
        .post(format!("/approvals/{approval_id}/decide"))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "decision": "approved", "comment": "Design looks clean" }))
        .await;
    d1.assert_status(200);
    assert_eq!(d1.json()["approval"]["status"], "pending");
    assert_eq!(d1.json()["approval"]["current_stage"], 2);
    assert_eq!(d1.json()["auto_transitioned"], false);

    // Stage 2 approved by reviewer -> request approved + Issue auto-transitioned to done_status!
    let d2 = app
        .post(format!("/approvals/{approval_id}/decide"))
        .acting_as(&reviewer)
        .header("Accept", "application/json")
        .json(json!({ "decision": "approved", "comment": "CAB approved" }))
        .await;
    d2.assert_status(200);
    assert_eq!(d2.json()["approval"]["status"], "approved");
    assert_eq!(d2.json()["auto_transitioned"], true);

    let updated_issue = Issue::find_or_fail(issue.id).await?;
    assert_eq!(updated_issue.status_id, done_status.id);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn lifecycles_raid_meetings_vsa_dora_freeform_grid_and_pivot_work(app: Application) -> laravel::Result<()> {
    let (admin, _, project, issue, _) = setup_governance_env().await?;

    // 1. Project Lifecycle Phase Gate (Initiating -> Go)
    let st = app
        .post(format!("/projects/{}/lifecycles", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Architecture Phase Gate",
            "stage_order": 1,
            "is_gate": true
        }))
        .await;
    st.assert_status(201);
    let stage_id = st.json()["stage"]["id"].as_u64().unwrap();

    let st_up = app
        .patch(format!("/projects/{}/lifecycles/{stage_id}", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "status": "completed", "gate_status": "go" }))
        .await;
    st_up.assert_status(200);
    assert_eq!(st_up.json()["stage"]["gate_status"], "go");

    // 2. RAID Log auto-computing risk_score = probability * impact
    let raid = app
        .post(format!("/projects/{}/raid", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "kind": "risk",
            "title": "Third-party payment API latency",
            "probability": 4,
            "impact": 5,
            "mitigation_plan": "Add circuit breaker + fallback queue"
        }))
        .await;
    raid.assert_status(201);
    assert_eq!(raid.json()["raid_item"]["risk_score"], 20);

    // 3. Structured Meetings + Series Backlog Carryover + 1-click Action Item -> Issue
    let m1 = app
        .post(format!("/projects/{}/meetings", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "title": "Weekly PMO Sync #1", "series_key": "pmo-weekly" }))
        .await;
    m1.assert_status(201);
    let m1_id = m1.json()["meeting"]["id"].as_u64().unwrap();

    let m2 = app
        .post(format!("/projects/{}/meetings", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "title": "Weekly PMO Sync #2", "series_key": "pmo-weekly" }))
        .await;
    m2.assert_status(201);
    let m2_id = m2.json()["meeting"]["id"].as_u64().unwrap();

    let ag = app
        .post(format!("/projects/{}/meetings/{m1_id}/agenda", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "title": "Finalize DR failover checklist",
            "item_kind": "action_item",
            "duration_minutes": 15,
            "assignee_id": admin.id
        }))
        .await;
    ag.assert_status(201);
    let agenda_id = ag.json()["agenda_item"]["id"].as_u64().unwrap();

    let converted = app
        .post(format!("/meeting-agenda/{agenda_id}/convert-issue"))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({}))
        .await;
    converted.assert_status(201);
    assert!(converted.json()["agenda_item"]["linked_issue_id"].as_u64().is_some());

    let carried = app
        .post(format!("/projects/{}/meetings/{m1_id}/carryover", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "target_meeting_id": m2_id }))
        .await;
    carried.assert_status(200);
    assert_eq!(carried.json()["carried_count"], 1);

    // 4. VSA & DORA 4 Metrics computed from dev_deployments & alert_incidents
    let org_id = project.organization_id as i64;
    let pid = project.id as i64;
    let iid = issue.id as i64;
    db::query!(
        "INSERT INTO dev_deployments (organization_id, project_id, issue_id, provider, external_id, repo_name, environment_name, git_ref, commit_sha, status, occurred_at)
         VALUES ({org_id}, {pid}, {iid}, 'github', 'dep-1', 'acme/core', 'production', 'main', 'abc123', 'success', clock_timestamp()),
                ({org_id}, {pid}, {iid}, 'github', 'dep-2', 'acme/core', 'production', 'main', 'def456', 'failed', clock_timestamp())"
    )
    .statement()
    .await?;

    let dora_res = app
        .get(format!("/projects/{}/vsa-dora", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .await;
    dora_res.assert_status(200);
    let dora = dora_res.json();
    assert_eq!(dora["dora"]["deployments_count"], 2);
    assert_eq!(dora["dora"]["failed_deployments_count"], 1);
    assert_eq!(dora["dora"]["change_failure_rate_pct"], 50.0);

    // 5. Freeform Dashboard Grid + Custom Pivot Report Builder
    let dash = create!(Dashboard {
        organization_id: project.organization_id,
        owner_id: admin.id,
        name: "Executive PMO Grid",
        layout: DashboardLayout::Col2,
        share_scope: DashboardShareScope::Organization,
        is_favorite: false,
    })
    .await?;
    let gadget = create!(DashboardGadget {
        dashboard_id: dash.id,
        column_index: 0,
        position: 0,
        gadget_type: GadgetType::AssignedToMe,
        title: "My Items",
        config: json!({ "limit": 10 }),
    })
    .await?;

    let grid_res = app
        .patch(format!("/dashboards/{}/grid-layout", dash.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "grid_mode": "freeform",
            "items": [{ "gadget_id": gadget.id, "grid_x": 2, "grid_y": 1, "grid_w": 8, "grid_h": 5 }]
        }))
        .await;
    grid_res.assert_status(200);
    assert_eq!(grid_res.json()["dashboard"]["grid_mode"], "freeform");
    assert_eq!(grid_res.json()["gadgets"][0]["grid_w"], 8);

    let pivot_res = app
        .post("/reports/pivot")
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "project_id": project.id,
            "x_field": "status",
            "y_field": "priority",
            "aggregation": "story_points"
        }))
        .await;
    pivot_res.assert_status(200);
    assert!(!pivot_res.json()["cells"].as_array().unwrap().is_empty());

    Ok(())
}
