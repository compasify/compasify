//! The engine against an item type it has never heard of: `test_document` (one open request at
//! a time) and `test_record` (any number), both served by the in-memory adapter below.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use app::models::{OrgRole, Organization, OrganizationMember, User};
use async_trait::async_trait;
use compasify_approvals::engine::{self, Approver, Capacity, Rule, StageSpec, Submission};
use compasify_approvals::{
    ApprovalAdapter, ApprovalDecision, ApprovalEvent, ApprovalFinished, ApprovalRequest, ApprovalRequested,
    ApprovalStage, Change, Notice, Revision, SubjectInfo, SubjectRef, Verdict,
};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::{db, event};
use serde_json::json;
use tokio::sync::Barrier;

const DOCUMENT: &str = "test_document";
const RECORD: &str = "test_record";

#[derive(Clone, Default)]
struct Item {
    organization_id: u64,
    version: u32,
    admins: HashSet<u64>,
    hidden_from: HashSet<u64>,
    read_only_for: HashSet<u64>,
    fail_apply: bool,
    fail_notify: bool,
    changes: Vec<Change>,
    notices: Vec<Notice>,
}

static ITEMS: LazyLock<Mutex<HashMap<u64, Item>>> = LazyLock::new(Mutex::default);
static NEXT_ITEM: AtomicU64 = AtomicU64::new(1);

fn items() -> MutexGuard<'static, HashMap<u64, Item>> {
    ITEMS.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn item(id: u64) -> Item {
    items().get(&id).cloned().expect("test item")
}

fn edit(id: u64, change: impl FnOnce(&mut Item)) {
    change(items().get_mut(&id).expect("test item"));
}

struct TestAdapter {
    exclusive: bool,
}

#[async_trait]
impl ApprovalAdapter for TestAdapter {
    fn exclusive(&self) -> bool {
        self.exclusive
    }

    async fn lock(&self, subject: &SubjectRef) -> laravel::Result<()> {
        let key = subject.entity_id as i64;
        db::query!("SELECT pg_advisory_xact_lock({key})").statement().await?;
        Ok(())
    }

    async fn describe(&self, subject: &SubjectRef) -> laravel::Result<Option<SubjectInfo>> {
        Ok(items().get(&subject.entity_id).map(|item| SubjectInfo {
            organization_id: item.organization_id,
            project_id: None,
            title: format!("Item {}", subject.entity_id),
            url: format!("/test/{}", subject.entity_id),
        }))
    }

    async fn capture(&self, subject: &SubjectRef, _actor: &User) -> laravel::Result<Revision> {
        let version = item(subject.entity_id).version;
        Ok(Revision {
            revision: Some(version.to_string()),
            hash: Some(format!("hash-{version}")),
            meta: json!({ "version": version }),
        })
    }

    async fn can_view(&self, user: &User, subject: &SubjectRef) -> laravel::Result<bool> {
        Ok(items()
            .get(&subject.entity_id)
            .is_some_and(|item| !item.hidden_from.contains(&user.id)))
    }

    async fn can_submit(&self, user: &User, subject: &SubjectRef) -> laravel::Result<bool> {
        Ok(!item(subject.entity_id).read_only_for.contains(&user.id))
    }

    async fn is_admin(&self, user: &User, subject: &SubjectRef) -> laravel::Result<bool> {
        Ok(item(subject.entity_id).admins.contains(&user.id))
    }

    async fn admin_ids(&self, subject: &SubjectRef) -> laravel::Result<Vec<u64>> {
        Ok(item(subject.entity_id).admins.into_iter().collect())
    }

    async fn apply(&self, request: &ApprovalRequest, change: &Change) -> laravel::Result<()> {
        if item(request.entity_id).fail_apply {
            return Err(laravel::abort(500));
        }
        edit(request.entity_id, |item| item.changes.push(change.clone()));
        Ok(())
    }

    async fn notify(&self, request: &ApprovalRequest, notice: &Notice) -> laravel::Result<()> {
        edit(request.entity_id, |item| item.notices.push(notice.clone()));
        if item(request.entity_id).fail_notify {
            return Err(laravel::abort(500));
        }
        Ok(())
    }
}

struct Team {
    organization_id: u64,
    author: User,
    admin: User,
    reviewers: Vec<User>,
}

async fn member(organization_id: u64, role: OrgRole) -> laravel::Result<User> {
    let user = User::factory().create().await?;
    create!(OrganizationMember {
        organization_id,
        user_id: user.id,
        role,
        joined_at: laravel::now(),
    })
    .await?;
    Ok(user)
}

/// An organization with an author, an item administrator and four reviewers.
async fn team() -> laravel::Result<Team> {
    compasify_approvals::register(&[DOCUMENT], Arc::new(TestAdapter { exclusive: true }));
    compasify_approvals::register(&[RECORD], Arc::new(TestAdapter { exclusive: false }));

    let organization = Organization::factory().create().await?;
    let author = member(organization.id, OrgRole::Member).await?;
    let admin = member(organization.id, OrgRole::Member).await?;
    let mut reviewers = Vec::new();
    for _ in 0..4 {
        reviewers.push(member(organization.id, OrgRole::Member).await?);
    }
    Ok(Team {
        organization_id: organization.id,
        author,
        admin,
        reviewers,
    })
}

impl Team {
    fn item(&self) -> u64 {
        let id = NEXT_ITEM.fetch_add(1, Ordering::Relaxed);
        items().insert(
            id,
            Item {
                organization_id: self.organization_id,
                version: 1,
                admins: HashSet::from([self.admin.id]),
                ..Item::default()
            },
        );
        id
    }

    async fn open(&self, item: u64, stages: Vec<StageSpec>) -> laravel::Result<ApprovalRequest> {
        engine::submit(&self.author, submission(DOCUMENT, item, stages)).await
    }
}

fn submission(entity_type: &str, entity_id: u64, stages: Vec<StageSpec>) -> Submission {
    Submission {
        subject: SubjectRef::new(entity_type, entity_id),
        title: None,
        description: None,
        due_at: None,
        auto_transition_status_id: None,
        stages,
    }
}

fn step(rule: Rule, reviewers: &[&User]) -> StageSpec {
    StageSpec {
        name: "Review".to_owned(),
        rule,
        approvers: reviewers.iter().map(|user| Approver::chosen(user.id)).collect(),
        required_by_flow: false,
    }
}

async fn approve(request: u64, actor: &User) -> laravel::Result<engine::Decided> {
    engine::decide(request, actor, Verdict::Approved, None, Capacity::Reviewer).await
}

async fn override_step(request: u64, actor: &User) -> laravel::Result<engine::Decided> {
    engine::decide(request, actor, Verdict::Approved, None, Capacity::Administrator).await
}

fn status<T>(result: laravel::Result<T>) -> u16 {
    result.map_or_else(|error| error.status().as_u16(), |_| 200)
}

/// Handlers can only await futures that are `Send`.
fn sendable<F: Future + Send>(future: F) -> F {
    future
}

async fn reload(request: u64) -> laravel::Result<ApprovalRequest> {
    ApprovalRequest::find_or_fail(request).await
}

/// `(step, reviewer, decision, origin)` in creation order.
async fn rows(request: u64) -> laravel::Result<Vec<(i32, u64, String, String)>> {
    let stages = ApprovalStage::query()
        .filter(ApprovalStage::approval_request_id.eq(request))
        .order_by(ApprovalStage::stage_order.asc())
        .get()
        .await?;
    let mut rows = Vec::new();
    for stage in stages {
        let decisions = ApprovalDecision::query()
            .filter(ApprovalDecision::approval_stage_id.eq(stage.id))
            .order_by(ApprovalDecision::id.asc())
            .get()
            .await?;
        rows.extend(
            decisions
                .into_iter()
                .map(|row| (stage.stage_order, row.reviewer_id, row.decision, row.origin)),
        );
    }
    Ok(rows)
}

async fn decisions_of(request: u64) -> laravel::Result<Vec<(u64, String)>> {
    Ok(rows(request)
        .await?
        .into_iter()
        .map(|(_, reviewer, decision, _)| (reviewer, decision))
        .collect())
}

async fn history(request: u64) -> laravel::Result<Vec<String>> {
    Ok(ApprovalEvent::query()
        .filter(ApprovalEvent::approval_request_id.eq(request))
        .order_by(ApprovalEvent::id.asc())
        .get()
        .await?
        .into_iter()
        .map(|event| event.kind)
        .collect())
}

async fn requests_on(item: u64) -> laravel::Result<Vec<String>> {
    Ok(ApprovalRequest::query()
        .filter(ApprovalRequest::entity_id.eq(item))
        .order_by(ApprovalRequest::id.asc())
        .get()
        .await?
        .into_iter()
        .map(|request| request.status)
        .collect())
}

fn row(reviewer: &User, decision: &str) -> (u64, String) {
    (reviewer.id, decision.to_owned())
}

#[laravel::test(app = app::testing::create)]
async fn a_reviewer_who_became_a_guest_neither_answers_nor_passes_it_on(_app: Application) -> laravel::Result<()> {
    let team = team().await?;
    let [a, b, ..] = &team.reviewers[..] else {
        unreachable!()
    };
    let request = team.open(team.item(), vec![step(Rule::All, &[a])]).await?;
    let waiting = async || compasify_approvals::inbox::waiting_count(a, team.organization_id, 10).await;
    assert!(engine::can_hand_over(a, &request).await?);
    assert_eq!(waiting().await?, 1);

    let mut membership = OrganizationMember::first_where(OrganizationMember::user_id.eq(a.id))
        .await?
        .expect("membership");
    update!(membership { role: OrgRole::Guest }).await?;

    assert!(!engine::can_hand_over(a, &request).await?);
    assert_eq!(status(engine::hand_over(request.id, a, 1, b.id, None).await), 403);
    assert_eq!(status(approve(request.id, a).await), 403);
    assert_eq!(waiting().await?, 0);
    assert_eq!(decisions_of(request.id).await?, [row(a, "pending")]);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn steps_run_in_order_and_the_last_approval_finishes_the_request(_app: Application) -> laravel::Result<()> {
    let team = team().await?;
    let [a, b, c, d] = &team.reviewers[..] else {
        unreachable!()
    };
    let item_id = team.item();
    let events = event::fake();

    let request = sendable(engine::submit(
        &team.author,
        submission(
            DOCUMENT,
            item_id,
            vec![step(Rule::Any, &[a, b]), step(Rule::All, &[c, d])],
        ),
    ))
    .await?;
    assert_eq!(request.status, "pending");
    assert_eq!(request.title, format!("Item {item_id}"));
    assert_eq!(request.subject_revision.as_deref(), Some("1"));
    assert_eq!(request.subject_hash.as_deref(), Some("hash-1"));
    assert_eq!(request.subject_meta, json!({ "version": 1 }));
    assert!(request.exclusive);
    events.assert_dispatched_times::<ApprovalRequested>(1);

    assert_eq!(status(approve(request.id, c).await), 403);
    let first = sendable(approve(request.id, a)).await?;
    assert_eq!(first.request.current_stage, 2);
    assert_eq!(first.request.status, "pending");
    assert_eq!(first.stage.stage_order, 1);
    assert_eq!(first.stage.status, "approved");
    assert_eq!(status(approve(request.id, b).await), 409);

    approve(request.id, c).await?;
    assert_eq!(status(approve(request.id, c).await), 409);
    assert_eq!(reload(request.id).await?.status, "pending");
    events.assert_not_dispatched::<ApprovalFinished>();

    let last = approve(request.id, d).await?;
    assert_eq!(last.request.status, "approved");
    assert!(last.request.decided_at.is_some());
    assert_eq!(status(approve(request.id, d).await), 409);

    events.assert_dispatched_times::<ApprovalFinished>(1);
    events.assert_dispatched_where::<ApprovalFinished>(|event| {
        event.request_id == request.id
            && event.entity_type == DOCUMENT
            && event.entity_id == item_id
            && event.outcome == Verdict::Approved
            && event.revision.as_deref() == Some("1")
            && event.hash.as_deref() == Some("hash-1")
    });
    assert_eq!(
        history(request.id).await?,
        [
            "submitted",
            "decided",
            "stage_advanced",
            "decided",
            "decided",
            "finished"
        ]
    );
    let state = item(item_id);
    assert_eq!(state.changes, [Change::Submitted, Change::Finished(Verdict::Approved)]);
    let decided = |actor: &User, outcome| Notice::Decided {
        actor_id: actor.id,
        verdict: Verdict::Approved,
        comment: None,
        overridden: false,
        outcome,
    };
    assert_eq!(
        state.notices,
        [
            Notice::Requested {
                actor_id: team.author.id,
                reviewer_ids: vec![a.id, b.id],
            },
            decided(a, None),
            Notice::Requested {
                actor_id: a.id,
                reviewer_ids: vec![c.id, d.id],
            },
            decided(c, None),
            decided(d, Some(Verdict::Approved)),
        ]
    );

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn quorum_and_negative_verdicts_settle_a_step(_app: Application) -> laravel::Result<()> {
    let team = team().await?;
    let [a, b, c, _] = &team.reviewers[..] else {
        unreachable!()
    };

    let request = team.open(team.item(), vec![step(Rule::Quorum(2), &[a, b, c])]).await?;
    assert_eq!(approve(request.id, a).await?.request.status, "pending");
    assert_eq!(approve(request.id, b).await?.request.status, "approved");
    assert_eq!(status(approve(request.id, c).await), 409);

    let request = team
        .open(team.item(), vec![step(Rule::All, &[a, b]), step(Rule::All, &[c])])
        .await?;
    let decided = engine::decide(
        request.id,
        a,
        Verdict::ChangesRequested,
        Some("  Please revise  "),
        Capacity::Reviewer,
    )
    .await?;
    assert_eq!(decided.request.status, "changes_requested");
    assert_eq!(decided.request.current_stage, 1);
    assert_eq!(decided.decision.comment.as_deref(), Some("Please revise"));
    assert_eq!(status(approve(request.id, b).await), 409);

    let request = team.open(team.item(), vec![step(Rule::Any, &[a, b])]).await?;
    let decided = engine::decide(request.id, b, Verdict::Rejected, None, Capacity::Reviewer).await?;
    assert_eq!(decided.request.status, "rejected");
    assert_eq!(decided.stage.status, "rejected");

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn override_adds_one_row_and_leaves_the_others_pending(_app: Application) -> laravel::Result<()> {
    let team = team().await?;
    let [a, b, c, _] = &team.reviewers[..] else {
        unreachable!()
    };
    let item_id = team.item();
    let request = team.open(item_id, vec![step(Rule::All, &[a, b])]).await?;

    assert_eq!(status(approve(request.id, &team.admin).await), 403);
    assert_eq!(status(override_step(request.id, c).await), 403);
    let decided = override_step(request.id, &team.admin).await?;
    assert_eq!(decided.request.status, "approved");
    assert_eq!(
        rows(request.id).await?,
        [
            (1, a.id, "pending".to_owned(), "assigned".to_owned()),
            (1, b.id, "pending".to_owned(), "assigned".to_owned()),
            (1, team.admin.id, "approved".to_owned(), "override".to_owned()),
        ]
    );
    assert_eq!(history(request.id).await?, ["submitted", "overridden", "finished"]);
    assert!(
        item(item_id)
            .notices
            .iter()
            .any(|notice| matches!(notice, Notice::Decided { overridden: true, .. }))
    );

    // An override settles only the current step, also for an administrator who is a reviewer of it.
    let request = team
        .open(
            team.item(),
            vec![step(Rule::All, &[&team.admin, a]), step(Rule::All, &[b])],
        )
        .await?;
    let decided = override_step(request.id, &team.admin).await?;
    assert_eq!(decided.request.status, "pending");
    assert_eq!(decided.request.current_stage, 2);
    assert_eq!(
        decisions_of(request.id).await?,
        [row(&team.admin, "approved"), row(a, "pending"), row(b, "pending")]
    );

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn an_unstated_capacity_is_a_reviewers_when_asked_and_an_administrators_otherwise(
    _app: Application,
) -> laravel::Result<()> {
    let team = team().await?;
    let [a, b, c, _] = &team.reviewers[..] else {
        unreachable!()
    };
    let unstated = |request, actor| engine::decide(request, actor, Verdict::Approved, None, Capacity::Either);

    let request = team
        .open(team.item(), vec![step(Rule::All, &[&team.admin, a, b])])
        .await?;
    assert_eq!(status(unstated(request.id, c).await), 403);
    assert_eq!(unstated(request.id, &team.admin).await?.decision.origin, "assigned");

    // Removed from the step, the administrator can still settle it, but only as an administrator.
    let request = team.open(team.item(), vec![step(Rule::All, &[a, b])]).await?;
    assert_eq!(status(approve(request.id, &team.admin).await), 403);
    assert_eq!(unstated(request.id, &team.admin).await?.decision.origin, "override");

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn an_agent_cannot_complete_a_step_by_removing_who_is_left_to_ask(_app: Application) -> laravel::Result<()> {
    let team = team().await?;
    let [a, b, c, _] = &team.reviewers[..] else {
        unreachable!()
    };
    let mut agent = member(team.organization_id, OrgRole::Member).await?;
    update!(agent { auth_source: "agent" }).await?;
    let id = engine::submit(
        &agent,
        submission(DOCUMENT, team.item(), vec![step(Rule::All, &[a, b, c])]),
    )
    .await?
    .id;

    // Removing someone while another answer is still awaited settles nothing.
    engine::change_approvers(id, &agent, 1, &[], &[c.id]).await?;
    approve(id, a).await?;
    assert_eq!(status(engine::change_approvers(id, &agent, 1, &[], &[b.id]).await), 403);
    assert_eq!(reload(id).await?.status, "pending");
    assert_eq!(
        decisions_of(id).await?,
        [row(a, "approved"), row(b, "pending"), row(c, "removed")]
    );

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn reviewers_must_be_active_human_members_who_can_view_the_item(_app: Application) -> laravel::Result<()> {
    let team = team().await?;
    let item_id = team.item();
    let guest = member(team.organization_id, OrgRole::Guest).await?;
    let outsider = User::factory().create().await?;
    let mut suspended = member(team.organization_id, OrgRole::Member).await?;
    update!(suspended {
        suspended_at: Some(laravel::now()),
    })
    .await?;
    let mut agent = member(team.organization_id, OrgRole::Member).await?;
    update!(agent { auth_source: "agent" }).await?;
    let hidden = member(team.organization_id, OrgRole::Member).await?;
    edit(item_id, |item| {
        item.hidden_from.insert(hidden.id);
    });

    let eligible = &team.reviewers[0];
    for reviewer in [&guest, &outsider, &suspended, &agent, &hidden] {
        let result = team.open(item_id, vec![step(Rule::All, &[eligible, reviewer])]).await;
        assert_eq!(status(result), 422, "reviewer {}", reviewer.id);
    }

    let crowd = StageSpec {
        name: "Crowd".to_owned(),
        rule: Rule::All,
        approvers: (1..=26).map(Approver::chosen).collect(),
        required_by_flow: false,
    };
    for stages in [
        Vec::new(),
        vec![step(Rule::All, &[])],
        vec![crowd],
        vec![step(Rule::Quorum(0), &[eligible])],
        vec![step(Rule::Quorum(2), &[eligible, eligible])],
    ] {
        assert_eq!(status(team.open(item_id, stages).await), 422);
    }
    assert_eq!(requests_on(item_id).await?, Vec::<String>::new());

    // A reviewer who later becomes an agent account can no longer decide.
    let request = team.open(item_id, vec![step(Rule::All, &[eligible])]).await?;
    let mut eligible = eligible.clone();
    update!(eligible { auth_source: "agent" }).await?;
    assert_eq!(status(approve(request.id, &eligible).await), 403);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn only_viewable_items_of_a_registered_type_accept_requests(_app: Application) -> laravel::Result<()> {
    let team = team().await?;
    let reviewer = &team.reviewers[0];
    let item_id = team.item();
    let stages = || vec![step(Rule::All, &[reviewer])];

    let unregistered = engine::submit(&team.author, submission("unknown", item_id, stages())).await;
    assert_eq!(status(unregistered), 422);
    assert_eq!(status(team.open(u64::from(u32::MAX), stages()).await), 404);

    let outsider = User::factory().create().await?;
    let foreign = engine::submit(&outsider, submission(DOCUMENT, item_id, stages())).await;
    assert_eq!(status(foreign), 404);

    edit(item_id, |item| {
        item.read_only_for.insert(team.author.id);
    });
    assert_eq!(status(team.open(item_id, stages()).await), 403);
    edit(item_id, |item| {
        item.hidden_from.insert(team.author.id);
    });
    assert_eq!(status(team.open(item_id, stages()).await), 404);

    // Data whose adapter is not registered is refused, never waved through.
    let orphan = create!(ApprovalRequest {
        organization_id: team.organization_id,
        entity_type: "unknown",
        entity_id: 1,
        title: "Left by a removed module",
        requester_id: Some(team.author.id),
        status: "pending",
    })
    .await?;
    assert_eq!(status(approve(orphan.id, reviewer).await), 503);
    assert_eq!(status(engine::cancel(orphan.id, &team.author).await), 503);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_failing_apply_saves_nothing(_app: Application) -> laravel::Result<()> {
    let team = team().await?;
    let reviewer = &team.reviewers[0];
    let item_id = team.item();
    let events = event::fake();

    edit(item_id, |item| item.fail_apply = true);
    assert_eq!(
        status(team.open(item_id, vec![step(Rule::All, &[reviewer])]).await),
        500
    );
    assert_eq!(requests_on(item_id).await?, Vec::<String>::new());
    events.assert_not_dispatched::<ApprovalRequested>();

    edit(item_id, |item| item.fail_apply = false);
    let request = team.open(item_id, vec![step(Rule::All, &[reviewer])]).await?;
    edit(item_id, |item| item.fail_apply = true);
    assert_eq!(status(approve(request.id, reviewer).await), 500);

    assert_eq!(reload(request.id).await?.status, "pending");
    assert_eq!(decisions_of(request.id).await?, [row(reviewer, "pending")]);
    assert_eq!(history(request.id).await?, ["submitted"]);
    assert_eq!(item(item_id).notices.len(), 1);
    events.assert_not_dispatched::<ApprovalFinished>();

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn notices_wait_for_the_outer_commit_and_their_failure_changes_nothing(_app: Application) -> laravel::Result<()> {
    let team = team().await?;
    let reviewer = &team.reviewers[0];
    let item_id = team.item();

    db::transaction(async |_| {
        team.open(item_id, vec![step(Rule::All, &[reviewer])]).await?;
        assert!(item(item_id).notices.is_empty());
        Ok(())
    })
    .await?;
    assert_eq!(item(item_id).notices.len(), 1);

    let rolled_back = team.item();
    let outcome = db::transaction(async |_| {
        team.open(rolled_back, vec![step(Rule::All, &[reviewer])]).await?;
        Err::<(), _>(laravel::abort(418))
    })
    .await;
    assert_eq!(status(outcome), 418);
    assert_eq!(requests_on(rolled_back).await?, Vec::<String>::new());
    assert!(item(rolled_back).notices.is_empty());

    let failing = team.item();
    edit(failing, |item| item.fail_notify = true);
    let request = team.open(failing, vec![step(Rule::All, &[reviewer])]).await?;
    assert_eq!(approve(request.id, reviewer).await?.request.status, "approved");
    assert_eq!(item(failing).notices.len(), 2);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn resubmitting_supersedes_the_open_request_only_for_exclusive_items(_app: Application) -> laravel::Result<()> {
    let team = team().await?;
    let reviewer = &team.reviewers[0];
    let stages = || vec![step(Rule::All, &[reviewer])];

    let item_id = team.item();
    let first = team.open(item_id, stages()).await?;
    edit(item_id, |item| item.version = 2);
    let second = team.open(item_id, stages()).await?;
    assert_eq!(second.subject_revision.as_deref(), Some("2"));
    assert_eq!(requests_on(item_id).await?, ["superseded", "pending"]);
    assert_eq!(history(first.id).await?, ["submitted", "superseded"]);
    assert_eq!(status(approve(first.id, reviewer).await), 409);

    let record = team.item();
    for _ in 0..2 {
        engine::submit(&team.author, submission(RECORD, record, stages())).await?;
    }
    assert_eq!(requests_on(record).await?, ["pending", "pending"]);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn open_requests_can_change_reviewers(_app: Application) -> laravel::Result<()> {
    let team = team().await?;
    let [a, b, c, d] = &team.reviewers[..] else {
        unreachable!()
    };
    let item_id = team.item();
    let request = team
        .open(item_id, vec![step(Rule::Quorum(2), &[a, b]), step(Rule::All, &[c])])
        .await?;
    let id = request.id;
    let author = &team.author;

    assert_eq!(status(engine::change_approvers(id, a, 1, &[d.id], &[]).await), 403);
    assert_eq!(
        status(engine::change_approvers(id, author, 1, &[], &[b.id]).await),
        422,
        "below the quorum"
    );
    assert_eq!(status(engine::change_approvers(id, author, 3, &[d.id], &[]).await), 404);
    let outsider = User::factory().create().await?;
    assert_eq!(
        status(engine::change_approvers(id, author, 1, &[outsider.id], &[]).await),
        422
    );

    sendable(engine::change_approvers(id, author, 1, &[d.id], &[b.id])).await?;
    engine::change_approvers(id, author, 1, &[b.id], &[]).await?;
    assert_eq!(
        decisions_of(id).await?,
        [
            row(a, "pending"),
            row(b, "pending"),
            row(d, "pending"),
            row(c, "pending")
        ]
    );
    assert!(item(item_id).notices.contains(&Notice::Requested {
        actor_id: author.id,
        reviewer_ids: vec![d.id],
    }));

    approve(id, a).await?;
    assert_eq!(
        status(engine::change_approvers(id, author, 1, &[], &[a.id]).await),
        422,
        "already decided"
    );
    approve(id, b).await?;
    assert_eq!(
        status(engine::change_approvers(id, author, 1, &[d.id], &[]).await),
        422,
        "completed step"
    );

    // Removing the only reviewer still waited on completes an `all` step.
    engine::change_approvers(id, author, 2, &[d.id], &[]).await?;
    approve(id, c).await?;
    let finished = engine::change_approvers(id, author, 2, &[], &[d.id]).await?;
    assert_eq!(finished.status, "approved");
    assert_eq!(
        item(item_id).notices.last(),
        Some(&Notice::Finished {
            actor_id: author.id,
            outcome: Verdict::Approved,
        })
    );
    assert_eq!(status(engine::change_approvers(id, author, 2, &[a.id], &[]).await), 409);
    assert_eq!(
        history(id).await?,
        [
            "submitted",
            "approvers_changed",
            "approvers_changed",
            "decided",
            "decided",
            "stage_advanced",
            "approvers_changed",
            "decided",
            "approvers_changed",
            "finished"
        ]
    );

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn only_an_administrator_removes_reviewers_the_flow_requires(_app: Application) -> laravel::Result<()> {
    let team = team().await?;
    let [a, b, ..] = &team.reviewers[..] else {
        unreachable!()
    };
    let stages = vec![StageSpec {
        name: "Legal".to_owned(),
        rule: Rule::All,
        approvers: vec![Approver::chosen(a.id), Approver::chosen(b.id), Approver::required(b.id)],
        required_by_flow: true,
    }];
    let request = team.open(team.item(), stages).await?;
    assert_eq!(decisions_of(request.id).await?.len(), 2);

    let by_author = engine::change_approvers(request.id, &team.author, 1, &[], &[b.id]).await;
    assert_eq!(status(by_author), 403);
    engine::change_approvers(request.id, &team.admin, 1, &[], &[b.id]).await?;
    assert_eq!(decisions_of(request.id).await?, [row(a, "pending"), row(b, "removed")]);
    assert_eq!(status(approve(request.id, b).await), 403);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn requesters_and_administrators_can_cancel(_app: Application) -> laravel::Result<()> {
    let team = team().await?;
    let reviewer = &team.reviewers[0];
    let item_id = team.item();
    let stages = || vec![step(Rule::All, &[reviewer])];

    let request = team.open(item_id, stages()).await?;
    assert_eq!(status(engine::cancel(request.id, reviewer).await), 403);
    let cancelled = sendable(engine::cancel(request.id, &team.author)).await?;
    assert_eq!(cancelled.status, "cancelled");
    assert_eq!(status(engine::cancel(request.id, &team.author).await), 409);
    assert_eq!(status(approve(request.id, reviewer).await), 409);
    assert_eq!(history(request.id).await?, ["submitted", "cancelled"]);
    assert_eq!(item(item_id).changes, [Change::Submitted, Change::Cancelled]);

    let request = team.open(item_id, stages()).await?;
    assert_eq!(engine::cancel(request.id, &team.admin).await?.status, "cancelled");

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn invalidation_keeps_the_result_and_deletion_removes_the_history(_app: Application) -> laravel::Result<()> {
    let team = team().await?;
    let reviewer = &team.reviewers[0];
    let item_id = team.item();
    let subject = SubjectRef::new(DOCUMENT, item_id);
    assert!(engine::invalidate(&subject, None).await?.is_none());

    let request = team.open(item_id, vec![step(Rule::All, &[reviewer])]).await?;
    assert!(engine::invalidate(&subject, None).await?.is_none());
    approve(request.id, reviewer).await?;

    let invalidated = sendable(engine::invalidate(&subject, Some(team.author.id)))
        .await?
        .expect("an approval to invalidate");
    assert_eq!(invalidated.id, request.id);
    let request = reload(request.id).await?;
    assert_eq!(request.status, "approved");
    assert!(request.invalidated_at.is_some());
    assert!(engine::invalidate(&subject, None).await?.is_none());
    assert_eq!(item(item_id).changes.last(), Some(&Change::Invalidated));

    engine::delete_for_subjects(DOCUMENT, &[item_id]).await?;
    assert_eq!(requests_on(item_id).await?, Vec::<String>::new());
    assert_eq!(history(request.id).await?, Vec::<String>::new());

    Ok(())
}

/// Runs `action` in a transaction of its own that is already open when the other worker starts.
async fn worker<T>(barrier: &Barrier, action: impl Future<Output = laravel::Result<T>>) -> laravel::Result<(i32, u16)> {
    db::transaction(async |_| {
        let pid = db::query!("SELECT pg_backend_pid()")
            .scalar::<i32>()
            .await?
            .or_abort(500)?;
        barrier.wait().await;
        Ok((pid, status(Box::pin(action).await)))
    })
    .await
}

/// Returns both statuses, lowest first.
async fn race<T>(
    a: impl Future<Output = laravel::Result<T>>,
    b: impl Future<Output = laravel::Result<T>>,
) -> laravel::Result<[u16; 2]> {
    let barrier = Barrier::new(2);
    let (left, right) = tokio::time::timeout(Duration::from_secs(15), async {
        tokio::join!(worker(&barrier, a), worker(&barrier, b))
    })
    .await
    .expect("concurrent operations deadlocked");
    let (first, one) = left?;
    let (second, other) = right?;
    assert_ne!(first, second, "both workers used one PostgreSQL session");
    let mut statuses = [one, other];
    statuses.sort_unstable();
    Ok(statuses)
}

struct RaceResult {
    any: ([u16; 2], i32, Vec<String>),
    all: ([u16; 2], i32, Vec<String>),
    submit: ([u16; 2], Vec<String>),
}

async fn run_races(team: &Team) -> laravel::Result<RaceResult> {
    let [a, b, c, _] = &team.reviewers[..] else {
        unreachable!()
    };

    let mut decided = Vec::new();
    for rule in [Rule::Any, Rule::All] {
        let request = team
            .open(team.item(), vec![step(rule, &[a, b]), step(Rule::All, &[c])])
            .await?;
        let statuses = race(approve(request.id, a), approve(request.id, b)).await?;
        let request = reload(request.id).await?;
        decided.push((statuses, request.current_stage, history(request.id).await?));
    }

    let item_id = team.item();
    let submit = || team.open(item_id, vec![step(Rule::All, &[a])]);
    let statuses = race(submit(), submit()).await?;
    let submit = (statuses, requests_on(item_id).await?);

    let all = decided.remove(1);
    let any = decided.remove(0);
    Ok(RaceResult { any, all, submit })
}

/// `refresh_database()` pins one uncommitted connection, so races need a second application
/// with a pool on the same leased test database, and must clean up what it commits.
#[laravel::test(app = app::testing::create)]
async fn concurrent_operations_are_serialized(_app: Application) -> laravel::Result<()> {
    let database = || async {
        db::query!("SELECT current_database()::text")
            .scalar::<String>()
            .await?
            .or_abort(500)
    };
    let slot = database().await?;
    let connection = db::default_connection()?;
    let laravel::config::database::Source::Url(base) = &connection.configuration().source else {
        panic!("the concurrency test requires a PostgreSQL DATABASE_URL");
    };
    let mut url = url::Url::parse(base).expect("PostgreSQL test URL");
    let prefix = format!("{}_", url.path().trim_start_matches('/'));
    assert!(
        slot.strip_prefix(&prefix)
            .is_some_and(|suffix| suffix.parse::<u32>().is_ok()),
        "expected an isolated Laravel test database"
    );
    url.set_path(&format!("/{slot}"));
    // The workers commit rows. Committing the slot's claim too makes the next test rebuild it.
    db::query!("COMMIT").statement().await?;
    let workers = Application::configure()
        .replace_env(laravel::config::Env::default())
        .with_envs([
            ("APP_ENV", "testing"),
            ("DATABASE_URL", url.as_str()),
            ("DB_MAX_CONNECTIONS", "4"),
            ("BCRYPT_ROUNDS", "4"),
        ])
        .create();
    workers.boot().await?;

    workers
        .scope(async || {
            assert_eq!(database().await?, slot);
            let team = team().await?;
            let outcome = run_races(&team).await;

            let organization = Organization::find_or_fail(team.organization_id).await?;
            let users: Vec<u64> = team
                .reviewers
                .iter()
                .chain([&team.author, &team.admin])
                .map(|user| user.id)
                .chain([organization.created_by])
                .collect();
            organization.delete().await?;
            User::query().filter(User::id.is_in(users)).delete().await?;
            let outcome = outcome?;

            // `any`: the first approval completes the step, so the second arrives too late.
            let (statuses, stage, events) = outcome.any;
            assert_eq!((statuses, stage), ([200, 409], 2));
            assert_eq!(events, ["submitted", "decided", "stage_advanced"]);
            // `all`: both count, and exactly one of them moves the request on.
            let (statuses, stage, events) = outcome.all;
            assert_eq!((statuses, stage), ([200, 200], 2));
            assert_eq!(events, ["submitted", "decided", "decided", "stage_advanced"]);
            let (statuses, requests) = outcome.submit;
            assert_eq!(statuses, [200, 200]);
            assert_eq!(requests, ["superseded", "pending"]);

            Ok(())
        })
        .await
}
