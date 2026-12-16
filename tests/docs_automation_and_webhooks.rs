#![recursion_limit = "256"]

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::console::docs_stale::evaluate_stale_page_rules;
use app::jobs::deliver_webhook::sign_webhook_payload;
use app::models::{
    AutomationRule, AutomationRunStatus, Notification, OrgRole, Organization, OrganizationMember, Page, PageAccess,
    PageLabel, PageLabelAssignment, PageSpace, PageTemplate, Project, ProjectRole, ProjectRoleAssignment, Sprint,
    SprintState, SubjectType, User, Version, VersionStatus, Webhook,
};
use laravel::db;
use laravel::http::client;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

fn app_with_database_workflows() -> Application {
    app::testing::configure()
        .with_env("WORKFLOW_STORE", "database")
        .create()
}

struct AutoFixture {
    org: Organization,
    owner: User,
    member: User,
    project: Project,
    retro_space: PageSpace,
    retro_template: PageTemplate,
    release_template: PageTemplate,
}

async fn setup_fixture(app: &Application) -> laravel::Result<AutoFixture> {
    let owner = User::factory().super_admin().create().await?;
    let member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Docs Auto Org", Some("docs-auto-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "AUTO", "name": "Automation Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("AUTO"))
        .await?
        .unwrap();
    let dev_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: dev_role.id,
        subject_type: SubjectType::User,
        subject_id: member.id,
    })
    .await?;

    let space_res: Value = app
        .post("/docs/spaces")
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({ "key": "RETRO", "name": "Retrospectives", "kind": "workspace" }))
        .await
        .assert_status(201)
        .json();
    let retro_space = PageSpace::find_or_fail(space_res["space"]["id"].as_u64().unwrap()).await?;

    let retro_template = create!(PageTemplate {
        organization_id: Some(org.id),
        space_id: Some(retro_space.id),
        project_id: None,
        slug: "sprint-retro-tpl",
        name: "Sprint Retro Template",
        description: Some("Retrospective"),
        category: "retrospective",
        icon_emoji: None,
        cover_color: None,
        content_json: json!({
            "type": "doc",
            "content": [
                { "type": "heading", "attrs": { "level": 1 }, "content": [{ "type": "text", "text": "Sprint {{sprint.name}}" }] },
                { "type": "paragraph", "content": [{ "type": "text", "text": "Project {{project.key}} retrospective." }] }
            ]
        }),
        variables_schema: json!([]),
        is_system: false,
        created_by_id: Some(owner.id),
    })
    .await?;

    let release_template = create!(PageTemplate {
        organization_id: Some(org.id),
        space_id: Some(retro_space.id),
        project_id: None,
        slug: "release-notes-tpl",
        name: "Release Notes Template",
        description: Some("Release Notes"),
        category: "release",
        icon_emoji: None,
        cover_color: None,
        content_json: json!({
            "type": "doc",
            "content": [
                { "type": "heading", "attrs": { "level": 1 }, "content": [{ "type": "text", "text": "Release {{release.name}}" }] },
                { "type": "paragraph", "content": [{ "type": "text", "text": "Published for {{project.key}}." }] }
            ]
        }),
        variables_schema: json!([]),
        is_system: false,
        created_by_id: Some(owner.id),
    })
    .await?;

    Ok(AutoFixture {
        org,
        owner,
        member,
        project,
        retro_space,
        retro_template,
        release_template,
    })
}

#[laravel::test(app = app_with_database_workflows)]
async fn sprint_completed_creates_doc_and_attaches_retro_label(app: Application) -> laravel::Result<()> {
    let f = setup_fixture(&app).await?;

    // Rule: Sprint completed -> create_doc_from_template + attach_label("retro")
    app.post(format!("/projects/{}/automation", f.project.id))
        .acting_as(&f.owner)
        .json(json!({
            "name": "Sprint Retro Doc + Label",
            "trigger_type": "sprint_completed",
            "rule_tree": {
                "conditions": [],
                "branches": [],
                "actions": [
                    {
                        "type": "create_doc_from_template",
                        "template_id": f.retro_template.id,
                        "space_id": f.retro_space.id,
                        "title_template": "Retro — {{sprint.name}}"
                    },
                    {
                        "type": "attach_label",
                        "label_name": "retro"
                    }
                ]
            }
        }))
        .await
        .assert_status(201);

    let sprint = create!(Sprint {
        project_id: f.project.id,
        name: "Sprint 42",
        goal: Some("Ship Phase 5"),
        state: SprintState::Active,
        start_date: None,
        end_date: None,
    })
    .await?;

    app.post(format!("/sprints/{}/complete", sprint.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({}))
        .await
        .assert_ok();

    let retro_page = Page::first_where(
        Page::organization_id.eq(f.org.id) & Page::space_id.eq(f.retro_space.id) & Page::title.eq("Retro — Sprint 42"),
    )
    .await?
    .expect("retro doc created from template on sprint completion");
    assert!(
        retro_page
            .content_stripped
            .as_deref()
            .unwrap_or("")
            .contains("Project AUTO retrospective")
    );

    let retro_label = PageLabel::first_where(PageLabel::organization_id.eq(f.org.id) & PageLabel::name.eq("retro"))
        .await?
        .expect("retro label created");
    assert!(
        PageLabelAssignment::query()
            .filter(
                PageLabelAssignment::page_id.eq(retro_page.id) & PageLabelAssignment::page_label_id.eq(retro_label.id)
            )
            .exists()
            .await?,
        "attach_label(retro) must be applied to the newly created retro doc"
    );

    Ok(())
}

#[laravel::test(app = app_with_database_workflows)]
async fn release_published_creates_doc_from_template(app: Application) -> laravel::Result<()> {
    let f = setup_fixture(&app).await?;

    // Rule: Release published -> create_doc_from_template
    app.post(format!("/projects/{}/automation", f.project.id))
        .acting_as(&f.owner)
        .json(json!({
            "name": "Release Notes Doc",
            "trigger_type": "release.published",
            "rule_tree": {
                "conditions": [],
                "branches": [],
                "actions": [
                    {
                        "type": "create_doc_from_template",
                        "template_id": f.release_template.id,
                        "space_id": f.retro_space.id,
                        "title_template": "Release Notes — {{release.name}}"
                    }
                ]
            }
        }))
        .await
        .assert_status(201);

    let version = create!(Version {
        project_id: f.project.id,
        name: "v2.5.0",
        description: Some("Phase 5"),
        status: VersionStatus::Unreleased,
        start_date: None,
        release_date: None,
        lead_id: Some(f.owner.id),
    })
    .await?;

    app.patch(format!("/projects/{}/releases/{}", f.project.id, version.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "status": "released" }))
        .await
        .assert_ok();

    let release_page = Page::first_where(
        Page::organization_id.eq(f.org.id)
            & Page::space_id.eq(f.retro_space.id)
            & Page::title.eq("Release Notes — v2.5.0"),
    )
    .await?
    .expect("release notes doc created on release.published");
    assert!(
        release_page
            .content_stripped
            .as_deref()
            .unwrap_or("")
            .contains("Published for AUTO.")
    );

    Ok(())
}

#[laravel::test(app = app_with_database_workflows)]
async fn stale_page_scheduler_anti_loop_cooldown_and_visible_runs_page_policy(app: Application) -> laravel::Result<()> {
    let f = setup_fixture(&app).await?;
    let http = client::fake()
        .with("https://1.1.1.1/docs-hooks", 200)
        .prevent_stray_requests();

    // Create outbound webhook subscribed to docs lifecycle events
    let secret = "whsec_docs_secret_12345";
    create!(Webhook {
        organization_id: f.org.id,
        project_id: None,
        name: "Docs Events Hook",
        url: "https://1.1.1.1/docs-hooks",
        secret,
        events: json!(["page.created", "page.updated", "page.approved", "page.stale"]),
        is_active: true,
        created_by: f.owner.id,
    })
    .await?;

    // Rule 1: Stale page > 180 days -> attach_label("stale") + send_notification
    let stale_rule_res: Value = app
        .post("/admin/automation")
        .acting_as(&f.owner)
        .json(json!({
            "name": "Stale Page Label & Notify",
            "trigger_type": "page.stale",
            "trigger_config": { "space_id": f.retro_space.id, "days": 180, "cooldown_days": 7 },
            "rule_tree": {
                "conditions": [
                    { "type": "days_since_updated", "operator": "gte", "days": 180 }
                ],
                "branches": [],
                "actions": [
                    { "type": "attach_label", "label_name": "stale" },
                    {
                        "type": "send_notification",
                        "recipient_type": "page_owner",
                        "title_template": "Page stale: {{page.title}}",
                        "body_template": "Please review {{page.title}}."
                    }
                ]
            }
        }))
        .await
        .assert_status(201)
        .json();
    let stale_rule_id = stale_rule_res["id"].as_u64().unwrap();

    // Rule 2: Anti-loop listener on page.created/page.updated (must skip ActorType::Automation!)
    let anti_loop_rule = create!(AutomationRule {
        organization_id: f.org.id,
        project_id: None,
        name: "Anti-loop Docs Watcher",
        description: None,
        is_enabled: true,
        trigger_type: "page.created",
        trigger_config: json!({}),
        rule_tree: json!({
            "conditions": [],
            "branches": [],
            "actions": [
                {
                    "type": "send_notification",
                    "recipient_type": "page_owner",
                    "title_template": "Should not retrigger for automation: {{page.title}}"
                }
            ]
        }),
        webhook_token: None,
        actor_user_id: f.owner.id,
        last_triggered_at: None,
    })
    .await?;

    // Create a public stale page and a private stale page
    let pub_stale: Value = app
        .post("/docs")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "space_key": "RETRO",
            "title": "Old Public Architecture",
            "content_markdown": "# Old Public\n\nNeeds review."
        }))
        .await
        .assert_status(201)
        .json();
    let pub_stale_id = pub_stale["id"].as_u64().unwrap();

    let priv_stale: Value = app
        .post("/docs")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "space_key": "RETRO",
            "title": "Secret Executive Plan",
            "access": "private",
            "content_markdown": "# Secret\n\nPrivate board notes."
        }))
        .await
        .assert_status(201)
        .json();
    let priv_stale_id = priv_stale["id"].as_u64().unwrap();

    // Backdate both pages to 200 days ago
    for pid in [pub_stale_id as i64, priv_stale_id as i64] {
        db::query!("UPDATE pages SET updated_at = NOW() - interval '200 days' WHERE id = {pid}")
            .update()
            .await?;
    }

    // Run stale page scheduler once -> triggers both stale pages
    let count1 = evaluate_stale_page_rules().await?;
    assert_eq!(count1, 2);

    // Label "stale" attached and notification sent
    let stale_label = PageLabel::first_where(PageLabel::organization_id.eq(f.org.id) & PageLabel::name.eq("stale"))
        .await?
        .expect("stale label created");
    assert!(
        PageLabelAssignment::query()
            .filter(
                PageLabelAssignment::page_id.eq(pub_stale_id) & PageLabelAssignment::page_label_id.eq(stale_label.id)
            )
            .exists()
            .await?
    );
    assert!(
        Notification::query()
            .filter(Notification::user_id.eq(f.owner.id) & Notification::event_type.eq("docs_automation"))
            .exists()
            .await?
    );

    // Cooldown deduplication: running scheduler immediately again dispatches 0
    let count2 = evaluate_stale_page_rules().await?;
    assert_eq!(count2, 0, "cooldown + existing label must prevent duplicate stale runs");

    // Verify anti-loop: dispatching a page.created event with ActorType::Automation records SkippedCycleGuard
    let auto_payload = json!({
        "event": "page.created",
        "page_id": pub_stale_id,
        "organization_id": f.org.id,
        "space_id": f.retro_space.id,
        "title": "Old Public Architecture",
        "slug": "old-public-architecture",
        "actor_id": f.owner.id,
        "actor_type": "automation",
        "correlation_id": "corr-auto-loop-test",
        "origin_rule_id": anti_loop_rule.id
    });
    let skipped_run = app::listeners::automation_triggers::dispatch_single_automation_rule(
        &anti_loop_rule,
        None,
        "page.created",
        auto_payload,
        0,
    )
    .await?;
    assert_eq!(skipped_run.status, AutomationRunStatus::SkippedCycleGuard);

    // Verify visible_runs enforces PagePolicy::view for trigger_page_id:
    // Member (who cannot view priv_stale_id) sees ONLY pub_stale_id run (1 run, not 2!)
    // Make member an org admin temporarily so AutomationRulePolicy::view passes, then check PagePolicy::view filtering
    let mut mem_rec = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(f.org.id) & OrganizationMember::user_id.eq(f.member.id),
    )
    .await?
    .unwrap();
    update!(mem_rec { role: OrgRole::Admin }).await?;

    let member_runs: Value = app
        .get(format!("/admin/automation/{stale_rule_id}/runs"))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let member_run_list = member_runs.as_array().unwrap();
    assert_eq!(
        member_run_list.len(),
        1,
        "member must NOT see automation run whose trigger_page_id is Private"
    );
    assert_eq!(member_run_list[0]["trigger_page_id"], pub_stale_id);

    // Owner sees both runs
    let owner_runs: Value = app
        .get(format!("/admin/automation/{stale_rule_id}/runs"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(owner_runs.as_array().unwrap().len(), 2);

    // Verify HMAC-SHA256 outbound Docs webhooks were sent for page.created & page.stale
    http.assert_sent(|req| {
        let ev = req.header("x-compasify-event").unwrap_or_default();
        let sig = req.header("x-compasify-signature").unwrap_or_default();
        let body = serde_json::to_vec(&req.data()).unwrap_or_default();
        let expected = sign_webhook_payload(secret, &body);
        (ev == "page.created" || ev == "page.stale")
            && sig.starts_with("sha256=")
            && sig == expected
            && !req.data().to_string().contains("Private board notes.")
    });

    // Ensure unauthorized webhook creator does NOT receive private page webhook
    let member_hook_url = "https://1.1.1.1/member-private-check";
    drop(http);
    let http2 = client::fake()
        .with(member_hook_url, 200)
        .with("https://1.1.1.1/docs-hooks", 200)
        .prevent_stray_requests();

    create!(Webhook {
        organization_id: f.org.id,
        project_id: None,
        name: "Member Hook",
        url: member_hook_url,
        secret: "member_sec",
        events: json!(["page.updated"]),
        is_active: true,
        created_by: f.member.id,
    })
    .await?;

    let priv_page = Page::find_or_fail(priv_stale_id).await?;
    assert_eq!(priv_page.access, PageAccess::Private);
    app.patch(format!("/docs/{priv_stale_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "content_json": { "type": "doc", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Updated ultra private text" }] }] },
            "expected_version": priv_page.content_version
        }))
        .await
        .assert_ok();

    // Member hook must NOT receive page.updated for private page; owner hook DOES receive metadata only (no body leak)
    http2.assert_not_sent(|req| req.url() == member_hook_url);
    http2.assert_sent(|req| {
        req.url() == "https://1.1.1.1/docs-hooks"
            && req.header("x-compasify-event") == Some("page.updated")
            && !req.data().to_string().contains("Updated ultra private text")
    });

    Ok(())
}
