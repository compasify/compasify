//! Approval flows for Docs spaces and projects: who a step finds, what is left for the sender to
//! choose, and why nobody approves their own work through a flow or a phase gate.

use std::collections::BTreeSet;

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::projects::create::{CreateProjectParams, create_project};
use app::models::{
    AuditLog, AutomationRule, AutomationRuleRun, DefaultAssignee, DocsPermission, GranteeType, Group, GroupMember,
    OrgRole, Organization, OrganizationMember, Page, PagePolicy, PageSpace, PermissionScheme, PermissionSchemeGrant,
    PersonalApiToken, Project, ProjectBudget, ProjectLifecycleStage, ProjectPermission, ProjectPolicy, ProjectRole,
    ProjectRoleAssignment, ProjectTemplate, SpacePermission, SpacePermissionSubjectType, SubjectType, Team, TeamMember,
    TeamRole, User,
};
use compasify_approvals::{ApprovalDecision, ApprovalFlow, ApprovalRequest, ApprovalStage, SubjectRef, adapter_for};
use laravel::auth::Access;
use laravel::db::Json as DbJson;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use ProjectPermission::{AdministerProjects, BrowseProjects, EditIssues};

pub(crate) struct Fixture {
    pub(crate) org: Organization,
    pub(crate) owner: User,
    /// Edits pages and issues; administers nothing.
    pub(crate) author: User,
    pub(crate) lead: User,
    /// Administers the project.
    pub(crate) manager: User,
    /// Views the project.
    pub(crate) reviewer: User,
    /// Views the project.
    pub(crate) second: User,
    pub(crate) scheme: PermissionScheme,
    pub(crate) project: Project,
    pub(crate) space: PageSpace,
    pub(crate) page: u64,
}

pub(crate) async fn member(org: &Organization, role: OrgRole) -> laravel::Result<User> {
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

pub(crate) async fn grant(
    f_scheme: &PermissionScheme,
    user: &User,
    permissions: &[ProjectPermission],
) -> laravel::Result<()> {
    for &permission in permissions {
        create!(PermissionSchemeGrant {
            permission_scheme_id: f_scheme.id,
            permission,
            grantee_type: GranteeType::User,
            grantee_id: Some(user.id),
        })
        .await?;
    }
    Ok(())
}

pub(crate) async fn fixture(app: &Application) -> laravel::Result<Fixture> {
    let owner = User::factory().super_admin().create().await?;
    let org = create_organization_with_defaults(&owner, "Flow Org", None).await?;
    let author = member(&org, OrgRole::Member).await?;
    let lead = member(&org, OrgRole::Member).await?;
    let manager = member(&org, OrgRole::Member).await?;
    let reviewer = member(&org, OrgRole::Member).await?;
    let second = member(&org, OrgRole::Member).await?;

    let mut project = create_project(CreateProjectParams {
        organization: &org,
        creator: &owner,
        key: "FLW",
        name: "Flow project",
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
        name: "Flow access",
        is_default: false,
    })
    .await?;
    update!(project {
        permission_scheme_id: scheme.id
    })
    .await?;
    grant(&scheme, &author, &[BrowseProjects, EditIssues]).await?;
    grant(&scheme, &lead, &[BrowseProjects]).await?;
    grant(&scheme, &manager, &[BrowseProjects, AdministerProjects]).await?;
    grant(&scheme, &reviewer, &[BrowseProjects]).await?;
    grant(&scheme, &second, &[BrowseProjects]).await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "FLOW", "name": "Flow handbook", "blueprint_key": "documents" }))
        .await
        .assert_redirect();
    let grants: Vec<_> = ["view_space", "create_edit_pages", "export_pages", "comment_pages"]
        .into_iter()
        .map(|permission| serde_json::json!({ "subject_type": "org_members", "subject_id": 0, "permission": permission }))
        .collect();
    app.put("/docs/projects/FLOW/permissions")
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({ "grants": grants }))
        .await
        .assert_ok();
    let space = PageSpace::first_where(PageSpace::organization_id.eq(org.id) & PageSpace::key.eq("FLOW"))
        .await?
        .expect("docs settings");
    let page = new_page(app, &author).await;

    Ok(Fixture {
        org,
        owner,
        author,
        lead,
        manager,
        reviewer,
        second,
        scheme,
        project,
        space,
        page,
    })
}

pub(crate) async fn new_page(app: &Application, author: &User) -> u64 {
    let created = app
        .post("/docs")
        .acting_as(author)
        .header("accept", "application/json")
        .json(json!({ "space_key": "FLOW", "title": "Runbook", "content_json": { "type": "doc", "content": [] } }))
        .await;
    created.assert_status(201);
    created.json()["id"].as_u64().expect("page id")
}

async fn team(org: &Organization, members: &[(&User, TeamRole)]) -> laravel::Result<Team> {
    let number = Team::query().count().await? + 1;
    let team = create!(Team {
        organization_id: org.id,
        name: format!("Team {number}"),
        handle: format!("team-{number}"),
    })
    .await?;
    for (user, role) in members {
        create!(TeamMember {
            team_id: team.id,
            user_id: user.id,
            role: *role,
            created_at: laravel::now(),
        })
        .await?;
    }
    Ok(team)
}

async fn group(org: &Organization, name: &str, members: &[&User]) -> laravel::Result<Group> {
    let group = create!(Group {
        organization_id: org.id,
        name,
        slug: name,
        is_system: false,
    })
    .await?;
    for user in members {
        join(&group, user).await?;
    }
    Ok(group)
}

async fn join(group: &Group, user: &User) -> laravel::Result<()> {
    create!(GroupMember {
        group_id: group.id,
        user_id: user.id,
        created_at: laravel::now(),
    })
    .await?;
    Ok(())
}

pub(crate) async fn budget(f: &Fixture) -> laravel::Result<ProjectBudget> {
    create!(ProjectBudget {
        organization_id: f.org.id,
        project_id: f.project.id,
        name: "Delivery budget",
        currency_code: "USD",
        budget_type: "opex",
    })
    .await
}

pub(crate) async fn gate(f: &Fixture) -> laravel::Result<ProjectLifecycleStage> {
    create!(ProjectLifecycleStage {
        organization_id: f.org.id,
        project_id: f.project.id,
        name: "Design gate",
        stage_order: 1,
        is_gate: true,
        status: "in_progress",
        gate_status: "pending",
    })
    .await
}

async fn gate_status(gate: &ProjectLifecycleStage) -> laravel::Result<String> {
    Ok(ProjectLifecycleStage::find_or_fail(gate.id).await?.gate_status)
}

pub(crate) const SPACE_FLOW: &str = "/docs/projects/FLOW/approval-flow";

fn project_flow(f: &Fixture) -> String {
    format!("/projects/{}/approval-flow", f.project.id)
}

pub(crate) async fn configure(app: &Application, admin: &User, url: &str, flow: Value) -> Value {
    let saved = app.put(url).acting_as(admin).json(flow).await;
    saved.assert_ok();
    saved.json()
}

fn step(mode: &str, count: u32, sources: Value) -> Value {
    json!({ "rule": { "mode": mode, "count": count }, "sources": sources })
}

fn custom(steps: Vec<Value>) -> Value {
    json!({ "preset": "custom", "steps": steps })
}

/// `POST url` as the person, with the status and body of the answer.
pub(crate) async fn post(app: &Application, user: &User, url: &str, body: Value) -> (u16, Value) {
    let answer = app
        .post(url)
        .acting_as(user)
        .header("accept", "application/json")
        .json(body)
        .await;
    (answer.status().as_u16(), answer.json())
}

async fn preview(app: &Application, user: &User, entity_type: &str, entity_id: u64, choices: Value) -> (u16, Value) {
    let body = json!({ "entity_type": entity_type, "entity_id": entity_id, "approver_choices": choices });
    post(app, user, "/approvals/preview", body).await
}

pub(crate) async fn send_page(app: &Application, user: &User, page: u64, body: Value) -> (u16, Value) {
    post(app, user, &format!("/docs/{page}/approvals"), body).await
}

pub(crate) async fn send(
    app: &Application,
    user: &User,
    entity_type: &str,
    entity_id: u64,
    extra: Value,
) -> (u16, Value) {
    let mut body = json!({ "entity_type": entity_type, "entity_id": entity_id, "title": "Sign-off" });
    for (key, value) in extra.as_object().expect("object") {
        body[key] = value.clone();
    }
    post(app, user, "/approvals", body).await
}

/// `(user id, picked_by)` of a previewed step.
fn found(preview: &Value, step: usize) -> BTreeSet<(u64, String)> {
    preview["steps"][step]["approvers"]
        .as_array()
        .expect("approvers")
        .iter()
        .map(|approver| {
            (
                approver["user"]["id"].as_u64().expect("user id"),
                approver["picked_by"].as_str().expect("picked_by").to_owned(),
            )
        })
        .collect()
}

fn by_flow(users: &[&User]) -> BTreeSet<(u64, String)> {
    users.iter().map(|user| (user.id, "flow".to_owned())).collect()
}

pub(crate) async fn latest(entity_type: &str, entity_id: u64) -> laravel::Result<ApprovalRequest> {
    Ok(ApprovalRequest::query()
        .filter(ApprovalRequest::entity_type.eq(entity_type) & ApprovalRequest::entity_id.eq(entity_id))
        .order_by(ApprovalRequest::id.desc())
        .first()
        .await?
        .expect("request"))
}

/// Each step's reviewers as `(user id, picked_by)`, in step order.
pub(crate) async fn steps_of(request: &ApprovalRequest) -> laravel::Result<Vec<Vec<(u64, String)>>> {
    let stages = ApprovalStage::query()
        .filter(ApprovalStage::approval_request_id.eq(request.id))
        .order_by(ApprovalStage::stage_order.asc())
        .get()
        .await?;
    let mut steps = Vec::new();
    for stage in stages {
        steps.push(
            ApprovalDecision::query()
                .filter(ApprovalDecision::approval_stage_id.eq(stage.id))
                .order_by(ApprovalDecision::id.asc())
                .get()
                .await?
                .into_iter()
                .filter(|row| row.decision != "removed")
                .map(|row| (row.reviewer_id, row.picked_by))
                .collect(),
        );
    }
    Ok(steps)
}

fn chosen(user: &User) -> (u64, String) {
    (user.id, "submitter".to_owned())
}

fn required(user: &User) -> (u64, String) {
    (user.id, "flow".to_owned())
}

async fn requests() -> laravel::Result<u64> {
    ApprovalRequest::query().count().await
}

fn error(body: &Value, field: &str) -> String {
    body["errors"][field][0].as_str().unwrap_or_default().to_owned()
}

#[laravel::test(app = app::testing::create)]
async fn without_a_flow_the_sender_picks_the_reviewers(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let budget = budget(&f).await?;

    for (entity_type, id) in [("page", f.page), ("budget", budget.id)] {
        let (status, shown) = preview(&app, &f.author, entity_type, id, json!({})).await;
        assert_eq!(status, 200, "{shown}");
        assert_eq!(shown["configured"], false);
        assert_eq!(shown["preset"], "submitter_choice");
        assert_eq!(shown["needs_choice"], json!([1]));
        assert_eq!(shown["steps"][0]["choice_reason"], "submitter_choice");
        assert_eq!(shown["steps"][0]["rule"]["mode"], "all");
        assert_eq!(shown["steps"][0]["required_by_flow"], false);
    }

    let (status, refused) = send_page(&app, &f.author, f.page, json!({ "reviewer_ids": [] })).await;
    assert_eq!(status, 422);
    assert_eq!(error(&refused, "reviewer_ids"), "Select at least one reviewer.");
    let (status, _) = send(&app, &f.author, "budget", budget.id, json!({ "stages": [] })).await;
    assert_eq!(status, 422);
    assert_eq!(requests().await?, 0);

    // The sender may still pick themselves here.
    let (status, _) = send_page(
        &app,
        &f.author,
        f.page,
        json!({ "reviewer_ids": [f.reviewer.id, f.author.id, f.reviewer.id] }),
    )
    .await;
    assert_eq!(status, 201);
    assert_eq!(
        steps_of(&latest("page", f.page).await?).await?,
        [[chosen(&f.reviewer), chosen(&f.author)]]
    );

    let stages = json!([{ "name": "Finance", "reviewer_ids": [f.reviewer.id] }]);
    let (status, _) = send(&app, &f.author, "budget", budget.id, json!({ "stages": stages })).await;
    assert_eq!(status, 201);
    assert_eq!(
        steps_of(&latest("budget", budget.id).await?).await?,
        [[chosen(&f.reviewer)]]
    );
    // What the preview asks for can be answered the same way on both.
    let choice = json!({ "approver_choices": { "1": [f.second.id] } });
    assert_eq!(send(&app, &f.author, "budget", budget.id, choice.clone()).await.0, 201);
    assert_eq!(
        steps_of(&latest("budget", budget.id).await?).await?,
        [[chosen(&f.second)]]
    );
    assert_eq!(send_page(&app, &f.author, f.page, choice).await.0, 201);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn each_source_finds_its_people_and_never_the_sender(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let budget = budget(&f).await?;
    let other_lead = member(&f.org, OrgRole::Member).await?;
    grant(&f.scheme, &other_lead, &[BrowseProjects]).await?;
    team(&f.org, &[(&f.author, TeamRole::Member), (&f.lead, TeamRole::Lead)]).await?;
    team(
        &f.org,
        &[
            (&f.author, TeamRole::Lead),
            (&other_lead, TeamRole::Lead),
            (&f.second, TeamRole::Member),
        ],
    )
    .await?;
    // A team of another organization has no say, even when the sender is in it.
    let elsewhere = Organization::factory().create().await?;
    team(
        &elsewhere,
        &[(&f.author, TeamRole::Member), (&f.second, TeamRole::Lead)],
    )
    .await?;

    let guest = member(&f.org, OrgRole::Guest).await?;
    let mut suspended = member(&f.org, OrgRole::Member).await?;
    let mut agent = member(&f.org, OrgRole::Member).await?;
    let blind = member(&f.org, OrgRole::Member).await?;
    let stranger = User::factory().create().await?;
    grant(&f.scheme, &suspended, &[BrowseProjects]).await?;
    let circle = group(
        &f.org,
        "circle",
        &[
            &f.author,
            &f.reviewer,
            &f.second,
            &guest,
            &suspended,
            &agent,
            &blind,
            &stranger,
        ],
    )
    .await?;

    let sources = |kind: &str| json!([{ "type": kind }]);
    configure(
        &app,
        &f.manager,
        &project_flow(&f),
        custom(vec![
            step(
                "all",
                1,
                json!([{ "type": "users", "ids": [f.author.id, f.reviewer.id, suspended.id] }]),
            ),
            step("any", 1, json!([{ "type": "groups", "ids": [circle.id] }])),
            step("any", 1, sources("submitter_team_lead")),
            step("any", 1, sources("subject_admins")),
            step(
                "all",
                1,
                json!([{ "type": "users", "ids": [f.second.id] }, { "type": "submitter_choice" }]),
            ),
        ]),
    )
    .await;
    // Accounts change after the flow was saved.
    update!(suspended {
        suspended_at: Some(laravel::now())
    })
    .await?;
    update!(agent { auth_source: "agent" }).await?;

    let (status, shown) = preview(&app, &f.author, "budget", budget.id, json!({})).await;
    assert_eq!(status, 200, "{shown}");
    assert_eq!(shown["preset"], "custom");
    assert_eq!(shown["needs_choice"], json!([]));
    assert_eq!(found(&shown, 0), by_flow(&[&f.reviewer]));
    assert_eq!(found(&shown, 1), by_flow(&[&f.reviewer, &f.second]));
    assert_eq!(
        found(&shown, 2),
        by_flow(&[&f.lead, &other_lead]),
        "leads of both teams"
    );
    assert_eq!(found(&shown, 3), by_flow(&[&f.manager, &f.owner]));
    assert_eq!(shown["steps"][4]["accepts_choice"], true);
    assert_eq!(requests().await?, 0, "a preview writes nothing");

    let choices = json!({ "approver_choices": { "5": [f.reviewer.id, f.second.id] } });
    let (status, _) = send(&app, &f.author, "budget", budget.id, choices).await;
    assert_eq!(status, 201);
    let request = latest("budget", budget.id).await?;
    let steps = steps_of(&request).await?;
    assert_eq!(steps.len(), 5);
    assert_eq!(steps[0], [required(&f.reviewer)]);
    assert_eq!(steps[4], [required(&f.second), chosen(&f.reviewer)]);

    // The same person decides each step they are in.
    for user in [&f.reviewer, &f.reviewer, &f.lead, &f.manager, &f.reviewer] {
        let url = format!("/approvals/{}/decide", request.id);
        let (status, body) = post(&app, user, &url, json!({ "decision": "approved" })).await;
        assert_eq!(status, 200, "{body}");
    }
    assert_eq!(ApprovalRequest::find_or_fail(request.id).await?.current_stage, 5);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_step_that_finds_nobody_asks_the_sender_for_someone_else(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    team(&f.org, &[(&f.author, TeamRole::Lead), (&f.second, TeamRole::Member)]).await?;
    configure(&app, &f.owner, SPACE_FLOW, json!({ "preset": "team_lead" })).await;

    let (_, shown) = preview(&app, &f.author, "page", f.page, json!({})).await;
    assert_eq!(shown["needs_choice"], json!([1]));
    assert_eq!(shown["steps"][0]["choice_reason"], "submitter_is_team_lead");
    let (_, in_no_team) = preview(&app, &f.owner, "page", f.page, json!({})).await;
    assert_eq!(in_no_team["steps"][0]["choice_reason"], "no_team_lead");
    assert_eq!(shown["steps"][0]["missing"], 1);
    assert_eq!(shown["steps"][0]["required_by_flow"], true);

    let (status, refused) = send_page(&app, &f.author, f.page, json!({})).await;
    assert_eq!(status, 422);
    assert!(
        error(&refused, "approver_choices.1").contains("is the team lead"),
        "{refused}"
    );

    // Neither when sending nor afterwards can the sender stand in for their own lead.
    let own = json!({ "approver_choices": { "1": [f.author.id] } });
    let (status, refused) = send_page(&app, &f.author, f.page, own).await;
    assert_eq!(status, 422);
    assert!(
        error(&refused, "approver_choices.1").contains("other than the sender"),
        "{refused}"
    );
    assert_eq!(requests().await?, 0);

    let (_, shown) = preview(&app, &f.author, "page", f.page, json!({ "1": [f.reviewer.id] })).await;
    assert_eq!(shown["needs_choice"], json!([]));
    assert_eq!(found(&shown, 0), BTreeSet::from([chosen(&f.reviewer)]));
    let choice = json!({ "approver_choices": { "1": [f.reviewer.id] } });
    assert_eq!(send_page(&app, &f.author, f.page, choice).await.0, 201);
    assert_eq!(change(&app, &f.author, &f, json!({ "add": [f.author.id] })).await, 422);
    assert_eq!(
        change(
            &app,
            &f.author,
            &f,
            json!({ "add": [f.second.id], "remove": [f.reviewer.id] })
        )
        .await,
        200
    );
    assert_eq!(steps_of(&latest("page", f.page).await?).await?, [[chosen(&f.second)]]);

    // Too few people for the rule, an empty group, and choices nobody asked for.
    let empty = group(&f.org, "empty", &[]).await?;
    let pair = group(&f.org, "pair", &[&f.reviewer, &f.author]).await?;
    configure(
        &app,
        &f.owner,
        SPACE_FLOW,
        custom(vec![
            step("quorum", 2, json!([{ "type": "groups", "ids": [pair.id] }])),
            step("any", 1, json!([{ "type": "groups", "ids": [empty.id] }])),
            step("any", 1, json!([{ "type": "subject_admins" }])),
        ]),
    )
    .await;
    let (_, shown) = preview(&app, &f.author, "page", f.page, json!({})).await;
    assert_eq!(shown["needs_choice"], json!([1, 2]));
    assert_eq!(shown["steps"][0]["choice_reason"], "not_enough_approvers");
    assert_eq!(shown["steps"][1]["choice_reason"], "no_eligible_approver");
    let wrong = json!({ "3": [f.lead.id], "7": [f.lead.id] });
    let (status, refused) = preview(&app, &f.author, "page", f.page, wrong).await;
    assert_eq!(status, 422);
    assert!(!error(&refused, "approver_choices.3").is_empty());
    assert!(!error(&refused, "approver_choices.7").is_empty());

    let choices = json!({ "approver_choices": { "1": [f.second.id], "2": [f.lead.id] } });
    assert_eq!(send_page(&app, &f.author, f.page, choices).await.0, 201);
    let steps = steps_of(&latest("page", f.page).await?).await?;
    assert_eq!(steps[0], [required(&f.reviewer), chosen(&f.second)]);
    assert_eq!(steps[1], [chosen(&f.lead)]);
    assert_eq!(steps[2], [required(&f.owner)]);

    Ok(())
}

/// `PATCH /docs/{page}/approvals/approvers`.
async fn change(app: &Application, user: &User, f: &Fixture, body: Value) -> u16 {
    app.patch(format!("/docs/{}/approvals/approvers", f.page))
        .acting_as(user)
        .header("accept", "application/json")
        .json(body)
        .await
        .status()
        .as_u16()
}

#[laravel::test(app = app::testing::create)]
async fn the_sender_cannot_weaken_a_step_the_flow_requires(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    team(&f.org, &[(&f.author, TeamRole::Member), (&f.lead, TeamRole::Lead)]).await?;
    configure(&app, &f.owner, SPACE_FLOW, json!({ "preset": "team_lead" })).await;
    assert_eq!(send_page(&app, &f.author, f.page, json!({})).await.0, 201);

    // Each person is offered only the changes that are accepted from them.
    let offered = async |user: &User| {
        let page = app
            .get(format!("/docs/{}/approvals", f.page))
            .acting_as(user)
            .header("accept", "application/json")
            .await
            .json();
        let step = page["active"]["steps"][0].clone();
        (step["can_add"].clone(), step["reviewers"][0]["can_remove"].clone())
    };
    assert_eq!(offered(&f.author).await, (json!(false), json!(false)));
    assert_eq!(offered(&f.owner).await, (json!(true), json!(false)));
    assert_eq!(change(&app, &f.owner, &f, json!({ "add": [f.reviewer.id] })).await, 200);
    assert_eq!(offered(&f.owner).await, (json!(true), json!(true)));
    assert_eq!(offered(&f.reviewer).await, (json!(false), json!(false)));
    assert_eq!(
        change(&app, &f.owner, &f, json!({ "remove": [f.reviewer.id] })).await,
        200
    );

    // One approval is enough, so adding a friend would replace the lead.
    assert_eq!(change(&app, &f.author, &f, json!({ "add": [f.second.id] })).await, 403);
    assert_eq!(change(&app, &f.author, &f, json!({ "add": [f.author.id] })).await, 422);
    assert_eq!(
        change(
            &app,
            &f.author,
            &f,
            json!({ "add": [f.second.id], "remove": [f.lead.id] })
        )
        .await,
        403
    );
    assert_eq!(steps_of(&latest("page", f.page).await?).await?, [[required(&f.lead)]]);
    assert_eq!(
        change(
            &app,
            &f.owner,
            &f,
            json!({ "add": [f.second.id], "remove": [f.lead.id] })
        )
        .await,
        200
    );
    assert_eq!(steps_of(&latest("page", f.page).await?).await?, [[chosen(&f.second)]]);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_step_that_names_people_is_never_settled_by_the_sender(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let legal = group(&f.org, "legal", &[&f.lead]).await?;
    let mixed = json!([{ "type": "groups", "ids": [legal.id] }, { "type": "submitter_choice" }]);
    configure(&app, &f.owner, SPACE_FLOW, custom(vec![step("any", 1, mixed)])).await;

    let (_, shown) = preview(&app, &f.author, "page", f.page, json!({})).await;
    assert_eq!(shown["steps"][0]["accepts_choice"], true);
    assert_eq!(shown["steps"][0]["required_by_flow"], true);
    for (field, body) in [
        (
            "approver_choices.1",
            json!({ "approver_choices": { "1": [f.author.id] } }),
        ),
        ("reviewer_ids", json!({ "reviewer_ids": [f.author.id] })),
    ] {
        let (status, refused) = send_page(&app, &f.author, f.page, body).await;
        assert_eq!(status, 422, "{refused}");
        assert!(error(&refused, field).contains("other than the sender"), "{refused}");
    }
    assert_eq!(requests().await?, 0);

    // The flow lets the sender ask others as well, but not themselves later either.
    let body = json!({ "approver_choices": { "1": [f.second.id] } });
    assert_eq!(send_page(&app, &f.author, f.page, body).await.0, 201);
    assert_eq!(change(&app, &f.author, &f, json!({ "add": [f.author.id] })).await, 422);
    let request = latest("page", f.page).await?;
    let to_sender = json!({ "approval_id": request.id, "user_id": f.author.id });
    let url = format!("/docs/{}/approvals/hand-over", f.page);
    for reviewer in [&f.lead, &f.second] {
        assert_eq!(post(&app, reviewer, &url, to_sender.clone()).await.0, 422);
    }
    assert_eq!(steps_of(&request).await?, [[required(&f.lead), chosen(&f.second)]]);
    Ok(())
}

pub(crate) async fn token(user: &User) -> laravel::Result<String> {
    let raw = format!("jc_test_{}", laravel::str::random(32));
    create!(PersonalApiToken {
        user_id: user.id,
        name: "flows",
        token_prefix: &raw[..12],
        token_hash: hex::encode(Sha256::digest(raw.as_bytes())),
        scopes: DbJson(vec!["read:docs".to_owned(), "write:docs".to_owned()]),
        project_ids: None,
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    Ok(raw)
}

async fn approval_rule(f: &Fixture, trigger: &str, action: Value) -> laravel::Result<AutomationRule> {
    create!(AutomationRule {
        organization_id: f.org.id,
        project_id: None,
        name: "Ask for approval",
        description: None,
        is_enabled: true,
        trigger_type: trigger,
        trigger_config: json!({}),
        rule_tree: json!({ "conditions": [], "branches": [], "actions": [action] }),
        webhook_token: None,
        actor_user_id: f.owner.id,
        last_triggered_at: None,
    })
    .await
}

fn app_with_database_workflows() -> Application {
    app::testing::configure()
        .with_env("WORKFLOW_STORE", "database")
        .create()
}

#[laravel::test(app = app_with_database_workflows)]
async fn required_steps_stay_whoever_sends_the_page(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    team(&f.org, &[(&f.author, TeamRole::Member), (&f.lead, TeamRole::Lead)]).await?;
    configure(&app, &f.owner, SPACE_FLOW, json!({ "preset": "team_lead" })).await;
    let expected = [vec![chosen(&f.reviewer)], vec![required(&f.lead)]];
    let picked = json!({ "reviewer_ids": [f.reviewer.id] });

    let (status, sent) = send_page(&app, &f.author, f.page, picked.clone()).await;
    assert_eq!(status, 201, "{sent}");
    assert_eq!(steps_of(&latest("page", f.page).await?).await?, expected);
    assert_eq!(sent["active"]["steps"][1]["required_by_flow"], true);

    let bearer = token(&f.author).await?;
    app.post(format!("/api/v1/docs/{}/approvals", f.page))
        .token(&bearer)
        .json(picked)
        .await
        .assert_status(201);
    assert_eq!(steps_of(&latest("page", f.page).await?).await?, expected);

    // The rule sends as the owner, who has no lead: it cannot choose, so the run says why.
    let action = json!({ "type": "request_approval", "reviewer_ids": [f.reviewer.id] });
    let rule = approval_rule(&f, "page.created", action).await?;
    let page = new_page(&app, &f.author).await;
    assert_eq!(
        ApprovalRequest::query()
            .filter(ApprovalRequest::entity_type.eq("page") & ApprovalRequest::entity_id.eq(page))
            .count()
            .await?,
        0
    );
    let run = AutomationRuleRun::first_where(AutomationRuleRun::automation_rule_id.eq(rule.id))
        .await?
        .expect("run");
    let recorded = format!("{:?} {}", run.error_message, run.steps_log);
    assert!(recorded.contains("no team lead"), "{recorded}");

    // With a lead it goes through, and a flow that finds everyone needs nobody from the rule.
    team(&f.org, &[(&f.owner, TeamRole::Member), (&f.lead, TeamRole::Lead)]).await?;
    let page = new_page(&app, &f.author).await;
    assert_eq!(steps_of(&latest("page", page).await?).await?, expected);
    rule.delete().await?;
    approval_rule(&f, "page.created", json!({ "type": "request_approval" })).await?;
    let page = new_page(&app, &f.author).await;
    assert_eq!(steps_of(&latest("page", page).await?).await?, [[required(&f.lead)]]);

    // A step left to the sender takes the reviewers they named.
    let choice_then_lead = custom(vec![
        step("any", 1, json!([{ "type": "submitter_choice" }])),
        step("any", 1, json!([{ "type": "submitter_team_lead" }])),
    ]);
    configure(&app, &f.owner, SPACE_FLOW, choice_then_lead).await;
    assert_eq!(
        send_page(&app, &f.author, f.page, json!({ "reviewer_ids": [f.reviewer.id] }))
            .await
            .0,
        201
    );
    assert_eq!(steps_of(&latest("page", f.page).await?).await?, expected);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_project_flow_follows_the_steps_the_sender_adds(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let budget = budget(&f).await?;
    let admins = custom(vec![step("any", 1, json!([{ "type": "subject_admins" }]))]);
    configure(&app, &f.manager, &project_flow(&f), admins).await;

    let stages = json!({ "stages": [{ "name": "Mine", "rule_mode": "any", "reviewer_ids": [f.author.id] }] });
    let (status, sent) = send(&app, &f.author, "budget", budget.id, stages).await;
    assert_eq!(status, 201, "{sent}");
    assert_eq!(sent["stages"][0]["stage"]["name"], "Mine");
    assert_eq!(sent["stages"][1]["stage"]["required_by_flow"], true);
    let request = latest("budget", budget.id).await?;
    let url = format!("/approvals/{}/decide", request.id);
    let approve = json!({ "decision": "approved" });
    assert_eq!(post(&app, &f.author, &url, approve.clone()).await.0, 200);
    assert_eq!(
        ApprovalRequest::find_or_fail(request.id).await?.status,
        "pending",
        "the project's own step is still open"
    );
    assert_eq!(post(&app, &f.author, &url, approve).await.0, 403);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn open_requests_keep_their_reviewers_and_stale_previews_are_refused(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let budget = budget(&f).await?;
    let circle = group(&f.org, "circle", &[&f.reviewer]).await?;
    let fixed = json!({
        "preset": "fixed_approvers",
        "steps": [step("all", 1, json!([{ "type": "groups", "ids": [circle.id] }]))]
    });
    configure(&app, &f.owner, SPACE_FLOW, fixed.clone()).await;
    configure(&app, &f.owner, &project_flow(&f), fixed).await;

    let (_, seen) = preview(&app, &f.author, "page", f.page, json!({})).await;
    let with_token = json!({ "preview_token": seen["preview_token"] });
    assert_eq!(send_page(&app, &f.author, f.page, with_token.clone()).await.0, 201);
    let open = latest("page", f.page).await?;
    let (_, seen_budget) = preview(&app, &f.author, "budget", budget.id, json!({})).await;

    join(&circle, &f.second).await?;
    assert_eq!(steps_of(&open).await?, [[required(&f.reviewer)]]);

    let (status, conflict) = send_page(&app, &f.author, f.page, with_token).await;
    assert_eq!(status, 409, "{conflict}");
    assert!(conflict["message"].as_str().is_some_and(|message| !message.is_empty()));
    assert_eq!(
        found(&conflict["preview"], 0),
        by_flow(&[&f.reviewer, &f.second]),
        "the answer carries the new preview"
    );
    assert_ne!(conflict["preview"]["preview_token"], seen["preview_token"]);
    assert_eq!(latest("page", f.page).await?.id, open.id);
    let stale = json!({ "preview_token": seen_budget["preview_token"] });
    let (status, conflict) = send(&app, &f.author, "budget", budget.id, stale).await;
    assert_eq!(status, 409);
    assert_eq!(found(&conflict["preview"], 0), by_flow(&[&f.reviewer, &f.second]));

    app.delete(SPACE_FLOW)
        .acting_as(&f.owner)
        .json(json!({}))
        .await
        .assert_ok();
    assert_eq!(steps_of(&open).await?, [[required(&f.reviewer)]]);

    // Choosing after a preview does not make it stale.
    let (_, seen) = preview(&app, &f.author, "page", f.page, json!({})).await;
    let answer = json!({ "preview_token": seen["preview_token"], "approver_choices": { "1": [f.second.id] } });
    assert_eq!(send_page(&app, &f.author, f.page, answer).await.0, 201);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_step_never_asks_more_than_25_people(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let crowd = group(&f.org, "crowd", &[]).await?;
    for _ in 0..25 {
        join(&crowd, &member(&f.org, OrgRole::Member).await?).await?;
    }
    let everyone = json!({
        "preset": "fixed_approvers",
        "steps": [step("quorum", 3, json!([{ "type": "groups", "ids": [crowd.id] }]))]
    });
    configure(&app, &f.owner, SPACE_FLOW, everyone).await;
    assert_eq!(preview(&app, &f.author, "page", f.page, json!({})).await.0, 200);

    join(&crowd, &f.reviewer).await?;
    let (status, refused) = preview(&app, &f.author, "page", f.page, json!({})).await;
    assert_eq!(status, 422);
    assert!(
        error(&refused, "approver_choices.1").contains("smaller group"),
        "{refused}"
    );
    assert_eq!(send_page(&app, &f.author, f.page, json!({})).await.0, 422);

    // People named one by one are counted when the flow is saved already.
    let mut named = vec![f.lead.id, f.second.id];
    named.extend(
        GroupMember::query()
            .filter(GroupMember::group_id.eq(crowd.id))
            .pluck(GroupMember::user_id)
            .await?,
    );
    app.put(SPACE_FLOW)
        .acting_as(&f.owner)
        .json(custom(vec![step("any", 1, json!([{ "type": "users", "ids": named }]))]))
        .await
        .assert_status(422);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_crowd_of_administrators_can_still_be_asked(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    for _ in 0..27 {
        member(&f.org, OrgRole::Admin).await?;
    }
    let admins = json!([{ "type": "users", "ids": [f.second.id] }, { "type": "subject_admins" }]);
    configure(&app, &f.owner, SPACE_FLOW, custom(vec![step("any", 1, admins.clone())])).await;
    let (status, shown) = preview(&app, &f.author, "page", f.page, json!({})).await;
    assert_eq!(status, 200, "{shown}");
    let asked = found(&shown, 0);
    assert_eq!(asked.len(), 25);
    assert!(
        asked.contains(&required(&f.second)),
        "people named by the flow come first"
    );
    assert_eq!(send_page(&app, &f.author, f.page, json!({})).await.0, 201);

    // An administrator who was not asked by name still settles the step.
    let asked: BTreeSet<u64> = asked.into_iter().map(|(id, _)| id).collect();
    let left_out = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(f.org.id) & OrganizationMember::role.eq(OrgRole::Admin))
        .pluck(OrganizationMember::user_id)
        .await?
        .into_iter()
        .find(|id| !asked.contains(id))
        .expect("an administrator who was not asked");
    let admin = User::find_or_fail(left_out).await?;
    let url = format!("/docs/{}/approvals/decide", f.page);
    assert_eq!(post(&app, &admin, &url, json!({ "decision": "approved" })).await.0, 200);

    configure(&app, &f.owner, SPACE_FLOW, custom(vec![step("all", 1, admins)])).await;
    let (status, refused) = preview(&app, &f.author, "page", f.page, json!({})).await;
    assert_eq!(status, 422);
    assert!(
        error(&refused, "approver_choices.1").contains("every administrator"),
        "{refused}"
    );
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn people_who_cannot_approve_the_item_do_not_count_towards_the_limit(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let gate = gate(&f).await?;
    let crowd = group(&f.org, "crowd", &[&f.manager]).await?;
    for _ in 0..27 {
        join(&crowd, &member(&f.org, OrgRole::Member).await?).await?;
    }
    let everyone = json!([{ "type": "groups", "ids": [crowd.id] }]);
    configure(
        &app,
        &f.manager,
        &project_flow(&f),
        custom(vec![step("any", 1, everyone)]),
    )
    .await;
    let (status, shown) = preview(&app, &f.author, "phase_gate", gate.id, json!({})).await;
    assert_eq!(status, 200, "{shown}");
    assert_eq!(found(&shown, 0), by_flow(&[&f.manager]));
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn only_administrators_configure_a_flow_and_only_with_their_own_people(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let project_url = project_flow(&f);
    let lead = json!({ "preset": "team_lead" });
    for url in [SPACE_FLOW, project_url.as_str()] {
        app.get(url).acting_as(&f.author).await.assert_forbidden();
        app.put(url)
            .acting_as(&f.author)
            .json(lead.clone())
            .await
            .assert_forbidden();
        app.delete(url)
            .acting_as(&f.author)
            .json(json!({}))
            .await
            .assert_forbidden();
    }

    let elsewhere = Organization::factory().create().await?;
    let foreign_group = group(&elsewhere, "theirs", &[&f.reviewer]).await?;
    let stranger = member(&elsewhere, OrgRole::Member).await?;
    let guest = member(&f.org, OrgRole::Guest).await?;
    let users = |ids: &[u64]| json!([{ "type": "users", "ids": ids }]);
    let good = step("any", 1, users(&[f.reviewer.id]));
    let mut signing = good.clone();
    signing["action"] = json!("sign");
    let refused = [
        json!({ "preset": "unknown" }),
        json!({ "preset": "custom", "steps": [] }),
        custom(vec![good.clone(); 6]),
        custom(vec![signing]),
        custom(vec![step("most", 1, users(&[f.reviewer.id]))]),
        custom(vec![step("quorum", 0, users(&[f.reviewer.id]))]),
        custom(vec![step("quorum", 2, users(&[f.reviewer.id]))]),
        custom(vec![step("any", 1, json!([]))]),
        custom(vec![step("any", 1, users(&[]))]),
        custom(vec![step("any", 1, users(&[stranger.id]))]),
        custom(vec![step("any", 1, users(&[guest.id]))]),
        custom(vec![step(
            "any",
            1,
            json!([{ "type": "groups", "ids": [foreign_group.id] }]),
        )]),
        custom(vec![step("any", 1, json!([{ "type": "roles" }]))]),
        json!({ "preset": "fixed_approvers", "steps": [good.clone(), good.clone()] }),
        json!({ "preset": "fixed_approvers", "steps": [step("any", 1, json!([{ "type": "submitter_choice" }]))] }),
    ];
    for flow in refused {
        for (admin, url) in [(&f.owner, SPACE_FLOW), (&f.manager, project_url.as_str())] {
            app.put(url)
                .acting_as(admin)
                .header("accept", "application/json")
                .json(flow.clone())
                .await
                .assert_status(422);
        }
    }
    assert_eq!(ApprovalFlow::query().count().await?, 0);

    let saved = configure(&app, &f.owner, SPACE_FLOW, json!({ "preset": "team_lead_then_admins" })).await;
    assert_eq!(saved["configured"], true);
    assert_eq!(saved["flow"]["preset"], "team_lead_then_admins");
    assert_eq!(
        saved["flow"]["steps"][0]["sources"],
        json!([{ "type": "submitter_team_lead" }])
    );
    assert_eq!(
        saved["flow"]["steps"][1]["sources"],
        json!([{ "type": "subject_admins" }])
    );
    assert_eq!(saved["flow"]["updated_by"]["id"], f.owner.id);
    let offered = saved["options"]["users"].as_array().expect("users");
    assert!(offered.iter().any(|user| user["id"] == f.reviewer.id));
    assert!(offered.iter().all(|user| user["id"] != guest.id));
    configure(&app, &f.owner, SPACE_FLOW, custom(vec![good])).await;
    assert_eq!(ApprovalFlow::query().count().await?, 1);

    // The API offers the same to a space administrator.
    let bearer = token(&f.owner).await?;
    let url = format!("/api/v1{SPACE_FLOW}");
    let shown: Value = app.get(url.as_str()).token(&bearer).await.assert_ok().json();
    assert_eq!(shown["flow"]["preset"], "custom");
    app.put(url.as_str()).token(&bearer).json(lead).await.assert_ok();
    let reset: Value = app.delete(url.as_str()).token(&bearer).await.assert_ok().json();
    assert_eq!(reset["configured"], false);
    assert_eq!(reset["flow"]["preset"], "submitter_choice");

    configure(&app, &f.manager, &project_url, json!({ "preset": "team_lead" })).await;
    let default = configure(&app, &f.manager, &project_url, json!({ "preset": "submitter_choice" })).await;
    assert_eq!(default["configured"], false);
    assert_eq!(ApprovalFlow::query().count().await?, 0);

    let audited: Vec<String> = AuditLog::query()
        .filter(AuditLog::action.is_in(["approval_flow.updated", "approval_flow.reset"]))
        .order_by(AuditLog::id.asc())
        .pluck(AuditLog::action)
        .await?;
    let (updated, reset) = ("approval_flow.updated", "approval_flow.reset");
    assert_eq!(audited, [updated, updated, updated, reset, updated, reset]);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_preview_needs_permission_to_send_the_item(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let budget = budget(&f).await?;
    let outsider = member(&f.org, OrgRole::Member).await?;
    let stranger = User::factory().create().await?;
    let none = json!({});

    assert_eq!(
        preview(&app, &f.reviewer, "budget", budget.id, none.clone()).await.0,
        403
    );
    assert_eq!(preview(&app, &outsider, "budget", budget.id, none.clone()).await.0, 404);
    assert_eq!(preview(&app, &stranger, "page", f.page, none.clone()).await.0, 404);
    assert_eq!(preview(&app, &f.author, "page", 9_999_999, none.clone()).await.0, 404);
    assert_eq!(preview(&app, &f.author, "timesheet", 1, none).await.0, 422);

    Ok(())
}

/// The administrators a step finds, next to the members for whom the permission check says yes.
async fn compare_admins(f: &Fixture, budget: &ProjectBudget) -> laravel::Result<(BTreeSet<u64>, BTreeSet<u64>)> {
    let page = Page::find_or_fail(f.page).await?;
    let project = Project::find_or_fail(f.project.id).await?;
    let everyone = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(f.org.id))
        .pluck(OrganizationMember::user_id)
        .await?;
    let (mut of_page, mut of_project) = (BTreeSet::new(), BTreeSet::new());
    for user in User::find_many(everyone).await? {
        if PagePolicy::is_space_admin(&user, &page).await? {
            of_page.insert(user.id);
        }
        if ProjectPolicy::administer(&user, &project).await? == Access::allow() {
            of_project.insert(user.id);
        }
    }
    for (entity_type, id, expected) in [("page", f.page, &of_page), ("budget", budget.id, &of_project)] {
        let subject = SubjectRef::new(entity_type, id);
        let ids = adapter_for(entity_type).expect("adapter").admin_ids(&subject).await?;
        assert_eq!(&BTreeSet::from_iter(ids), expected, "{entity_type}");
    }
    Ok((of_page, of_project))
}

#[laravel::test(app = app::testing::create)]
async fn administrators_found_are_those_the_permission_checks_accept(app: Application) -> laravel::Result<()> {
    let mut f = fixture(&app).await?;
    let budget = budget(&f).await?;
    let mut people = Vec::new();
    for _ in 0..5 {
        people.push(member(&f.org, OrgRole::Member).await?);
    }
    let [direct, in_group, by_role, by_group_role, site_admin] = &people[..] else {
        unreachable!()
    };
    let admins = member(&f.org, OrgRole::Admin).await?;
    let guest = member(&f.org, OrgRole::Guest).await?;
    let keepers = group(&f.org, "keepers", &[in_group, &guest]).await?;
    let role_group = group(&f.org, "role-group", &[by_group_role]).await?;
    let site_admins = Group::first_where(Group::organization_id.eq(f.org.id) & Group::slug.eq("site-admins")).await?;
    match site_admins {
        Some(group) => join(&group, site_admin).await?,
        None => {
            group(&f.org, "site-admins", &[site_admin]).await?;
        }
    }
    let role = create!(ProjectRole {
        organization_id: f.org.id,
        name: "Gatekeepers",
    })
    .await?;
    for (subject_type, subject_id) in [(SubjectType::User, by_role.id), (SubjectType::Group, role_group.id)] {
        create!(ProjectRoleAssignment {
            project_id: f.project.id,
            project_role_id: role.id,
            subject_type,
            subject_id,
        })
        .await?;
    }
    for (subject_type, subject_id) in [
        (SpacePermissionSubjectType::User, direct.id),
        (SpacePermissionSubjectType::Group, keepers.id),
        (SpacePermissionSubjectType::ProjectRole, role.id),
    ] {
        create!(SpacePermission {
            organization_id: f.org.id,
            space_id: f.space.id,
            subject_type,
            subject_id,
            permission: DocsPermission::AdminSpace,
        })
        .await?;
    }
    for (grantee_type, grantee_id) in [
        (GranteeType::Group, Some(keepers.id)),
        (GranteeType::ProjectRole, Some(role.id)),
        (GranteeType::ProjectLead, None),
        (GranteeType::Reporter, None),
    ] {
        create!(PermissionSchemeGrant {
            permission_scheme_id: f.scheme.id,
            permission: AdministerProjects,
            grantee_type,
            grantee_id,
        })
        .await?;
    }
    let mut project = Project::find_or_fail(f.project.id).await?;
    update!(project {
        lead_id: Some(f.second.id)
    })
    .await?;

    let (of_page, of_project) = compare_admins(&f, &budget).await?;
    let always = [f.owner.id, admins.id, site_admin.id, in_group.id];
    assert_eq!(of_page, BTreeSet::from_iter(always.into_iter().chain([direct.id])));
    assert_eq!(
        of_project,
        BTreeSet::from_iter(
            always
                .into_iter()
                .chain([f.manager.id, f.second.id, by_role.id, by_group_role.id])
        )
    );

    // Roles of a space that belongs to a project, then a project space without grants of its own.
    let project_id = f.project.id;
    PageSpace::query()
        .filter(PageSpace::project_id.eq(project_id))
        .delete()
        .await?;
    update!(f.space {
        project_id: Some(project_id)
    })
    .await?;
    let (of_page, _) = compare_admins(&f, &budget).await?;
    assert!(of_page.contains(&by_role.id) && of_page.contains(&by_group_role.id));
    SpacePermission::query()
        .filter(SpacePermission::space_id.eq(f.space.id))
        .delete()
        .await?;
    let (of_page, of_project) = compare_admins(&f, &budget).await?;
    assert!(of_page.contains(&f.manager.id) && of_page.is_subset(&of_project));
    assert!(
        !of_page.contains(&by_role.id),
        "administers the project without browsing it"
    );

    // Members of a parent project administer a project that inherits them.
    let parent = create_project(CreateProjectParams {
        organization: &f.org,
        creator: &f.owner,
        key: "PRNT",
        name: "Parent",
        description: None,
        template: ProjectTemplate::Scrum,
        lead_id: Some(f.owner.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
    })
    .await?;
    create!(ProjectRoleAssignment {
        project_id: parent.id,
        project_role_id: role.id,
        subject_type: SubjectType::User,
        subject_id: f.reviewer.id,
    })
    .await?;
    update!(project {
        parent_project_id: Some(parent.id),
        inherit_members: true,
    })
    .await?;
    let (_, of_project) = compare_admins(&f, &budget).await?;
    assert!(of_project.contains(&f.reviewer.id));

    // Everyone administers.
    create!(PermissionSchemeGrant {
        permission_scheme_id: f.scheme.id,
        permission: AdministerProjects,
        grantee_type: GranteeType::AnyLoggedIn,
        grantee_id: None,
    })
    .await?;
    let (_, of_project) = compare_admins(&f, &budget).await?;
    assert!(of_project.contains(&f.author.id) && !of_project.contains(&guest.id));

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn only_project_administrators_review_a_phase_gate(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let gate = gate(&f).await?;
    let asking = |users: &[&User]| {
        let ids: Vec<u64> = users.iter().map(|user| user.id).collect();
        json!({ "stages": [{ "name": "Gate", "reviewer_ids": ids }] })
    };

    // Someone who can edit issues sends the gate, but not to themselves or another member.
    for users in [&[&f.author][..], &[&f.reviewer][..], &[&f.manager, &f.author][..]] {
        let (status, refused) = send(&app, &f.author, "phase_gate", gate.id, asking(users)).await;
        assert_eq!(status, 422, "{refused}");
        assert!(
            error(&refused, "reviewer_ids").contains("project administrators"),
            "{refused}"
        );
    }
    assert_eq!(requests().await?, 0);
    let offered = |query: String| {
        let (app, author) = (&app, &f.author);
        async move {
            let answer = app
                .get(format!("/approvals/reviewers?{query}"))
                .acting_as(author)
                .header("accept", "application/json")
                .await;
            answer.assert_ok();
            answer.json()["users"]
                .as_array()
                .expect("users")
                .iter()
                .filter_map(|user| user["id"].as_u64())
                .collect::<BTreeSet<u64>>()
        }
    };
    let administrators = BTreeSet::from([f.manager.id, f.owner.id]);
    assert_eq!(
        offered(format!("entity_type=phase_gate&entity_id={}", gate.id)).await,
        administrators
    );

    let (status, sent) = send(&app, &f.author, "phase_gate", gate.id, asking(&[&f.manager])).await;
    assert_eq!(status, 201, "{sent}");
    let request = latest("phase_gate", gate.id).await?;
    assert_eq!(offered(format!("approval_id={}", request.id)).await, administrators);
    app.patch(format!("/approvals/{}/approvers", request.id))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "add": [f.author.id], "remove": [f.manager.id] }))
        .await
        .assert_status(422);
    assert_eq!(steps_of(&request).await?, [[chosen(&f.manager)]]);

    // An administrator who loses the role before answering no longer decides the gate.
    let role = PermissionSchemeGrant::first_where(
        PermissionSchemeGrant::permission_scheme_id.eq(f.scheme.id)
            & PermissionSchemeGrant::permission.eq(AdministerProjects)
            & PermissionSchemeGrant::grantee_id.eq(f.manager.id),
    )
    .await?
    .expect("grant");
    role.delete().await?;
    let governance = app
        .get(format!("/projects/{}/governance", f.project.id))
        .acting_as(&f.manager)
        .await;
    governance.assert_ok();
    let item = governance.assert_inertia().page().props["approvals"][0].clone();
    assert_eq!(item["can_decide"], false, "the button is not offered either");
    let url = format!("/approvals/{}/decide", request.id);
    let approve = json!({ "decision": "approved" });
    assert_eq!(post(&app, &f.manager, &url, approve.clone()).await.0, 403);
    assert_eq!(gate_status(&gate).await?, "pending");
    assert_eq!(ApprovalRequest::find_or_fail(request.id).await?.status, "pending");

    grant(&f.scheme, &f.manager, &[AdministerProjects]).await?;
    assert_eq!(post(&app, &f.manager, &url, approve).await.0, 200);
    assert_eq!(gate_status(&gate).await?, "go");

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_flow_finds_only_project_administrators_for_a_gate(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let gate = gate(&f).await?;
    let budget = budget(&f).await?;
    team(&f.org, &[(&f.author, TeamRole::Member), (&f.lead, TeamRole::Lead)]).await?;
    configure(
        &app,
        &f.manager,
        &project_flow(&f),
        custom(vec![
            step("any", 1, json!([{ "type": "submitter_team_lead" }])),
            step(
                "all",
                1,
                json!([{ "type": "users", "ids": [f.reviewer.id, f.manager.id] }]),
            ),
        ]),
    )
    .await;

    let (_, shown) = preview(&app, &f.author, "budget", budget.id, json!({})).await;
    assert_eq!(found(&shown, 0), by_flow(&[&f.lead]));
    assert_eq!(found(&shown, 1), by_flow(&[&f.reviewer, &f.manager]));

    let (_, shown) = preview(&app, &f.author, "phase_gate", gate.id, json!({})).await;
    assert_eq!(shown["needs_choice"], json!([1]), "the lead does not administer");
    assert_eq!(shown["steps"][0]["choice_reason"], "no_eligible_approver");
    assert_eq!(found(&shown, 1), by_flow(&[&f.manager]));

    for (choice, expected) in [(&f.lead, 422), (&f.author, 422), (&f.owner, 201)] {
        let body = json!({ "approver_choices": { "1": [choice.id] } });
        let (status, answer) = send(&app, &f.author, "phase_gate", gate.id, body).await;
        assert_eq!(status, expected, "{answer}");
    }
    assert_eq!(
        steps_of(&latest("phase_gate", gate.id).await?).await?,
        [[chosen(&f.owner)], [required(&f.manager)]]
    );

    Ok(())
}
