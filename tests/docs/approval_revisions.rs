//! Page approvals on the shared approval module: a decision covers the version that was sent,
//! old approval records move over, and the rest of the product keeps counting what it counted.

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::events::PageMetadataUpdated;
use app::models::{
    AuditLog, AutomationRule, Notification, OrgRole, Organization, OrganizationMember, Page, PageApprovalStatus,
    PageVersion, PageVersionReason, PersonalApiToken, User, Webhook,
};
use compasify_approvals::{ApprovalDecision, ApprovalEvent, ApprovalRequest, ApprovalStage};
use laravel::broadcast;
use laravel::db;
use laravel::db::AssertSqlSafe;
use laravel::db::Json as DbJson;
use laravel::http::client;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

#[path = "../../database/migrations/2026_12_22_000004_move_page_approvals_to_shared_requests.rs"]
mod data_move;

struct Fixture {
    org: Organization,
    owner: User,
    author: User,
    reviewer: User,
    second: User,
}

async fn member(org: &Organization, role: OrgRole) -> laravel::Result<User> {
    let user = User::factory().create().await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: user.id,
        role,
        joined_at: laravel::now(),
    })
    .await?;
    Ok(user)
}

async fn fixture() -> laravel::Result<Fixture> {
    let owner = User::factory().super_admin().create().await?;
    let org = create_organization_with_defaults(&owner, "Revision Org", Some("revision-org")).await?;
    Ok(Fixture {
        author: member(&org, OrgRole::Member).await?,
        reviewer: member(&org, OrgRole::Member).await?,
        second: member(&org, OrgRole::Member).await?,
        owner,
        org,
    })
}

async fn create_space(app: &Application, owner: &User, key: &str, settings: Value) {
    app.post("/docs/spaces")
        .acting_as(owner)
        .header("accept", "application/json")
        .json(json!({ "key": key, "name": format!("{key} Space"), "kind": "workspace", "settings": settings }))
        .await
        .assert_status(201);
    app.put(format!("/docs/spaces/{key}/permissions"))
        .acting_as(owner)
        .header("accept", "application/json")
        .json(json!({
            "grants": [
                { "subject_type": "org_members", "subject_id": 0, "permission": "view_space" },
                { "subject_type": "org_members", "subject_id": 0, "permission": "create_edit_pages" },
                { "subject_type": "org_members", "subject_id": 0, "permission": "comment_pages" }
            ]
        }))
        .await
        .assert_ok();
}

fn text(value: &str) -> Value {
    json!({ "type": "text", "text": value })
}

/// Text carrying a comment anchor or a suggestion, as the editor saves it.
fn marked(value: &str, mark: &str) -> Value {
    let attrs = if mark == "commentHighlight" {
        json!({ "anchorId": "anchor-1" })
    } else {
        json!({ "suggestion_id": "s1", "author_id": 1, "author_name": "Editor", "created_at": "2026-12-22T00:00:00Z" })
    };
    json!({ "type": "text", "text": value, "marks": [{ "type": mark, "attrs": attrs }] })
}

fn paragraph(children: Vec<Value>) -> Value {
    json!({ "type": "paragraph", "content": children })
}

fn task_list(checked: bool) -> Value {
    json!({ "type": "taskList", "content": [
        { "type": "taskItem", "attrs": { "checked": checked }, "content": [paragraph(vec![text("Ship it")])] }
    ] })
}

fn doc(content: Vec<Value>) -> Value {
    json!({ "type": "doc", "content": content })
}

fn original() -> Value {
    doc(vec![paragraph(vec![text("Restart the service")]), task_list(false)])
}

fn rewritten() -> Value {
    doc(vec![paragraph(vec![text("Rebuild the service")]), task_list(false)])
}

async fn create_page(app: &Application, user: &User, body: Value) -> u64 {
    app.post("/docs")
        .acting_as(user)
        .header("accept", "application/json")
        .json(body)
        .await
        .assert_status(201)
        .json()["id"]
        .as_u64()
        .unwrap()
}

async fn runbook(app: &Application, user: &User, space_key: Option<&str>) -> u64 {
    create_page(
        app,
        user,
        json!({ "space_key": space_key, "title": "Runbook", "content_json": original() }),
    )
    .await
}

async fn save(app: &Application, user: &User, page_id: u64, content: Value) -> laravel::Result<Value> {
    let version = Page::find_or_fail(page_id).await?.content_version;
    Ok(app
        .patch(format!("/docs/{page_id}/content"))
        .acting_as(user)
        .header("accept", "application/json")
        .json(json!({ "content_json": content, "expected_version": version }))
        .await
        .assert_ok()
        .json())
}

async fn submit(app: &Application, user: &User, page_id: u64, reviewers: &[&User]) -> Value {
    app.post(format!("/docs/{page_id}/approvals"))
        .acting_as(user)
        .header("accept", "application/json")
        .json(json!({ "reviewer_ids": reviewers.iter().map(|u| u.id).collect::<Vec<_>>() }))
        .await
        .assert_status(201)
        .json()
}

async fn decide(app: &Application, user: &User, page_id: u64, body: Value) -> (u16, Value) {
    let response = app
        .post(format!("/docs/{page_id}/approvals/decide"))
        .acting_as(user)
        .header("accept", "application/json")
        .json(body)
        .await;
    let status = response.status().as_u16();
    let body = response.json();
    (status, body)
}

async fn approve(app: &Application, user: &User, page_id: u64) -> Value {
    let (status, body) = decide(app, user, page_id, json!({ "decision": "approved" })).await;
    assert_eq!(status, 200, "{body}");
    body
}

async fn approvals(app: &Application, user: &User, page_id: u64) -> Value {
    app.get(format!("/docs/{page_id}/approvals"))
        .acting_as(user)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json()
}

async fn state(page_id: u64) -> laravel::Result<(PageApprovalStatus, bool)> {
    let page = Page::find_or_fail(page_id).await?;
    Ok((page.approval_status, page.edited_after_approval))
}

async fn requests(page_id: u64) -> laravel::Result<Vec<ApprovalRequest>> {
    ApprovalRequest::query()
        .filter(ApprovalRequest::entity_type.eq("page") & ApprovalRequest::entity_id.eq(page_id))
        .order_by(ApprovalRequest::id.asc())
        .get()
        .await
}

async fn statuses(page_id: u64) -> laravel::Result<Vec<String>> {
    Ok(requests(page_id).await?.into_iter().map(|r| r.status).collect())
}

/// `(reviewer, decision, origin)` of a request.
async fn decisions(request_id: u64) -> laravel::Result<Vec<(u64, String, String)>> {
    let stages = ApprovalStage::query()
        .filter(ApprovalStage::approval_request_id.eq(request_id))
        .pluck(ApprovalStage::id)
        .await?;
    Ok(ApprovalDecision::query()
        .filter(ApprovalDecision::approval_stage_id.is_in(stages))
        .order_by(ApprovalDecision::id.asc())
        .get()
        .await?
        .into_iter()
        .map(|d| (d.reviewer_id, d.decision, d.origin))
        .collect())
}

fn row(user: &User, decision: &str, origin: &str) -> (u64, String, String) {
    (user.id, decision.to_owned(), origin.to_owned())
}

async fn events(request_id: u64, kind: &str) -> laravel::Result<Vec<Value>> {
    Ok(ApprovalEvent::query()
        .filter(ApprovalEvent::approval_request_id.eq(request_id) & ApprovalEvent::kind.eq(kind))
        .order_by(ApprovalEvent::id.asc())
        .get()
        .await?
        .into_iter()
        .map(|e| e.payload)
        .collect())
}

#[laravel::test]
async fn people_with_the_page_open_hear_about_each_approval_step(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let page_id = runbook(&app, &f.author, None).await;
    let heard = |actor: u64| {
        move |b: &broadcast::Broadcasted| {
            b.channels == [format!("private-pages.{page_id}")]
                && b.payload["change"] == "approval"
                && b.payload["actor_id"] == actor
        }
    };

    let broadcasts = broadcast::fake();
    submit(&app, &f.author, page_id, &[&f.reviewer]).await;
    broadcasts.assert_broadcasted_where::<PageMetadataUpdated>(heard(f.author.id));
    approve(&app, &f.reviewer, page_id).await;
    broadcasts.assert_broadcasted_where::<PageMetadataUpdated>(heard(f.reviewer.id));
    Ok(())
}

#[laravel::test]
async fn an_edit_during_review_is_never_approved_silently(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    create_space(
        &app,
        &f.owner,
        "MARK",
        json!({ "approval_edit_behavior": "mark_edited" }),
    )
    .await;
    create_space(
        &app,
        &f.owner,
        "RESET",
        json!({ "approval_edit_behavior": "reset_status" }),
    )
    .await;

    let marked_page = runbook(&app, &f.author, Some("MARK")).await;
    let reset_page = runbook(&app, &f.author, Some("RESET")).await;
    for page_id in [marked_page, reset_page] {
        let submitted = submit(&app, &f.author, page_id, &[&f.reviewer]).await;
        assert_eq!(submitted["approval"]["has_newer_changes"], false);
        save(&app, &f.author, page_id, rewritten()).await?;
        assert_eq!(state(page_id).await?, (PageApprovalStatus::InReview, false));
    }

    let seen = approvals(&app, &f.reviewer, marked_page).await;
    assert_eq!(seen["active"]["has_newer_changes"], true);
    assert_eq!(seen["active"]["can_decide"], true);
    assert_eq!(seen["active"]["can_cancel"], false);
    assert_eq!(seen["active"]["steps"][0]["rule_mode"], "all");
    assert_eq!(seen["active"]["events"][0]["kind"], "submitted");

    let version_id = seen["active"]["submitted_version_id"].as_u64().unwrap();
    let version = PageVersion::find_or_fail(version_id).await?;
    assert_eq!(version.snapshot_reason, PageVersionReason::Approval);
    assert_eq!(
        version.content_json,
        original(),
        "the submitted version does not change"
    );
    assert_eq!(seen["active"]["submitted_version_number"], version.version_number);
    app.get(format!("/docs/{marked_page}/versions/{version_id}"))
        .acting_as(&f.reviewer)
        .header("accept", "application/json")
        .await
        .assert_ok();

    let body = approve(&app, &f.reviewer, marked_page).await;
    assert_eq!(body["approval_status"], "approved");
    assert_eq!(body["edited_after_approval"], true);
    assert_eq!(body["approval"]["edited_after_approval"], true);
    assert_eq!(state(marked_page).await?, (PageApprovalStatus::Approved, true));

    let body = approve(&app, &f.reviewer, reset_page).await;
    assert_eq!(body["approval_status"], "draft");
    assert_eq!(body["approval"]["status"], "draft");
    assert_eq!(body["approval"]["outcome"], "approved");
    assert!(body["approval"]["invalidated_at"].is_string());
    assert_eq!(state(reset_page).await?, (PageApprovalStatus::Draft, false));
    assert_eq!(statuses(reset_page).await?, ["approved"]);

    // Putting the submitted text back clears the warning.
    save(&app, &f.author, marked_page, original()).await?;
    assert_eq!(state(marked_page).await?, (PageApprovalStatus::Approved, false));

    Ok(())
}

#[laravel::test]
async fn reviewing_is_not_editing_but_renaming_is(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let page_id = runbook(&app, &f.author, None).await;
    submit(&app, &f.author, page_id, &[&f.reviewer]).await;
    approve(&app, &f.reviewer, page_id).await;

    let commented = doc(vec![
        paragraph(vec![text("Restart "), marked("the service", "commentHighlight")]),
        task_list(false),
    ]);
    let suggested = doc(vec![
        paragraph(vec![
            text("Restart "),
            marked("the service", "suggestionDelete"),
            marked("every service", "suggestionInsert"),
        ]),
        paragraph(vec![marked("And check the logs", "suggestionInsert")]),
        task_list(false),
    ]);
    let ticked = doc(vec![paragraph(vec![text("Restart the service")]), task_list(true)]);
    for content in [commented, suggested, ticked] {
        save(&app, &f.author, page_id, content.clone()).await?;
        let stored = Page::find_or_fail(page_id).await?.content_json;
        assert!(stored != original(), "the save kept the review markup: {stored}");
        assert_eq!(
            state(page_id).await?,
            (PageApprovalStatus::Approved, false),
            "{content}"
        );
    }

    app.patch(format!("/docs/{page_id}"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "title": "Runbook v2" }))
        .await
        .assert_ok();
    assert_eq!(state(page_id).await?, (PageApprovalStatus::Approved, true));

    Ok(())
}

#[laravel::test]
async fn a_replaced_or_withdrawn_request_cannot_be_decided(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let page_id = runbook(&app, &f.author, None).await;

    let first = submit(&app, &f.author, page_id, &[&f.reviewer]).await["approval"]["id"]
        .as_u64()
        .unwrap();
    save(&app, &f.author, page_id, rewritten()).await?;
    let second = submit(&app, &f.author, page_id, &[&f.reviewer]).await["approval"]["id"]
        .as_u64()
        .unwrap();
    assert_eq!(statuses(page_id).await?, ["superseded", "pending"]);

    let stale = json!({ "decision": "approved", "approval_id": first });
    assert_eq!(decide(&app, &f.reviewer, page_id, stale).await.0, 409);
    assert_eq!(decisions(second).await?, [row(&f.reviewer, "pending", "assigned")]);

    let seen = json!({ "decision": "approved", "approval_id": second });
    assert_eq!(decide(&app, &f.reviewer, page_id, seen).await.0, 200);
    assert_eq!(
        decide(&app, &f.reviewer, page_id, json!({ "decision": "approved" }))
            .await
            .0,
        422
    );

    // Withdrawing a resubmission returns the page to the approval before it.
    save(&app, &f.author, page_id, original()).await?;
    assert_eq!(state(page_id).await?, (PageApprovalStatus::Approved, true));
    let third = submit(&app, &f.author, page_id, &[&f.reviewer]).await["approval"]["id"]
        .as_u64()
        .unwrap();
    assert_eq!(state(page_id).await?, (PageApprovalStatus::InReview, false));

    app.delete(format!("/docs/{page_id}/approvals"))
        .acting_as(&f.reviewer)
        .header("accept", "application/json")
        .await
        .assert_status(403);
    let cancelled: Value = app
        .delete(format!("/docs/{page_id}/approvals"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(cancelled["approval_status"], "approved");
    assert_eq!(cancelled["edited_after_approval"], true);
    assert_eq!(cancelled["active"]["id"], second);
    assert_eq!(cancelled["history"][0]["id"], third);
    assert_eq!(cancelled["history"][0]["outcome"], "cancelled");
    assert_eq!(cancelled["history"][0]["status"], "draft");
    let late = json!({ "decision": "approved", "approval_id": third });
    assert_eq!(decide(&app, &f.reviewer, page_id, late).await.0, 409);
    app.delete(format!("/docs/{page_id}/approvals"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .await
        .assert_status(422);

    Ok(())
}

#[laravel::test]
async fn answers_can_change_and_an_administrator_adds_only_their_own(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let page_id = runbook(&app, &f.author, None).await;
    let request = submit(&app, &f.author, page_id, &[&f.reviewer, &f.second]).await["approval"]["id"]
        .as_u64()
        .unwrap();

    approve(&app, &f.reviewer, page_id).await;
    approve(&app, &f.reviewer, page_id).await;
    assert_eq!(state(page_id).await?, (PageApprovalStatus::InReview, false));
    assert_eq!(events(request, "decided").await?.len(), 2, "every answer is kept");

    let seen = approvals(&app, &f.owner, page_id).await;
    assert_eq!(seen["active"]["can_decide"], false);
    assert_eq!(seen["active"]["can_override"], true);

    let body = approve(&app, &f.owner, page_id).await;
    assert_eq!(body["approval_status"], "approved");
    assert_eq!(body["approval"]["reviewers"][2]["origin"], "override");
    assert_eq!(
        decisions(request).await?,
        [
            row(&f.reviewer, "approved", "assigned"),
            row(&f.second, "pending", "assigned"),
            row(&f.owner, "approved", "override"),
        ]
    );
    let log = AuditLog::query()
        .filter(AuditLog::organization_id.eq(f.org.id) & AuditLog::action.eq("page.approval_decided"))
        .order_by(AuditLog::id.desc())
        .first()
        .await?
        .expect("audit entry");
    assert!(log.diff.to_string().contains("\"override\":true"), "{}", log.diff);
    assert!(
        Notification::query()
            .filter(Notification::user_id.eq(f.author.id) & Notification::event_type.eq("page_approval_decided"))
            .get()
            .await?
            .iter()
            .any(|n| n.title.ends_with("as a space administrator"))
    );

    Ok(())
}

#[laravel::test]
async fn reviewers_can_be_changed_while_the_request_is_open(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let third = member(&f.org, OrgRole::Member).await?;
    let page_id = runbook(&app, &f.author, None).await;
    let request = submit(&app, &f.author, page_id, &[&f.reviewer, &f.second]).await["approval"]["id"]
        .as_u64()
        .unwrap();
    let change = |user: &User, body: Value| {
        app.patch(format!("/docs/{page_id}/approvals/approvers"))
            .acting_as(user)
            .header("accept", "application/json")
            .json(body)
    };

    change(&f.reviewer, json!({ "add": [third.id] }))
        .await
        .assert_status(403);
    let body: Value = change(&f.author, json!({ "add": [third.id], "remove": [f.second.id] }))
        .await
        .assert_ok()
        .json();
    assert_eq!(body["active"]["reviewers"].as_array().map(Vec::len), Some(2));
    assert_eq!(
        body["active"]["steps"][0]["reviewers"].as_array().map(Vec::len),
        Some(3)
    );
    assert_eq!(
        decide(&app, &f.second, page_id, json!({ "decision": "approved" }))
            .await
            .0,
        403
    );

    approve(&app, &f.reviewer, page_id).await;
    let body: Value = change(&f.author, json!({ "remove": [third.id] }))
        .await
        .assert_ok()
        .json();
    assert_eq!(body["approval_status"], "approved");
    assert_eq!(events(request, "approvers_changed").await?.len(), 2);
    change(&f.author, json!({ "add": [third.id] })).await.assert_status(422);

    Ok(())
}

async fn token(user: &User) -> laravel::Result<String> {
    let raw = format!("jc_test_{}", laravel::str::random(32));
    let prefix = raw[..12].to_owned();
    let hash = hex::encode(Sha256::digest(raw.as_bytes()));
    create!(PersonalApiToken {
        user_id: user.id,
        name: "approvals",
        token_prefix: &prefix,
        token_hash: &hash,
        scopes: DbJson(vec!["read:docs".to_owned(), "write:docs".to_owned()]),
        project_ids: None,
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    Ok(raw)
}

#[laravel::test]
async fn the_api_offers_the_same_operations(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let page_id = runbook(&app, &f.author, None).await;
    let author = token(&f.author).await?;
    let url = format!("/api/v1/docs/{page_id}/approvals");

    app.post(url.as_str())
        .token(&author)
        .json(json!({ "reviewer_ids": [f.reviewer.id] }))
        .await
        .assert_status(201);
    app.patch(format!("{url}/approvers"))
        .token(&author)
        .json(json!({ "add": [f.second.id] }))
        .await
        .assert_ok();
    let shown: Value = app.get(url.as_str()).token(&author).await.assert_ok().json();
    assert_eq!(shown["active"]["reviewers"].as_array().map(Vec::len), Some(2));
    assert_eq!(shown["can_submit"], true);
    let cancelled: Value = app.delete(url.as_str()).token(&author).await.assert_ok().json();
    assert_eq!(cancelled["approval_status"], "draft");
    assert!(cancelled["active"].is_null());

    Ok(())
}

#[laravel::test]
async fn guests_agents_and_people_without_access_cannot_act(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let guest = member(&f.org, OrgRole::Guest).await?;
    let mut agent = member(&f.org, OrgRole::Member).await?;
    update!(agent { auth_source: "agent" }).await?;
    let page_id = runbook(&app, &f.author, None).await;

    for reviewer in [&guest, &agent] {
        app.post(format!("/docs/{page_id}/approvals"))
            .acting_as(&f.author)
            .header("accept", "application/json")
            .json(json!({ "reviewer_ids": [reviewer.id] }))
            .await
            .assert_status(422);
    }
    submit(&app, &f.author, page_id, &[&f.reviewer]).await;
    app.delete(format!("/docs/{page_id}/approvals"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .await
        .assert_status(403);
    assert_eq!(
        decide(&app, &agent, page_id, json!({ "decision": "approved" })).await.0,
        403
    );

    let mut page = Page::find_or_fail(page_id).await?;
    let id = page.id as i64;
    db::query!("UPDATE pages SET access = 'private' WHERE id = {id}")
        .update()
        .await?;
    assert_eq!(
        decide(&app, &f.reviewer, page_id, json!({ "decision": "approved" }))
            .await
            .0,
        404
    );
    page = Page::find_or_fail(page_id).await?;
    assert_eq!(page.approval_status, PageApprovalStatus::InReview);

    Ok(())
}

#[laravel::test]
async fn page_requests_stay_out_of_project_governance_and_die_with_the_page(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let page_id = runbook(&app, &f.author, None).await;
    let request = submit(&app, &f.author, page_id, &[&f.reviewer]).await["approval"]["id"]
        .as_u64()
        .unwrap();

    let home: Value = app
        .get("/docs")
        .acting_as(&f.reviewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(home.to_string().contains(&format!("/docs/{page_id}")), "{home}");

    let listed: Value = app
        .get("/approvals")
        .acting_as(&f.reviewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(listed["approvals"], json!([]));
    app.post(format!("/approvals/{request}/decide"))
        .acting_as(&f.reviewer)
        .header("accept", "application/json")
        .json(json!({ "decision": "approved" }))
        .await
        .assert_status(404);

    approve(&app, &f.reviewer, page_id).await;
    let fleet: Value = app
        .get("/admin/agent-fleet")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(fleet["approval_stats"], json!({ "approved": 0, "rejected": 0 }));

    let page = Page::find_or_fail(page_id).await?;
    app.delete(format!("/docs/{}", page.id))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.delete(format!("/docs/trash/purge?id={}", page.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();
    assert!(Page::find(page_id).await?.is_none());
    assert_eq!(statuses(page_id).await?, Vec::<String>::new());

    Ok(())
}

fn app_with_database_workflows() -> Application {
    app::testing::configure()
        .with_env("WORKFLOW_STORE", "database")
        .create()
}

async fn rule(f: &Fixture, trigger: &str, action: Value) -> laravel::Result<()> {
    create!(AutomationRule {
        organization_id: f.org.id,
        project_id: None,
        name: trigger,
        description: None,
        is_enabled: true,
        trigger_type: trigger,
        trigger_config: json!({}),
        rule_tree: json!({ "conditions": [], "branches": [], "actions": [action] }),
        webhook_token: None,
        actor_user_id: f.owner.id,
        last_triggered_at: None,
    })
    .await?;
    Ok(())
}

fn tell_owner(title: &str) -> Value {
    json!({ "type": "send_notification", "recipient_type": "page_owner", "title_template": title })
}

async fn told(user: &User, title: &str) -> laravel::Result<bool> {
    Notification::query()
        .filter(Notification::user_id.eq(user.id) & Notification::title.eq(title))
        .exists()
        .await
}

#[laravel::test(app = app_with_database_workflows)]
async fn automation_webhooks_and_search_follow_an_approval(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let http = client::fake()
        .with("https://1.1.1.1/approval-hooks", 200)
        .prevent_stray_requests();
    create!(Webhook {
        organization_id: f.org.id,
        project_id: None,
        name: "Approval Hook",
        url: "https://1.1.1.1/approval-hooks",
        secret: "whsec_approvals",
        events: json!(["page.approved"]),
        is_active: true,
        created_by: f.owner.id,
    })
    .await?;
    rule(
        &f,
        "page.created",
        json!({ "type": "request_approval", "reviewer_ids": [f.reviewer.id] }),
    )
    .await?;
    rule(&f, "page.approval_requested", tell_owner("Asked: {{page.title}}")).await?;
    rule(&f, "page.approved", tell_owner("Signed off: {{page.title}}")).await?;

    let page_id = runbook(&app, &f.author, None).await;
    assert_eq!(state(page_id).await?.0, PageApprovalStatus::InReview);
    assert_eq!(requests(page_id).await?[0].requester_id, Some(f.owner.id));

    // A request a person sends reaches the rules; the one a rule sent does not loop back into them.
    assert!(!told(&f.author, "Asked: Runbook").await?);
    submit(&app, &f.author, page_id, &[&f.reviewer]).await;
    assert!(told(&f.author, "Asked: Runbook").await?);
    assert!(!told(&f.author, "Signed off: Runbook").await?);

    approve(&app, &f.reviewer, page_id).await;
    assert!(told(&f.author, "Signed off: Runbook").await?);
    http.assert_sent(|request| request.header("x-compasify-event").unwrap_or_default() == "page.approved");

    let found: Value = app
        .get("/docs/page-search?cql=status+%3D+%22approved%22")
        .acting_as(&f.author)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(found["pages"][0]["id"], page_id, "{found}");

    Ok(())
}

/// One record as the previous release wrote it.
async fn legacy(
    f: &Fixture,
    page_id: u64,
    status: &str,
    version_at_request: i32,
    age_in_days: i32,
    reviewers: &[(&User, &str)],
) -> laravel::Result<i64> {
    let (org, page, requester) = (f.org.id as i64, page_id as i64, f.author.id as i64);
    let decided = (status != "in_review").then_some(version_at_request);
    let id = db::query!(
        "INSERT INTO page_approvals (organization_id, page_id, status, requested_by_id, content_version_at_request,
             content_version_at_decision, note, created_at, updated_at)
         VALUES ({org}, {page}, {status}, {requester}, {version_at_request}, {decided}, 'Please check',
             now() - make_interval(days => {age_in_days}), now() - make_interval(days => {age_in_days}))
         RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .expect("inserted approval");
    for (user, decision) in reviewers {
        let user = user.id as i64;
        let decision = *decision;
        db::query!(
            "INSERT INTO page_approval_reviewers (page_approval_id, user_id, decision, comment, created_at, updated_at)
             VALUES ({id}, {user}, {decision}, {decision}, now(), now())"
        )
        .statement()
        .await?;
    }
    Ok(id)
}

async fn legacy_page(app: &Application, f: &Fixture, status: &str) -> laravel::Result<u64> {
    let page_id = runbook(app, &f.author, None).await;
    let id = page_id as i64;
    db::query!("UPDATE pages SET approval_status = {status} WHERE id = {id}")
        .update()
        .await?;
    Ok(page_id)
}

async fn write_notes(app: &Application, user: &User, page_id: u64, note: &str) {
    app.patch(format!("/docs/{page_id}/whiteboard"))
        .acting_as(user)
        .header("accept", "application/json")
        .json(json!({ "elements_json": [{ "id": "a", "text": note, "color": "yellow", "x": 10, "y": 20 }] }))
        .await
        .assert_ok();
}

#[laravel::test]
async fn old_page_approvals_move_over_without_loss(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let (r, s) = (&f.reviewer, &f.second);

    let unchanged = legacy_page(&app, &f, "in_review").await?;
    legacy(&f, unchanged, "in_review", 1, 1, &[(r, "approved"), (s, "pending")]).await?;
    let changed = legacy_page(&app, &f, "in_review").await?;
    legacy(&f, changed, "in_review", 0, 1, &[(r, "approved"), (s, "pending")]).await?;
    let doubled = legacy_page(&app, &f, "in_review").await?;
    legacy(&f, doubled, "in_review", 1, 2, &[(r, "pending")]).await?;
    legacy(&f, doubled, "in_review", 1, 1, &[(s, "pending")]).await?;
    let approved = legacy_page(&app, &f, "approved").await?;
    legacy(&f, approved, "approved", 1, 1, &[(r, "approved")]).await?;
    let returned = legacy_page(&app, &f, "changes_requested").await?;
    legacy(&f, returned, "changes_requested", 1, 1, &[(r, "changes_requested")]).await?;
    let reset = legacy_page(&app, &f, "draft").await?;
    legacy(&f, reset, "draft", 1, 1, &[(r, "approved")]).await?;
    let replaced = legacy_page(&app, &f, "draft").await?;
    legacy(&f, replaced, "draft", 1, 1, &[(r, "approved"), (s, "pending")]).await?;
    let stranded = legacy_page(&app, &f, "in_review").await?;
    let id = stranded as i64;
    db::query!("UPDATE pages SET updated_at = now() - make_interval(days => 400) WHERE id = {id}")
        .update()
        .await?;
    let board = create_page(
        &app,
        &f.author,
        json!({ "content_type": "whiteboard", "title": "Ideas" }),
    )
    .await;
    let id = board as i64;
    db::query!("UPDATE pages SET approval_status = 'in_review' WHERE id = {id}")
        .update()
        .await?;
    legacy(&f, board, "in_review", 1, 1, &[(r, "pending")]).await?;

    db::transaction(async |tx| data_move::migrate(tx).await).await?;

    assert_eq!(statuses(unchanged).await?, ["pending"]);
    assert_eq!(statuses(changed).await?, ["pending"]);
    assert_eq!(statuses(doubled).await?, ["superseded", "pending"]);
    assert_eq!(statuses(approved).await?, ["approved"]);
    assert_eq!(statuses(returned).await?, ["changes_requested"]);
    assert_eq!(statuses(reset).await?, ["approved"]);
    assert_eq!(statuses(replaced).await?, ["superseded"]);
    assert_eq!(state(stranded).await?.0, PageApprovalStatus::Draft);
    // Draft retention counts from the last update, so the return to draft is one.
    let id = stranded as i64;
    let touched = db::query!("SELECT COUNT(*) FROM pages WHERE id = {id} AND updated_at > now() - interval '1 day'")
        .scalar::<i64>()
        .await?;
    assert_eq!(touched, Some(1));
    assert_eq!(state(reset).await?.0, PageApprovalStatus::Draft);
    assert!(requests(reset).await?[0].invalidated_at.is_some());

    let kept = &requests(unchanged).await?[0];
    assert_eq!(kept.description.as_deref(), Some("Please check"));
    assert_eq!(kept.project_id, None);
    assert!(kept.exclusive && kept.legacy_page_approval_id.is_some() && kept.subject_hash.is_none());
    assert_eq!(
        decisions(kept.id).await?,
        [row(r, "approved", "assigned"), row(s, "pending", "assigned")]
    );
    let version = PageVersion::find_or_fail(kept.subject_revision.as_deref().unwrap().parse::<u64>().unwrap()).await?;
    assert_eq!(version.snapshot_reason, PageVersionReason::Approval);
    assert_eq!(version.page_id, unchanged);

    let asked_again = &requests(changed).await?[0];
    assert_eq!(
        decisions(asked_again.id).await?,
        [row(r, "pending", "assigned"), row(s, "pending", "assigned")]
    );
    let note = events(asked_again.id, "migrated").await?.remove(0);
    assert_eq!(note["reset_decisions"][0]["reviewer_id"], r.id);
    assert_eq!(note["reset_decisions"][0]["decision"], "approved");
    assert_eq!(note["content_version_at_request"], 0);

    let old = db::query!("SELECT COUNT(*) FROM page_approvals")
        .scalar::<i64>()
        .await?;
    assert_eq!(old, Some(9), "old records stay");
    let still_open = db::query!("SELECT COUNT(*) FROM page_approvals WHERE status = 'in_review'")
        .scalar::<i64>()
        .await?;
    assert_eq!(still_open, Some(5));

    // Nothing can be kept for a whiteboard here, so any later change to it counts.
    assert_eq!(requests(board).await?[0].subject_revision, None);
    assert_eq!(approvals(&app, r, board).await["active"]["has_newer_changes"], false);
    write_notes(&app, &f.author, board, "Changed after the upgrade").await;
    assert_eq!(approvals(&app, r, board).await["active"]["has_newer_changes"], true);
    approve(&app, r, board).await;
    assert_eq!(state(board).await?, (PageApprovalStatus::Approved, true));

    // A migrated open request is decided like any other, against the version kept for it.
    let shown = approvals(&app, r, unchanged).await;
    assert_eq!(shown["active"]["has_newer_changes"], false);
    let body = approve(&app, s, unchanged).await;
    assert_eq!(body["approval_status"], "approved");
    assert_eq!(body["edited_after_approval"], false);

    // An approval from before snapshots cannot be compared, so any edit counts.
    let shown = approvals(&app, r, approved).await;
    assert!(shown["active"]["submitted_version_id"].is_null());
    save(&app, &f.author, approved, rewritten()).await?;
    save(&app, &f.author, approved, original()).await?;
    assert_eq!(state(approved).await?, (PageApprovalStatus::Approved, true));

    // Also an edit made while a newer request is in review and then withdrawn.
    let page_id = legacy_page(&app, &f, "approved").await?;
    let (org, page) = (f.org.id as i64, page_id as i64);
    let requester = f.author.id as i64;
    db::query!(
        "INSERT INTO approval_requests (organization_id, entity_type, entity_id, title, requester_id, status,
             exclusive, subject_meta)
         VALUES ({org}, 'page', {page}, 'Runbook', {requester}, 'approved', true,
             '{{\"content_version\": 1, \"content_version_at_decision\": 1}}')"
    )
    .statement()
    .await?;
    submit(&app, &f.author, page_id, &[r]).await;
    app.patch(format!("/docs/{page_id}"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "title": "Renamed during review" }))
        .await
        .assert_ok();
    app.delete(format!("/docs/{page_id}/approvals"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .await
        .assert_ok();
    assert_eq!(state(page_id).await?, (PageApprovalStatus::Approved, true));

    Ok(())
}

#[laravel::test]
async fn only_people_who_could_be_assigned_are_offered_as_reviewers(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let guest = member(&f.org, OrgRole::Guest).await?;
    let mut agent = member(&f.org, OrgRole::Member).await?;
    update!(agent { auth_source: "agent" }).await?;
    let mut suspended = member(&f.org, OrgRole::Member).await?;
    let suspended_at: laravel::time::Timestamp = laravel::now().into();
    update!(suspended {
        suspended_at: Some(suspended_at),
    })
    .await?;
    let page_id = runbook(&app, &f.author, None).await;
    let search = |user: &User| {
        app.get(format!("/docs/{page_id}/approvals/reviewers"))
            .acting_as(user)
            .header("accept", "application/json")
    };
    let offered = |body: Value| -> Vec<u64> {
        body["users"]
            .as_array()
            .expect("users")
            .iter()
            .filter_map(|user| user["id"].as_u64())
            .collect()
    };

    let ids = offered(search(&f.author).await.assert_ok().json());
    assert!(ids.contains(&f.reviewer.id) && ids.contains(&f.author.id));
    for refused in [&guest, &agent, &suspended] {
        assert!(!ids.contains(&refused.id));
    }
    search(&guest).await.assert_status(403);

    let id = page_id as i64;
    db::query!("UPDATE pages SET access = 'private' WHERE id = {id}")
        .update()
        .await?;
    let ids = offered(search(&f.author).await.assert_ok().json());
    assert!(!ids.contains(&f.reviewer.id), "cannot view the private page");

    Ok(())
}

#[laravel::test]
async fn a_submitted_version_can_be_compared_with_the_page_as_it_stands(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let page_id = runbook(&app, &f.author, None).await;
    let sent = submit(&app, &f.author, page_id, &[&f.reviewer]).await;
    let version = sent["active"]["submitted_version_id"]
        .as_u64()
        .expect("submitted version");
    let compare = || {
        app.get(format!("/docs/{page_id}/versions/diff?from={version}"))
            .acting_as(&f.reviewer)
            .header("accept", "application/json")
    };

    let same: Value = compare().await.assert_ok().json();
    assert_eq!(same["modified_count"], 0);
    assert!(same["to_version"].is_null());

    save(&app, &f.author, page_id, rewritten()).await?;
    let changed: Value = compare().await.assert_ok().json();
    assert_eq!(changed["modified_count"], 1);

    Ok(())
}

#[laravel::test]
async fn pages_that_keep_their_content_elsewhere_are_sent_as_they_are_shown(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    create_space(
        &app,
        &f.owner,
        "KEEP",
        json!({ "approval_edit_behavior": "mark_edited" }),
    )
    .await;
    let new_page = |body: Value| create_page(&app, &f.author, body);
    let board = new_page(json!({ "space_key": "KEEP", "content_type": "whiteboard", "title": "Ideas" })).await;
    let link = new_page(json!({
        "space_key": "KEEP", "content_type": "smart_link", "title": "Spec",
        "external_url": "https://example.test/a"
    }))
    .await;
    let table = new_page(json!({ "space_key": "KEEP", "content_type": "database", "title": "Plan" })).await;
    write_notes(&app, &f.author, board, "Launch checklist").await;
    let database = Page::find_or_fail(table).await?.properties["database_id"]
        .as_u64()
        .expect("database of the page");
    app.patch(format!("/docs/databases/{database}"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "columns_schema": [{ "id": "title", "name": "Title", "type": "text" }] }))
        .await
        .assert_ok();
    let add_row = |title: &str| {
        app.post(format!("/docs/databases/{database}/rows"))
            .acting_as(&f.author)
            .header("accept", "application/json")
            .json(json!({ "cells": { "title": title } }))
    };
    add_row("Rollback plan").await.assert_status(201);

    let pages = [
        (board, "Launch checklist"),
        (link, "https://example.test/a"),
        (table, "Rollback plan"),
    ];
    let mut versions = Vec::new();
    for (page_id, shown) in pages {
        let sent = submit(&app, &f.author, page_id, &[&f.reviewer]).await;
        assert_eq!(sent["active"]["has_newer_changes"], false, "{sent}");
        let version = sent["active"]["submitted_version_id"].as_u64().expect("sent version");
        let kept = PageVersion::find_or_fail(version).await?.content_json.to_string();
        assert!(kept.contains(shown), "{kept}");
        versions.push(version);
    }

    write_notes(&app, &f.author, board, "Skip the checklist").await;
    app.patch(format!("/docs/{link}"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "properties": { "external_url": "https://example.test/b" } }))
        .await
        .assert_ok();
    add_row("Ship without one").await.assert_status(201);

    for ((page_id, _), version) in pages.into_iter().zip(&versions) {
        let seen = approvals(&app, &f.reviewer, page_id).await;
        assert_eq!(seen["active"]["has_newer_changes"], true, "{seen}");
        let changes: Value = app
            .get(format!("/docs/{page_id}/versions/diff?from={version}"))
            .acting_as(&f.reviewer)
            .header("accept", "application/json")
            .await
            .assert_ok()
            .json();
        let counted: u64 = ["added_count", "removed_count", "modified_count"]
            .iter()
            .filter_map(|key| changes[*key].as_u64())
            .sum();
        assert!(counted > 0, "{changes}");
        approve(&app, &f.reviewer, page_id).await;
        assert_eq!(state(page_id).await?, (PageApprovalStatus::Approved, true));
        app.post(format!("/docs/{page_id}/versions/{version}/restore"))
            .acting_as(&f.author)
            .header("accept", "application/json")
            .await
            .assert_status(422);
    }

    write_notes(&app, &f.author, board, "Launch checklist").await;
    assert_eq!(state(board).await?, (PageApprovalStatus::Approved, false));

    // A copy shows the same database. Making the original private takes that database away from
    // readers of the copy, also through the version sent from the copy.
    let copy: Value = app
        .post(format!("/docs/{table}/duplicate"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .await
        .assert_status(201)
        .json();
    let copy = copy["id"].as_u64().expect("copy");
    let sent = submit(&app, &f.author, copy, &[&f.reviewer]).await;
    let version = sent["active"]["submitted_version_id"].as_u64().expect("sent version");
    let read = || {
        app.get(format!("/docs/{copy}/versions/{version}"))
            .acting_as(&f.reviewer)
            .header("accept", "application/json")
    };
    read().await.assert_ok();
    let id = table as i64;
    db::query!("UPDATE pages SET access = 'private' WHERE id = {id}")
        .update()
        .await?;
    read().await.assert_status(404);

    Ok(())
}

#[laravel::test]
async fn a_reviewer_who_was_removed_does_not_decide_as_an_administrator(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let page_id = runbook(&app, &f.author, None).await;
    let request = submit(&app, &f.author, page_id, &[&f.owner, &f.reviewer]).await["approval"]["id"]
        .as_u64()
        .unwrap();
    app.patch(format!("/docs/{page_id}/approvals/approvers"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "remove": [f.owner.id], "approval_id": request }))
        .await
        .assert_ok();

    // Their screen still offers the answer of an assigned reviewer.
    let stale = json!({ "decision": "approved", "approval_id": request, "override": false });
    let (status, body) = decide(&app, &f.owner, page_id, stale).await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(state(page_id).await?.0, PageApprovalStatus::InReview);

    let meant = json!({ "decision": "approved", "approval_id": request, "override": true });
    let (status, body) = decide(&app, &f.owner, page_id, meant).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(state(page_id).await?.0, PageApprovalStatus::Approved);

    Ok(())
}

#[laravel::test]
async fn a_request_replaced_meanwhile_is_neither_changed_nor_cancelled(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let page_id = runbook(&app, &f.author, None).await;
    let first = submit(&app, &f.author, page_id, &[&f.reviewer]).await["approval"]["id"]
        .as_u64()
        .unwrap();
    let second = submit(&app, &f.author, page_id, &[&f.reviewer]).await["approval"]["id"]
        .as_u64()
        .unwrap();

    app.patch(format!("/docs/{page_id}/approvals/approvers"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "add": [f.second.id], "approval_id": first }))
        .await
        .assert_status(409);
    app.delete(format!("/docs/{page_id}/approvals"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "approval_id": first }))
        .await
        .assert_status(409);
    assert_eq!(statuses(page_id).await?, ["superseded", "pending"]);
    assert_eq!(decisions(second).await?, [row(&f.reviewer, "pending", "assigned")]);

    app.delete(format!("/docs/{page_id}/approvals"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "approval_id": second }))
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn ticking_a_task_does_not_make_an_older_approval_look_edited(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let page_id = legacy_page(&app, &f, "approved").await?;
    let (org, page) = (f.org.id as i64, page_id as i64);
    let version = Page::find_or_fail(page_id).await?.content_version;
    // An approval from before snapshots knows the text only by its version number.
    db::query!(
        "INSERT INTO approval_requests (organization_id, entity_type, entity_id, title, status, exclusive, subject_meta)
         VALUES ({org}, 'page', {page}, 'Runbook', 'approved', true,
             jsonb_build_object('content_version', {version}::int, 'content_version_at_decision', {version}::int))"
    )
    .statement()
    .await?;

    app.post(format!("/docs/{page_id}/inline-tasks/t-0/toggle"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "checked": true }))
        .await
        .assert_ok();
    assert!(Page::find_or_fail(page_id).await?.content_version > version);

    submit(&app, &f.author, page_id, &[&f.reviewer]).await;
    app.delete(format!("/docs/{page_id}/approvals"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .await
        .assert_ok();
    assert_eq!(state(page_id).await?, (PageApprovalStatus::Approved, false));

    Ok(())
}

const ROLLBACK: &str = include_str!("../../scripts/rollback-shared-approvals.sql");

/// Runs the rollback script the way `psql` would, inside one transaction.
async fn roll_back() -> laravel::Result<()> {
    let script: Vec<&str> = ROLLBACK.lines().filter(|line| !line.starts_with("--")).collect();
    let script = script.join("\n");
    db::transaction(async |tx| {
        for statement in script.split(';').map(str::trim) {
            if !matches!(statement, "" | "BEGIN" | "COMMIT") {
                tx.query(AssertSqlSafe(statement.to_owned())).statement().await?;
            }
        }
        Ok(())
    })
    .await
}

async fn count(sql: &'static str) -> laravel::Result<i64> {
    Ok(db::default_connection()?.query(sql).scalar::<i64>().await?.unwrap_or(0))
}

#[laravel::test]
async fn the_rollback_script_hands_approvals_back_to_the_previous_release(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let carried = legacy_page(&app, &f, "in_review").await?;
    legacy(&f, carried, "in_review", 1, 1, &[(&f.reviewer, "pending")]).await?;
    let answered = legacy_page(&app, &f, "in_review").await?;
    legacy(&f, answered, "in_review", 1, 1, &[(&f.reviewer, "pending")]).await?;
    db::transaction(async |tx| data_move::migrate(tx).await).await?;

    // What the new release adds: an answer, a request of its own and a removed reviewer.
    approve(&app, &f.reviewer, answered).await;
    let added = runbook(&app, &f.author, None).await;
    let sent = submit(&app, &f.author, added, &[&f.reviewer, &f.second]).await;
    let version = sent["active"]["submitted_version_id"].as_u64().expect("sent version");
    app.patch(format!("/docs/{added}/approvals/approvers"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "remove": [f.second.id] }))
        .await
        .assert_ok();
    let recorded = "SELECT COUNT(*) FROM migrations WHERE migration LIKE '2026_12_22_00000%'";
    let before = count(recorded).await?;

    roll_back().await?;

    assert_eq!(
        count("SELECT COUNT(*) FROM page_versions WHERE snapshot_reason = 'approval'").await?,
        0
    );
    let kept = PageVersion::find_or_fail(version).await?;
    assert_eq!(kept.snapshot_reason, PageVersionReason::Manual);
    assert_eq!(kept.version_name.as_deref(), Some("Sent for approval"));
    assert_eq!(
        count("SELECT COUNT(*) FROM approval_requests WHERE entity_type = 'page'").await?,
        0
    );
    let dropped = "SELECT COUNT(*) FROM approval_decisions WHERE decision IN ('removed', 'handed_over')";
    assert_eq!(count(dropped).await?, 0);
    assert_eq!(count("SELECT COUNT(*) FROM page_approvals").await?, 2);
    assert_eq!(state(carried).await?.0, PageApprovalStatus::InReview);
    assert_eq!(state(answered).await?.0, PageApprovalStatus::InReview);
    assert_eq!(state(added).await?.0, PageApprovalStatus::Draft);
    assert_eq!(count(recorded).await?, before - 2);

    // Upgrading again copies what the old records hold by then.
    db::transaction(async |tx| data_move::migrate(tx).await).await?;
    assert_eq!(statuses(carried).await?, ["pending"]);
    assert_eq!(statuses(answered).await?, ["pending"]);
    assert_eq!(statuses(added).await?, Vec::<String>::new());

    Ok(())
}
