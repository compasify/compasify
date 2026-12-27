//! One inbox for page and project approvals: what waits, what was sent, what is done, and nothing
//! about items the person cannot view.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use app::models::{OrgRole, OrganizationMember, Page, PermissionSchemeGrant, PersonalApiToken, User};
use compasify_approvals::ApprovalRequest;
use laravel::db::{self, Json as DbJson};
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value, json};

use crate::approval_flows::{Fixture, budget, fixture, gate, new_page, post, send, send_page, token};

async fn read(app: &Application, user: &User, url: &str) -> Value {
    let answer = app.get(url).acting_as(user).header("accept", "application/json").await;
    answer.assert_ok();
    answer.json()
}

async fn tab(app: &Application, user: &User, name: &str) -> Vec<Value> {
    let page = read(app, user, &format!("/approvals/inbox?tab={name}")).await;
    page["items"].as_array().expect("items").clone()
}

/// `(entity type, entity id)` of each row.
fn subjects(items: &[Value]) -> Vec<(String, u64)> {
    items
        .iter()
        .map(|item| {
            (
                item["entity_type"].as_str().expect("entity type").to_owned(),
                item["entity_id"].as_u64().expect("entity id"),
            )
        })
        .collect()
}

async fn waiting(app: &Application, user: &User) -> u64 {
    read(app, user, "/approvals/inbox/count").await["waiting"]
        .as_u64()
        .expect("count")
}

fn steps(reviewers: &[&User]) -> Value {
    let stages: Vec<Value> = reviewers
        .iter()
        .enumerate()
        .map(|(index, user)| json!({ "name": format!("Step {}", index + 1), "reviewer_ids": [user.id] }))
        .collect();
    json!({ "stages": stages })
}

async fn send_budget(app: &Application, f: &Fixture, reviewers: &[&User]) -> laravel::Result<(u64, u64)> {
    let budget = budget(f).await?;
    let (status, sent) = send(app, &f.author, "budget", budget.id, steps(reviewers)).await;
    assert_eq!(status, 201, "{sent}");
    Ok((budget.id, sent["approval"]["id"].as_u64().expect("approval id")))
}

async fn send_to(app: &Application, f: &Fixture, page: u64, reviewer: &User) {
    let (status, sent) = send_page(app, &f.author, page, json!({ "reviewer_ids": [reviewer.id] })).await;
    assert_eq!(status, 201, "{sent}");
}

async fn answer(app: &Application, user: &User, request: u64) {
    let (status, body) = post(
        app,
        user,
        &format!("/approvals/{request}/decide"),
        json!({ "decision": "approved" }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
}

#[laravel::test(app = app::testing::create)]
async fn pages_and_project_items_share_one_inbox(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let (budget, request) = send_budget(&app, &f, &[&f.reviewer]).await?;
    send_to(&app, &f, f.page, &f.reviewer).await;

    let items = tab(&app, &f.reviewer, "waiting").await;
    assert_eq!(
        subjects(&items),
        [("page".to_owned(), f.page), ("budget".to_owned(), budget)]
    );
    assert_eq!(waiting(&app, &f.reviewer).await, 2);

    assert_eq!(items[0]["title"], "Runbook");
    let docs_project = Page::find_or_fail(f.page).await?.project_id().await?.expect("project");
    assert_eq!(items[0]["url"], format!("/projects/{docs_project}/docs/{}", f.page));
    assert_eq!(items[0]["item_url"], Value::Null);
    assert_eq!(items[0]["requested_by"]["id"], f.author.id);
    assert_eq!(items[0]["overdue"], false);
    assert_eq!(items[1]["step"], json!({ "name": "Step 1", "number": 1, "total": 1 }));
    assert_eq!(
        items[1]["url"],
        format!("/projects/{}/governance#approval-{request}", f.project.id)
    );

    assert_eq!(tab(&app, &f.author, "sent").await.len(), 2);
    assert_eq!(waiting(&app, &f.author).await, 0);

    app.get("/approvals/inbox")
        .acting_as(&f.reviewer)
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("items", 2);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_step_shows_up_only_once_it_starts(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let (_, request) = send_budget(&app, &f, &[&f.reviewer, &f.second]).await?;

    assert_eq!(waiting(&app, &f.reviewer).await, 1);
    assert_eq!(waiting(&app, &f.second).await, 0);
    assert!(tab(&app, &f.second, "waiting").await.is_empty());

    answer(&app, &f.reviewer, request).await;
    assert_eq!(waiting(&app, &f.reviewer).await, 0);
    let answered = tab(&app, &f.reviewer, "done").await;
    assert_eq!(answered[0]["status"], "pending");
    assert_eq!(answered[0]["step"]["number"], 2);
    let started = tab(&app, &f.second, "waiting").await;
    assert_eq!(started[0]["step"], json!({ "name": "Step 2", "number": 2, "total": 2 }));

    answer(&app, &f.second, request).await;
    for user in [&f.author, &f.reviewer, &f.second] {
        assert!(tab(&app, user, "waiting").await.is_empty());
        assert!(tab(&app, user, "sent").await.is_empty());
        assert_eq!(tab(&app, user, "done").await[0]["status"], "approved");
    }

    // Closed by the first step, so the second reviewer was never asked.
    let (_, refused) = send_budget(&app, &f, &[&f.reviewer, &f.second]).await?;
    let url = format!("/approvals/{refused}/decide");
    post(&app, &f.reviewer, &url, json!({ "decision": "rejected" })).await;
    assert_eq!(tab(&app, &f.reviewer, "done").await.len(), 2);
    assert_eq!(tab(&app, &f.second, "done").await.len(), 1);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn items_out_of_reach_leave_the_inbox(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let (_, request) = send_budget(&app, &f, &[&f.reviewer]).await?;
    send_to(&app, &f, f.page, &f.reviewer).await;
    assert_eq!(waiting(&app, &f.reviewer).await, 2);

    PermissionSchemeGrant::query()
        .filter(PermissionSchemeGrant::grantee_id.eq(f.reviewer.id))
        .delete()
        .await?;
    let items = tab(&app, &f.reviewer, "waiting").await;
    assert_eq!(subjects(&items), [("page".to_owned(), f.page)]);
    assert_eq!(waiting(&app, &f.reviewer).await, 1);

    let mut finished = ApprovalRequest::find_or_fail(request).await?;
    update!(finished { status: "approved" }).await?;
    assert!(tab(&app, &f.reviewer, "done").await.is_empty());

    let mut membership = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(f.org.id) & OrganizationMember::user_id.eq(f.reviewer.id),
    )
    .await?
    .expect("membership");
    update!(membership { role: OrgRole::Guest }).await?;
    app.get("/approvals/inbox")
        .acting_as(&f.reviewer)
        .header("accept", "application/json")
        .await
        .assert_status(403);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn the_inbox_follows_the_active_organization(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    send_budget(&app, &f, &[&f.reviewer]).await?;

    let other =
        app::actions::organizations::bootstrap::create_organization_with_defaults(&f.reviewer, "Other", None).await?;
    let mut reviewer = User::find_or_fail(f.reviewer.id).await?;
    update!(reviewer {
        active_organization_id: Some(other.id)
    })
    .await?;
    assert_eq!(waiting(&app, &reviewer).await, 0);
    assert!(tab(&app, &reviewer, "waiting").await.is_empty());

    update!(reviewer {
        active_organization_id: Some(f.org.id)
    })
    .await?;
    assert_eq!(waiting(&app, &reviewer).await, 1);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn reading_on_neither_repeats_nor_skips(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let mut sent = Vec::new();
    for _ in 0..27 {
        sent.push(send_budget(&app, &f, &[&f.reviewer]).await?.1);
    }

    let first = read(&app, &f.reviewer, "/approvals/inbox").await;
    let cursor = first["next_cursor"].as_u64().expect("more to read");
    assert_eq!(first["items"].as_array().expect("items").len(), 25);
    // Neither a new request nor an answer moves the rest of the list.
    send_budget(&app, &f, &[&f.reviewer]).await?;
    answer(&app, &f.reviewer, sent[20]).await;

    let rest = read(&app, &f.reviewer, &format!("/approvals/inbox?cursor={cursor}")).await;
    assert_eq!(rest["next_cursor"], Value::Null);
    let mut seen: Vec<u64> = [&first, &rest]
        .iter()
        .flat_map(|page| page["items"].as_array().expect("items"))
        .filter_map(|item| item["id"].as_u64())
        .collect();
    seen.reverse();
    assert_eq!(seen, sent);
    assert_eq!(waiting(&app, &f.reviewer).await, 27);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn the_page_the_inbox_links_to_shows_old_open_requests(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let (_, oldest) = send_budget(&app, &f, &[&f.reviewer]).await?;
    for _ in 0..50 {
        let (_, request) = send_budget(&app, &f, &[&f.second]).await?;
        answer(&app, &f.second, request).await;
    }
    let governance = app
        .get(format!("/projects/{}/governance", f.project.id))
        .acting_as(&f.reviewer)
        .await;
    governance.assert_ok();
    let shown = governance.assert_inertia().page().props["approvals"].clone();
    let shown = shown.as_array().expect("approvals");
    assert_eq!(shown.len(), 51);
    let item = shown.last().expect("the oldest request");
    assert_eq!(item["request"]["id"], oldest);
    assert_eq!(item["can_decide"], true);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_longer_inbox_does_not_cost_more_queries(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let queries = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&queries);
    db::listen(move |_| {
        counter.fetch_add(1, Ordering::Relaxed);
    });
    let count = async || {
        queries.store(0, Ordering::Relaxed);
        let waiting = waiting(&app, &f.manager).await;
        (waiting, queries.load(Ordering::Relaxed))
    };
    let send_two = async || -> laravel::Result<()> {
        send_to(&app, &f, new_page(&app, &f.author).await, &f.manager).await;
        let gate = gate(&f).await?;
        let (status, sent) = send(&app, &f.author, "phase_gate", gate.id, steps(&[&f.manager])).await;
        assert_eq!(status, 201, "{sent}");
        Ok(())
    };

    send_two().await?;
    let (waiting_few, few) = count().await;
    for _ in 0..8 {
        send_two().await?;
    }
    let (waiting_many, many) = count().await;
    assert_eq!((waiting_few, waiting_many), (2, 18));
    assert!(few > 0 && many <= few, "{few} queries for 2 requests, {many} for 18");
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn late_requests_are_marked(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let page = new_page(&app, &f.author).await;
    send_to(&app, &f, f.page, &f.reviewer).await;
    send_to(&app, &f, page, &f.reviewer).await;
    let mut late =
        ApprovalRequest::first_where(ApprovalRequest::entity_id.eq(page) & ApprovalRequest::entity_type.eq("page"))
            .await?
            .expect("request");
    update!(late {
        due_at: Some(laravel::now().minus(1.days()).timestamp())
    })
    .await?;

    let items = tab(&app, &f.reviewer, "waiting").await;
    assert_eq!([&items[0]["overdue"], &items[1]["overdue"]], [true, false]);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn the_api_needs_both_read_scopes_and_an_unrestricted_token(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    send_to(&app, &f, f.page, &f.reviewer).await;
    let raw = token(&f.reviewer).await?;
    let read = || {
        app.get("/api/v1/approvals/inbox")
            .header("authorization", format!("Bearer {raw}"))
    };
    read().await.assert_status(403);

    let mut stored = PersonalApiToken::first_where(PersonalApiToken::user_id.eq(f.reviewer.id))
        .await?
        .expect("token");
    let scopes = DbJson(vec!["read:docs".to_owned(), "read:issues".to_owned()]);
    update!(stored { scopes: scopes }).await?;
    let answer = read().await;
    answer.assert_ok();
    assert_eq!(answer.json()["items"][0]["entity_id"], f.page);

    update!(stored {
        project_ids: Some(DbJson(vec![f.project.id]))
    })
    .await?;
    read().await.assert_status(403);
    Ok(())
}
