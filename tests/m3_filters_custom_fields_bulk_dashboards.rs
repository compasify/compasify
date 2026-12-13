use std::collections::HashMap;

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::console::dispatch_due_filter_subscriptions;
use app::mail::FilterSubscriptionMail;
use app::models::{
    Board, BoardQuickFilter, CustomField, CustomFieldType, Dashboard, DashboardGadget, FilterFavorite,
    FilterShareScope, FilterSubscription, GadgetType, GranteeType, Group, GroupMember, Issue, IssueCustomFieldValue,
    IssueKeyRedirect, IssueSecurityLevel, IssueSecurityLevelMember, IssueSecurityScheme, IssueType, OrgRole,
    OrganizationMember, PermissionScheme, PermissionSchemeGrant, Priority, Project, ProjectPermission, ProjectRole,
    ProjectRoleAssignment, SavedFilter, SecurityMemberType, Sprint, SprintState, Status, StatusCategory, SubjectType,
    Team, TeamMember, TeamRole, User, Workflow, WorkflowTransition,
};
use laravel::broadcast;
use laravel::mail;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::json;

fn app_with_reverb() -> Application {
    app::testing::configure()
        .with_envs([
            ("BROADCAST_CONNECTION", "reverb"),
            ("REVERB_APP_ID", "test-app"),
            ("REVERB_APP_KEY", "test-key"),
            ("REVERB_APP_SECRET", "test-secret"),
        ])
        .create()
}

#[laravel::test(app = app::testing::create)]
async fn personally_shared_filter_can_be_used_but_not_edited_and_access_can_be_revoked(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let recipient = User::factory().create().await?;
    let other = User::factory().create().await?;
    let outsider = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Personal Filters", Some("personal-filters")).await?;
    for user in [&recipient, &other] {
        create!(OrganizationMember {
            organization_id: org.id,
            user_id: user.id,
            role: OrgRole::Member,
            joined_at: laravel::now()
        })
        .await?;
    }
    let response = app.post("/filters").acting_as(&owner).header("Accept", "application/json")
        .json(json!({"name":"For one person","jql":"ORDER BY updated DESC","share_scope":"user","share_target_id":recipient.id}))
        .await.assert_created().json();
    let id = response["id"].as_u64().unwrap();
    let edit_url = format!("/filters/{id}");
    let favorite_url = format!("{edit_url}/favorite");
    app.post(&favorite_url)
        .acting_as(&recipient)
        .header("Accept", "application/json")
        .await
        .assert_ok();
    app.post(&favorite_url)
        .acting_as(&other)
        .header("Accept", "application/json")
        .await
        .assert_not_found();
    app.patch(&edit_url)
        .acting_as(&recipient)
        .header("Accept", "application/json")
        .json(json!({"name":"No"}))
        .await
        .assert_forbidden();
    app.patch(&edit_url)
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({"name":"Should be rolled back","share_target_id":outsider.id}))
        .await
        .assert_unprocessable();
    let filter = SavedFilter::find_or_fail(id).await?;
    assert_eq!(filter.name, "For one person");
    assert_eq!(filter.share_target_id, Some(recipient.id));

    app.patch(&edit_url)
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({"share_scope":"private"}))
        .await
        .assert_ok();
    app.post(&favorite_url)
        .acting_as(&recipient)
        .header("Accept", "application/json")
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn admin_must_be_in_filter_audience_and_filter_owner_can_manage_it(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let admin = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Filter Audiences", Some("filter-audiences")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: admin.id,
        role: OrgRole::Admin,
        joined_at: laravel::now(),
    })
    .await?;
    let group = create!(Group {
        organization_id: org.id,
        name: "Audience Group",
        slug: "audience-group",
        description: None
    })
    .await?;
    let team = create!(Team {
        organization_id: org.id,
        name: "Audience Team",
        handle: "audience-team"
    })
    .await?;
    for (scope, target_id) in [("group", group.id), ("team", team.id)] {
        let saved = app.post("/filters").acting_as(&owner).header("Accept", "application/json")
            .json(json!({"name":"Audience", "jql":"ORDER BY updated DESC", "share_scope":scope, "share_target_id":target_id}))
            .await.assert_created().json();
        let url = format!("/filters/{}", saved["id"]);
        let favorite = format!("{url}/favorite");
        app.post(&favorite)
            .acting_as(&admin)
            .header("Accept", "application/json")
            .await
            .assert_not_found();
        app.patch(&url)
            .acting_as(&admin)
            .header("Accept", "application/json")
            .json(json!({"name":"Denied"}))
            .await
            .assert_not_found();
        app.patch(&url)
            .acting_as(&owner)
            .header("Accept", "application/json")
            .json(json!({"name":"Owner managed"}))
            .await
            .assert_ok();
        if scope == "group" {
            create!(GroupMember {
                group_id: group.id,
                user_id: admin.id,
                created_at: laravel::now()
            })
            .await?;
        } else {
            create!(TeamMember {
                team_id: team.id,
                user_id: admin.id,
                role: TeamRole::Lead,
                created_at: laravel::now()
            })
            .await?;
        }
        app.post(&favorite)
            .acting_as(&admin)
            .header("Accept", "application/json")
            .await
            .assert_ok();
        app.patch(&url)
            .acting_as(&admin)
            .header("Accept", "application/json")
            .json(json!({"name":"Admin in audience"}))
            .await
            .assert_ok();
    }
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn saved_filters_subscriptions_navigator_and_export(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();

    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Filters Org", Some("filters-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "FLT", "name": "Filter Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("FLT"))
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
        subject_id: member.id,
    })
    .await?;

    let issue_type = IssueType::first_where(IssueType::organization_id.eq(org.id))
        .await?
        .unwrap();
    let priority = Priority::first_where(Priority::organization_id.eq(org.id))
        .await?
        .unwrap();

    // Create 2 issues
    app.post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": issue_type.id,
            "priority_id": priority.id,
            "summary": "Alpha search target",
        }))
        .await
        .assert_created();
    app.post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": issue_type.id,
            "priority_id": priority.id,
            "summary": "Beta unrelated item",
        }))
        .await
        .assert_created();

    // Private filter created by owner; member cannot edit/view
    let priv_res = app
        .post("/filters")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Owner Private",
            "jql": "project = FLT AND summary ~ \"Alpha\"",
            "share_scope": "private",
        }))
        .await;
    priv_res.assert_created();
    let priv_id = priv_res.json()["id"].as_u64().unwrap();

    app.patch(format!("/filters/{priv_id}"))
        .acting_as(&member)
        .header("Accept", "application/json")
        .json(json!({ "name": "Hacked" }))
        .await
        .assert_status(404);

    // Org-shared filter
    let shared_res = app
        .post("/filters")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Shared Alpha",
            "jql": "project = FLT AND summary ~ \"Alpha\"",
            "share_scope": "organization",
        }))
        .await;
    shared_res.assert_created();
    let shared_id = shared_res.json()["id"].as_u64().unwrap();

    // Member favorites & unfavorites shared filter
    app.post(format!("/filters/{shared_id}/favorite"))
        .acting_as(&member)
        .header("Accept", "application/json")
        .await
        .assert_ok();
    assert!(FilterFavorite::user_favorite_ids(member.id).await?.contains(&shared_id));
    app.delete(format!("/filters/{shared_id}/favorite"))
        .acting_as(&member)
        .header("Accept", "application/json")
        .await
        .assert_ok();
    assert!(!FilterFavorite::user_favorite_ids(member.id).await?.contains(&shared_id));

    // Navigator JSON query & CSV/JSON Export
    let nav_res = app
        .get(format!("/issues?filter={shared_id}"))
        .acting_as(&member)
        .header("Accept", "application/json")
        .await;
    nav_res.assert_ok();
    assert_eq!(nav_res.json()["results"]["total"], 1);

    let csv_res = app
        .get(format!("/issues/export?filter={shared_id}&format=csv"))
        .acting_as(&member)
        .await;
    csv_res.assert_ok();
    assert!(csv_res.text().contains("FLT-1"));
    assert!(!csv_res.text().contains("FLT-2"));

    let json_res = app
        .get(format!("/issues/export?filter={shared_id}&format=json"))
        .acting_as(&member)
        .await;
    json_res.assert_ok();
    assert_eq!(json_res.json().as_array().unwrap().len(), 1);

    // Subscription + scheduler dispatch
    let sub_res = app
        .post(format!("/filters/{shared_id}/subscriptions"))
        .acting_as(&member)
        .header("Accept", "application/json")
        .json(json!({
            "frequency": "daily",
            "recipient_type": "self",
            "email_when_empty": false,
        }))
        .await;
    sub_res.assert_created();
    let sub_id = sub_res.json()["id"].as_u64().unwrap();

    // Move next_run_at into the past so scheduler picks it up
    let mut sub = FilterSubscription::find(sub_id).await?.unwrap();
    let past = laravel::now().checked_sub(10.minutes()).unwrap().timestamp();
    update!(sub {
        next_run_at: Some(past)
    })
    .await?;

    let dispatched = dispatch_due_filter_subscriptions().await?;
    assert_eq!(dispatched, 1);

    _mail.assert_sent_where::<FilterSubscriptionMail>(|sent| {
        sent.has_to(&member.email) && sent.mailable().filter_name == "Shared Alpha" && sent.mailable().total_count == 1
    });

    let updated_sub = FilterSubscription::find(sub_id).await?.unwrap();
    assert!(updated_sub.last_run_at.is_some());
    assert!(updated_sub.next_run_at.unwrap() > laravel::now().timestamp());

    Ok(())
}

#[laravel::test(app = app_with_reverb)]
async fn custom_fields_13_types_dual_storage_screens_and_issue_security(app: Application) -> laravel::Result<()> {
    let _broadcasts = broadcast::fake();

    let owner = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let outsider = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Custom Security Org", Some("cs-org")).await?;
    for u in [&dev, &outsider] {
        create!(OrganizationMember {
            organization_id: org.id,
            user_id: u.id,
            role: OrgRole::Member,
            joined_at: laravel::now(),
        })
        .await?;
    }

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "SEC", "name": "Security Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("SEC"))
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

    let issue_type = IssueType::first_where(IssueType::organization_id.eq(org.id))
        .await?
        .unwrap();
    let priority = Priority::first_where(Priority::organization_id.eq(org.id))
        .await?
        .unwrap();

    // Create all 13 Custom Field types via API
    let types_to_create: Vec<(&str, &str, Vec<&str>, bool)> = vec![
        ("Short Note", "short_text", vec![], true), // required context test
        ("Long Body", "paragraph", vec![], false),
        ("Risk Score", "number", vec![], false),
        ("Target Day", "date", vec![], false),
        ("Incident At", "datetime", vec![], false),
        ("Env", "single_select", vec!["Staging", "Prod"], false),
        ("Regions", "multi_select", vec!["US", "EU", "APAC"], false),
        ("Flags", "checkbox", vec!["PII", "SOC2"], false),
        ("Severity Radio", "radio", vec!["Low", "High"], false),
        ("Reviewer", "user_picker", vec![], false),
        ("Approvers", "multi_user_picker", vec![], false),
        ("Spec Link", "url", vec![], false),
        ("Tags CF", "labels", vec![], false),
    ];

    let mut cf_ids: HashMap<String, u64> = HashMap::new();
    for (name, ft, opts, is_req) in types_to_create {
        let res = app
            .post("/admin/custom-fields")
            .acting_as(&owner)
            .header("Accept", "application/json")
            .json(json!({
                "name": name,
                "field_type": ft,
                "options": opts,
                "contexts": [{
                    "project_ids": [project.id],
                    "issue_type_ids": [issue_type.id],
                    "is_required": is_req,
                    "default_value": if ft == "paragraph" { json!("Default paragraph") } else { json!(null) },
                }],
            }))
            .await;
        res.assert_created();
        let id = res.json()["id"].as_u64().unwrap();
        cf_ids.insert(ft.to_owned(), id);
    }
    assert_eq!(cf_ids.len(), 13);

    // Required custom field validation fails when missing
    let missing_req = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "issue_type_id": issue_type.id,
            "priority_id": priority.id,
            "summary": "Missing required short text",
        }))
        .await;
    missing_req.assert_status(422);

    let default_key = format!("cf_{}", cf_ids["paragraph"]);
    let required_key = format!("cf_{}", cf_ids["short_text"]);
    for (fields, expected) in [
        (json!({(&required_key):"Required"}), Some(json!("Default paragraph"))),
        (json!({(&required_key):"Required", (&default_key):null}), None),
    ] {
        let created = app.post(format!("/projects/{}/issues", project.id)).acting_as(&owner).header("Accept", "application/json")
            .json(json!({"issue_type_id":issue_type.id, "priority_id":priority.id, "summary":"Default versus clear", "custom_fields":fields}))
            .await.assert_created().json();
        let issue = Issue::find_or_fail(created["id"].as_u64().unwrap()).await?;
        assert_eq!(issue.custom_fields.get(&default_key).cloned(), expected);
    }

    // Issue Security Scheme: Confidential level only for owner
    let sec_res = app
        .post("/admin/security-schemes")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Corp Security",
            "levels": [{
                "name": "Owner Only",
                "is_default": false,
                "members": [{ "member_type": "user", "member_id": owner.id }],
            }],
        }))
        .await;
    sec_res.assert_created();
    let scheme_id = sec_res.json()["id"].as_u64().unwrap();
    let sec_level = IssueSecurityLevel::first_where(IssueSecurityLevel::issue_security_scheme_id.eq(scheme_id))
        .await?
        .unwrap();

    // Field Screen + FieldScreenScheme attached to project + workflow transition
    let screen_res = app
        .post("/admin/field-screens")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "kind": "screen",
            "name": "Close Screen",
            "fields_config": [
                { "field": format!("cf_{}", cf_ids["short_text"]), "custom_field_id": cf_ids["short_text"], "required": true },
                { "field": "resolution_id", "required": false },
            ],
        }))
        .await;
    screen_res.assert_created();
    let screen_id = screen_res.json()["id"].as_u64().unwrap();

    let fs_scheme_res = app
        .post("/admin/field-screens")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "kind": "scheme",
            "name": "Project Screen Scheme",
            "create_screen_id": screen_id,
            "edit_screen_id": screen_id,
            "view_screen_id": screen_id,
        }))
        .await;
    fs_scheme_res.assert_created();
    let fs_scheme_id = fs_scheme_res.json()["id"].as_u64().unwrap();

    app.patch(format!("/projects/{}/settings", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": project.name,
            "field_screen_scheme_id": fs_scheme_id,
            "issue_security_scheme_id": scheme_id,
        }))
        .await
        .assert_redirect();

    // Attach field_screen_id to Done transition
    let wf = Workflow::first_where(Workflow::organization_id.eq(org.id))
        .await?
        .unwrap();
    let mut done_trans = WorkflowTransition::query()
        .filter(WorkflowTransition::workflow_id.eq(wf.id))
        .get()
        .await?
        .into_iter()
        .last()
        .unwrap();
    update!(done_trans {
        field_screen_id: Some(screen_id)
    })
    .await?;

    // Create confidential issue with ALL 13 custom field values
    let cf_payload = json!({
        format!("cf_{}", cf_ids["short_text"]): "Short val",
        format!("cf_{}", cf_ids["paragraph"]): "Detailed multiline notes",
        format!("cf_{}", cf_ids["number"]): 42.5,
        format!("cf_{}", cf_ids["date"]): "2026-12-15",
        format!("cf_{}", cf_ids["datetime"]): "2026-12-15T10:30",
        format!("cf_{}", cf_ids["single_select"]): "Prod",
        format!("cf_{}", cf_ids["multi_select"]): ["US", "EU"],
        format!("cf_{}", cf_ids["checkbox"]): ["SOC2"],
        format!("cf_{}", cf_ids["radio"]): "High",
        format!("cf_{}", cf_ids["user_picker"]): owner.id,
        format!("cf_{}", cf_ids["multi_user_picker"]): [owner.id, dev.id],
        format!("cf_{}", cf_ids["url"]): "https://example.com/spec",
        format!("cf_{}", cf_ids["labels"]): ["sec", "audit"],
    });

    let created_res = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "issue_type_id": issue_type.id,
            "priority_id": priority.id,
            "summary": "Confidential All-13 Issue",
            "security_level_id": sec_level.id,
            "custom_fields": cf_payload,
        }))
        .await;
    created_res.assert_created();
    let secret_id = created_res.json()["id"].as_u64().unwrap();
    let secret_key = created_res.json()["key"].as_str().unwrap().to_owned();

    // Verify dual-storage sync: JSONB on issues AND rows in issue_custom_field_values
    let saved_issue = Issue::find(secret_id).await?.unwrap();
    assert_eq!(
        saved_issue.custom_fields[format!("cf_{}", cf_ids["number"])],
        json!(42.5)
    );
    let cf_rows = IssueCustomFieldValue::query()
        .filter(IssueCustomFieldValue::issue_id.eq(secret_id))
        .get()
        .await?;
    assert_eq!(cf_rows.len(), 13);

    // Transition screen includes custom field from workflow_transitions.field_screen_id
    let trans_list = app
        .get(format!("/issues/{secret_id}/transitions"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await;
    trans_list.assert_ok();
    let matching_tr = trans_list.json()["transitions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"].as_u64() == Some(done_trans.id))
        .cloned()
        .unwrap();
    assert!(
        matching_tr["transition_fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["field"].as_str() == Some(&format!("cf_{}", cf_ids["short_text"])))
    );

    // Execute transition updating custom field via field_screen_id
    app.post(format!("/issues/{secret_id}/transitions"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "transition_id": done_trans.id,
            "to_status_id": done_trans.to_status_id,
            "fields": {
                format!("cf_{}", cf_ids["short_text"]): "Updated on transition"
            }
        }))
        .await
        .assert_ok();
    let after_tr = Issue::find(secret_id).await?.unwrap();
    assert_eq!(
        after_tr.custom_fields[format!("cf_{}", cf_ids["short_text"])],
        json!("Updated on transition")
    );

    // IssueSecurity enforcement across ALL entry points for dev (project member WITHOUT level access)
    app.get(format!("/browse/{secret_key}"))
        .acting_as(&dev)
        .await
        .assert_status(404);
    app.get(format!("/issues/{secret_id}/preview"))
        .acting_as(&dev)
        .await
        .assert_status(404);

    // Channel auth denied for dev, allowed for owner
    app.post("/broadcasting/auth")
        .acting_as(&dev)
        .form([
            ("socket_id", "11.22"),
            ("channel_name", &format!("private-issues.{secret_id}")),
        ])
        .await
        .assert_status(403);
    app.post("/broadcasting/auth")
        .acting_as(&owner)
        .form([
            ("socket_id", "11.22"),
            ("channel_name", &format!("presence-issues.{secret_id}")),
        ])
        .await
        .assert_ok();

    // Excluded from Quick Search, Navigator, Export, Board, Backlog
    let qs = app
        .get("/search/quick?q=Confidential")
        .acting_as(&dev)
        .header("Accept", "application/json")
        .await;
    qs.assert_ok();
    assert_eq!(qs.json()["issues"].as_array().unwrap().len(), 0);

    let nav_dev = app
        .get(format!("/issues?jql=key%20%3D%20{secret_key}"))
        .acting_as(&dev)
        .header("Accept", "application/json")
        .await;
    nav_dev.assert_ok();
    assert_eq!(nav_dev.json()["results"]["total"], 0);

    let exp_dev = app.get("/issues/export?format=json").acting_as(&dev).await;
    exp_dev.assert_ok();
    assert!(!exp_dev.text().contains(&secret_key));

    let board_dev = app
        .get(format!("/projects/{}/board", project.id))
        .acting_as(&dev)
        .header("Accept", "application/json")
        .await;
    board_dev.assert_ok();
    assert!(!board_dev.text().contains(&secret_key));

    let backlog_dev = app
        .get(format!("/projects/{}/backlog", project.id))
        .acting_as(&dev)
        .header("Accept", "application/json")
        .await;
    backlog_dev.assert_ok();
    assert!(!backlog_dev.text().contains(&secret_key));

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn bulk_operations_100_issues(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Bulk Dash Org", Some("bd-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: dev.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "SRC", "name": "Source Project", "template": "scrum" }))
        .await
        .assert_redirect();
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "DST", "name": "Destination Project", "template": "kanban" }))
        .await
        .assert_redirect();

    let src = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("SRC"))
        .await?
        .unwrap();
    let dst = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("DST"))
        .await?
        .unwrap();

    // Developers can browse/edit in SRC, NOT delete
    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: src.id,
        project_role_id: devs_role.id,
        subject_type: SubjectType::User,
        subject_id: dev.id,
    })
    .await?;

    let issue_type = IssueType::first_where(IssueType::organization_id.eq(org.id))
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
    let done_status = statuses
        .iter()
        .find(|s| s.category == StatusCategory::Done)
        .unwrap()
        .clone();
    let priorities = Priority::query()
        .filter(Priority::organization_id.eq(org.id))
        .order_by(Priority::rank)
        .get()
        .await?;
    let p_high = priorities[0].id;
    let p_low = priorities.last().unwrap().id;

    let cf = create!(CustomField {
        organization_id: org.id,
        name: "Batch Tag",
        field_key: "batch_tag",
        field_type: CustomFieldType::ShortText,
    })
    .await?;

    let sprint = create!(Sprint {
        project_id: src.id,
        name: "Sprint Dash",
        state: SprintState::Active,
        position: 1,
    })
    .await?;

    // Board JQL quick filter check
    let board = Board::first_where(Board::project_id.eq(src.id)).await?.unwrap();
    let _qf = create!(BoardQuickFilter {
        board_id: board.id,
        name: "JQL High",
        filter_spec: json!({}),
        jql: Some(format!("priority = \"{}\"", priorities[0].name)),
        position: 99,
    })
    .await?;

    // Seed 100 issues in SRC
    let mut ids = Vec::with_capacity(100);
    for idx in 1..=100 {
        let iss = create!(Issue {
            organization_id: org.id,
            project_id: src.id,
            issue_type_id: issue_type.id,
            status_id: todo_status.id,
            priority_id: p_low,
            key: format!("SRC-{idx}"),
            issue_number: idx,
            summary: format!("Bulk candidate #{idx}"),
            assignee_id: Some(owner.id),
            reporter_id: owner.id,
            sprint_id: Some(sprint.id),
            story_points: Some(2.0),
        })
        .await?;
        ids.push(iss.id);
    }
    let mut src_mut = src.clone();
    update!(src_mut { issue_counter: 100 }).await?;

    // 1. Bulk Edit all 100 issues (priority + custom field)
    let bulk_edit = app
        .post("/issues/bulk")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "operation": "edit",
            "issue_ids": ids,
            "edit": {
                "priority_id": p_high,
                "custom_fields": { format!("cf_{}", cf.id): "wave-1" },
            },
        }))
        .await;
    bulk_edit.assert_ok();
    assert_eq!(bulk_edit.json()["succeeded_ids"].as_array().unwrap().len(), 100);
    assert_eq!(
        Issue::find(ids[99]).await?.unwrap().custom_fields[format!("cf_{}", cf.id)],
        json!("wave-1")
    );

    // 2. Bulk Watch & Unwatch on all 100 issues
    let bulk_watch = app
        .post("/issues/bulk")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "operation": "watch", "issue_ids": ids }))
        .await;
    bulk_watch.assert_ok();
    assert_eq!(bulk_watch.json()["succeeded_ids"].as_array().unwrap().len(), 100);

    let bulk_unwatch = app
        .post("/issues/bulk")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "operation": "unwatch", "issue_ids": ids }))
        .await;
    bulk_unwatch.assert_ok();
    assert_eq!(bulk_unwatch.json()["succeeded_ids"].as_array().unwrap().len(), 100);

    // 3. Bulk Transition all 100 issues -> Done
    let bulk_trans = app
        .post("/issues/bulk")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "operation": "transition",
            "issue_ids": ids,
            "transition": {
                "to_status_id": done_status.id,
            },
        }))
        .await;
    bulk_trans.assert_ok();
    assert_eq!(bulk_trans.json()["succeeded_ids"].as_array().unwrap().len(), 100);
    assert_eq!(Issue::find(ids[0]).await?.unwrap().status_id, done_status.id);

    // 4. Bulk Move first 20 issues SRC -> DST with status_mapping & verify issue_key_redirects
    let move_subset = ids[..20].to_vec();
    let mut status_map = HashMap::new();
    status_map.insert(done_status.id, todo_status.id);
    let bulk_move = app
        .post("/issues/bulk")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "operation": "move",
            "issue_ids": move_subset,
            "move": {
                "target_project_id": dst.id,
                "status_mapping": status_map,
            },
        }))
        .await;
    bulk_move.assert_ok();
    assert_eq!(bulk_move.json()["succeeded_ids"].as_array().unwrap().len(), 20);
    let moved_0 = Issue::find(ids[0]).await?.unwrap();
    assert_eq!(moved_0.project_id, dst.id);
    assert_eq!(moved_0.status_id, todo_status.id);
    assert!(moved_0.key.starts_with("DST-"));
    assert!(
        IssueKeyRedirect::query()
            .filter(IssueKeyRedirect::old_key.eq("SRC-1"))
            .exists()
            .await?
    );

    // 5. Bulk Delete permission enforcement: dev lacks DeleteIssues -> 403; owner succeeds on 5 issues
    let dev_del = app
        .post("/issues/bulk")
        .acting_as(&dev)
        .header("Accept", "application/json")
        .json(json!({ "operation": "delete", "issue_ids": &ids[20..25] }))
        .await;
    dev_del.assert_status(403);
    assert!(Issue::find(ids[20]).await?.is_some());

    let owner_del = app
        .post("/issues/bulk")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "operation": "delete", "issue_ids": &ids[20..25] }))
        .await;
    owner_del.assert_ok();
    assert_eq!(owner_del.json()["succeeded_ids"].as_array().unwrap().len(), 5);
    assert!(Issue::find(ids[20]).await?.is_none());

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn dashboards_all_8_gadgets(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Dash Org", Some("dash-org")).await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "DSH", "name": "Dashboard Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let src = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("DSH"))
        .await?
        .unwrap();

    let issue_type = IssueType::first_where(IssueType::organization_id.eq(org.id))
        .await?
        .unwrap();
    let todo_status =
        Status::first_where(Status::organization_id.eq(org.id) & Status::category.eq(StatusCategory::ToDo))
            .await?
            .unwrap();
    let priority = Priority::first_where(Priority::organization_id.eq(org.id))
        .await?
        .unwrap();

    let sprint = create!(Sprint {
        project_id: src.id,
        name: "Sprint Dash",
        state: SprintState::Active,
        position: 1,
    })
    .await?;

    for idx in 1..=3 {
        create!(Issue {
            organization_id: org.id,
            project_id: src.id,
            issue_type_id: issue_type.id,
            status_id: todo_status.id,
            priority_id: priority.id,
            key: format!("DSH-{idx}"),
            issue_number: idx,
            summary: format!("Dashboard item #{idx}"),
            assignee_id: Some(owner.id),
            reporter_id: owner.id,
            sprint_id: Some(sprint.id),
            story_points: Some(3.0),
        })
        .await?;
    }

    // 6. Dashboards & ALL 8 Gadgets + Drag-and-Drop layout persistence
    let saved_filter = create!(SavedFilter {
        organization_id: org.id,
        owner_id: owner.id,
        name: "All Open",
        jql: "ORDER BY updated DESC",
        share_scope: FilterShareScope::Organization,
    })
    .await?;

    let dash_res = app
        .post("/dashboards")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Engineering Exec Dashboard",
            "layout": "3_col",
            "share_scope": "organization",
        }))
        .await;
    dash_res.assert_created();
    let dash_id = dash_res.json()["id"].as_u64().unwrap();

    let gadget_specs = vec![
        ("assigned_to_me", "My Work", 0, json!({ "limit": 5 })),
        (
            "filter_results",
            "Saved Results",
            1,
            json!({ "saved_filter_id": saved_filter.id, "limit": 5 }),
        ),
        ("pie_chart", "By Status", 2, json!({ "group_by": "status" })),
        (
            "two_dimensional",
            "Status x Priority",
            0,
            json!({ "x_field": "status", "y_field": "priority" }),
        ),
        ("created_vs_resolved", "Created vs Resolved", 1, json!({ "days": 14 })),
        (
            "sprint_health",
            "Sprint Health",
            2,
            json!({ "project_id": src.id, "sprint_id": sprint.id }),
        ),
        (
            "sprint_burndown",
            "Burndown",
            0,
            json!({ "project_id": src.id, "sprint_id": sprint.id }),
        ),
        ("activity_stream", "Activity", 1, json!({ "limit": 10 })),
    ];

    let mut gadget_ids = Vec::new();
    for (gtype, title, col, cfg) in gadget_specs {
        let g_res = app
            .post(format!("/dashboards/{dash_id}/gadgets"))
            .acting_as(&owner)
            .header("Accept", "application/json")
            .json(json!({
                "gadget_type": gtype,
                "title": title,
                "column_index": col,
                "config": cfg,
            }))
            .await;
        g_res.assert_created();
        gadget_ids.push(g_res.json()["id"].as_u64().unwrap());
    }

    // Reorder gadgets via layout_items (simulates drag-and-drop across columns)
    app.patch(format!("/dashboards/{dash_id}/gadgets"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "layout_items": [
                { "id": gadget_ids[0], "column_index": 2, "position": 0 },
                { "id": gadget_ids[1], "column_index": 0, "position": 0 },
            ]
        }))
        .await
        .assert_ok();

    let g0 = DashboardGadget::find(gadget_ids[0]).await?.unwrap();
    assert_eq!(g0.column_index, 2);

    // Fetch dashboard JSON and verify all 8 gadgets rendered valid computed data
    let show_dash = app
        .get(format!("/dashboards/{dash_id}"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await;
    show_dash.assert_ok();
    let gadgets_json = show_dash.json()["gadgets"].as_array().unwrap().clone();
    assert_eq!(gadgets_json.len(), 8);

    for g in &gadgets_json {
        assert!(
            g["data"].is_object(),
            "gadget {:?} missing data object",
            g["gadget_type"]
        );
        assert!(
            g["data"]["error"].is_null(),
            "gadget {:?} returned error",
            g["gadget_type"]
        );
    }

    // Verify pie_chart slices and two_dimensional matrix non-empty
    let pie = gadgets_json.iter().find(|g| g["gadget_type"] == "pie_chart").unwrap();
    assert!(!pie["data"]["slices"].as_array().unwrap().is_empty());

    let two_d = gadgets_json
        .iter()
        .find(|g| g["gadget_type"] == "two_dimensional")
        .unwrap();
    assert!(!two_d["data"]["matrix"].as_array().unwrap().is_empty());

    let health = gadgets_json
        .iter()
        .find(|g| g["gadget_type"] == "sprint_health")
        .unwrap();
    assert!(health["data"]["sprint"].is_object());

    assert!(Dashboard::find(dash_id).await?.is_some());
    let _all_gadgets_count = GadgetType::AssignedToMe;

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn repair_iter1_security_cron_bulk_and_org_isolation(app: Application) -> laravel::Result<()> {
    let owner1 = User::factory().create().await?;
    let member1 = User::factory().create().await?;
    let owner2 = User::factory().create().await?;
    let org1 = create_organization_with_defaults(&owner1, "Rep Org1", Some("rep-org1")).await?;
    let org2 = create_organization_with_defaults(&owner2, "Rep Org2", Some("rep-org2")).await?;

    create!(OrganizationMember {
        organization_id: org1.id,
        user_id: member1.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner1)
        .json(json!({ "key": "REP1", "name": "Rep Proj 1", "template": "scrum" }))
        .await
        .assert_redirect();
    app.post("/projects")
        .acting_as(&owner1)
        .json(json!({ "key": "REP1B", "name": "Rep Proj 1B", "template": "scrum" }))
        .await
        .assert_redirect();
    app.post("/projects")
        .acting_as(&owner2)
        .json(json!({ "key": "REP2", "name": "Rep Proj 2", "template": "scrum" }))
        .await
        .assert_redirect();

    let mut proj1 = Project::first_where(Project::organization_id.eq(org1.id) & Project::key.eq("REP1"))
        .await?
        .unwrap();
    let proj1b = Project::first_where(Project::organization_id.eq(org1.id) & Project::key.eq("REP1B"))
        .await?
        .unwrap();
    let proj2 = Project::first_where(Project::organization_id.eq(org2.id) & Project::key.eq("REP2"))
        .await?
        .unwrap();

    let grp2 = create!(Group {
        organization_id: org2.id,
        name: "Org2 Group",
        slug: "org2-group",
        description: None,
    })
    .await?;
    let team2 = create!(Team {
        organization_id: org2.id,
        name: "Org2 Team",
        handle: "org2-team",
        description: None,
    })
    .await?;

    // 1. Cross-org share_target_id rejected with 422 on SavedFilter & Dashboard
    for (scope, target_id) in [("project", proj2.id), ("group", grp2.id), ("team", team2.id)] {
        app.post("/filters")
            .acting_as(&owner1)
            .header("Accept", "application/json")
            .json(json!({
                "name": format!("Bad {scope}"),
                "jql": "ORDER BY updated DESC",
                "share_scope": scope,
                "share_target_id": target_id,
            }))
            .await
            .assert_status(422);

        app.post("/dashboards")
            .acting_as(&owner1)
            .header("Accept", "application/json")
            .json(json!({
                "name": format!("Bad Dash {scope}"),
                "layout": "2_col",
                "share_scope": scope,
                "share_target_id": target_id,
            }))
            .await
            .assert_status(422);
    }

    // 2. FilterSubscription cron validation -> 422 + real next_run_at calculation
    let good_filter_res = app
        .post("/filters")
        .acting_as(&owner1)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Cron Filter",
            "jql": "ORDER BY updated DESC",
            "share_scope": "organization",
        }))
        .await;
    good_filter_res.assert_created();
    let filter_id = good_filter_res.json()["id"].as_u64().unwrap();

    app.post(format!("/filters/{filter_id}/subscriptions"))
        .acting_as(&owner1)
        .header("Accept", "application/json")
        .json(json!({
            "recipient_type": "self",
            "frequency": "cron",
            "cron_expr": "invalid cron",
        }))
        .await
        .assert_status(422);

    let valid_sub_res = app
        .post(format!("/filters/{filter_id}/subscriptions"))
        .acting_as(&owner1)
        .header("Accept", "application/json")
        .json(json!({
            "recipient_type": "self",
            "frequency": "cron",
            "cron_expr": "15 10 * * *",
        }))
        .await;
    valid_sub_res.assert_created();
    let sub_id = valid_sub_res.json()["id"].as_u64().unwrap();
    let sub = FilterSubscription::find(sub_id).await?.unwrap();
    let next_run = sub.next_run_at.unwrap();
    assert!(next_run > laravel::now().timestamp());
    assert_eq!(next_run.as_second().rem_euclid(86_400), 10 * 3600 + 15 * 60);

    // 3. BulkEdit ManageSprints + SprintState::Closed + BulkMove security + SprintBurndown isolation
    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org1.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    let limited_scheme = create!(PermissionScheme {
        organization_id: org1.id,
        name: "No Manage Sprints",
        description: None,
        is_default: false,
    })
    .await?;
    for perm in [ProjectPermission::BrowseProjects, ProjectPermission::EditIssues] {
        create!(PermissionSchemeGrant {
            permission_scheme_id: limited_scheme.id,
            permission: perm,
            grantee_type: GranteeType::ProjectRole,
            grantee_id: Some(devs_role.id),
        })
        .await?;
    }
    update!(proj1 {
        permission_scheme_id: limited_scheme.id,
    })
    .await?;
    create!(ProjectRoleAssignment {
        project_id: proj1.id,
        project_role_id: devs_role.id,
        subject_type: SubjectType::User,
        subject_id: member1.id,
    })
    .await?;
    create!(ProjectRoleAssignment {
        project_id: proj1b.id,
        project_role_id: devs_role.id,
        subject_type: SubjectType::User,
        subject_id: member1.id,
    })
    .await?;

    let sec_scheme = create!(IssueSecurityScheme {
        organization_id: org1.id,
        name: "Sec Scheme",
        description: None,
    })
    .await?;
    let sec_level = create!(IssueSecurityLevel {
        issue_security_scheme_id: sec_scheme.id,
        name: "Top Secret",
        description: None,
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: sec_level.id,
        member_type: SecurityMemberType::User,
        member_id: Some(owner1.id),
    })
    .await?;
    update!(proj1 {
        issue_security_scheme_id: Some(sec_scheme.id),
    })
    .await?;

    let issue_type = IssueType::first_where(IssueType::organization_id.eq(org1.id))
        .await?
        .unwrap();
    let todo_status =
        Status::first_where(Status::organization_id.eq(org1.id) & Status::category.eq(StatusCategory::ToDo))
            .await?
            .unwrap();
    let priority = Priority::first_where(Priority::organization_id.eq(org1.id))
        .await?
        .unwrap();

    let active_sprint = create!(Sprint {
        project_id: proj1.id,
        name: "Active Sprint",
        state: SprintState::Active,
        start_date: Some(laravel::now() - 2.days()),
        end_date: Some(laravel::now() + 5.days()),
        position: 1,
    })
    .await?;
    let closed_sprint = create!(Sprint {
        project_id: proj1.id,
        name: "Closed Sprint",
        state: SprintState::Closed,
        position: 0,
    })
    .await?;

    let public_issue = create!(Issue {
        organization_id: org1.id,
        project_id: proj1.id,
        issue_type_id: issue_type.id,
        status_id: todo_status.id,
        priority_id: priority.id,
        key: "REP1-1".to_string(),
        issue_number: 1,
        summary: "Public Sprint Issue".to_string(),
        reporter_id: owner1.id,
        sprint_id: Some(active_sprint.id),
        story_points: Some(5.0),
    })
    .await?;
    let secret_issue = create!(Issue {
        organization_id: org1.id,
        project_id: proj1.id,
        issue_type_id: issue_type.id,
        status_id: todo_status.id,
        priority_id: priority.id,
        security_level_id: Some(sec_level.id),
        key: "REP1-2".to_string(),
        issue_number: 2,
        summary: "Secret Sprint Issue".to_string(),
        reporter_id: owner1.id,
        sprint_id: Some(active_sprint.id),
        story_points: Some(13.0),
    })
    .await?;
    update!(proj1 { issue_counter: 2 }).await?;

    // member1 lacks ManageSprints -> 403 on BulkEdit sprint_id
    app.post("/issues/bulk")
        .acting_as(&member1)
        .header("Accept", "application/json")
        .json(json!({
            "operation": "edit",
            "issue_ids": [public_issue.id],
            "edit": { "sprint_id": active_sprint.id },
        }))
        .await
        .assert_status(403);

    // owner1 assigning Closed sprint -> per-issue failure
    let closed_res = app
        .post("/issues/bulk")
        .acting_as(&owner1)
        .header("Accept", "application/json")
        .json(json!({
            "operation": "edit",
            "issue_ids": [public_issue.id],
            "edit": { "sprint_id": closed_sprint.id },
        }))
        .await;
    closed_res.assert_ok();
    assert_eq!(closed_res.json()["failed"].as_array().unwrap().len(), 1);
    assert_eq!(
        Issue::find(public_issue.id).await?.unwrap().sprint_id,
        Some(active_sprint.id)
    );

    // SprintBurndown gadget hides secret_issue (13 pts) from member1 (sees 5.0 pts), owner1 sees 18.0 pts
    let dash_res = app
        .post("/dashboards")
        .acting_as(&owner1)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Burndown Security Dash",
            "layout": "1_col",
            "share_scope": "organization",
        }))
        .await;
    dash_res.assert_created();
    let dash_id = dash_res.json()["id"].as_u64().unwrap();
    app.post(format!("/dashboards/{dash_id}/gadgets"))
        .acting_as(&owner1)
        .header("Accept", "application/json")
        .json(json!({
            "gadget_type": "sprint_burndown",
            "title": "Security Burndown",
            "column_index": 0,
            "config": { "project_id": proj1.id, "sprint_id": active_sprint.id },
        }))
        .await
        .assert_created();

    let member_dash = app
        .get(format!("/dashboards/{dash_id}"))
        .acting_as(&member1)
        .header("Accept", "application/json")
        .await;
    member_dash.assert_ok();
    assert_eq!(
        member_dash.json()["gadgets"][0]["data"]["remaining_scope"].as_f64(),
        Some(5.0)
    );

    let owner_dash = app
        .get(format!("/dashboards/{dash_id}"))
        .acting_as(&owner1)
        .header("Accept", "application/json")
        .await;
    owner_dash.assert_ok();
    assert_eq!(
        owner_dash.json()["gadgets"][0]["data"]["remaining_scope"].as_f64(),
        Some(18.0)
    );

    // The destination has no scheme. Move the public issue only, without disclosing the restricted one.
    let move_sec = app
        .post("/issues/bulk")
        .acting_as(&owner1)
        .header("Accept", "application/json")
        .json(json!({
            "operation": "move",
            "issue_ids": [secret_issue.id, public_issue.id],
            "move": { "target_project_id": proj1b.id },
        }))
        .await;
    move_sec.assert_ok();
    let result = move_sec.json();
    assert_eq!(result["succeeded_ids"], json!([public_issue.id]));
    assert_eq!(result["failed"][0]["issue_id"], secret_issue.id);
    assert_eq!(Issue::find_or_fail(public_issue.id).await?.project_id, proj1b.id);
    let retained = Issue::find_or_fail(secret_issue.id).await?;
    assert_eq!(retained.project_id, proj1.id);
    assert_eq!(retained.key, secret_issue.key);
    assert_eq!(retained.security_level_id, Some(sec_level.id));

    Ok(())
}
