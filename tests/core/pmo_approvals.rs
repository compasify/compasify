//! PMO approvals on the shared approval module: who may see and create a request, what an approval
//! does to an issue or a phase gate, and the repair of links stored before targets were checked.

use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::projects::create::{CreateProjectParams, create_project};
use app::events::IssueUpdated;
use app::models::{
    ApprovalDecision, ApprovalRequest, ApprovalStage, Attachment, AttachmentVersion, AuditLog, DefaultAssignee,
    GranteeType, Issue, IssueStatusHistory, IssueType, Notification, NotificationPreference, OrgRole, Organization,
    OrganizationMember, PermissionScheme, PermissionSchemeGrant, Project, ProjectBudget, ProjectLifecycleStage,
    ProjectPermission, ProjectTemplate, Status, StatusCategory, User,
};
use compasify_approvals::ApprovalEvent;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::{broadcast, db, storage};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

#[path = "../../database/migrations/2026_12_22_000005_repair_project_approval_links.rs"]
mod link_repair;

use ProjectPermission::{AdministerProjects, BrowseProjects, EditIssues, TransitionIssues};

struct Fixture {
    org: Organization,
    /// Organization administrator.
    owner: User,
    /// Edits and transitions issues of the project.
    author: User,
    /// Edits but cannot transition.
    editor: User,
    /// Project administrator.
    manager: User,
    reviewer: User,
    second: User,
    /// Organization member without any access to the project.
    outsider: User,
    scheme: PermissionScheme,
    project: Project,
    issue: Issue,
    done: Status,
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

async fn grant(scheme: &PermissionScheme, user: &User, permissions: &[ProjectPermission]) -> laravel::Result<()> {
    for &permission in permissions {
        create!(PermissionSchemeGrant {
            permission_scheme_id: scheme.id,
            permission,
            grantee_type: GranteeType::User,
            grantee_id: Some(user.id),
        })
        .await?;
    }
    Ok(())
}

/// A project on a permission scheme that grants nothing by itself.
async fn project(org: &Organization, owner: &User, key: &str) -> laravel::Result<(Project, PermissionScheme)> {
    let mut project = create_project(CreateProjectParams {
        organization: org,
        creator: owner,
        key,
        name: key,
        description: None,
        template: ProjectTemplate::Scrum,
        lead_id: Some(owner.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
    })
    .await?;
    let scheme = create!(PermissionScheme {
        organization_id: org.id,
        name: format!("{key} access"),
        is_default: false,
    })
    .await?;
    update!(project {
        permission_scheme_id: scheme.id,
    })
    .await?;
    Ok((project, scheme))
}

async fn issue(project: &Project, reporter: &User, summary: &str) -> laravel::Result<Issue> {
    let issue_type = IssueType::query()
        .filter(IssueType::organization_id.eq(project.organization_id) & IssueType::is_subtask.eq(false))
        .order_by(IssueType::id.asc())
        .first()
        .await?
        .expect("default issue type");
    create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: reporter.clone(),
        issue_type_id: issue_type.id,
        status_id: None,
        priority_id: None,
        summary: summary.to_owned(),
        description_json: None,
        assignee_id: None,
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: None,
        original_estimate_minutes: None,
        start_date: None,
        due_date: None,
        labels: Vec::new(),
        component_ids: Vec::new(),
        fix_version_ids: Vec::new(),
        affects_version_ids: Vec::new(),
        automation_depth: 0,
    })
    .await
}

async fn fixture() -> laravel::Result<Fixture> {
    let owner = User::factory().create().await?;
    let created = create_organization_with_defaults(&owner, "Approval Org", None).await?;
    let org = Organization::find_or_fail(created.id).await?;
    let author = member(org.id, OrgRole::Member).await?;
    let editor = member(org.id, OrgRole::Member).await?;
    let manager = member(org.id, OrgRole::Member).await?;
    let reviewer = member(org.id, OrgRole::Member).await?;
    let second = member(org.id, OrgRole::Member).await?;
    let outsider = member(org.id, OrgRole::Member).await?;

    let (project, scheme) = project(&org, &owner, "APR").await?;
    grant(&scheme, &author, &[BrowseProjects, EditIssues, TransitionIssues]).await?;
    grant(&scheme, &editor, &[BrowseProjects, EditIssues]).await?;
    grant(&scheme, &manager, &[BrowseProjects, AdministerProjects]).await?;
    grant(&scheme, &reviewer, &[BrowseProjects]).await?;
    grant(&scheme, &second, &[BrowseProjects]).await?;

    let issue = issue(&project, &owner, "Ship the payment flow").await?;
    let done = Status::query()
        .filter(Status::organization_id.eq(org.id) & Status::category.eq(StatusCategory::Done))
        .first()
        .await?
        .expect("done status");

    Ok(Fixture {
        org,
        owner,
        author,
        editor,
        manager,
        reviewer,
        second,
        outsider,
        scheme,
        project,
        issue,
        done,
    })
}

async fn gate(project: &Project, name: &str, is_gate: bool) -> laravel::Result<ProjectLifecycleStage> {
    create!(ProjectLifecycleStage {
        organization_id: project.organization_id,
        project_id: project.id,
        name,
        stage_order: 1,
        is_gate,
        status: "in_progress",
        gate_status: "pending",
    })
    .await
}

async fn budget(project: &Project) -> laravel::Result<ProjectBudget> {
    create!(ProjectBudget {
        organization_id: project.organization_id,
        project_id: project.id,
        name: "Delivery budget",
        currency_code: "USD",
        budget_type: "opex",
        planned_labor_cents: 500_000,
    })
    .await
}

async fn attachment(issue: &Issue, uploader: &User, path: &str) -> laravel::Result<Attachment> {
    create!(Attachment {
        issue_id: issue.id,
        uploader_id: uploader.id,
        filename: "design.pdf",
        storage_disk: "local",
        storage_path: path,
        mime_type: "application/pdf",
        size_bytes: 12,
        created_at: laravel::now(),
    })
    .await
}

fn body(entity_type: &str, entity_id: u64, reviewers: &[&[&User]]) -> Value {
    let stages: Vec<Value> = reviewers
        .iter()
        .enumerate()
        .map(|(index, users)| {
            json!({
                "name": format!("Step {}", index + 1),
                "reviewer_ids": users.iter().map(|user| user.id).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({ "entity_type": entity_type, "entity_id": entity_id, "title": "Sign-off", "stages": stages })
}

fn with(mut body: Value, key: &str, value: Value) -> Value {
    body[key] = value;
    body
}

async fn submit(app: &Application, user: &User, body: Value) -> u64 {
    let created = app.post("/approvals").acting_as(user).json(body).await;
    created.assert_status(201);
    created.json()["approval"]["id"].as_u64().expect("approval id")
}

async fn refused(app: &Application, user: &User, body: Value, status: u16) {
    app.post("/approvals")
        .acting_as(user)
        .json(body)
        .await
        .assert_status(status);
}

async fn decide(app: &Application, user: &User, request: u64, decision: &str) -> Value {
    let decided = app
        .post(format!("/approvals/{request}/decide"))
        .acting_as(user)
        .json(json!({ "decision": decision }))
        .await;
    decided.assert_ok();
    decided.json()
}

/// The ids `GET /approvals` returns to this person.
async fn listed(app: &Application, user: &User) -> Vec<u64> {
    let list = app
        .get("/approvals")
        .acting_as(user)
        .header("accept", "application/json")
        .await;
    list.assert_ok();
    list.json()["approvals"]
        .as_array()
        .expect("approvals")
        .iter()
        .filter_map(|item| item["request"]["id"].as_u64())
        .collect()
}

async fn governance_count(app: &Application, user: &User, project: &Project, expected: usize) {
    app.get(format!("/projects/{}/governance", project.id))
        .acting_as(user)
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("approvals", expected);
}

async fn reload_gate(id: u64) -> laravel::Result<ProjectLifecycleStage> {
    ProjectLifecycleStage::find_or_fail(id).await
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

async fn notifications(user: &User, event_type: &str) -> laravel::Result<Vec<Notification>> {
    Notification::query()
        .filter(Notification::user_id.eq(user.id) & Notification::event_type.eq(event_type))
        .order_by(Notification::id.asc())
        .get()
        .await
}

async fn request_count() -> laravel::Result<u64> {
    ApprovalRequest::query().count().await
}

/// A request as it was stored before targets were checked, with one pending reviewer.
async fn stored_request(
    f: &Fixture,
    project_id: Option<u64>,
    entity_type: &str,
    entity_id: u64,
    requester: &User,
    reviewer: &User,
) -> laravel::Result<u64> {
    let request = create!(ApprovalRequest {
        organization_id: f.org.id,
        project_id,
        entity_type,
        entity_id,
        title: "Stored request",
        requester_id: Some(requester.id),
        status: "pending",
        current_stage: 1,
    })
    .await?;
    let stage = create!(ApprovalStage {
        approval_request_id: request.id,
        stage_order: 1,
        name: "Review",
        rule_mode: "all",
        quorum_count: 1,
        status: "pending",
    })
    .await?;
    create!(ApprovalDecision {
        approval_stage_id: stage.id,
        reviewer_id: reviewer.id,
        decision: "pending",
    })
    .await?;
    Ok(request.id)
}

#[laravel::test(app = app::testing::create)]
async fn approvals_are_listed_only_to_people_who_can_view_the_item_or_take_part(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture().await?;
    grant(&f.scheme, &f.reviewer, &[AdministerProjects]).await?;
    let gate = gate(&f.project, "Design gate", true).await?;
    let budget = budget(&f.project).await?;
    let file = attachment(&f.issue, &f.author, "attachments/demo/design.pdf").await?;
    let mut requests = Vec::new();
    for (entity_type, entity_id) in [
        ("issue", f.issue.id),
        ("attachment", file.id),
        ("phase_gate", gate.id),
        ("budget", budget.id),
    ] {
        requests.push(submit(&app, &f.author, body(entity_type, entity_id, &[&[&f.reviewer]])).await);
    }
    requests.reverse();

    assert_eq!(listed(&app, &f.outsider).await, Vec::<u64>::new());
    assert_eq!(listed(&app, &f.second).await, requests, "can view the project");
    assert_eq!(listed(&app, &f.owner).await, requests);
    governance_count(&app, &f.second, &f.project, 4).await;

    // Nothing about a request is revealed to someone who cannot view its item.
    let issue_request = requests[3];
    app.post(format!("/approvals/{issue_request}/decide"))
        .acting_as(&f.outsider)
        .json(json!({ "decision": "approved" }))
        .await
        .assert_not_found();
    app.delete(format!("/approvals/{issue_request}"))
        .acting_as(&f.outsider)
        .json(json!({}))
        .await
        .assert_not_found();

    // Sender and reviewer keep seeing what they took part in after losing access to the project,
    // but the reviewer can no longer decide.
    PermissionSchemeGrant::query()
        .filter(
            PermissionSchemeGrant::permission_scheme_id.eq(f.scheme.id)
                & PermissionSchemeGrant::grantee_id.is_in([f.author.id, f.reviewer.id]),
        )
        .delete()
        .await?;
    assert_eq!(listed(&app, &f.author).await, requests);
    assert_eq!(listed(&app, &f.reviewer).await, requests);
    app.post(format!("/approvals/{issue_request}/decide"))
        .acting_as(&f.reviewer)
        .json(json!({ "decision": "approved" }))
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn the_list_limit_counts_visible_requests(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let (open, open_scheme) = project(&f.org, &f.owner, "OPEN").await?;
    grant(&open_scheme, &f.outsider, &[BrowseProjects]).await?;
    let visible = budget(&open).await?;
    let oldest = submit(&app, &f.owner, body("budget", visible.id, &[&[&f.owner]])).await;

    // More newer requests than one scan batch, none of them visible to the outsider.
    let (org, project, owner) = (f.org.id as i64, f.project.id as i64, f.owner.id as i64);
    db::query!(
        "INSERT INTO approval_requests (organization_id, project_id, entity_type, entity_id, title, requester_id)
         SELECT {org}, {project}, 'budget', n, 'Hidden', {owner} FROM generate_series(1, 230) n"
    )
    .statement()
    .await?;

    assert_eq!(listed(&app, &f.outsider).await, [oldest]);
    assert_eq!(listed(&app, &f.second).await.len(), 100);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn requests_need_permission_on_the_item_with_or_without_a_project(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let gate = gate(&f.project, "Design gate", true).await?;
    let budget = budget(&f.project).await?;
    let file = attachment(&f.issue, &f.author, "attachments/demo/design.pdf").await?;

    for (entity_type, entity_id) in [("attachment", file.id), ("phase_gate", gate.id), ("budget", budget.id)] {
        let request = body(entity_type, entity_id, &[&[&f.reviewer]]);
        let with_project = with(request.clone(), "project_id", json!(f.project.id));
        for request in [request, with_project] {
            refused(&app, &f.outsider, request.clone(), 404).await;
            refused(&app, &f.reviewer, request, 403).await;
        }
    }
    refused(&app, &f.author, body("phase_gate", 9_999_999, &[&[&f.reviewer]]), 404).await;
    assert_eq!(request_count().await?, 0);
    assert!(reload_gate(gate.id).await?.approval_request_id.is_none());

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_project_must_be_the_one_the_item_belongs_to(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let gate = gate(&f.project, "Design gate", true).await?;
    let budget = budget(&f.project).await?;
    let file = attachment(&f.issue, &f.author, "attachments/demo/design.pdf").await?;
    let (same_org, _) = project(&f.org, &f.owner, "SIDE").await?;
    let other_owner = User::factory().create().await?;
    let created = create_organization_with_defaults(&other_owner, "Other Org", None).await?;
    let other_org = Organization::find_or_fail(created.id).await?;
    let (foreign, _) = project(&other_org, &other_owner, "FRGN").await?;
    let foreign_issue = issue(&foreign, &other_owner, "Their work").await?;

    for (entity_type, entity_id) in [
        ("issue", f.issue.id),
        ("change_request", f.issue.id),
        ("attachment", file.id),
        ("phase_gate", gate.id),
        ("budget", budget.id),
    ] {
        for project_id in [foreign.id, same_org.id] {
            let request = body(entity_type, entity_id, &[&[&f.reviewer]]);
            refused(&app, &f.owner, with(request, "project_id", json!(project_id)), 422).await;
        }
    }
    refused(&app, &f.owner, body("issue", foreign_issue.id, &[&[&f.reviewer]]), 404).await;
    assert_eq!(request_count().await?, 0);
    governance_count(&app, &other_owner, &foreign, 0).await;

    let request = submit(&app, &f.author, body("issue", f.issue.id, &[&[&f.reviewer]])).await;
    assert_eq!(
        ApprovalRequest::find_or_fail(request).await?.project_id,
        Some(f.project.id),
        "filled in from the item"
    );

    // A stored row that points at another organization's project stays out of its Governance page.
    stored_request(&f, Some(foreign.id), "issue", f.issue.id, &f.author, &f.reviewer).await?;
    governance_count(&app, &other_owner, &foreign, 0).await;

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn changing_status_on_approval_needs_the_transition_permission(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    grant(&f.scheme, &f.reviewer, &[AdministerProjects]).await?;
    let gate = gate(&f.project, "Design gate", true).await?;
    let change_status = |entity_type: &str, entity_id| {
        with(
            body(entity_type, entity_id, &[&[&f.reviewer]]),
            "auto_transition_status_id",
            json!(f.done.id),
        )
    };

    refused(&app, &f.editor, change_status("issue", f.issue.id), 403).await;
    assert_eq!(request_count().await?, 0);

    // Other items never used the field, so it is still accepted and ignored.
    for request in [
        change_status("phase_gate", gate.id),
        change_status("change_request", f.issue.id),
    ] {
        let id = submit(&app, &f.editor, request).await;
        assert_eq!(ApprovalRequest::find_or_fail(id).await?.auto_transition_status_id, None);
    }
    let id = submit(&app, &f.author, change_status("issue", f.issue.id)).await;
    assert_eq!(
        ApprovalRequest::find_or_fail(id).await?.auto_transition_status_id,
        Some(f.done.id)
    );

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn approval_moves_the_issue_through_its_workflow(app: Application) -> laravel::Result<()> {
    let broadcasts = broadcast::fake();
    let f = fixture().await?;
    let request = with(
        body("issue", f.issue.id, &[&[&f.reviewer]]),
        "auto_transition_status_id",
        json!(f.done.id),
    );
    let id = submit(&app, &f.author, request).await;

    let decided = decide(&app, &f.reviewer, id, "approved").await;
    assert_eq!(decided["auto_transitioned"], true);
    assert_eq!(decided["auto_transition_failed"], false);

    assert_eq!(Issue::find_or_fail(f.issue.id).await?.status_id, f.done.id);
    let history = IssueStatusHistory::query()
        .filter(IssueStatusHistory::issue_id.eq(f.issue.id) & IssueStatusHistory::to_status_id.eq(f.done.id))
        .count()
        .await?;
    assert_eq!(history, 1);
    broadcasts.assert_broadcasted::<IssueUpdated>();

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_refused_status_change_leaves_the_approval_standing(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let unreachable = create!(Status {
        organization_id: f.org.id,
        name: "Parked",
        slug: "parked",
        category: StatusCategory::InProgress,
    })
    .await?;
    let change_status = |status: u64| {
        with(
            body("issue", f.issue.id, &[&[&f.reviewer]]),
            "auto_transition_status_id",
            json!(status),
        )
    };

    // The workflow has no transition into this status.
    let blocked_by_workflow = submit(&app, &f.author, change_status(unreachable.id)).await;
    // The requester loses the permission while the request is open.
    let blocked_by_permission = submit(&app, &f.author, change_status(f.done.id)).await;

    let decided = decide(&app, &f.reviewer, blocked_by_workflow, "approved").await;
    assert_eq!(decided["approval"]["status"], "approved");
    assert_eq!(decided["auto_transitioned"], false);
    assert_eq!(decided["auto_transition_failed"], true);

    PermissionSchemeGrant::query()
        .filter(
            PermissionSchemeGrant::permission_scheme_id.eq(f.scheme.id)
                & PermissionSchemeGrant::permission.eq(TransitionIssues),
        )
        .delete()
        .await?;
    let decided = decide(&app, &f.reviewer, blocked_by_permission, "approved").await;
    assert_eq!(decided["approval"]["status"], "approved");
    assert_eq!(decided["auto_transition_failed"], true);

    assert_eq!(Issue::find_or_fail(f.issue.id).await?.status_id, f.issue.status_id);
    for id in [blocked_by_workflow, blocked_by_permission] {
        assert_eq!(events(id, "auto_transition_failed").await?.len(), 1);
    }
    let told = notifications(&f.author, "approval_decided").await?;
    assert_eq!(told.len(), 2);
    assert!(told[0].title.contains("the issue status did not change"));

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_gate_follows_its_own_decision(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let first = gate(&f.project, "Design gate", true).await?;
    let second = gate(&f.project, "Release gate", true).await?;
    let phase = gate(&f.project, "Build phase", false).await?;

    refused(&app, &f.author, body("phase_gate", phase.id, &[&[&f.manager]]), 422).await;
    assert_eq!(request_count().await?, 0);

    let request = submit(&app, &f.author, body("phase_gate", second.id, &[&[&f.manager]])).await;
    assert_eq!(reload_gate(second.id).await?.approval_request_id, Some(request));
    decide(&app, &f.manager, request, "approved").await;
    assert_eq!(reload_gate(second.id).await?.gate_status, "go");

    let untouched = reload_gate(first.id).await?;
    assert_eq!(untouched.gate_status, "pending");
    assert_eq!(untouched.approval_request_id, None);

    let again = submit(&app, &f.author, body("phase_gate", first.id, &[&[&f.manager]])).await;
    decide(&app, &f.manager, again, "changes_requested").await;
    assert_eq!(reload_gate(first.id).await?.gate_status, "pending");
    let last = submit(&app, &f.author, body("phase_gate", first.id, &[&[&f.manager]])).await;
    assert_eq!(reload_gate(first.id).await?.approval_request_id, Some(last));
    decide(&app, &f.manager, last, "rejected").await;
    assert_eq!(reload_gate(first.id).await?.gate_status, "no_go");
    assert_eq!(reload_gate(second.id).await?.gate_status, "go");

    let audited = AuditLog::query()
        .filter(AuditLog::action.eq("project.gate_decided") & AuditLog::organization_id.eq(f.org.id))
        .order_by(AuditLog::id.asc())
        .get()
        .await?;
    assert_eq!(audited.len(), 2);
    assert_eq!(audited[0].actor_id, Some(f.manager.id));
    assert_eq!(audited[0].diff["gate_status"]["to"], "go");

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn only_the_latest_request_sent_for_a_gate_moves_it(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let gate = gate(&f.project, "Design gate", true).await?;
    let send = || body("phase_gate", gate.id, &[&[&f.manager]]);

    let older = submit(&app, &f.author, send()).await;
    let newer = submit(&app, &f.author, send()).await;
    decide(&app, &f.manager, newer, "approved").await;
    decide(&app, &f.manager, older, "rejected").await;
    let after = reload_gate(gate.id).await?;
    assert_eq!(after.gate_status, "go");
    assert_eq!(after.approval_request_id, Some(newer));

    // A withdrawn request no longer speaks for the gate.
    let older = submit(&app, &f.author, send()).await;
    let newer = submit(&app, &f.author, send()).await;
    app.delete(format!("/approvals/{newer}"))
        .acting_as(&f.author)
        .json(json!({}))
        .await
        .assert_ok();
    decide(&app, &f.manager, older, "rejected").await;
    let after = reload_gate(gate.id).await?;
    assert_eq!(after.gate_status, "no_go");
    assert_eq!(after.approval_request_id, Some(older));

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_request_stored_before_it_named_its_gate_moves_no_gate(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    // The old panel attached every request to the first stage, whatever it was about.
    let first = gate(&f.project, "Design gate", true).await?;
    let own = Some(f.project.id);
    let approve = stored_request(&f, own, "phase_gate", first.id, &f.author, &f.manager).await?;
    let reject = stored_request(&f, own, "phase_gate", first.id, &f.author, &f.manager).await?;

    decide(&app, &f.manager, approve, "approved").await;
    decide(&app, &f.manager, reject, "rejected").await;

    let after = reload_gate(first.id).await?;
    assert_eq!(after.gate_status, "pending");
    assert_eq!(after.approval_request_id, None);
    assert_eq!(ApprovalRequest::find_or_fail(approve).await?.status, "approved");

    Ok(())
}

/// `has_newer_changes` of each request on the Governance page.
async fn changed_since_sent(app: &Application, user: &User, project: &Project) -> Vec<(u64, bool)> {
    let page = app
        .get(format!("/projects/{}/governance", project.id))
        .acting_as(user)
        .await;
    page.assert_ok();
    let mut found: Vec<(u64, bool)> = page.assert_inertia().page().props["approvals"]
        .as_array()
        .expect("approvals")
        .iter()
        .map(|item| {
            (
                item["request"]["id"].as_u64().expect("request id"),
                item["has_newer_changes"].as_bool().expect("flag"),
            )
        })
        .collect();
    found.sort_unstable();
    found
}

#[laravel::test(app = app::testing::create)]
async fn reviewers_are_told_when_an_item_changed_after_it_was_sent(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    storage::disk("local")?
        .put("attachments/demo/design.pdf", "version one")
        .await?;
    let f = fixture().await?;
    grant(&f.scheme, &f.reviewer, &[AdministerProjects]).await?;
    let mut gate = gate(&f.project, "Design gate", true).await?;
    let mut budget = budget(&f.project).await?;
    let file = attachment(&f.issue, &f.author, "attachments/demo/design.pdf").await?;
    let mut ids = Vec::new();
    for (entity_type, entity_id) in [
        ("issue", f.issue.id),
        ("attachment", file.id),
        ("phase_gate", gate.id),
        ("budget", budget.id),
    ] {
        ids.push(submit(&app, &f.author, body(entity_type, entity_id, &[&[&f.reviewer]])).await);
    }
    // Stored without a record of what was sent, so nothing can be said about it.
    let old = stored_request(&f, Some(f.project.id), "issue", f.issue.id, &f.author, &f.reviewer).await?;

    let flags =
        |changed: bool| -> Vec<(u64, bool)> { ids.iter().map(|&id| (id, changed)).chain([(old, false)]).collect() };
    assert_eq!(changed_since_sent(&app, &f.reviewer, &f.project).await, flags(false));

    let mut issue = Issue::find_or_fail(f.issue.id).await?;
    update!(issue {
        summary: "Ship the refund flow"
    })
    .await?;
    create!(AttachmentVersion {
        attachment_id: file.id,
        version_number: 2,
        storage_disk: "local",
        storage_path: "attachments/demo/design-2.pdf",
        filename: "design.pdf",
        mime_type: "application/pdf",
    })
    .await?;
    update!(gate {
        name: "Design review gate"
    })
    .await?;
    update!(budget {
        planned_labor_cents: 900_000
    })
    .await?;
    assert_eq!(changed_since_sent(&app, &f.reviewer, &f.project).await, flags(true));

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn reviewers_must_be_members_who_can_view_the_item(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let guest = member(f.org.id, OrgRole::Guest).await?;
    let stranger = User::factory().create().await?;
    let gate = gate(&f.project, "Design gate", true).await?;
    let budget = budget(&f.project).await?;
    let file = attachment(&f.issue, &f.author, "attachments/demo/design.pdf").await?;

    for (entity_type, entity_id) in [
        ("issue", f.issue.id),
        ("attachment", file.id),
        ("phase_gate", gate.id),
        ("budget", budget.id),
    ] {
        for reviewer in [&guest, &f.outsider, &stranger] {
            refused(&app, &f.author, body(entity_type, entity_id, &[&[reviewer]]), 422).await;
        }
    }
    assert_eq!(request_count().await?, 0);

    let id = submit(&app, &f.author, body("budget", budget.id, &[&[&f.reviewer]])).await;
    app.patch(format!("/approvals/{id}/approvers"))
        .acting_as(&f.author)
        .json(json!({ "add": [f.outsider.id] }))
        .await
        .assert_status(422);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn requester_or_project_administrator_cancels_and_changes_reviewers(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let id = submit(&app, &f.author, body("issue", f.issue.id, &[&[&f.reviewer]])).await;

    app.patch(format!("/approvals/{id}/approvers"))
        .acting_as(&f.second)
        .json(json!({ "add": [f.second.id] }))
        .await
        .assert_forbidden();
    let changed = app
        .patch(format!("/approvals/{id}/approvers"))
        .acting_as(&f.author)
        .json(json!({ "add": [f.second.id], "remove": [f.reviewer.id] }))
        .await;
    changed.assert_ok();
    let rows = changed.json()["stages"][0]["decisions"].clone();
    assert_eq!(rows[0]["decision"], "removed");
    assert_eq!(rows[1]["reviewer_id"], f.second.id);
    assert_eq!(notifications(&f.second, "approval_requested").await?.len(), 1);

    app.delete(format!("/approvals/{id}"))
        .acting_as(&f.second)
        .json(json!({}))
        .await
        .assert_forbidden();
    let cancelled = app
        .delete(format!("/approvals/{id}"))
        .acting_as(&f.manager)
        .json(json!({}))
        .await;
    cancelled.assert_ok();
    assert_eq!(cancelled.json()["approval"]["status"], "cancelled");
    app.delete(format!("/approvals/{id}"))
        .acting_as(&f.author)
        .json(json!({}))
        .await
        .assert_status(409);

    // Page requests belong to Docs.
    let page = stored_request(&f, None, "page", 1, &f.author, &f.reviewer).await?;
    app.delete(format!("/approvals/{page}"))
        .acting_as(&f.author)
        .json(json!({}))
        .await
        .assert_not_found();
    app.patch(format!("/approvals/{page}/approvers"))
        .acting_as(&f.author)
        .json(json!({ "add": [f.second.id] }))
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn decisions_are_one_shot_and_administrators_override_explicitly(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let id = submit(&app, &f.author, body("issue", f.issue.id, &[&[&f.reviewer, &f.second]])).await;
    let path = format!("/approvals/{id}/decide");
    let approve = json!({ "decision": "approved" });
    let force = json!({ "decision": "approved", "override": true });

    app.post(&path)
        .acting_as(&f.manager)
        .json(approve.clone())
        .await
        .assert_forbidden();
    app.post(&path)
        .acting_as(&f.author)
        .json(force.clone())
        .await
        .assert_forbidden();

    decide(&app, &f.reviewer, id, "approved").await;
    let again = app.post(&path).acting_as(&f.reviewer).json(approve.clone()).await;
    again.assert_status(422);
    assert_eq!(
        again.json()["message"],
        "Reviewer has already submitted a decision for this stage."
    );

    let forced = app.post(&path).acting_as(&f.manager).json(force).await;
    forced.assert_ok();
    assert_eq!(forced.json()["approval"]["status"], "approved");
    assert_eq!(forced.json()["decision"]["origin"], "override");
    let waiting = ApprovalDecision::query()
        .filter(ApprovalDecision::reviewer_id.eq(f.second.id))
        .first()
        .await?
        .expect("second reviewer row");
    assert_eq!(waiting.decision, "pending");

    let late = app.post(&path).acting_as(&f.second).json(approve).await;
    late.assert_status(422);
    assert_eq!(late.json()["message"], "Approval request is already finalized.");

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn each_step_is_notified_when_it_starts(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let mut quiet = NotificationPreference::for_user_in_org(f.manager.id, f.org.id).await?;
    update!(quiet { channel_in_app: false }).await?;

    let id = submit(
        &app,
        &f.author,
        body("issue", f.issue.id, &[&[&f.reviewer, &f.manager], &[&f.second]]),
    )
    .await;
    let asked = notifications(&f.reviewer, "approval_requested").await?;
    assert_eq!(asked.len(), 1);
    let answered_at = format!("/projects/{}/governance#approval-", f.project.id);
    assert_eq!(asked[0].url, format!("{answered_at}{id}"));
    assert_eq!(asked[0].issue_id, Some(f.issue.id));
    assert!(notifications(&f.manager, "approval_requested").await?.is_empty());
    assert!(notifications(&f.second, "approval_requested").await?.is_empty());

    decide(&app, &f.reviewer, id, "approved").await;
    assert!(notifications(&f.second, "approval_requested").await?.is_empty());
    decide(&app, &f.manager, id, "approved").await;
    assert_eq!(notifications(&f.second, "approval_requested").await?.len(), 1);
    let decided = notifications(&f.author, "approval_decided").await?;
    assert_eq!(decided.len(), 2);
    assert_eq!(decided[0].url, format!("/browse/{}", f.issue.key));

    let budget = budget(&f.project).await?;
    let id = submit(&app, &f.author, body("budget", budget.id, &[&[&f.second]])).await;
    let asked = notifications(&f.second, "approval_requested").await?;
    assert_eq!(asked[1].url, format!("{answered_at}{id}"));

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_file_approval_records_the_version_and_fingerprint_sent(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    storage::disk("local")?
        .put("attachments/demo/design.pdf", "version one")
        .await?;
    let f = fixture().await?;
    let file = attachment(&f.issue, &f.author, "attachments/demo/design.pdf").await?;

    let id = submit(&app, &f.author, body("attachment", file.id, &[&[&f.reviewer]])).await;
    let request = ApprovalRequest::find_or_fail(id).await?;
    assert_eq!(request.subject_revision.as_deref(), Some("1"));
    assert_eq!(request.subject_hash, Some(hex::encode(Sha256::digest("version one"))));

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn requests_on_orphaned_gates_can_be_cancelled_and_change_no_gate(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let (other, other_scheme) = project(&f.org, &f.owner, "NEXT").await?;
    let other_manager = member(f.org.id, OrgRole::Member).await?;
    grant(&other_scheme, &other_manager, &[BrowseProjects, AdministerProjects]).await?;
    let other_gate = gate(&other, "Their gate", true).await?;

    // Stored with an id that is a gate of another project, and with an id that is no gate at all.
    let own = Some(f.project.id);
    let collides = stored_request(&f, own, "phase_gate", other_gate.id, &f.author, &f.reviewer).await?;
    let nowhere = stored_request(&f, own, "phase_gate", 9_999_999, &f.author, &f.reviewer).await?;
    let decided = stored_request(&f, own, "phase_gate", other_gate.id, &f.author, &f.manager).await?;

    // Administering the project that owns the colliding id gives no say here.
    assert_eq!(listed(&app, &other_manager).await, Vec::<u64>::new());
    app.delete(format!("/approvals/{collides}"))
        .acting_as(&other_manager)
        .json(json!({}))
        .await
        .assert_not_found();

    decide(&app, &f.manager, decided, "approved").await;
    let untouched = reload_gate(other_gate.id).await?;
    assert_eq!(untouched.gate_status, "pending");
    assert_eq!(untouched.approval_request_id, None);

    app.delete(format!("/approvals/{collides}"))
        .acting_as(&f.author)
        .json(json!({}))
        .await
        .assert_ok();
    app.delete(format!("/approvals/{nowhere}"))
        .acting_as(&f.manager)
        .json(json!({}))
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn stored_links_are_repaired_without_touching_gate_results(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let other_owner = User::factory().create().await?;
    let created = create_organization_with_defaults(&other_owner, "Other Org", None).await?;
    let other_org = Organization::find_or_fail(created.id).await?;
    let (foreign, _) = project(&other_org, &other_owner, "FRGN").await?;

    let single = gate(&f.project, "Single", true).await?;
    let double = gate(&f.project, "Double", true).await?;
    let mut decided = gate(&f.project, "Decided", true).await?;
    update!(decided { gate_status: "go" }).await?;
    let phase = gate(&f.project, "Phase", false).await?;
    let loose = gate(&f.project, "Loose", true).await?;
    let spend = budget(&f.project).await?;

    let (own, author, reviewer) = (Some(f.project.id), &f.author, &f.manager);
    let crossed = stored_request(&f, Some(foreign.id), "issue", f.issue.id, author, reviewer).await?;
    let only = stored_request(&f, own, "phase_gate", single.id, author, reviewer).await?;
    stored_request(&f, own, "phase_gate", double.id, author, reviewer).await?;
    stored_request(&f, own, "phase_gate", double.id, author, reviewer).await?;
    let on_decided = stored_request(&f, own, "phase_gate", decided.id, author, reviewer).await?;
    let on_phase = stored_request(&f, own, "phase_gate", phase.id, author, reviewer).await?;
    let unscoped = stored_request(&f, None, "phase_gate", loose.id, author, reviewer).await?;
    let budget_row = stored_request(&f, Some(foreign.id), "budget", spend.id, author, reviewer).await?;
    let nowhere = stored_request(&f, None, "budget", 9_999_999, author, reviewer).await?;

    for _ in 0..2 {
        db::transaction(async |tx| link_repair::migrate(tx).await).await?;

        assert_eq!(ApprovalRequest::find_or_fail(crossed).await?.project_id, None);
        assert_eq!(ApprovalRequest::find_or_fail(nowhere).await?.project_id, None);
        assert_eq!(
            events(crossed, "migrated").await?,
            [json!({ "cleared_project_id": foreign.id })]
        );
        // A gate or budget request takes its item's project, also after a foreign one was dropped.
        assert_eq!(ApprovalRequest::find_or_fail(unscoped).await?.project_id, own);
        assert_eq!(ApprovalRequest::find_or_fail(budget_row).await?.project_id, own);
        assert_eq!(
            events(unscoped, "migrated").await?,
            [json!({ "filled_project_id": f.project.id })]
        );
        assert_eq!(
            events(budget_row, "migrated").await?,
            [
                json!({ "cleared_project_id": foreign.id }),
                json!({ "filled_project_id": f.project.id }),
            ]
        );
        assert_eq!(events(on_phase, "migrated").await?, [json!({ "orphan": true })]);
        assert!(events(only, "migrated").await?.is_empty());

        assert_eq!(reload_gate(single.id).await?.approval_request_id, Some(only));
        assert_eq!(reload_gate(double.id).await?.approval_request_id, None);
        assert_eq!(reload_gate(phase.id).await?.approval_request_id, None);
        let kept = reload_gate(decided.id).await?;
        assert_eq!(kept.approval_request_id, Some(on_decided));
        assert_eq!(kept.gate_status, "go");
    }

    // Reviewers and administrators reach a repaired request again. Being old, it moves no gate.
    assert!(listed(&app, &f.owner).await.contains(&unscoped));
    decide(&app, &f.manager, unscoped, "approved").await;
    let after = reload_gate(loose.id).await?;
    assert_eq!(after.approval_request_id, Some(unscoped));
    assert_eq!(after.gate_status, "pending");

    Ok(())
}

/// The user ids `GET /approvals/reviewers` offers.
async fn offered(app: &Application, user: &User, query: String) -> Vec<u64> {
    let found = app
        .get(format!("/approvals/reviewers?{query}"))
        .acting_as(user)
        .header("accept", "application/json")
        .await;
    found.assert_ok();
    found.json()["users"]
        .as_array()
        .expect("users")
        .iter()
        .filter_map(|user| user["id"].as_u64())
        .collect()
}

/// `(can_decide, can_override, can_cancel, can_change_approvers)` of the only listed request.
async fn actions(app: &Application, user: &User, project: &Project) -> (bool, bool, bool, bool) {
    let page = app
        .get(format!("/projects/{}/governance", project.id))
        .acting_as(user)
        .await;
    page.assert_ok();
    let item = page.assert_inertia().page().props["approvals"][0].clone();
    let flag = |name: &str| item[name].as_bool().expect("flag");
    (
        flag("can_decide"),
        flag("can_override"),
        flag("can_cancel"),
        flag("can_change_approvers"),
    )
}

#[laravel::test(app = app::testing::create)]
async fn the_review_screen_offers_only_what_the_server_accepts(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let budget = budget(&f.project).await?;
    let new_item = format!("entity_type=budget&entity_id={}", budget.id);

    let eligible = offered(&app, &f.author, new_item.clone()).await;
    assert!(eligible.contains(&f.reviewer.id) && eligible.contains(&f.manager.id));
    assert!(!eligible.contains(&f.outsider.id), "cannot view the budget");
    app.get(format!("/approvals/reviewers?{new_item}"))
        .acting_as(&f.outsider)
        .header("accept", "application/json")
        .await
        .assert_status(404);

    let request = submit(&app, &f.author, body("budget", budget.id, &[&[&f.reviewer]])).await;
    let open = format!("approval_id={request}");
    assert!(offered(&app, &f.author, open.clone()).await.contains(&f.second.id));
    // A reviewer looks for someone to hand their own part over to.
    assert!(offered(&app, &f.reviewer, open.clone()).await.contains(&f.second.id));
    for (user, status) in [(&f.second, 403), (&f.outsider, 404)] {
        app.get(format!("/approvals/reviewers?{open}"))
            .acting_as(user)
            .header("accept", "application/json")
            .await
            .assert_status(status);
    }

    assert_eq!(
        actions(&app, &f.reviewer, &f.project).await,
        (true, false, false, false)
    );
    assert_eq!(actions(&app, &f.author, &f.project).await, (false, false, true, true));
    assert_eq!(actions(&app, &f.manager, &f.project).await, (false, true, true, true));
    assert_eq!(actions(&app, &f.second, &f.project).await, (false, false, false, false));

    decide(&app, &f.reviewer, request, "approved").await;
    for user in [&f.reviewer, &f.author, &f.manager] {
        assert_eq!(actions(&app, user, &f.project).await, (false, false, false, false));
    }

    Ok(())
}
