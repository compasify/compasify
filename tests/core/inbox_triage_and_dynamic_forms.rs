use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::projects::create::{CreateProjectParams, create_project};
use app::models::{
    Comment, DefaultAssignee, IntakeStatus, Issue, IssueLink, IssueLinkType, IssueType, OrgRole, Organization,
    OrganizationMember, Project, ProjectTemplate, User,
};
use app::services::jql_executor::JqlExecutor;
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use serde_json::{Value, json};

async fn setup_org_and_users() -> laravel::Result<(User, User, u64)> {
    let admin = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let org = create_organization_with_defaults(&admin, "Inbox & Forms Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: dev.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    Ok((admin, dev, org.id))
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
async fn inbox_triage_isolation_accept_merge_snooze_decline_and_rules_work(app: Application) -> laravel::Result<()> {
    let (admin, dev, org_id) = setup_org_and_users().await?;
    let project = make_project(org_id, "INB", "Inbox Project", &admin).await?;

    let task_type = IssueType::query()
        .filter(IssueType::organization_id.eq(org_id) & IssueType::is_subtask.eq(false))
        .first()
        .await?
        .unwrap();

    // Active issue already in Backlog
    let active_res = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "issue_type_id": task_type.id,
            "summary": "Database connection timeout in production",
        }))
        .await;
    active_res.assert_status(201);
    let active_json = active_res.json();
    let active_id = active_json["id"]
        .as_u64()
        .or_else(|| active_json["issue"]["id"].as_u64())
        .unwrap();

    // Triage Rule: keyword "urgent" -> assign dev + label "triage-urgent"
    let rule_res = app
        .post(format!("/projects/{}/inbox/rules", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Route urgent tickets",
            "match_keywords": ["urgent"],
            "default_assignee_id": dev.id,
            "default_labels": ["triage-urgent"],
            "auto_accept": false,
        }))
        .await;
    rule_res.assert_status(201);

    // Ingest Item A (matches triage rule + overlaps active issue summary for duplicate detection)
    let a_res = app
        .post(format!("/projects/{}/inbox", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "summary": "Urgent database connection timeout report",
            "description": "Customer saw 504 timeouts on EU cluster.",
            "intake_source": "email",
        }))
        .await;
    a_res.assert_status(201);
    let item_a_id = a_res.json()["issue"]["id"].as_u64().unwrap();
    let item_a = Issue::find_or_fail(item_a_id).await?;
    assert_eq!(item_a.intake_status, Some(IntakeStatus::Pending));
    assert_eq!(item_a.assignee_id, Some(dev.id));

    // Verify Inbox isolation: JQL search only returns active_id, NOT pending Inbox items!
    let jql_before = JqlExecutor::search_paginated(&admin, org_id, "project = INB", 1, 50)
        .await
        .unwrap();
    assert_eq!(jql_before.total(), 1);
    assert_eq!(jql_before.items()[0].id, active_id);

    // Verify Inbox list suggests active_id as a duplicate for Item A
    let inbox_res = app
        .get(format!("/projects/{}/inbox", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .await;
    inbox_res.assert_ok();
    let items_arr = inbox_res.json()["items"].as_array().cloned().unwrap();
    assert_eq!(items_arr.len(), 1);
    let dups = items_arr[0]["duplicate_suggestions"].as_array().unwrap();
    assert!(!dups.is_empty());
    assert_eq!(dups[0]["id"].as_u64().unwrap(), active_id);

    // Add a watcher & comment to Item A, then Context-Preserving Merge into active_id!
    let wa_iid = item_a_id as i64;
    let wa_uid = dev.id as i64;
    db::query!("INSERT INTO issue_watchers (issue_id, user_id) VALUES ({wa_iid}, {wa_uid}) ON CONFLICT DO NOTHING")
        .statement()
        .await?;
    create!(Comment {
        issue_id: item_a_id,
        author_id: dev.id,
        body_json: json!({"type":"doc","content":[]}),
        body_text: "Customer attached trace ID #991",
    })
    .await?;

    let merge_res = app
        .post(format!("/projects/{}/inbox/{}/merge", project.id, item_a_id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "target_issue_id": active_id }))
        .await;
    merge_res.assert_ok();
    let merge_body: Value = merge_res.json();
    assert_eq!(merge_body["moved_comments"], 1);
    assert_eq!(merge_body["moved_watchers"], 1);

    let item_a_after = Issue::find_or_fail(item_a_id).await?;
    assert_eq!(item_a_after.intake_status, Some(IntakeStatus::Merged));
    assert_eq!(item_a_after.merged_into_issue_id, Some(active_id));

    let target_comments = Comment::query().filter(Comment::issue_id.eq(active_id)).get().await?;
    assert_eq!(
        target_comments.len(),
        2,
        "original comment + merge context note moved to target"
    );
    let dup_link = IssueLink::query()
        .filter(
            IssueLink::source_issue_id.eq(item_a_id)
                & IssueLink::target_issue_id.eq(active_id)
                & IssueLink::link_type.eq(IssueLinkType::Duplicates),
        )
        .exists()
        .await?;
    assert!(dup_link);

    // Ingest Item B -> Snooze (past) -> Auto-Unsnooze -> Accept into Backlog
    let b_res = app
        .post(format!("/projects/{}/inbox", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "summary": "Billing invoice PDF alignment" }))
        .await;
    b_res.assert_status(201);
    let item_b_id = b_res.json()["issue"]["id"].as_u64().unwrap();

    let past_ts = laravel::now().timestamp().checked_sub(1.hours()).unwrap();
    app.post(format!("/projects/{}/inbox/{}/snooze", project.id, item_b_id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "snoozed_until": past_ts }))
        .await
        .assert_ok();
    assert_eq!(
        Issue::find_or_fail(item_b_id).await?.intake_status,
        Some(IntakeStatus::Snoozed)
    );

    let unsnooze_res = app
        .post(format!("/projects/{}/inbox/unsnooze-due", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({}))
        .await;
    unsnooze_res.assert_ok();
    assert_eq!(unsnooze_res.json()["unsnoozed_count"], 1);
    assert_eq!(
        Issue::find_or_fail(item_b_id).await?.intake_status,
        Some(IntakeStatus::Pending)
    );

    app.post(format!("/projects/{}/inbox/{}/accept", project.id, item_b_id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "assignee_id": dev.id }))
        .await
        .assert_ok();
    assert_eq!(
        Issue::find_or_fail(item_b_id).await?.intake_status,
        Some(IntakeStatus::Accepted)
    );

    // Now JQL sees 2 active issues (active_id + accepted item_b_id)
    let jql_after_accept = JqlExecutor::search_paginated(&admin, org_id, "project = INB", 1, 50)
        .await
        .unwrap();
    assert_eq!(jql_after_accept.total(), 2);

    // Ingest Item C -> Decline with reason -> remains excluded from Backlog
    let c_res = app
        .post(format!("/projects/{}/inbox", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "summary": "Out of scope widget" }))
        .await;
    c_res.assert_status(201);
    let item_c_id = c_res.json()["issue"]["id"].as_u64().unwrap();

    app.post(format!("/projects/{}/inbox/{}/decline", project.id, item_c_id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "reason": "Not aligned with Q3 goals" }))
        .await
        .assert_ok();
    let item_c = Issue::find_or_fail(item_c_id).await?;
    assert_eq!(item_c.intake_status, Some(IntakeStatus::Declined));
    assert_eq!(item_c.declined_reason.as_deref(), Some("Not aligned with Q3 goals"));

    let jql_final = JqlExecutor::search_paginated(&admin, org_id, "project = INB", 1, 50)
        .await
        .unwrap();
    assert_eq!(jql_final.total(), 2);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn dynamic_branching_forms_domain_guard_blueprint_launch_and_yaml_work(app: Application) -> laravel::Result<()> {
    let (admin, _dev, org_id) = setup_org_and_users().await?;
    let project = make_project(org_id, "FRM", "Forms & Blueprints", &admin).await?;

    let task_type = IssueType::query()
        .filter(IssueType::organization_id.eq(org_id) & IssueType::is_subtask.eq(false))
        .first()
        .await?
        .unwrap();

    // 1. Create a staging ProjectBlueprint to be auto-launched by the Form
    let bp_res = app
        .post("/blueprints")
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Campaign Launch Pack",
            "template": "scrum",
            "staging_data": {
                "tasks": [
                    { "ref_id": "t1", "summary": "Landing Page Copy", "issue_type_slug": "epic", "offset_days": 0, "duration_days": 2 },
                    { "ref_id": "t2", "summary": "Analytics QA", "issue_type_slug": "task", "parent_ref": "t1", "offset_days": 3, "duration_days": 4 }
                ],
                "links": [
                    { "from_ref": "t1", "to_ref": "t2", "link_type": "blocks" }
                ]
            }
        }))
        .await;
    bp_res.assert_status(201);
    let bp_id = bp_res.json()["blueprint"]["id"].as_u64().unwrap();

    // 2. Create public form with email domain allowlist, Blueprint Launch, and AND/OR branching rule
    let form_res = app
        .post(format!("/projects/{}/forms", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({
            "title": "Launch Request Intake",
            "issue_type_id": task_type.id,
            "public_enabled": true,
            "route_to_inbox": false,
            "blueprint_id": bp_id,
            "blueprint_launch_date_field": "start_date",
            "allowed_email_domains": ["acme.com"],
            "fields_config": [
                { "id": "f_summary", "source": "standard", "field_key": "summary", "label": "Summary", "required": true },
                { "id": "f_email", "source": "standard", "field_key": "reporter_email", "label": "Work Email", "required": true },
                { "id": "f_start", "source": "standard", "field_key": "start_date", "label": "Launch Date", "required": false }
            ],
            "branching_rules": [
                {
                    "match_mode": "all",
                    "conditions": [
                        { "field": "summary", "operator": "contains", "value": "Launch" }
                    ],
                    "route_to_inbox": true,
                    "set_labels": ["branch-matched"]
                }
            ]
        }))
        .await;
    form_res.assert_status(201);
    let form_json = form_res.json();
    let form_id = form_json["id"].as_u64().unwrap();
    let public_token = form_json["public_token"].as_str().unwrap().to_owned();

    // 3. Domain guard rejects unauthorized domain
    let bad_domain = app
        .post(format!("/intake/{public_token}"))
        .header("Accept", "application/json")
        .json(json!({
            "summary": "Unauthorized Launch",
            "reporter_email": "external@evil.org",
        }))
        .await;
    bad_domain.assert_status(422);

    // 4. Valid domain passes -> branching rule routes intake issue to Inbox AND Blueprint launches 2 tasks with relative dates!
    let good_sub = app
        .post(format!("/intake/{public_token}"))
        .header("Accept", "application/json")
        .json(json!({
            "summary": "Q4 Launch Request",
            "reporter_email": "pm@acme.com",
            "start_date": "2026-08-01",
        }))
        .await;
    good_sub.assert_status(201);
    let sub_body: Value = good_sub.json();
    assert_eq!(sub_body["routed_to"], "inbox");
    let launched_keys = sub_body["launched_issue_keys"].as_array().unwrap();
    assert_eq!(launched_keys.len(), 2);

    let intake_issue_id = sub_body["issue"]["id"].as_u64().unwrap();
    assert_eq!(
        Issue::find_or_fail(intake_issue_id).await?.intake_status,
        Some(IntakeStatus::Pending)
    );

    let launched_qa = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::summary.eq("Analytics QA"))
        .first()
        .await?
        .unwrap();
    assert_eq!(launched_qa.start_date, Some("2026-08-04".parse::<Date>().unwrap()));
    assert_eq!(launched_qa.due_date, Some("2026-08-08".parse::<Date>().unwrap()));

    // 5. Forms-as-Code YAML export + re-import round-trip!
    let export_res = app
        .get(format!("/projects/{}/forms/{}/export-yaml", project.id, form_id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .await;
    export_res.assert_ok();
    let yaml_text = export_res.json()["yaml"].as_str().unwrap().to_owned();
    assert!(yaml_text.contains("Launch Request Intake"));
    assert!(yaml_text.contains("acme.com"));

    let import_res = app
        .post(format!("/projects/{}/forms/import-yaml", project.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "yaml": yaml_text }))
        .await;
    import_res.assert_status(201);
    let imported = import_res.json()["form"].clone();
    assert_eq!(imported["title"], "Launch Request Intake");
    assert_eq!(imported["blueprint_id"], bp_id);

    Ok(())
}
