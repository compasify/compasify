use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    AuditLog, Notification, OrgRole, Organization, OrganizationMember, Page, PageApprovalStatus, PageAsset, PageSpace,
    PageTemplate, PageVerificationStatus, User,
};
use app::services::docs_governance;
use laravel::db;
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

struct Fixture {
    org: Organization,
    owner: User,
    author: User,
    reviewer: User,
}

async fn fixture() -> laravel::Result<Fixture> {
    let owner = User::factory().super_admin().create().await?;
    let author = User::factory().create().await?;
    let reviewer = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Governance Org", Some("gov-org")).await?;
    for user in [&author, &reviewer] {
        create!(OrganizationMember {
            organization_id: org.id,
            user_id: user.id,
            role: OrgRole::Member,
            joined_at: laravel::now(),
        })
        .await?;
    }
    Ok(Fixture {
        org,
        owner,
        author,
        reviewer,
    })
}

async fn create_space(app: &Application, owner: &User, key: &str, settings: Value) -> u64 {
    let res: Value = app
        .post("/docs/spaces")
        .acting_as(owner)
        .header("accept", "application/json")
        .json(json!({
            "key": key,
            "name": format!("{key} Space"),
            "kind": "workspace",
            "settings": settings
        }))
        .await
        .assert_status(201)
        .json();
    let space_id = res["space"]["id"].as_u64().unwrap();
    app.put(format!("/docs/spaces/{key}/permissions"))
        .acting_as(owner)
        .header("accept", "application/json")
        .json(json!({
            "grants": [
                { "subject_type": "org_members", "subject_id": 0, "permission": "view_space" },
                { "subject_type": "org_members", "subject_id": 0, "permission": "create_edit_pages" },
                { "subject_type": "org_members", "subject_id": 0, "permission": "comment_pages" },
                { "subject_type": "org_members", "subject_id": 0, "permission": "export_pages" }
            ]
        }))
        .await
        .assert_ok();
    space_id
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

#[laravel::test]
async fn approvals_lifecycle_edit_behavior_and_audit_log(app: Application) -> laravel::Result<()> {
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

    // 1. Mark-edited behavior + changes_requested -> re-submit -> approved -> edit
    let p1 = create_page(
        &app,
        &f.author,
        json!({ "space_key": "MARK", "title": "Production Runbook" }),
    )
    .await;

    // Request approval
    app.post(format!("/docs/{p1}/approvals"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({
            "reviewer_ids": [f.reviewer.id],
            "note": "Initial review"
        }))
        .await
        .assert_status(201)
        .assert_json_path("approval_status", "in_review");

    // Non-reviewer (author) cannot decide
    app.post(format!("/docs/{p1}/approvals/decide"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "decision": "approved" }))
        .await
        .assert_status(403);

    // Reviewer requests changes
    app.post(format!("/docs/{p1}/approvals/decide"))
        .acting_as(&f.reviewer)
        .header("accept", "application/json")
        .json(json!({ "decision": "changes_requested", "comment": "Add rollback steps" }))
        .await
        .assert_ok()
        .assert_json_path("approval_status", "changes_requested");

    // Re-submit & approve
    app.post(format!("/docs/{p1}/approvals"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "reviewer_ids": [f.reviewer.id], "note": "Added rollback" }))
        .await
        .assert_status(201);

    app.post(format!("/docs/{p1}/approvals/decide"))
        .acting_as(&f.reviewer)
        .header("accept", "application/json")
        .json(json!({ "decision": "approved", "comment": "LGTM" }))
        .await
        .assert_ok()
        .assert_json_path("approval_status", "approved");

    let page1 = Page::find_or_fail(p1).await?;
    assert_eq!(page1.approval_status, PageApprovalStatus::Approved);
    assert!(!page1.edited_after_approval);
    assert!(
        AuditLog::query()
            .filter(
                AuditLog::organization_id.eq(f.org.id)
                    & AuditLog::target_id.eq(p1 as i64)
                    & AuditLog::category.eq("docs")
            )
            .exists()
            .await?
    );

    // Edit content under mark_edited -> edited_after_approval flips to true, status stays approved
    let saved = app
        .patch(format!("/docs/{p1}/content"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({
            "content_json": { "type": "doc", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Post-approval edit" }] }] },
            "expected_version": 1
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(saved["edited_after_approval"], true);
    assert_eq!(saved["approval_status"], "approved");

    // 2. Reset-status behavior: editing title or content resets approval_status to draft
    let p2 = create_page(
        &app,
        &f.author,
        json!({ "space_key": "RESET", "title": "Strict Compliance SOP" }),
    )
    .await;
    app.post(format!("/docs/{p2}/approvals"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "reviewer_ids": [f.reviewer.id] }))
        .await
        .assert_status(201);
    app.post(format!("/docs/{p2}/approvals/decide"))
        .acting_as(&f.reviewer)
        .header("accept", "application/json")
        .json(json!({ "decision": "approved" }))
        .await
        .assert_ok();

    app.patch(format!("/docs/{p2}"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "title": "Strict Compliance SOP v2" }))
        .await
        .assert_ok();
    let page2 = Page::find_or_fail(p2).await?;
    assert_eq!(page2.approval_status, PageApprovalStatus::Draft);
    assert!(!page2.edited_after_approval);

    Ok(())
}

#[laravel::test]
async fn verified_wiki_ttl_and_auto_expiry_scheduler(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let page_id = create_page(&app, &f.author, json!({ "title": "Incident Escalation Policy" })).await;

    let verified_res: Value = app
        .post(format!("/docs/{page_id}/verify"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "ttl_days": 30 }))
        .await
        .assert_ok()
        .json();
    assert_eq!(verified_res["verification_status"], "verified");
    assert!(verified_res["verified_until"].is_string());

    // Backdate verified_until past NOW() and run scheduler
    let pid = page_id as i64;
    db::query!("UPDATE pages SET verified_until = NOW() - interval '1 day' WHERE id = {pid}")
        .update()
        .await?;

    let expired_count = docs_governance::expire_due_verifications().await?;
    assert!(expired_count >= 1);

    let refreshed = Page::find_or_fail(page_id).await?;
    assert_eq!(refreshed.verification_status, PageVerificationStatus::NeedsReview);

    // Owner receives notification and Audit Log records expiry
    assert!(
        Notification::query()
            .filter(
                Notification::user_id.eq(f.author.id)
                    & Notification::organization_id.eq(f.org.id)
                    & Notification::event_type.eq("page_verification_expired")
            )
            .exists()
            .await?
    );
    assert!(
        AuditLog::query()
            .filter(
                AuditLog::organization_id.eq(f.org.id)
                    & AuditLog::target_id.eq(pid)
                    & AuditLog::action.eq("page.verification_expired")
            )
            .exists()
            .await?
    );

    Ok(())
}

#[laravel::test]
async fn template_variables_substitution_and_xss_sanitization(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let space_id = create_space(&app, &f.owner, "ENG", json!({})).await;

    // Create a template with built-in and {{input:...}} variables
    let src_id = create_page(
        &app,
        &f.author,
        json!({
            "space_key": "ENG",
            "title": "RFC Template Source",
            "content_json": {
                "type": "doc",
                "content": [
                    {
                        "type": "heading",
                        "attrs": { "level": 1 },
                        "content": [{ "type": "text", "text": "Service: {{input:Service Name}}" }]
                    },
                    {
                        "type": "paragraph",
                        "content": [
                            { "type": "text", "text": "Space={{space.key}} Date={{date}} Author={{user.name}}" }
                        ]
                    }
                ]
            }
        }),
    )
    .await;

    let saved_tmpl: Value = app
        .post(format!("/docs/{src_id}/save-as-template"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "name": "Service RFC Blueprint", "description": "Standard RFC" }))
        .await
        .assert_status(201)
        .json();
    let template_id = saved_tmpl["id"].as_u64().unwrap();

    // Instantiate template with malicious HTML/script payload inside {{input:Service Name}}
    let created = app
        .post("/docs")
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({
            "space_id": space_id,
            "template_id": template_id,
            "title": "RFC - Billing API",
            "template_inputs": {
                "Service Name": "<script>alert(1)</script> Billing API"
            }
        }))
        .await
        .assert_status(201)
        .json();
    let created_id = created["id"].as_u64().unwrap();

    let page = Page::find_or_fail(created_id).await?;
    let doc_str = page.content_json.to_string();
    assert!(doc_str.contains("Billing API"));
    assert!(doc_str.contains("Space=ENG"));
    assert!(doc_str.contains(&format!("Author={}", f.author.name)));
    assert!(!doc_str.contains("{{input:"));
    assert!(!doc_str.contains("{{space.key}}"));
    assert!(!doc_str.contains("{{date}}"));
    assert!(!doc_str.contains("{{user.name}}"));
    assert!(
        !page.content_html.contains("<script>"),
        "raw <script> tag must never appear in HTML"
    );

    // Verify PageTemplate variables_schema captured Service Name
    let tmpl_model = PageTemplate::find_or_fail(template_id).await?;
    let schema_dump = tmpl_model.variables_schema.to_string();
    assert!(schema_dump.contains("Service Name"));

    Ok(())
}

#[laravel::test]
async fn analytics_zero_results_stale_pages_and_retention_scheduler(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let f = fixture().await?;

    let ret_a_id = create_space(&app, &f.owner, "RETA", json!({})).await;
    let ret_b_id = create_space(&app, &f.owner, "RETB", json!({})).await;

    // 1. Analytics: views across multiple users, zero-result search, stale content
    let hot_page_id = create_page(
        &app,
        &f.owner,
        json!({ "space_key": "RETA", "title": "Hot Onboarding Doc" }),
    )
    .await;
    let stale_page_id = create_page(
        &app,
        &f.owner,
        json!({ "space_key": "RETA", "title": "Old Forgotten Spec" }),
    )
    .await;

    // Backdate stale_page_id by 120 days (note: keep approval_status approved so retention draft purge won't touch it yet)
    let stale_i64 = stale_page_id as i64;
    db::query!(
        "UPDATE pages SET updated_at = NOW() - interval '120 days', approval_status = 'approved' WHERE id = {stale_i64}"
    )
    .update()
    .await?;

    // View hot_page_id: owner x2, author x1 -> 3 views, 2 unique readers
    for viewer in [&f.owner, &f.owner, &f.author] {
        app.get(format!("/docs/{hot_page_id}"))
            .acting_as(viewer)
            .header("accept", "application/json")
            .await
            .assert_ok();
    }

    // Zero-result search
    app.get("/docs/page-search?q=nonexistent_xylophone_term_99")
        .acting_as(&f.author)
        .header("accept", "application/json")
        .await
        .assert_ok();

    let analytics: Value = app
        .get("/docs/spaces/RETA/analytics?days=30&stale_days=90")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(analytics["summary"]["total_views"].as_i64().unwrap() >= 3);
    assert!(analytics["summary"]["unique_readers"].as_i64().unwrap() >= 2);
    assert!(
        analytics["topPages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == hot_page_id)
    );
    assert!(
        analytics["stalePages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == stale_page_id)
    );

    let org_analytics: Value = app
        .get("/docs/analytics?days=30&stale_days=90")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        org_analytics["zeroResultQueries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|q| q["query_text"] == "nonexistent_xylophone_term_99")
    );

    // 2. Retention scheduler strictly respects policy scope, home_page_id, and verified/non-draft subtrees
    app.put("/docs/spaces/RETA/retention")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "is_enabled": true,
            "trash_retention_days": 30,
            "draft_retention_days": 14,
            "archive_stale_days": null
        }))
        .await
        .assert_ok();

    // RETA: old_trash (45d) -> PURGE; fresh_trash (5d) -> KEEP
    let old_trash_id = create_page(&app, &f.owner, json!({ "space_key": "RETA", "title": "Expired Trash" })).await;
    let old_asset_res: Value = app
        .post(format!("/docs/{old_trash_id}/assets"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(b"trash blob".to_vec(), "old.txt"))
        .await
        .assert_status(201)
        .json();
    let old_asset_id = old_asset_res["id"].as_u64().unwrap();
    app.delete(format!("/docs/{old_trash_id}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();
    let old_trash_i64 = old_trash_id as i64;
    db::query!("UPDATE pages SET deleted_at = NOW() - interval '45 days' WHERE id = {old_trash_i64}")
        .update()
        .await?;

    let fresh_trash_id = create_page(&app, &f.owner, json!({ "space_key": "RETA", "title": "Fresh Trash" })).await;
    app.delete(format!("/docs/{fresh_trash_id}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();

    // RETA: old_draft (30d) -> TRASH, restorable; home_draft (30d, home_page_id) -> KEEP;
    // verified_parent_draft (30d draft with verified child) -> KEEP; approved_old (30d approved) -> KEEP
    let old_draft_id = create_page(
        &app,
        &f.owner,
        json!({ "space_key": "RETA", "title": "Abandoned Draft" }),
    )
    .await;
    let home_draft_id = create_page(&app, &f.owner, json!({ "space_key": "RETA", "title": "RETA Home" })).await;
    app.patch("/docs/spaces/RETA")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "home_page_id": home_draft_id }))
        .await
        .assert_ok();

    let parent_draft_id = create_page(
        &app,
        &f.owner,
        json!({ "space_key": "RETA", "title": "Draft Parent With Verified Child" }),
    )
    .await;
    let verified_child_id = create_page(
        &app,
        &f.owner,
        json!({ "space_key": "RETA", "parent_id": parent_draft_id, "title": "Verified Child" }),
    )
    .await;
    app.post(format!("/docs/{verified_child_id}/verify"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "ttl_days": 90 }))
        .await
        .assert_ok();

    // A subpage that was approved and then edited is a draft again; its parent must not take it to the trash
    let reworked_parent_id = create_page(
        &app,
        &f.owner,
        json!({ "space_key": "RETA", "title": "Draft Parent With Reworked Child" }),
    )
    .await;
    let reworked_child_id = create_page(
        &app,
        &f.owner,
        json!({ "space_key": "RETA", "parent_id": reworked_parent_id, "title": "Reworked Child" }),
    )
    .await;
    app.post(format!("/docs/{reworked_child_id}/approvals"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "reviewer_ids": [f.reviewer.id] }))
        .await
        .assert_status(201);
    app.post(format!("/docs/{reworked_child_id}/approvals/decide"))
        .acting_as(&f.reviewer)
        .header("accept", "application/json")
        .json(json!({ "decision": "approved", "comment": "ok" }))
        .await
        .assert_ok();
    let reworked_child_i64 = reworked_child_id as i64;
    db::query!("UPDATE pages SET approval_status = 'draft' WHERE id = {reworked_child_i64}")
        .update()
        .await?;

    // RETB (retention disabled): old trash & old draft -> MUST SURVIVE
    let other_trash_id = create_page(&app, &f.owner, json!({ "space_key": "RETB", "title": "RETB Trash" })).await;
    app.delete(format!("/docs/{other_trash_id}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();
    let other_draft_id = create_page(&app, &f.owner, json!({ "space_key": "RETB", "title": "RETB Draft" })).await;

    for pid in [
        old_draft_id,
        home_draft_id,
        parent_draft_id,
        reworked_parent_id,
        reworked_child_id,
        other_draft_id,
    ] {
        let p = pid as i64;
        db::query!("UPDATE pages SET updated_at = NOW() - interval '30 days' WHERE id = {p}")
            .update()
            .await?;
    }
    // A page keeps the date it had in Confluence, but it only just arrived here
    let imported_id = create_page(&app, &f.owner, json!({ "space_key": "RETA", "title": "Imported Page" })).await;
    let imported_i64 = imported_id as i64;
    db::query!(
        "UPDATE pages SET updated_at = NOW() - interval '400 days', external_source = 'confluence', external_id = '77'
         WHERE id = {imported_i64}"
    )
    .update()
    .await?;
    let other_trash_i64 = other_trash_id as i64;
    db::query!("UPDATE pages SET deleted_at = NOW() - interval '45 days' WHERE id = {other_trash_i64}")
        .update()
        .await?;

    // Verify space IDs exist as expected
    let _ = (
        PageSpace::find_or_fail(ret_a_id).await?,
        PageSpace::find_or_fail(ret_b_id).await?,
    );

    docs_governance::run_retention_policies().await?;

    // Purged in-policy items
    assert!(
        Page::find(old_trash_id).await?.is_none(),
        "expired trash must be purged"
    );
    assert!(
        PageAsset::find(old_asset_id).await?.is_none(),
        "purged page asset must be deleted"
    );
    assert!(
        Page::find(old_draft_id).await?.is_some_and(|p| p.is_deleted()),
        "an untouched draft goes to the trash and is never deleted for good"
    );
    assert!(
        AuditLog::query()
            .filter(AuditLog::action.eq("retention.trashed_draft_page") & AuditLog::target_id.eq(old_draft_id as i64))
            .exists()
            .await?
    );

    // Preserved items
    assert!(Page::find(fresh_trash_id).await?.is_some(), "fresh trash must survive");
    assert!(
        Page::find(home_draft_id).await?.is_some_and(|p| !p.is_deleted()),
        "space home_page_id must survive"
    );
    assert!(
        Page::find(parent_draft_id).await?.is_some_and(|p| !p.is_deleted()),
        "draft parent of verified child must survive"
    );
    for id in [reworked_parent_id, reworked_child_id] {
        assert!(
            Page::find(id).await?.is_some_and(|p| !p.is_deleted()),
            "a page with an approved request, and its parent, must survive"
        );
    }
    assert!(
        Page::find(stale_page_id).await?.is_some_and(|p| !p.is_deleted()),
        "approved page must survive draft retention"
    );
    assert!(
        Page::find(imported_id).await?.is_some_and(|p| !p.is_deleted()),
        "a freshly imported page must survive whatever its original date"
    );
    assert!(Page::find(other_trash_id).await?.is_some(), "RETB trash must survive");
    assert!(
        Page::find(other_draft_id).await?.is_some_and(|p| !p.is_deleted()),
        "RETB draft must survive"
    );

    assert!(
        AuditLog::query()
            .filter(AuditLog::organization_id.eq(f.org.id) & AuditLog::action.eq("retention.purged_page"))
            .exists()
            .await?
    );

    Ok(())
}

#[laravel::test]
async fn concurrent_multi_reviewer_decide_transitions_to_approved(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let reviewer2 = User::factory().create().await?;
    create!(OrganizationMember {
        organization_id: f.org.id,
        user_id: reviewer2.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    let page_id = create_page(&app, &f.author, json!({ "title": "Concurrent Approval Page" })).await;
    app.post(format!("/docs/{page_id}/approvals"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "reviewer_ids": [f.reviewer.id, reviewer2.id] }))
        .await
        .assert_status(201);

    let (res1, res2) = tokio::join!(
        app.post(format!("/docs/{page_id}/approvals/decide"))
            .acting_as(&f.reviewer)
            .header("accept", "application/json")
            .json(json!({ "decision": "approved", "comment": "R1 ok" })),
        app.post(format!("/docs/{page_id}/approvals/decide"))
            .acting_as(&reviewer2)
            .header("accept", "application/json")
            .json(json!({ "decision": "approved", "comment": "R2 ok" })),
    );
    res1.assert_ok();
    res2.assert_ok();

    let final_page = Page::find_or_fail(page_id).await?;
    assert_eq!(final_page.approval_status, PageApprovalStatus::Approved);

    Ok(())
}

#[laravel::test]
async fn approval_requests_reach_each_reviewer_in_their_language(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let vietnamese = User::factory().locale("vi").create().await?;
    create!(OrganizationMember {
        organization_id: f.org.id,
        user_id: vietnamese.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    let page_id = create_page(&app, &f.author, json!({ "title": "Quy trình" })).await;
    app.post(format!("/docs/{page_id}/approvals"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "reviewer_ids": [f.reviewer.id, vietnamese.id] }))
        .await
        .assert_status(201);

    for (reviewer, expected) in [
        (&f.reviewer, "requested your approval on"),
        (&vietnamese, "cho bạn duyệt"),
    ] {
        let notification = Notification::first_where(
            Notification::user_id.eq(reviewer.id) & Notification::event_type.eq("page_approval_requested"),
        )
        .await?
        .unwrap();
        assert!(notification.title.contains(expected), "{}", notification.title);
    }
    Ok(())
}
