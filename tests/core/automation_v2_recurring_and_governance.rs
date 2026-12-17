use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::projects::create::{CreateProjectParams, create_project};
use app::models::{
    AutomationDelayedStep, Comment, DefaultAssignee, Issue, IssueChecklistItem, IssueLink, IssueType, OrgRole,
    Organization, OrganizationMember, Project, ProjectTemplate, Sprint, SprintState, Status, StatusCategory, User,
};
use app::workflows::automation_run::process_due_delayed_automation_steps;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use serde_json::{Value, json};

async fn setup_org_and_users() -> laravel::Result<(User, User, User, u64)> {
    let admin = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let qa = User::factory().create().await?;
    let org = create_organization_with_defaults(&admin, "Automation v2 Org", None).await?;
    for u in [&dev, &qa] {
        create!(OrganizationMember {
            organization_id: org.id,
            user_id: u.id,
            role: OrgRole::Member,
            joined_at: laravel::now(),
        })
        .await?;
    }
    Ok((admin, dev, qa, org.id))
}

async fn make_project(org_id: u64, key: &str, name: &str, creator: &User) -> laravel::Result<Project> {
    let org = Organization::find_or_fail(org_id).await?;
    create_project(CreateProjectParams {
        organization: &org,
        creator,
        key,
        name,
        description: None,
        template: ProjectTemplate::Scrum,
        lead_id: Some(creator.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
    })
    .await
}

#[laravel::test(app = app::testing::create)]
async fn manual_trigger_smart_values_lookup_if_else_cross_project_and_durable_delay_work(
    app: Application,
) -> laravel::Result<()> {
    let (admin, _dev, _qa, org_id) = setup_org_and_users().await?;
    let eng = make_project(org_id, "ENG", "Engineering", &admin).await?;
    let ops = make_project(org_id, "OPS", "Operations", &admin).await?;

    let task_type = IssueType::query()
        .filter(IssueType::organization_id.eq(org_id) & IssueType::is_subtask.eq(false))
        .first()
        .await?
        .unwrap();

    // Create 2 issues in ENG: ENG-1 (due Friday 2026-06-05, 5 story points) & ENG-2
    let r1 = app
        .post(format!("/projects/{}/issues", eng.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "issue_type_id": task_type.id,
            "summary": "Core API Migration",
            "story_points": 5.0,
            "due_date": "2026-06-05",
        }))
        .await;
    r1.assert_status(201);
    let r1_json = r1.json();
    let eng1_id = r1_json["id"]
        .as_u64()
        .or_else(|| r1_json["issue"]["id"].as_u64())
        .unwrap();

    let r2 = app
        .post(format!("/projects/{}/issues", eng.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "issue_type_id": task_type.id,
            "summary": "Secondary ENG Task",
        }))
        .await;
    r2.assert_status(201);

    // Create a manual_button automation rule exercising lookup_issues -> if_else(create_issue cross-project) -> delay -> add_comment
    let rule_res = app
        .post(format!("/projects/{}/automation", eng.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Escalate to Ops",
            "trigger_type": "manual_button",
            "trigger_config": {
                "button_label": "Escalate & Sync",
                "placement": "issue_card",
            },
            "rule_tree": {
                "conditions": [],
                "branches": [],
                "actions": [
                    {
                        "type": "lookup_issues",
                        "jql": "project = ENG"
                    },
                    {
                        "type": "if_else",
                        "conditions": [
                            { "type": "issue_fields", "field": "story_points", "operator": "gte", "value": 5 }
                        ],
                        "then_actions": [
                            {
                                "type": "create_issue",
                                "project_id": ops.id,
                                "summary": "Ops: {{ issue.key }} pts={{ issue.story_points * 2 }} due={{ issue.due_date.businessDays(2) }} found={{ lookupIssues.size }}",
                                "due_date": "{{ issue.due_date.businessDays(2) }}",
                                "link_type": "blocks"
                            }
                        ],
                        "else_actions": []
                    },
                    {
                        "type": "delay",
                        "minutes": 0
                    },
                    {
                        "type": "add_comment",
                        "body": "Delayed follow-up for {{ issue.key }} ({{ lookupIssues.size }} matched, {{ webhookData.$.tag }})"
                    }
                ]
            },
            "is_enabled": true,
        }))
        .await;
    rule_res.assert_status(201);
    let rule_id = rule_res.json()["id"].as_u64().unwrap();

    // 1. Verify button discovery endpoint returns our manual trigger button
    let btns_res = app
        .get(format!(
            "/projects/{}/automation/buttons?placement=issue_card&issue_id={}",
            eng.id, eng1_id
        ))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .await;
    btns_res.assert_ok();
    let btns = btns_res.json()["buttons"].as_array().cloned().unwrap();
    assert_eq!(btns.len(), 1);
    assert_eq!(btns[0]["button_label"], "Escalate & Sync");

    // 2. Trigger button manually with webhook_data payload
    let trig_res = app
        .post(format!("/automation-rules/{rule_id}/trigger"))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "issue_id": eng1_id,
            "payload": { "webhook_data": { "tag": "priority-q3" } }
        }))
        .await;
    trig_res.assert_ok();

    // 3. Assert cross-project issue OPS-1 created with Smart Values evaluated accurately
    let ops_issues = Issue::query().filter(Issue::project_id.eq(ops.id)).get().await?;
    assert_eq!(ops_issues.len(), 1);
    assert_eq!(ops_issues[0].summary, "Ops: ENG-1 pts=10 due=2026-06-09 found=2");
    assert_eq!(ops_issues[0].due_date, Some("2026-06-09".parse::<Date>().unwrap()));

    let links = IssueLink::query()
        .filter(IssueLink::source_issue_id.eq(eng1_id) & IssueLink::target_issue_id.eq(ops_issues[0].id))
        .get()
        .await?;
    assert_eq!(links.len(), 1);

    // 4. Verify durable delay paused before posting the follow-up comment
    let pending_delays = AutomationDelayedStep::query()
        .filter(AutomationDelayedStep::automation_rule_id.eq(rule_id) & AutomationDelayedStep::status.eq("pending"))
        .get()
        .await?;
    assert_eq!(pending_delays.len(), 1);

    let comments_before = Comment::query().filter(Comment::issue_id.eq(eng1_id)).get().await?;
    assert!(comments_before.is_empty(), "comment should wait until delay resumes");

    // 5. Process due delayed automation steps -> comment now appears with restored lookupIssues + webhookData!
    let processed = process_due_delayed_automation_steps().await?;
    assert_eq!(processed, 1);

    let comments_after = Comment::query().filter(Comment::issue_id.eq(eng1_id)).get().await?;
    assert_eq!(comments_after.len(), 1);
    assert_eq!(
        comments_after[0].body_text,
        "Delayed follow-up for ENG-1 (2 matched, priority-q3)"
    );

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn native_recurring_tasks_scheduled_and_after_completion_work(app: Application) -> laravel::Result<()> {
    let (admin, _dev, _qa, org_id) = setup_org_and_users().await?;
    let project = make_project(org_id, "REC", "Recurring Ops", &admin).await?;

    let task_type = IssueType::query()
        .filter(IssueType::organization_id.eq(org_id) & IssueType::is_subtask.eq(false))
        .first()
        .await?
        .unwrap();

    // Create an active sprint so auto_assign_active_sprint can place occurrences into it
    let sprint = create!(Sprint {
        project_id: project.id,
        name: "Sprint 1",
        state: SprintState::Active,
        started_at: Some(laravel::now()),
    })
    .await?;

    // Create source issue with 2 completed checklist items
    let src_res = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "issue_type_id": task_type.id,
            "summary": "Weekly Security Audit",
        }))
        .await;
    src_res.assert_status(201);
    let src_json = src_res.json();
    let src_issue_id = src_json["id"]
        .as_u64()
        .or_else(|| src_json["issue"]["id"].as_u64())
        .unwrap();

    for (pos, title) in ["Check IAM keys", "Review TLS certs"].iter().enumerate() {
        create!(IssueChecklistItem {
            issue_id: src_issue_id,
            title: *title,
            is_completed: true,
            position: pos as i32,
            created_by: Some(admin.id),
        })
        .await?;
    }

    // A. Scheduled recurring rule (due in the past) with reset_checklists + auto_assign_active_sprint
    let past_ts = laravel::now().timestamp().checked_sub(2.hours()).unwrap();
    let sched_rule = app
        .post(format!("/projects/{}/recurring-tasks", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "source_issue_id": src_issue_id,
            "issue_type_id": task_type.id,
            "summary": "Weekly Security Audit (Scheduled)",
            "schedule_mode": "weekly",
            "reset_checklists": true,
            "auto_assign_active_sprint": true,
            "next_run_at": past_ts,
        }))
        .await;
    sched_rule.assert_status(201);

    let tick_res = app
        .post(format!("/projects/{}/recurring-tasks/tick", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({}))
        .await;
    tick_res.assert_ok();
    assert_eq!(tick_res.json()["created_count"], 1);

    let spawned_sched = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::summary.eq("Weekly Security Audit (Scheduled)"))
        .first()
        .await?
        .unwrap();
    assert_eq!(spawned_sched.sprint_id, Some(sprint.id));
    let spawned_items = IssueChecklistItem::query()
        .filter(IssueChecklistItem::issue_id.eq(spawned_sched.id))
        .get()
        .await?;
    assert_eq!(spawned_items.len(), 2);
    assert!(
        spawned_items.iter().all(|i| !i.is_completed),
        "checklists must be reset to incomplete"
    );

    // B. After-completion recurring rule attached to src_issue_id
    let after_rule = app
        .post(format!("/projects/{}/recurring-tasks", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "source_issue_id": src_issue_id,
            "issue_type_id": task_type.id,
            "summary": "Weekly Security Audit (After Completion)",
            "schedule_mode": "after_completion",
            "reset_checklists": true,
            "auto_assign_active_sprint": true,
        }))
        .await;
    after_rule.assert_status(201);

    // Transition src_issue_id to Done -> triggers after-completion occurrence automatically!
    let done_status = Status::query()
        .filter(Status::organization_id.eq(org_id) & Status::category.eq(StatusCategory::Done))
        .first()
        .await?
        .unwrap();
    let trans_res = app
        .post(format!("/issues/{src_issue_id}/transitions"))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "to_status_id": done_status.id }))
        .await;
    trans_res.assert_ok();

    let spawned_after = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::summary.eq("Weekly Security Audit (After Completion)"))
        .first()
        .await?;
    assert!(
        spawned_after.is_some(),
        "after_completion recurrence should spawn new issue"
    );
    assert_eq!(spawned_after.unwrap().sprint_id, Some(sprint.id));

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn isolated_blueprints_staging_and_governance_bundles_sync_rollback_work(
    app: Application,
) -> laravel::Result<()> {
    let (admin, dev, qa, org_id) = setup_org_and_users().await?;

    // 1. Create an isolated staging Blueprint (zero leakage into live `issues` table!)
    let bp_res = app
        .post("/blueprints")
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Product Launch Blueprint",
            "description": "Reusable staged launch checklist",
            "template": "scrum",
            "status": "draft",
            "staging_data": {
                "roles": ["tech_lead", "qa_lead"],
                "tasks": [
                    {
                        "ref_id": "t1",
                        "summary": "Architecture Freeze",
                        "issue_type_slug": "epic",
                        "offset_days": 0,
                        "duration_days": 3,
                        "role_placeholder": "tech_lead",
                        "checklist": ["Sign off RFC", "Lock schema"]
                    },
                    {
                        "ref_id": "t2",
                        "summary": "QA Regression Sweep",
                        "issue_type_slug": "task",
                        "parent_ref": "t1",
                        "offset_days": 3,
                        "duration_days": 5,
                        "role_placeholder": "qa_lead",
                        "checklist": ["Run E2E suite"]
                    }
                ],
                "links": [
                    { "from_ref": "t1", "to_ref": "t2", "link_type": "blocks" }
                ]
            }
        }))
        .await;
    bp_res.assert_status(201);
    let bp_id = bp_res.json()["blueprint"]["id"].as_u64().unwrap();

    // Verify ZERO leakage into live `issues` table while blueprint is staged
    let live_issues_before = Issue::query().filter(Issue::organization_id.eq(org_id)).get().await?;
    assert!(
        live_issues_before.is_empty(),
        "staged blueprint must not leak into live issues"
    );

    // Launch blueprint into a brand-new live project with role mapping & relative dates
    let launch_res = app
        .post(format!("/blueprints/{bp_id}/launch"))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "key": "LNCH",
            "name": "Q3 Product Launch",
            "launch_date": "2026-07-01",
            "role_mappings": {
                "tech_lead": dev.id,
                "qa_lead": qa.id,
            }
        }))
        .await;
    launch_res.assert_status(201);
    let launch_body: Value = launch_res.json();
    assert_eq!(launch_body["created_issues_count"], 2);
    assert_eq!(launch_body["created_links_count"], 1);
    let launched_pid = launch_body["project"]["id"].as_u64().unwrap();

    let launched_issues = Issue::query()
        .filter(Issue::project_id.eq(launched_pid))
        .order_by(Issue::id.asc())
        .get()
        .await?;
    assert_eq!(launched_issues.len(), 2);
    assert_eq!(launched_issues[0].assignee_id, Some(dev.id));
    assert_eq!(
        launched_issues[0].start_date,
        Some("2026-07-01".parse::<Date>().unwrap())
    );
    assert_eq!(launched_issues[0].due_date, Some("2026-07-04".parse::<Date>().unwrap()));
    assert_eq!(launched_issues[1].assignee_id, Some(qa.id));
    assert_eq!(launched_issues[1].parent_id, Some(launched_issues[0].id));
    assert_eq!(
        launched_issues[1].start_date,
        Some("2026-07-04".parse::<Date>().unwrap())
    );
    assert_eq!(launched_issues[1].due_date, Some("2026-07-09".parse::<Date>().unwrap()));

    // 2. Cross-Project Governance Bundles: bind 10 projects -> Dry-Run Preview -> Live-Sync -> Atomic Rollback!
    let mut gov_projects = Vec::new();
    for i in 1..=10 {
        let p = make_project(org_id, &format!("GOV{i}"), &format!("Governed Project {i}"), &admin).await?;
        gov_projects.push(p);
    }
    let gov_ids: Vec<u64> = gov_projects.iter().map(|p| p.id).collect();
    let original_views = gov_projects[0].enabled_views.clone();

    let bundle_res = app
        .post("/admin/governance-bundles")
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Engineering Standard Bundle",
            "description": "Standard views & default lead assignment across all squads",
            "bundle_config": {
                "enabled_views": ["board", "list", "timeline"],
                "default_assignee": "project_lead"
            }
        }))
        .await;
    bundle_res.assert_status(201);
    let bundle_id = bundle_res.json()["bundle"]["id"].as_u64().unwrap();

    let bind_res = app
        .post(format!("/admin/governance-bundles/{bundle_id}/projects"))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "project_ids": gov_ids }))
        .await;
    bind_res.assert_ok();
    assert_eq!(bind_res.json()["bound_count"], 10);

    // Dry-Run Impact Preview: reports 10 affected projects, mutates 0
    let preview_res = app
        .post(format!("/admin/governance-bundles/{bundle_id}/preview"))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({}))
        .await;
    preview_res.assert_ok();
    let preview_body: Value = preview_res.json();
    assert_eq!(preview_body["impact_report"]["affected_projects_count"], 10);

    let p1_after_preview = Project::find_or_fail(gov_ids[0]).await?;
    assert_eq!(p1_after_preview.default_assignee, DefaultAssignee::Unassigned);
    assert_eq!(p1_after_preview.enabled_views, original_views);

    // Live-Sync across all 10 projects
    let sync_res = app
        .post(format!("/admin/governance-bundles/{bundle_id}/sync"))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({}))
        .await;
    sync_res.assert_ok();
    let sync_body: Value = sync_res.json();
    let run_id = sync_body["run"]["id"].as_u64().unwrap();
    assert_eq!(sync_body["run"]["status"], "applied");
    assert_eq!(sync_body["run"]["affected_projects_count"], 10);

    for pid in &gov_ids {
        let p = Project::find_or_fail(*pid).await?;
        assert_eq!(p.default_assignee, DefaultAssignee::ProjectLead);
        assert_eq!(p.enabled_views, json!(["board", "list", "timeline"]));
    }

    // Atomic Rollback restores all 10 projects cleanly
    let rb_res = app
        .post(format!("/admin/governance-bundles/{bundle_id}/rollback/{run_id}"))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({}))
        .await;
    rb_res.assert_ok();
    let rb_body: Value = rb_res.json();
    assert_eq!(rb_body["restored_projects_count"], 10);
    assert_eq!(rb_body["run"]["status"], "rolled_back");

    for pid in &gov_ids {
        let p = Project::find_or_fail(*pid).await?;
        assert_eq!(p.default_assignee, DefaultAssignee::Unassigned);
        assert_eq!(p.enabled_views, original_views);
    }

    Ok(())
}
