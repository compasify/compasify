//! Passing a review to someone else, and reminding reviewers before a request is due.

use app::console::send_approval_reminders;
use app::models::{Notification, NotificationPreference, OrgRole, Page, PageMute, ProjectPermission, User};
use compasify_approvals::reminders::send_due;
use compasify_approvals::{ApprovalDecision, ApprovalEvent, ApprovalRequest};
use laravel::db;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

use crate::approval_flows::{
    Fixture, SPACE_FLOW, budget, configure, fixture, gate, grant, latest, member, new_page, post, send, send_page,
    steps_of, token,
};

fn from_now(hours: i64) -> Timestamp {
    Timestamp::from(laravel::now()) + hours.hours()
}

/// The coming midnight, where whoever sends the requests lives unless a test says otherwise.
fn midnight() -> Timestamp {
    let now = Timestamp::from(laravel::now()).as_second();
    Timestamp::from_second((now / 86_400 + 1) * 86_400).expect("a date")
}

/// Starts a test in the morning, so that reminders are not held back for the night.
fn start_in_the_morning(app: &Application) {
    app.travel_to(midnight() + 9.hours());
}

fn ids(users: &[&User]) -> Vec<u64> {
    users.iter().map(|user| user.id).collect()
}

/// Sends a budget for approval, one step for each group of reviewers.
async fn send_budget(app: &Application, f: &Fixture, steps: &[&[&User]], extra: Value) -> laravel::Result<u64> {
    let budget = budget(f).await?;
    let stages: Vec<Value> = steps
        .iter()
        .enumerate()
        .map(|(index, users)| json!({ "name": format!("Step {}", index + 1), "reviewer_ids": ids(users) }))
        .collect();
    let mut body = json!({ "stages": stages });
    for (key, value) in extra.as_object().expect("object") {
        body[key] = value.clone();
    }
    let (status, sent) = send(app, &f.author, "budget", budget.id, body).await;
    assert_eq!(status, 201, "{sent}");
    Ok(sent["approval"]["id"].as_u64().expect("approval id"))
}

async fn hand_over(app: &Application, from: &User, request: u64, body: Value) -> (u16, Value) {
    post(app, from, &format!("/approvals/{request}/hand-over"), body).await
}

async fn give(app: &Application, from: &User, request: u64, to: &User) -> u16 {
    hand_over(app, from, request, json!({ "user_id": to.id })).await.0
}

async fn approve(app: &Application, user: &User, request: u64) -> u16 {
    let url = format!("/approvals/{request}/decide");
    post(app, user, &url, json!({ "decision": "approved" })).await.0
}

async fn change(app: &Application, user: &User, url: String, body: Value) -> u16 {
    app.patch(url)
        .acting_as(user)
        .header("accept", "application/json")
        .json(body)
        .await
        .status()
        .as_u16()
}

async fn reload(request: u64) -> laravel::Result<ApprovalRequest> {
    ApprovalRequest::find_or_fail(request).await
}

/// `(reviewer, decision, handed over by)` of the request's only step.
async fn rows(request: u64) -> laravel::Result<Vec<(u64, String, Option<u64>)>> {
    let request = reload(request).await?;
    let stage = compasify_approvals::ApprovalStage::first_where(
        compasify_approvals::ApprovalStage::approval_request_id.eq(request.id),
    )
    .await?
    .expect("step");
    let rows = ApprovalDecision::query()
        .filter(ApprovalDecision::approval_stage_id.eq(stage.id))
        .order_by(ApprovalDecision::id.asc())
        .get()
        .await?;
    Ok(rows
        .iter()
        .map(|row| {
            let giver = row
                .handed_over_from_id
                .and_then(|id| rows.iter().find(|other| other.id == id))
                .map(|other| other.reviewer_id);
            (row.reviewer_id, row.decision.clone(), giver)
        })
        .collect())
}

fn row(user: &User, decision: &str, from: Option<&User>) -> (u64, String, Option<u64>) {
    (user.id, decision.to_owned(), from.map(|user| user.id))
}

async fn told(user: &User, event_type: &str) -> laravel::Result<Vec<String>> {
    Ok(Notification::query()
        .filter(Notification::user_id.eq(user.id) & Notification::event_type.eq(event_type))
        .order_by(Notification::id.asc())
        .get()
        .await?
        .into_iter()
        .map(|notification| notification.title)
        .collect())
}

async fn events(request: u64, kind: &str) -> laravel::Result<Vec<Value>> {
    Ok(ApprovalEvent::query()
        .filter(ApprovalEvent::approval_request_id.eq(request) & ApprovalEvent::kind.eq(kind))
        .order_by(ApprovalEvent::id.asc())
        .get()
        .await?
        .into_iter()
        .map(|event| event.payload)
        .collect())
}

/// What the project's review screen offers this person for its newest request.
async fn shown(app: &Application, f: &Fixture, user: &User) -> Value {
    let governance = app
        .get(format!("/projects/{}/governance", f.project.id))
        .acting_as(user)
        .await;
    governance.assert_ok();
    governance.assert_inertia().page().props["approvals"][0].clone()
}

#[laravel::test(app = app::testing::create)]
async fn a_step_still_needs_as_many_approvals_after_a_review_changes_hands(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let request = send_budget(&app, &f, &[&[&f.reviewer, &f.second]], json!({})).await?;
    assert_eq!(shown(&app, &f, &f.reviewer).await["hand_over_steps"], json!([1]));
    assert_eq!(shown(&app, &f, &f.lead).await["hand_over_steps"], json!([]));

    let (status, answer) = hand_over(
        &app,
        &f.reviewer,
        request,
        json!({ "user_id": f.lead.id, "comment": " On leave " }),
    )
    .await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(
        rows(request).await?,
        [
            row(&f.reviewer, "handed_over", None),
            row(&f.second, "pending", None),
            row(&f.lead, "pending", Some(&f.reviewer)),
        ]
    );
    assert_eq!(
        events(request, "handed_over").await?,
        [json!({ "to": f.lead.id, "comment": "On leave" })]
    );
    assert_eq!(told(&f.lead, "approval_requested").await?.len(), 1);
    assert_eq!(told(&f.author, "approval_handed_over").await?.len(), 1);

    // Whoever passed their part on no longer has one.
    assert_eq!(approve(&app, &f.reviewer, request).await, 403);
    let item = shown(&app, &f, &f.lead).await;
    assert_eq!(item["can_decide"], true);
    let received = item["steps"][0]["reviewers"][2].clone();
    assert_eq!(received["handed_over_from"]["id"], f.reviewer.id);

    assert_eq!(approve(&app, &f.lead, request).await, 200);
    assert_eq!(
        reload(request).await?.status,
        "pending",
        "the other reviewer still counts"
    );
    assert_eq!(approve(&app, &f.second, request).await, 200);
    assert_eq!(reload(request).await?.status, "approved");
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_review_can_be_passed_on_and_given_back(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let request = send_budget(&app, &f, &[&[&f.reviewer]], json!({})).await?;

    assert_eq!(give(&app, &f.reviewer, request, &f.second).await, 200);
    assert_eq!(give(&app, &f.second, request, &f.lead).await, 200);
    assert_eq!(give(&app, &f.lead, request, &f.reviewer).await, 200);
    assert_eq!(
        rows(request).await?,
        [
            row(&f.reviewer, "pending", Some(&f.lead)),
            row(&f.second, "handed_over", Some(&f.reviewer)),
            row(&f.lead, "handed_over", Some(&f.second)),
        ]
    );
    assert_eq!(events(request, "handed_over").await?.len(), 3);
    assert_eq!(approve(&app, &f.reviewer, request).await, 200);
    assert_eq!(reload(request).await?.status, "approved");
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn only_your_own_open_part_goes_to_someone_who_may_review(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let guest = member(&f.org, OrgRole::Guest).await?;
    let outsider = member(&f.org, OrgRole::Member).await?;
    let mut suspended = member(&f.org, OrgRole::Member).await?;
    grant(&f.scheme, &suspended, &[ProjectPermission::BrowseProjects]).await?;
    update!(suspended {
        suspended_at: Some(Timestamp::from(laravel::now()))
    })
    .await?;
    let stranger = User::factory().create().await?;
    let request = send_budget(&app, &f, &[&[&f.reviewer, &f.second], &[&f.manager]], json!({})).await?;

    // Not somebody else's part, whoever asks.
    for user in [&f.author, &f.lead, &f.owner] {
        assert_eq!(give(&app, user, request, &f.lead).await, 403);
    }
    assert_eq!(give(&app, &outsider, request, &f.lead).await, 404);
    // Not to someone who may not review it, already does, or sent it.
    for user in [
        &guest,
        &outsider,
        &suspended,
        &stranger,
        &f.second,
        &f.reviewer,
        &f.author,
    ] {
        assert_eq!(give(&app, &f.reviewer, request, user).await, 422);
    }
    let first = json!({ "user_id": f.lead.id, "stage_order": 1 });
    assert_eq!(rows(request).await?.len(), 2);

    assert_eq!(approve(&app, &f.reviewer, request).await, 200);
    assert_eq!(give(&app, &f.reviewer, request, &f.lead).await, 409, "already answered");

    // A later step can be passed on before it starts.
    let (status, _) = hand_over(
        &app,
        &f.manager,
        request,
        json!({ "user_id": f.lead.id, "stage_order": 2 }),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(approve(&app, &f.second, request).await, 200);
    assert_eq!(
        hand_over(&app, &f.lead, request, first).await.0,
        409,
        "that step is over"
    );
    assert_eq!(told(&f.lead, "approval_requested").await?.len(), 2);
    assert_eq!(approve(&app, &f.lead, request).await, 200);
    assert_eq!(give(&app, &f.lead, request, &f.manager).await, 409, "closed");
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_phase_gate_goes_only_to_another_project_administrator(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let gate = gate(&f).await?;
    let stages = json!({ "stages": [{ "name": "Gate", "reviewer_ids": [f.manager.id] }] });
    let (status, sent) = send(&app, &f.author, "phase_gate", gate.id, stages).await;
    assert_eq!(status, 201, "{sent}");
    let request = latest("phase_gate", gate.id).await?.id;

    let offered = app
        .get(format!("/approvals/reviewers?approval_id={request}"))
        .acting_as(&f.manager)
        .header("accept", "application/json")
        .await;
    offered.assert_ok();
    let offered = offered.json();
    assert!(
        offered["users"]
            .as_array()
            .expect("users")
            .iter()
            .all(|user| user["id"] != f.reviewer.id)
    );
    assert_eq!(give(&app, &f.manager, request, &f.reviewer).await, 422);
    assert_eq!(give(&app, &f.manager, request, &f.owner).await, 200);
    assert_eq!(approve(&app, &f.owner, request).await, 200);
    assert_eq!(reload(request).await?.status, "approved");
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_reviewer_the_flow_requires_stays_required_in_other_hands(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let flow = json!({ "preset": "fixed_approvers", "steps": [
        { "rule": { "mode": "all", "count": 1 }, "sources": [{ "type": "users", "ids": [f.reviewer.id] }] }
    ] });
    configure(&app, &f.owner, SPACE_FLOW, flow).await;
    assert_eq!(send_page(&app, &f.author, f.page, json!({})).await.0, 201);
    let first = latest("page", f.page).await?;
    let url = format!("/docs/{}/approvals/hand-over", f.page);
    let approvers = format!("/docs/{}/approvals/approvers", f.page);

    // The reviewer, who cannot edit the page, may look for someone to take over.
    app.get(format!("/docs/{}/approvals/reviewers", f.page))
        .acting_as(&f.reviewer)
        .header("accept", "application/json")
        .await
        .assert_ok();

    let to = |user: &User, approval: u64| json!({ "user_id": user.id, "approval_id": approval });
    assert_eq!(post(&app, &f.reviewer, &url, to(&f.author, first.id)).await.0, 422);
    assert_eq!(
        post(&app, &f.reviewer, &url, json!({ "user_id": f.second.id })).await.0,
        422,
        "the request has to be named"
    );

    // Sent again meanwhile: the reviewer has not seen this request.
    assert_eq!(send_page(&app, &f.author, f.page, json!({})).await.0, 201);
    let open = latest("page", f.page).await?;
    assert_eq!(post(&app, &f.reviewer, &url, to(&f.second, first.id)).await.0, 409);

    let answer = app
        .post(format!("/api/v1/docs/{}/approvals/hand-over", f.page))
        .header("authorization", format!("Bearer {}", token(&f.reviewer).await?))
        .header("accept", "application/json")
        .json(to(&f.second, open.id))
        .await;
    answer.assert_ok();
    assert_eq!(answer.json()["active"]["hand_over_steps"], json!([]));
    assert_eq!(
        steps_of(&open).await?,
        [[(f.reviewer.id, "flow".to_owned()), (f.second.id, "flow".to_owned())]]
    );
    let removal = json!({ "remove": [f.second.id], "add": [f.lead.id] });
    assert_eq!(change(&app, &f.author, approvers, removal).await, 403);
    assert_eq!(told(&f.author, "page_approval_handed_over").await?.len(), 1);

    let decide = format!("/docs/{}/approvals/decide", f.page);
    let approved = json!({ "decision": "approved", "approval_id": open.id, "override": false });
    assert_eq!(post(&app, &f.reviewer, &decide, approved.clone()).await.0, 409);
    assert_eq!(post(&app, &f.second, &decide, approved).await.0, 200);
    assert_eq!(reload(open.id).await?.status, "approved");
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn reviewers_of_the_current_step_are_reminded_once(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    start_in_the_morning(&app);
    let due = json!({ "due_at": from_now(48) });
    let request = send_budget(&app, &f, &[&[&f.reviewer, &f.second], &[&f.manager]], due).await?;
    assert_eq!(
        reload(request).await?.due_at.map(Timestamp::as_second),
        Some(from_now(48).as_second())
    );
    assert_eq!(approve(&app, &f.reviewer, request).await, 200);
    assert_eq!(send_due().await?, 0, "too early");

    app.travel_to(from_now(30));
    assert_eq!(send_due().await?, 1);
    send_approval_reminders().await?;
    assert_eq!(send_due().await?, 0);
    assert_eq!(told(&f.second, "approval_due_soon").await?.len(), 1);
    for user in [&f.reviewer, &f.manager, &f.author] {
        assert!(told(user, "approval_due_soon").await?.is_empty());
    }
    assert_eq!(
        events(request, "reminded").await?,
        [json!({ "reviewer_ids": [f.second.id] })]
    );

    // Another date gets its own reminder; the same date does not.
    let url = format!("/approvals/{request}/approvers");
    let same = json!({ "due_at": reload(request).await?.due_at });
    assert_eq!(change(&app, &f.author, url.clone(), same).await, 200);
    assert_eq!(send_due().await?, 0);
    let moved = json!({ "due_at": from_now(40) });
    assert_eq!(change(&app, &f.reviewer, url.clone(), moved.clone()).await, 403);
    assert_eq!(change(&app, &f.author, url.clone(), moved).await, 200);
    assert_eq!(send_due().await?, 0);
    app.travel_to(from_now(20));
    assert_eq!(send_due().await?, 1);
    assert_eq!(told(&f.second, "approval_due_soon").await?.len(), 2);

    // Left out, the date stays; `null` clears it.
    assert_eq!(
        change(&app, &f.author, url.clone(), json!({ "add": [f.lead.id] })).await,
        200
    );
    assert!(reload(request).await?.due_at.is_some());
    assert_eq!(change(&app, &f.author, url, json!({ "due_at": null })).await, 200);
    assert!(reload(request).await?.due_at.is_none());
    assert_eq!(events(request, "due_changed").await?.len(), 2);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn nobody_is_reminded_too_soon_too_late_or_without_need(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    start_in_the_morning(&app);
    let due = |hours: i64| json!({ "due_at": from_now(hours) });
    let rushed = send_budget(&app, &f, &[&[&f.reviewer]], due(20)).await?;
    let cancelled = send_budget(&app, &f, &[&[&f.reviewer]], due(30)).await?;
    app.delete(format!("/approvals/{cancelled}"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .await
        .assert_ok();
    assert_eq!(send_due().await?, 0);

    // A deleted page is skipped, and still gets its reminder if it comes back in time.
    let body = json!({ "reviewer_ids": [f.reviewer.id, f.second.id], "due_at": from_now(30) });
    assert_eq!(send_page(&app, &f.author, f.page, body.clone()).await.0, 201);
    let muted = new_page(&app, &f.author).await;
    assert_eq!(send_page(&app, &f.author, muted, body).await.0, 201);
    PageMute::mute(f.org.id, muted, f.reviewer.id).await?;
    let mut quiet = NotificationPreference::for_user_in_org(f.second.id, f.org.id).await?;
    update!(quiet { channel_in_app: false }).await?;
    let mut page = Page::find_or_fail(f.page).await?;
    update!(page {
        deleted_at: Some(Timestamp::from(laravel::now()))
    })
    .await?;

    app.travel_to(from_now(10));
    assert_eq!(send_due().await?, 1, "only the page that is still there");
    assert!(told(&f.reviewer, "page_approval_due_soon").await?.is_empty(), "muted");
    update!(page {
        deleted_at: None::<Timestamp>
    })
    .await?;
    assert_eq!(send_due().await?, 1);
    assert_eq!(told(&f.reviewer, "page_approval_due_soon").await?.len(), 1);
    assert!(
        told(&f.second, "page_approval_due_soon").await?.is_empty(),
        "turned off"
    );

    // Late requests are only labelled: nothing decides or closes them.
    app.travel_to(from_now(48));
    assert_eq!(send_due().await?, 0);
    assert_eq!(reload(rushed).await?.status, "pending");
    assert!(told(&f.reviewer, "approval_due_soon").await?.is_empty());
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn reminders_wait_for_the_morning_of_whoever_sent_the_request(app: Application) -> laravel::Result<()> {
    let mut f = fixture(&app).await?;
    start_in_the_morning(&app);
    update!(f.author {
        timezone: "Asia/Ho_Chi_Minh"
    })
    .await?;
    // The end of a day in Vietnam, seven hours ahead.
    let first_night = midnight() + 17.hours();
    let due = json!({ "due_at": first_night + 24.hours() - 1.seconds() });
    send_budget(&app, &f, &[&[&f.reviewer]], due).await?;

    for at in [first_night, first_night + 7.hours() + 59.minutes()] {
        app.travel_to(at);
        assert_eq!(send_due().await?, 0, "still night");
    }
    app.travel_to(first_night + 8.hours());
    assert_eq!(send_due().await?, 1);
    assert_eq!(told(&f.reviewer, "approval_due_soon").await?.len(), 1);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn one_failed_notification_does_not_silence_the_others(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    start_in_the_morning(&app);
    NotificationPreference::for_user_in_org(f.reviewer.id, f.org.id).await?;
    let broken = f.reviewer.id as i64;
    db::query!("UPDATE notification_preferences SET email_mode = 'unreadable' WHERE user_id = {broken}")
        .update()
        .await?;

    send_budget(
        &app,
        &f,
        &[&[&f.reviewer, &f.second]],
        json!({ "due_at": from_now(30) }),
    )
    .await?;
    let body = json!({ "reviewer_ids": [f.reviewer.id, f.second.id], "due_at": from_now(30) });
    assert_eq!(send_page(&app, &f.author, f.page, body).await.0, 201);
    app.travel_to(from_now(10));
    assert_eq!(send_due().await?, 2);

    for event_type in [
        "approval_requested",
        "page_approval_requested",
        "approval_due_soon",
        "page_approval_due_soon",
    ] {
        assert!(told(&f.reviewer, event_type).await?.is_empty());
        assert_eq!(told(&f.second, event_type).await?.len(), 1, "{event_type}");
    }
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn reviewer_searches_tell_no_more_than_needed_and_leave_out_the_taken(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let request = send_budget(&app, &f, &[&[&f.reviewer]], json!({})).await?;
    let others = [&f.owner, &f.author, &f.reviewer, &f.second, &f.manager];
    let exclude = others.map(|user| user.id.to_string()).join(",");
    let lead = json!([{
        "id": f.lead.id,
        "name": f.lead.name,
        "email": f.lead.email,
        "avatar_url": null,
    }]);
    for url in [
        format!("/approvals/reviewers?approval_id={request}&exclude={exclude}"),
        format!("/docs/{}/approvals/reviewers?exclude={exclude}", f.page),
    ] {
        let found = app
            .get(url)
            .acting_as(&f.author)
            .header("accept", "application/json")
            .await;
        found.assert_ok();
        assert_eq!(found.json()["users"], lead);
    }
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_due_date_can_change_after_a_step_ends_but_not_to_the_past(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let late = budget(&f).await?;
    let stages = json!({
        "stages": [{ "name": "Late", "reviewer_ids": [f.reviewer.id] }],
        "due_at": from_now(-1),
    });
    let (status, refused) = send(&app, &f.author, "budget", late.id, stages).await;
    assert_eq!(status, 422);
    assert!(refused["errors"]["due_at"].is_array(), "{refused}");

    let due = json!({ "due_at": from_now(2) });
    let request = send_budget(&app, &f, &[&[&f.reviewer], &[&f.second]], due).await?;
    let url = format!("/approvals/{request}/approvers");
    assert_eq!(approve(&app, &f.reviewer, request).await, 200);
    // The screen still showed the first step.
    let later = json!({ "due_at": from_now(3), "stage_order": 1, "add": [], "remove": [] });
    assert_eq!(change(&app, &f.author, url.clone(), later).await, 200);

    let past = json!({ "due_at": from_now(-1) });
    assert_eq!(change(&app, &f.author, url.clone(), past).await, 422);
    app.travel_to(from_now(5));
    let same = json!({ "due_at": reload(request).await?.due_at, "add": [f.lead.id] });
    assert_eq!(
        change(&app, &f.author, url, same).await,
        200,
        "a date that passed may stay"
    );
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_former_reviewer_the_sender_adds_back_can_be_removed_again(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let flow = json!({ "preset": "fixed_approvers", "steps": [
        { "rule": { "mode": "all", "count": 1 }, "sources": [{ "type": "users", "ids": [f.reviewer.id] }] }
    ] });
    configure(&app, &f.owner, SPACE_FLOW, flow).await;
    assert_eq!(send_page(&app, &f.author, f.page, json!({})).await.0, 201);
    let open = latest("page", f.page).await?;
    let hand_over = format!("/docs/{}/approvals/hand-over", f.page);
    let to_second = json!({ "user_id": f.second.id, "approval_id": open.id });
    assert_eq!(post(&app, &f.reviewer, &hand_over, to_second).await.0, 200);

    let approvers = format!("/docs/{}/approvals/approvers", f.page);
    let one = |key: &str, user: &User| json!({ key: [user.id] });
    assert_eq!(
        change(&app, &f.author, approvers.clone(), one("add", &f.reviewer)).await,
        200
    );
    assert_eq!(
        change(&app, &f.author, approvers.clone(), one("remove", &f.second)).await,
        403,
        "now the one the flow requires"
    );
    assert_eq!(
        change(&app, &f.author, approvers.clone(), one("remove", &f.reviewer)).await,
        200
    );

    // An administrator who removes a required reviewer passes the requirement to nobody.
    let swap = json!({ "add": [f.lead.id], "remove": [f.second.id] });
    assert_eq!(change(&app, &f.owner, approvers.clone(), swap).await, 200);
    assert_eq!(
        change(&app, &f.author, approvers.clone(), one("add", &f.second)).await,
        200
    );
    assert_eq!(change(&app, &f.author, approvers, one("remove", &f.second)).await, 403);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn people_who_lost_access_get_no_reminder(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    start_in_the_morning(&app);
    let gate = gate(&f).await?;
    let mut leaving = member(&f.org, OrgRole::Member).await?;
    grant(
        &f.scheme,
        &leaving,
        &[ProjectPermission::BrowseProjects, ProjectPermission::AdministerProjects],
    )
    .await?;
    let body = json!({
        "stages": [{ "name": "Gate", "reviewer_ids": [leaving.id] }],
        "due_at": from_now(30),
    });
    assert_eq!(send(&app, &f.author, "phase_gate", gate.id, body).await.0, 201);
    let request = latest("phase_gate", gate.id).await?.id;
    update!(leaving {
        suspended_at: Some(Timestamp::from(laravel::now()))
    })
    .await?;

    app.travel_to(from_now(10));
    assert_eq!(send_due().await?, 0);
    assert!(reload(request).await?.due_reminder_sent_at.is_none());

    // Someone who can answer takes the place in time.
    let swap = json!({ "add": [f.manager.id], "remove": [leaving.id] });
    let url = format!("/approvals/{request}/approvers");
    assert_eq!(change(&app, &f.author, url, swap).await, 200);
    assert_eq!(send_due().await?, 1);
    assert_eq!(told(&f.manager, "approval_due_soon").await?.len(), 1);
    assert!(told(&leaving, "approval_due_soon").await?.is_empty());
    Ok(())
}
