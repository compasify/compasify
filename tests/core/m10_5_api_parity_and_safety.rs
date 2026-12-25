use app::actions::issues::create::{CreateIssueParams, create_issue_with_options};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    AuditLog, AutomationRule, AutomationRuleRun, AutomationRunStatus, Issue, IssueSecurityLevel,
    IssueSecurityLevelMember, IssueSecurityScheme, IssueType, OrgRole, OrganizationMember, PersonalApiToken, Project,
    ProjectMemory, ProjectRole, ProjectRoleAssignment, SecurityMemberType, SubjectType, User,
};
use app::support::provenance::{self, ActorType};
use compasify_sched::core::{
    Duration as SchedDuration, DurationUnit, Link, Minutes, Moment, ProjectInit, ScheduleAnchor, Task, TaskUid,
    TimeBasis,
};
use laravel::db::Json as DbJson;
use laravel::http::client::Attachment;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

async fn create_api_token(user: &User, name: &str) -> laravel::Result<String> {
    let raw = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(raw.as_bytes()));
    let prefix = raw[..12].to_owned();
    create!(PersonalApiToken {
        user_id: user.id,
        name,
        token_prefix: &prefix,
        token_hash: &hash,
        scopes: DbJson(vec!["read".to_owned(), "write".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    Ok(raw)
}

async fn setup_workspace(
    app: &Application,
) -> laravel::Result<(
    User,
    User,
    User,
    app::models::Organization,
    Project,
    String,
    String,
    String,
)> {
    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let outsider = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "API Parity Org", None).await?;
    let _other_org = create_organization_with_defaults(&outsider, "Outsider Org", None).await?;

    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "API", "name": "API Parity Project", "template": "scrum" }))
        .await
        .assert_redirect();

    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("API"))
        .await?
        .expect("project created");

    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .expect("developers role");
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: devs_role.id,
        subject_type: SubjectType::User,
        subject_id: member.id,
    })
    .await?;

    let owner_token = create_api_token(&owner, "Owner Token").await?;
    let member_token = create_api_token(&member, "Member Token").await?;
    let outsider_token = create_api_token(&outsider, "Outsider Token").await?;

    Ok((
        owner,
        member,
        outsider,
        org,
        project,
        owner_token,
        member_token,
        outsider_token,
    ))
}

#[laravel::test(app = app::testing::create)]
async fn work_leases_reject_competing_claims_and_recheck_issue_access(app: Application) -> laravel::Result<()> {
    let (owner, member, _, org, mut project, owner_token, member_token, outsider) = setup_workspace(&app).await?;
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let issue: Value = app
        .post("/api/v1/issues")
        .token(&owner_token)
        .json(json!({"project_id":project.id,"issue_type_id":task.id,"summary":"Claimable"}))
        .await
        .assert_status(201)
        .json();
    let path = format!("/api/v1/issues/{}/lease", issue["key"].as_str().unwrap());
    let claim = json!({"lease_ttl":60});
    app.post(&path).json(claim.clone()).await.assert_status(401);
    app.post(&path)
        .token(&outsider)
        .json(claim.clone())
        .await
        .assert_not_found();
    app.post(&path)
        .token(&member_token)
        .json(json!({"lease_ttl":0}))
        .await
        .assert_status(422);
    let first: Value = app
        .post(&path)
        .token(&member_token)
        .header("idempotency-key", "claim")
        .json(claim.clone())
        .await
        .assert_ok()
        .json();
    assert_eq!(first["user_id"], member.id);
    app.post(&path)
        .token(&member_token)
        .header("idempotency-key", "claim")
        .json(claim.clone())
        .await
        .assert_ok()
        .assert_header("idempotency-replayed", "true");
    let other = create_api_token(&member, "Other worker").await?;
    app.post(&path)
        .token(&other)
        .header("idempotency-key", "claim")
        .json(claim.clone())
        .await
        .assert_status(409);
    app.post(&path)
        .token(&owner_token)
        .json(claim.clone())
        .await
        .assert_status(409);
    let heartbeat = json!({"lease_id":first["id"],"lease_ttl":120});
    assert!(first.get("credential_digest").is_none());
    let stored = app::models::WorkLease::find_or_fail(first["id"].as_u64().unwrap()).await?;
    assert_ne!(
        stored.credential_digest,
        hex::encode(Sha256::digest(member_token.as_bytes()))
    );
    app.patch(&path)
        .token(&other)
        .json(heartbeat.clone())
        .await
        .assert_status(409);
    app.patch(&path)
        .token(&owner_token)
        .json(heartbeat.clone())
        .await
        .assert_status(409);
    app.patch(&path)
        .token(&member_token)
        .json(heartbeat.clone())
        .await
        .assert_ok();
    app.travel(90.seconds());
    app.post(&path)
        .token(&owner_token)
        .json(claim.clone())
        .await
        .assert_status(409);
    app.travel(60.seconds());
    let next: Value = app
        .post(&path)
        .token(&member_token)
        .json(claim.clone())
        .await
        .assert_ok()
        .json();
    assert_ne!(next["id"], first["id"]);
    app.patch(&path)
        .token(&member_token)
        .json(heartbeat)
        .await
        .assert_status(409);
    app.patch(&path)
        .token(&member_token)
        .json(json!({"lease_id":next["id"], "lease_ttl":0}))
        .await
        .assert_ok();
    app.post(&path)
        .token(&owner_token)
        .json(claim.clone())
        .await
        .assert_ok();

    let scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Restricted",
        description: None
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Private",
        description: None,
        is_default: false
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: level.id,
        member_type: SecurityMemberType::User,
        member_id: Some(owner.id)
    })
    .await?;
    update!(project {
        issue_security_scheme_id: Some(scheme.id)
    })
    .await?;
    let mut restricted = Issue::find_or_fail(issue["id"].as_u64().unwrap()).await?;
    update!(restricted {
        security_level_id: Some(level.id)
    })
    .await?;
    app.post(&path)
        .token(&member_token)
        .header("idempotency-key", "claim")
        .json(claim)
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn archived_projects_refuse_human_memory_proposals_before_replay(app: Application) -> laravel::Result<()> {
    let (_, _, _, _, mut project, human, _, outsider) = setup_workspace(&app).await?;
    let path = format!("/api/v1/projects/{}/memories", project.id);
    let proposal = json!({"category":"runbook","source_ref":"ADR-7","content":"Review checklist","confidence":95});
    let original = app
        .post(&path)
        .token(&human)
        .header("idempotency-key", "before-archive")
        .json(proposal.clone())
        .await
        .assert_created()
        .json();
    update!(project {
        archived_at: Some(laravel::now())
    })
    .await?;
    for key in ["before-archive", "new-proposal"] {
        let error = app
            .post(&path)
            .token(&human)
            .header("idempotency-key", key)
            .json(proposal.clone())
            .await
            .assert_unprocessable()
            .json();
        assert!(error["errors"]["project"][0].as_str().unwrap().contains("archived"));
    }
    app.post(&path).token(&outsider).json(proposal).await.assert_not_found();
    let rows = ProjectMemory::query()
        .filter(ProjectMemory::project_id.eq(project.id))
        .get()
        .await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(original["id"], rows[0].id);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn memory_follows_permissions_and_the_current_version(app: Application) -> laravel::Result<()> {
    let (owner, member, _, _, project, owner_token, token, outsider) = setup_workspace(&app).await?;
    let path = format!("/api/v1/projects/{}/memories", project.id);
    let context = format!("/api/v1/projects/{}/context", project.id);
    let review = format!("/projects/{}/memory", project.id);
    let proposal = json!({"category":"runbook","source_ref":"ADR-7","content":"Review the release checklist.","confidence":95,"ttl_hours":1});
    let scoped = create_api_token(&owner, "Scoped worker").await?;
    let mut credential = PersonalApiToken::first_where(
        PersonalApiToken::user_id.eq(owner.id) & PersonalApiToken::name.eq("Scoped worker"),
    )
    .await?
    .unwrap();
    update!(credential {
        project_ids: Some(DbJson(vec![project.id]))
    })
    .await?;
    app.post(&path)
        .token(&scoped)
        .header("idempotency-key", "proposal")
        .json(proposal.clone())
        .await
        .assert_status(201);
    update!(credential {
        scopes: DbJson(vec!["read:projects".to_owned()])
    })
    .await?;
    app.post(&path)
        .token(&scoped)
        .header("idempotency-key", "proposal")
        .json(proposal.clone())
        .await
        .assert_status(403);
    let other_project = Project::factory().create().await?;
    update!(credential {
        project_ids: Some(DbJson(vec![other_project.id]))
    })
    .await?;
    app.get(&context).token(&scoped).await.assert_status(403);
    app.get(&context).token(&outsider).await.assert_not_found();
    app.post(&path)
        .token(&outsider)
        .json(proposal.clone())
        .await
        .assert_not_found();
    app.post(&path)
        .token(&token)
        .json(json!({"category":"unknown","content":"test","source_ref":"test","confidence":100}))
        .await
        .assert_status(422);
    let mine: Value = app
        .post(&path)
        .token(&owner_token)
        .json(proposal.clone())
        .await
        .assert_status(201)
        .json();
    app.patch(&review)
        .acting_as(&owner)
        .json(json!({"memory_id":mine["id"],"action":"approve","expected_version":1}))
        .await
        .assert_redirect();
    let entry: Value = app
        .post(&path)
        .token(&token)
        .json(proposal)
        .await
        .assert_status(201)
        .json();
    let request =
        |action: &str, version: i32| json!({"memory_id":entry["id"],"action":action,"expected_version":version});
    let published: Value = app.get(&path).token(&token).await.assert_ok().json();
    assert_eq!(published.as_array().unwrap().len(), 1);
    assert_eq!(published[0]["id"], mine["id"]);
    for (action, version) in [("edit", 1), ("reject", 1), ("delete", 1)] {
        app.patch(&review)
            .acting_as(&member)
            .json(json!({"memory_id":entry["id"],"action":action,"expected_version":version,"content":"Changed"}))
            .await
            .assert_status(403);
    }
    let entry_path = format!("{path}/{}", entry["id"]);
    app.patch(&entry_path)
        .token(&token)
        .json(json!({"content":"Changed"}))
        .await
        .assert_status(403);
    app.delete(&entry_path).token(&token).await.assert_status(403);
    app.post(format!("{entry_path}/approval"))
        .token(&token)
        .json(json!({"expected_version":1}))
        .await
        .assert_status(403);
    app.patch(&review)
        .acting_as(&member)
        .json(request("approve", 1))
        .await
        .assert_status(403);
    app.patch(&review)
        .acting_as(&owner)
        .json(request("approve", 1))
        .await
        .assert_redirect();
    app.patch(&review)
        .acting_as(&owner)
        .json(request("reject", 1))
        .await
        .assert_status(409);
    let unpinned: Value = app.get(&context).token(&token).await.assert_ok().json();
    assert_eq!(unpinned["memories"], json!([]));
    app.patch(&review)
        .acting_as(&owner)
        .json(request("pin", 2))
        .await
        .assert_redirect();
    let pack: Value = app
        .get(&context)
        .token(&token)
        .await
        .assert_ok()
        .assert_header("cache-control", "private, no-store")
        .json();
    assert_eq!(pack["memories"][0]["version"], 3);
    assert_eq!(pack["memories"][0]["id"], entry["id"]);
    assert!(pack["pages"].is_array());
    app.travel(2.hours());
    let expired: Value = app.get(&context).token(&token).await.assert_ok().json();
    assert_eq!(expired["memories"], json!([]));
    app.delete(&entry_path).token(&owner_token).await.assert_ok();
    app.delete(&entry_path).token(&owner_token).await.assert_not_found();
    app.get(&review)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("memories", 2);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn the_project_reads_every_entry_and_an_admin_can_delete_old_pins(app: Application) -> laravel::Result<()> {
    let (owner, member, outsider, _, project, _, token, _) = setup_workspace(&app).await?;
    let path = format!("/projects/{}/memory", project.id);
    let context = format!("/api/v1/projects/{}/context", project.id);
    let other = Project::factory().create().await?;
    let mut old_id = None;
    for i in 0..=101 {
        let published = i == 0 || i == 101;
        let entry = create!(ProjectMemory {
            project_id: if i == 101 { other.id } else { project.id },
            author_id: Some(member.id),
            category: "runbook",
            content: if published {
                "Release 50%_ready"
            } else {
                "Review 500Xready"
            },
            source_ref: if published { "ADR-7" } else { "private-source" },
            confidence: 90,
            version: 1,
            state: if published { "approved" } else { "pending" },
            pinned: published,
            expires_at: None,
        })
        .await?;
        if i == 0 {
            old_id = Some(entry.id);
        }
    }
    let old_id = old_id.unwrap();
    let pack: Value = app.get(&context).token(&token).await.assert_ok().json();
    assert_eq!(pack["memories"][0]["id"], old_id);
    assert_eq!(pack["memories_total"], 1);
    assert_eq!(pack["memories_truncated"], false);
    app.get(&path).acting_as(&outsider).await.assert_not_found();
    app.get(&path)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .component("Projects/Memory")
        .equals("total", 101)
        .equals("lastPage", 5)
        .has_count("memories", 25);
    app.get(format!("{path}?page=5"))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("memories", 1)
        .equals("memories.0.id", old_id);
    app.get(format!("{path}?q=private-source"))
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("canApprove", false)
        .equals("canDelete", false)
        .equals("total", 100);
    app.get(format!("{path}?q=50%25_READY"))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("total", 1)
        .equals("memories.0.id", old_id);
    app.get(format!("{path}?q=runbook&page=6"))
        .acting_as(&owner)
        .await
        .assert_redirect_to(format!("{path}?q=runbook&page=5"));
    app.patch(format!("{path}?q=runbook&page=5"))
        .acting_as(&owner)
        .json(json!({"action":"delete", "memory_id":old_id, "expected_version":1}))
        .await
        .assert_redirect_to(format!("{path}?q=runbook&page=5"));
    let pack: Value = app.get(&context).token(&token).await.assert_ok().json();
    assert_eq!(pack["memories"], json!([]));
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn context_reports_truncation_and_published_memory_pages_recover_the_rest(
    app: Application,
) -> laravel::Result<()> {
    let (owner, _, _, _, project, token, _, _) = setup_workspace(&app).await?;
    let mut first = None;
    for _ in 0..101 {
        let pin = create!(ProjectMemory {
            project_id: project.id,
            author_id: Some(owner.id),
            category: "runbook",
            content: "Pin",
            source_ref: "source",
            confidence: 90,
            version: 1,
            state: "approved",
            pinned: true,
            expires_at: None,
        })
        .await?;
        first.get_or_insert(pin.id);
    }
    let path = format!("/api/v1/projects/{}", project.id);
    let pack: Value = app
        .get(format!("{path}/context"))
        .token(&token)
        .await
        .assert_ok()
        .json();
    assert_eq!(pack["memories"].as_array().unwrap().len(), 100);
    assert_eq!(pack["memories_total"], 101);
    assert_eq!(pack["memories_truncated"], true);
    let rest: Value = app
        .get(format!("{path}/memories?page=2"))
        .token(&token)
        .await
        .assert_ok()
        .json();
    assert_eq!(rest[0]["id"], first.unwrap());
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn sponsored_agent_is_a_scoped_actor_not_a_sponsor_or_a_web_user(app: Application) -> laravel::Result<()> {
    let (owner, member, outsider, org, mut project, owner_token, _, _) = setup_workspace(&app).await?;
    let path = format!("/projects/{}/agents", project.id);
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
        .await?
        .unwrap();
    let mut form = json!({
        "name":"Release review", "project_role_id":role.id,"skills":["qa", "release", "qa"],
        "expires_in_days":30, "scopes":["*"]
    });
    app.post(&path)
        .acting_as(&owner)
        .json(form.clone())
        .await
        .assert_status(422);
    form["scopes"] = json!([
        "read:user",
        "read:projects",
        "read:issues",
        "write:issues",
        "write:projects"
    ]);
    let admin =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Administrators"))
            .await?
            .unwrap();
    let mut elevated = form.clone();
    elevated["project_role_id"] = json!(admin.id);
    app.post(&path)
        .acting_as(&owner)
        .json(elevated)
        .await
        .assert_status(422);
    app.post(&path)
        .acting_as(&member)
        .json(form.clone())
        .await
        .assert_status(403);
    app.post(&path)
        .acting_as(&outsider)
        .json(form.clone())
        .await
        .assert_not_found();
    let issued: Value = app
        .post(&path)
        .acting_as(&owner)
        .json(form.clone())
        .await
        .assert_status(201)
        .assert_header("cache-control", "private, no-store")
        .json();
    let account = &issued["agent"];
    let token = issued["plaintext_token"].as_str().unwrap();
    let actor = User::find_or_fail(account["user_id"].as_u64().unwrap()).await?;
    assert!(actor.is_agent() && actor.password.is_none() && actor.id != owner.id);
    assert_eq!(account["sponsor_id"], owner.id);
    assert_eq!(account["skills"], json!(["qa", "release"]));
    assert!(account.get("token_id").is_none());
    app.get(&path)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .component("Projects/Agents")
        .has_count("agents", 1);
    app.get(&path).acting_as(&actor).await.assert_redirect();
    let me: Value = app
        .get("/api/v1/me")
        .token(token)
        .header("x-actor-type", "human")
        .header("x-correlation-id", "agent-identity-test")
        .await
        .assert_ok()
        .assert_header("x-actor-type", "agent")
        .json();
    assert_eq!(me["user"]["id"], actor.id);
    assert_eq!(me["agent"]["id"], account["id"]);
    let log =
        AuditLog::first_where(AuditLog::correlation_id.eq("agent-identity-test") & AuditLog::actor_id.eq(actor.id))
            .await?
            .unwrap();
    assert_eq!(log.actor_type, ActorType::Agent);
    assert!(!log.diff.to_string().contains(token));
    let unauthorized = create_api_token(&actor, "Unbound personal token").await?;
    app.get("/api/v1/me")
        .token(&unauthorized)
        .header("x-actor-type", "agent")
        .header("x-correlation-id", "failed-auth")
        .await
        .assert_unauthorized()
        .assert_header("x-correlation-id", "failed-auth")
        .assert_header_missing("x-actor-type");
    assert!(
        AuditLog::first_where(AuditLog::correlation_id.eq("failed-auth"))
            .await?
            .is_none()
    );
    let other = Project::factory().create().await?;
    app.get(format!("/api/v1/projects/{}/context", other.id))
        .token(token)
        .header("x-correlation-id", "wrong-project")
        .await
        .assert_status(403);
    app.get(format!("/api/v1/projects/{}/context", project.id))
        .token(token)
        .await
        .assert_ok();
    app.patch(format!("/api/v1/projects/{}", project.id))
        .token(token)
        .header("x-correlation-id", "blocked-route")
        .header("x-actor-type", "human")
        .json(json!({"name":"Forbidden"}))
        .await
        .assert_status(403);
    for (id, bucket) in [("wrong-project", "project"), ("blocked-route", "route")] {
        let entry =
            AuditLog::first_where(AuditLog::correlation_id.eq(id) & AuditLog::action.eq("agent.request_denied"))
                .await?
                .unwrap();
        assert_eq!(entry.actor_id, Some(actor.id));
        assert_eq!(entry.actor_type, ActorType::Agent);
        assert_eq!(entry.target_id, account["id"].as_i64());
        assert_eq!(entry.diff["status"], 403);
        assert_eq!(entry.diff["sample_bucket"], bucket);
        assert!(entry.diff["route"].as_str().unwrap().contains("{project}"));
        assert!(!entry.diff.to_string().contains("Forbidden"));
        assert!(!entry.diff.to_string().contains(token));
    }
    for n in 1..=3 {
        let target = other.id + n;
        let route_id = format!("blocked-route-{n}");
        let project_id = format!("wrong-project-{n}");
        app.patch(format!("/api/v1/projects/{target}"))
            .token(token)
            .header("x-correlation-id", &route_id)
            .json(json!({"name":"Denied"}))
            .await
            .assert_status(403)
            .assert_header("x-correlation-id", &route_id);
        app.get(format!("/api/v1/projects/{target}/context"))
            .token(token)
            .header("x-correlation-id", &project_id)
            .await
            .assert_status(403)
            .assert_header("x-correlation-id", &project_id);
        for id in [route_id, project_id] {
            assert!(AuditLog::first_where(AuditLog::correlation_id.eq(&id)).await?.is_none());
        }
    }
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let issue: Value = app
        .post("/api/v1/issues")
        .token(&owner_token)
        .json(json!({"project_id":project.id,"issue_type_id":task.id,"summary":"Review","assignee_id":actor.id}))
        .await
        .assert_status(201)
        .json();
    assert_eq!(issue["assignee_id"], actor.id);
    let issue_path = format!("/api/v1/issues/{}", issue["key"].as_str().unwrap());
    // Control: the original loaded relations serialize user fields at runtime.
    let human: Value = app.get(&issue_path).token(&owner_token).await.assert_ok().json();
    assert_eq!(human["reporter"]["email"], owner.email);
    assert_eq!(human["assignee"]["email"], actor.email);
    let detail: Value = app.get(&issue_path).token(token).await.assert_ok().json();
    let search: Value = app
        .get(format!("/api/v1/issues/search?jql=project%20%3D%20{}", project.key))
        .token(token)
        .await
        .assert_ok()
        .json();
    let children = format!("{issue_path}/subtasks");
    app.post(&children)
        .token(&owner_token)
        .json(json!({"summary":"Child", "assignee_id":member.id}))
        .await
        .assert_status(201);
    let subtasks: Value = app.get(&children).token(token).await.assert_ok().json();
    let queue = "/api/v1/issues/work-queue";
    app.get(queue).token(&owner_token).await.assert_status(403);
    app.get(format!("{queue}?jql=project%20%3D%20API"))
        .token(token)
        .await
        .assert_status(422);
    let assigned: Value = app
        .get(queue)
        .token(token)
        .await
        .assert_ok()
        .assert_header("cache-control", "private, no-store")
        .json();
    assert_eq!(assigned["total"], 1);
    assert_eq!(assigned["data"][0]["id"], issue["id"]);
    for (row, assignee) in [
        (&detail, &actor),
        (&search["data"][0], &actor),
        (&subtasks[0], &member),
        (&assigned["data"][0], &actor),
    ] {
        assert_eq!(row["reporter"], json!({"id":owner.id,"name":owner.name}));
        assert_eq!(row["assignee"], json!({"id":assignee.id,"name":assignee.name}));
        assert!(!row.to_string().contains("email"));
    }
    app.patch(&issue_path)
        .token(token)
        .json(json!({"summary":"Not permitted"}))
        .await
        .assert_status(403);
    let lease_path = format!("{issue_path}/lease");
    let claim = json!({"lease_ttl":60});
    let lease: Value = app
        .post(&lease_path)
        .token(token)
        .json(claim.clone())
        .await
        .assert_ok()
        .json();
    assert_eq!(lease["user_id"], actor.id);
    let page: Value = app
        .post(format!("/api/v1/projects/{}/docs", project.id))
        .token(&owner_token)
        .json(json!({"title":"Project notes","content_text":"Requires read:docs"}))
        .await
        .assert_status(201)
        .json();
    app.get(format!("/api/v1/docs/{}", page["id"]))
        .token(token)
        .await
        .assert_status(403);
    let memory: Value = app
        .post(format!("/api/v1/projects/{}/memories", project.id))
        .token(token)
        .header("x-correlation-id", token)
        .json(json!({"category":"runbook","content":"Unpublished draft","source_ref":"ADR-1","confidence":80}))
        .await
        .assert_status(201)
        .json();
    for (action, target) in [("lease.claimed", &lease), ("memory.proposed", &memory)] {
        let event = AuditLog::first_where(AuditLog::action.eq(action) & AuditLog::actor_id.eq(actor.id))
            .await?
            .unwrap();
        assert_eq!(event.actor_type, ActorType::Agent);
        assert_eq!(event.target_id, target["id"].as_i64());
        assert_ne!(event.correlation_id.as_deref(), Some(token));
        assert!(!event.diff.to_string().contains("Unpublished draft"));
    }
    let scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Private",
        description: None
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Sponsor only",
        description: None,
        is_default: false
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: level.id,
        member_type: SecurityMemberType::User,
        member_id: Some(owner.id)
    })
    .await?;
    update!(project {
        issue_security_scheme_id: Some(scheme.id)
    })
    .await?;
    let mut restricted = Issue::find_or_fail(issue["id"].as_u64().unwrap()).await?;
    update!(restricted {
        security_level_id: Some(level.id)
    })
    .await?;
    app.get(&issue_path)
        .token(token)
        .header("x-correlation-id", "private-issue")
        .await
        .assert_not_found();
    let denied = AuditLog::first_where(
        AuditLog::correlation_id.eq("private-issue") & AuditLog::action.eq("agent.request_denied"),
    )
    .await?
    .unwrap();
    assert_eq!(denied.diff["status"], 404);
    assert!(!denied.diff.to_string().contains(issue["key"].as_str().unwrap()));
    let hidden: Value = app.get(queue).token(token).await.assert_ok().json();
    assert_eq!(hidden["total"], 0);
    assert_eq!(hidden["data"], json!([]));
    app.post(&lease_path).token(token).json(claim).await.assert_not_found();
    let target = format!("{path}/{}", account["id"]);
    app.delete(&target)
        .acting_as(&member)
        .json(json!({}))
        .await
        .assert_status(403);
    app.delete(&target)
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_status(204);
    app.get("/api/v1/me")
        .token(token)
        .header("x-correlation-id", "revoked-credential")
        .await
        .assert_unauthorized();
    assert!(
        AuditLog::first_where(AuditLog::correlation_id.eq("revoked-credential"))
            .await?
            .is_none()
    );
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn agent_event_delivery_survives_retries_and_rechecks_security(app: Application) -> laravel::Result<()> {
    use app::models::{AgentDelivery, IssueActivity};
    let (owner, member, _, org, mut project, human, _, _) = setup_workspace(&app).await?;
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
        .await?
        .unwrap();
    let mut agents = Vec::new();
    for (name, scopes) in [
        ("Consumer", vec!["read:issues", "work:events"]),
        ("Peer", vec!["read:issues", "work:events"]),
        ("Reader", vec!["read:issues"]),
        ("No issue access", vec!["work:events"]),
    ] {
        let result: Value = app
            .post(format!("/projects/{}/agents", project.id))
            .acting_as(&owner)
            .json(json!({"name":name,"project_role_id":role.id,"expires_in_days":30,"scopes":scopes}))
            .await
            .assert_created()
            .json();
        agents.push(result);
    }
    let token = agents[0]["plaintext_token"].as_str().unwrap();
    let peer = agents[1]["plaintext_token"].as_str().unwrap();
    let actor = agents[0]["agent"]["user_id"].as_u64().unwrap();
    let subscriptions = "/api/v1/agent-events/subscriptions";
    let ready = "/api/v1/agent-events/ready";
    let claim = "/api/v1/agent-events/claim";
    let settle = "/api/v1/agent-events/settle";
    for denied in [
        human.as_str(),
        agents[2]["plaintext_token"].as_str().unwrap(),
        agents[3]["plaintext_token"].as_str().unwrap(),
    ] {
        app.get(ready).token(denied).await.assert_status(403);
    }
    app.post(subscriptions)
        .token(token)
        .json(json!({"event_kind":"*","enabled":true}))
        .await
        .assert_unprocessable();
    for kind in ["issue.assigned", "issue.assigned", "issue.transitioned"] {
        app.post(subscriptions)
            .token(token)
            .json(json!({"event_kind":kind,"enabled":true}))
            .await
            .assert_ok();
    }
    let active: Value = app.get(subscriptions).token(token).await.assert_ok().json();
    assert_eq!(active["subscriptions"], json!(["issue.assigned", "issue.transitioned"]));
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let created: Value = app
        .post("/api/v1/issues")
        .token(&human)
        .json(json!({"project_id":project.id,"issue_type_id":task.id,"summary":"No snapshot","assignee_id":actor}))
        .await
        .assert_created()
        .json();
    let issue_id = created["id"].as_u64().unwrap();
    let path = format!("/api/v1/issues/{}", created["key"].as_str().unwrap());
    let source =
        IssueActivity::first_where(IssueActivity::issue_id.eq(issue_id) & IssueActivity::field_name.eq("assignee_id"))
            .await?
            .unwrap();
    assert_eq!(
        AgentDelivery::query()
            .filter(AgentDelivery::issue_activity_id.eq(source.id))
            .count()
            .await?,
        1
    );
    AgentDelivery::enqueue(&source).await?;
    let page: Value = app
        .get(ready)
        .token(token)
        .await
        .assert_ok()
        .assert_header("cache-control", "private, no-store")
        .json();
    assert_eq!(page["data"].as_array().unwrap().len(), 1);
    let item = &page["data"][0];
    assert_eq!(item["event_kind"], "issue.assigned");
    assert_eq!(item["issue_key"], created["key"]);
    assert!(!page.to_string().contains("No snapshot"));
    let id = &item["delivery_id"];
    let first = json!({"delivery_id":id,"attempts":0});
    let empty: Value = app.get(ready).token(peer).await.assert_ok().json();
    assert_eq!(empty["data"], json!([]));
    app.post(claim).token(peer).json(first.clone()).await.assert_not_found();
    let receipt: Value = app
        .post(claim)
        .token(token)
        .header("idempotency-key", "same-key")
        .json(first.clone())
        .await
        .assert_ok()
        .json();
    app.post(claim)
        .token(token)
        .header("idempotency-key", "same-key")
        .json(first.clone())
        .await
        .assert_status(409);
    let stale = json!({"delivery_id":id,"receipt":receipt["receipt"],"outcome":"ack"});
    app.post(settle)
        .token(peer)
        .json(stale.clone())
        .await
        .assert_not_found();
    app.travel(3.minutes());
    app.post(settle)
        .token(token)
        .json(stale.clone())
        .await
        .assert_status(409);
    app.post(claim).token(token).json(first).await.assert_status(409);
    let second: Value = app
        .post(claim)
        .token(token)
        .json(json!({"delivery_id":id,"attempts":1}))
        .await
        .assert_ok()
        .json();
    app.post(settle).token(token).json(stale).await.assert_status(409);
    app.post(settle)
        .token(token)
        .json(json!({"delivery_id":id,"receipt":second["receipt"],"outcome":"retry"}))
        .await
        .assert_ok();
    let retry = json!({"delivery_id":id,"attempts":2});
    app.post(claim)
        .token(token)
        .json(retry.clone())
        .await
        .assert_status(409);
    app.travel(1.minute());
    let third: Value = app.post(claim).token(token).json(retry).await.assert_ok().json();
    let ack = json!({"delivery_id":id,"receipt":third["receipt"],"outcome":"ack"});
    for _ in 0..2 {
        app.post(settle).token(token).json(ack.clone()).await.assert_ok();
    }
    AgentDelivery::enqueue(&source).await?;
    let empty: Value = app.get(ready).token(token).await.assert_ok().json();
    assert_eq!(empty["data"], json!([]));
    let logs = AuditLog::query()
        .filter(AuditLog::action.eq("agent.delivery_acked"))
        .get()
        .await?;
    assert_eq!(logs.len(), 1);
    assert!(!logs[0].diff.to_string().contains("jcr_"));
    app.travel(144.hours());
    assert_eq!(AgentDelivery::prune_batch().await?, 0);
    app.post(settle).token(token).json(ack.clone()).await.assert_ok();
    app.travel(48.hours());
    assert_eq!(AgentDelivery::prune_batch().await?, 1);
    app.post(settle).token(token).json(ack).await.assert_not_found();
    AgentDelivery::enqueue(&source).await?;
    assert_eq!(
        AgentDelivery::query()
            .filter(AgentDelivery::issue_activity_id.eq(source.id))
            .count()
            .await?,
        0
    );

    let transitions = format!("{path}/transitions");
    let options: Value = app.get(&transitions).token(&human).await.assert_ok().json();
    let target = options["transitions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["to_status_id"] != created["status_id"])
        .unwrap();
    app.post(&transitions)
        .token(&human)
        .json(json!({"to_status_id":target["to_status_id"]}))
        .await
        .assert_ok();
    let page: Value = app.get(ready).token(token).await.assert_ok().json();
    assert_eq!(page["data"][0]["event_kind"], "issue.transitioned");
    let transition_id = &page["data"][0]["delivery_id"];
    let request = json!({"delivery_id":transition_id,"attempts":0});
    let current: Value = app
        .post(claim)
        .token(token)
        .json(request.clone())
        .await
        .assert_ok()
        .json();
    let settle_transition = json!({"delivery_id":transition_id,"receipt":current["receipt"],"outcome":"ack"});
    for assignee in [member.id, actor] {
        app.patch(&path)
            .token(&human)
            .json(json!({"assignee_id":assignee}))
            .await
            .assert_ok();
        app.post(settle)
            .token(token)
            .json(settle_transition.clone())
            .await
            .assert_not_found();
    }
    let page: Value = app.get(ready).token(token).await.assert_ok().json();
    assert_eq!(page["data"].as_array().unwrap().len(), 1);
    let new_id = &page["data"][0]["delivery_id"];
    assert_ne!(new_id, id);
    // Superseded, but its worker is still inside the 120-second claim.
    assert_eq!(AgentDelivery::prune_batch().await?, 0);
    app.travel(3.minutes());
    assert_eq!(AgentDelivery::prune_batch().await?, 1);
    assert!(AgentDelivery::find(transition_id.as_u64().unwrap()).await?.is_none());
    let scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Restricted",
        description: None
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Hidden",
        description: None,
        is_default: false
    })
    .await?;
    update!(project {
        issue_security_scheme_id: Some(scheme.id)
    })
    .await?;
    let mut issue = Issue::find_or_fail(issue_id).await?;
    update!(issue {
        security_level_id: Some(level.id)
    })
    .await?;
    let empty: Value = app.get(ready).token(token).await.assert_ok().json();
    assert_eq!(empty["data"], json!([]));
    app.post(claim)
        .token(token)
        .json(json!({"delivery_id":new_id,"attempts":0}))
        .await
        .assert_not_found();
    app.travel(192.hours());
    assert_eq!(AgentDelivery::prune_batch().await?, 0);
    update!(issue {
        security_level_id: None
    })
    .await?;
    let restored: Value = app.get(ready).token(token).await.assert_ok().json();
    assert_eq!(restored["data"][0]["delivery_id"], *new_id);
    app.post(subscriptions)
        .token(token)
        .json(json!({"event_kind":"issue.assigned","enabled":false}))
        .await
        .assert_ok();
    assert!(AgentDelivery::find(new_id.as_u64().unwrap()).await?.is_none());
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn edit_and_create_grants_do_not_authorize_status_remapping(app: Application) -> laravel::Result<()> {
    use app::models::{GranteeType, PermissionScheme, PermissionSchemeGrant, ProjectPermission, Status};
    let (owner, editor, _, org, mut project, human, editor_token, _) = setup_workspace(&app).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"NEXT","name":"Next","template":"scrum"}))
        .await
        .assert_redirect();
    let mut dest = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("NEXT"))
        .await?
        .unwrap();
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
        .await?
        .unwrap();
    create!(ProjectRoleAssignment {
        project_id: dest.id,
        project_role_id: role.id,
        subject_type: SubjectType::User,
        subject_id: editor.id
    })
    .await?;
    let scheme = create!(PermissionScheme {
        organization_id: org.id,
        name: "No transitions",
        is_default: false
    })
    .await?;
    for permission in [
        ProjectPermission::BrowseProjects,
        ProjectPermission::EditIssues,
        ProjectPermission::CreateIssues,
    ] {
        create!(PermissionSchemeGrant {
            permission_scheme_id: scheme.id,
            permission,
            grantee_type: GranteeType::ProjectRole,
            grantee_id: Some(role.id)
        })
        .await?;
    }
    update!(project {
        permission_scheme_id: scheme.id
    })
    .await?;
    update!(dest {
        permission_scheme_id: scheme.id
    })
    .await?;
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let bug = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("bug"))
        .await?
        .unwrap();
    let done = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("done"))
        .await?
        .unwrap();
    let row: Value = app
        .post("/api/v1/issues")
        .token(&human)
        .json(json!({"project_id":project.id,"issue_type_id":task.id,"summary":"Check permissions"}))
        .await
        .assert_created()
        .json();
    let id = row["id"].as_u64().unwrap();
    app.patch(format!("/api/v1/issues/{}", row["key"].as_str().unwrap()))
        .token(&editor_token)
        .json(json!({"issue_type_id":bug.id,"status_id":done.id}))
        .await
        .assert_status(403);
    let result:Value = app.post("/issues/bulk").acting_as(&editor).json(json!({"operation":"move","issue_ids":[id],"move":{"target_project_id":dest.id,"status_mapping":{(row["status_id"].to_string()):done.id}}})).await.assert_ok().json();
    assert_eq!(result["failed"][0]["issue_id"], id);
    assert_eq!(Issue::find_or_fail(id).await?.project_id, project.id);
    app.post(format!("/issues/{id}/move"))
        .acting_as(&editor)
        .json(json!({"target_project_id":dest.id}))
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn moves_preserve_restrictions_and_apply_destination_defaults(app: Application) -> laravel::Result<()> {
    let (owner, other, _, org, mut project, human, _, _) = setup_workspace(&app).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"SAFE","name":"Safe","template":"scrum"}))
        .await
        .assert_redirect();
    let mut dest = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("SAFE"))
        .await?
        .unwrap();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let mut ids = vec![];
    for i in 0..5 {
        let row: Value = app
            .post("/api/v1/issues")
            .token(&human)
            .json(json!({"project_id":project.id,"issue_type_id":task.id,"summary":format!("Security {i}")}))
            .await
            .assert_created()
            .json();
        ids.push(row["id"].as_u64().unwrap());
    }
    let scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Shared"
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Private",
        is_default: false
    })
    .await?;
    let default = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Default",
        is_default: true
    })
    .await?;
    for lid in [level.id, default.id] {
        create!(IssueSecurityLevelMember {
            issue_security_level_id: lid,
            member_type: SecurityMemberType::User,
            member_id: Some(owner.id)
        })
        .await?;
    }
    update!(project {
        issue_security_scheme_id: Some(scheme.id)
    })
    .await?;
    for &id in &ids[..3] {
        let mut row = Issue::find_or_fail(id).await?;
        update!(row {
            security_level_id: Some(level.id)
        })
        .await?;
    }
    let target = json!({"target_project_id":dest.id});
    let bulk = |items: Vec<u64>| json!({"operation":"move","issue_ids":items,"move":target});
    let single = |id: u64| format!("/issues/{id}/move");
    for scheme_id in [
        None,
        Some(
            create!(IssueSecurityScheme {
                organization_id: org.id,
                name: "Different"
            })
            .await?
            .id,
        ),
    ] {
        update!(dest {
            issue_security_scheme_id: scheme_id
        })
        .await?;
        app.post(single(ids[0]))
            .acting_as(&owner)
            .json(target.clone())
            .await
            .assert_unprocessable();
        let result: Value = app
            .post("/issues/bulk")
            .acting_as(&owner)
            .json(bulk(vec![ids[1]]))
            .await
            .assert_ok()
            .json();
        assert_eq!(result["failed"][0]["issue_id"], ids[1]);
        assert_eq!(Project::find_or_fail(dest.id).await?.issue_counter, 0);
        for &id in &ids[..2] {
            let row = Issue::find_or_fail(id).await?;
            assert_eq!((row.project_id, row.security_level_id), (project.id, Some(level.id)));
        }
    }
    update!(dest {
        issue_security_scheme_id: Some(scheme.id)
    })
    .await?;
    for id in [ids[0], ids[3]] {
        app.post(single(id))
            .acting_as(&owner)
            .json(target.clone())
            .await
            .assert_ok();
    }
    let result: Value = app
        .post("/issues/bulk")
        .acting_as(&owner)
        .json(bulk(vec![ids[1], ids[4]]))
        .await
        .assert_ok()
        .json();
    assert_eq!(result["failed"], json!([]));
    for (i, lid) in [(0, level.id), (1, level.id), (3, default.id), (4, default.id)] {
        let row = Issue::find_or_fail(ids[i]).await?;
        assert_eq!((row.project_id, row.security_level_id), (dest.id, Some(lid)));
        assert!(!app::services::issue_security::IssueSecurityService::can_view(&other, &row).await?);
    }
    create!(IssueSecurityLevelMember {
        issue_security_level_id: level.id,
        member_type: SecurityMemberType::ProjectLead,
        member_id: None::<u64>
    })
    .await?;
    app.post(single(ids[2]))
        .acting_as(&owner)
        .json(target)
        .await
        .assert_unprocessable();
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn type_swaps_and_moves_validate_the_final_workflow_before_writing(app: Application) -> laravel::Result<()> {
    use app::models::{IssueKeyRedirect, Status, Workflow};
    let (owner, _, _, org, project, human, _, _) = setup_workspace(&app).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"GATE","name":"Destination","template":"scrum"}))
        .await
        .assert_redirect();
    let dest = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("GATE"))
        .await?
        .unwrap();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let bug = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("bug"))
        .await?
        .unwrap();
    let todo = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("to-do"))
        .await?
        .unwrap();
    let done = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("done"))
        .await?
        .unwrap();
    let progress = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("in-progress"))
        .await?
        .unwrap();
    let default = Workflow::first_where(Workflow::organization_id.eq(org.id) & Workflow::is_default.eq(true))
        .await?
        .unwrap();
    use app::models::{StatusCategory, WorkflowTransition};
    let review = create!(Status {
        organization_id: org.id,
        name: "Review",
        slug: "release-review",
        category: StatusCategory::InProgress,
        is_system: false
    })
    .await?;
    let strict: Value = app
        .post("/organizations/workflows")
        .acting_as(&owner)
        .json(json!({
            "name":"Task release","statuses":[{"status_id":todo.id,"is_initial":true},{"status_id":review.id},{"status_id":done.id}],
            "transitions":[{"name":"Verify","from_status_id":todo.id,"to_status_id":review.id,
                "validators":[{"type":"handoff","version":1,"outputs":["spec"]}]},
                {"name":"Release","from_status_id":review.id,"to_status_id":done.id},
                {"name":"Revisit","from_status_id":done.id,"to_status_id":review.id}]
        }))
        .await
        .assert_created()
        .json();
    let scheme:Value = app.post("/organizations/workflow-schemes").acting_as(&owner).json(json!({
        "name":"Release checks","entries":[{"issue_type_id":null,"workflow_id":default.id},{"issue_type_id":task.id,"workflow_id":strict["id"]}]
    })).await.assert_created().json();
    let destination_scheme: Value = app
        .post("/organizations/workflow-schemes")
        .acting_as(&owner)
        .json(json!({
            "name":"All releases","entries":[{"issue_type_id":null,"workflow_id":strict["id"]}]
        }))
        .await
        .assert_created()
        .json();
    for (pid, scheme) in [(project.id, scheme), (dest.id, destination_scheme)] {
        app.patch(format!("/projects/{pid}/settings"))
            .acting_as(&owner)
            .json(json!({"workflow_scheme_id":scheme["id"]}))
            .await
            .assert_redirect();
    }
    let create = |kind: u64| json!({"project_id":project.id,"issue_type_id":kind,"summary":"Release"});
    let mut direct = create(task.id);
    direct["status_id"] = json!(done.id);
    app.post("/api/v1/issues")
        .token(&human)
        .json(direct.clone())
        .await
        .assert_unprocessable();
    let row: Value = app
        .post("/api/v1/issues")
        .token(&human)
        .json(create(bug.id))
        .await
        .assert_created()
        .json();
    let id = row["id"].as_u64().unwrap();
    let api = format!("/api/v1/issues/{}", row["key"].as_str().unwrap());
    let web = format!("/issues/{id}");
    let combined = json!({"issue_type_id":task.id,"status_id":done.id,"summary":"Should roll back"});
    app.patch(&api)
        .token(&human)
        .json(combined.clone())
        .await
        .assert_unprocessable();
    app.patch(&web)
        .acting_as(&owner)
        .json(combined)
        .await
        .assert_unprocessable();
    let unchanged = Issue::find_or_fail(id).await?;
    assert_eq!((unchanged.issue_type_id, unchanged.status_id), (bug.id, todo.id));
    assert_eq!(unchanged.summary, "Release");
    app.patch(&api)
        .token(&human)
        .json(json!({"status_id":done.id}))
        .await
        .assert_ok();
    app.patch(&api)
        .token(&human)
        .json(json!({"issue_type_id":task.id}))
        .await
        .assert_unprocessable();
    app.patch(&web)
        .acting_as(&owner)
        .json(json!({"issue_type_id":task.id,"status_id":done.id}))
        .await
        .assert_unprocessable();
    let single = format!("{web}/move");
    app.post(&single)
        .acting_as(&owner)
        .json(json!({"target_project_id":dest.id}))
        .await
        .assert_unprocessable();
    let unmapped: Value = app
        .post("/issues/bulk")
        .acting_as(&owner)
        .json(json!({"operation":"move","issue_ids":[id],"move":{"target_project_id":dest.id}}))
        .await
        .assert_ok()
        .json();
    assert_eq!(unmapped["failed"][0]["issue_id"], id);
    let target = json!({"target_project_id":dest.id,"issue_type_id":task.id});
    app.post(&single)
        .acting_as(&owner)
        .json(target.clone())
        .await
        .assert_unprocessable();
    let bulk = |map: Value| json!({"operation":"move","issue_ids":[id],"move":{"target_project_id":dest.id,"target_issue_type_id":task.id,"status_mapping":map}});
    for map in [json!({}), json!({(done.id.to_string()):done.id})] {
        let result: Value = app
            .post("/issues/bulk")
            .acting_as(&owner)
            .json(bulk(map))
            .await
            .assert_ok()
            .json();
        assert_eq!(result["failed"][0]["issue_id"], id);
        assert_eq!(result["succeeded_ids"], json!([]));
    }
    let current = Issue::find_or_fail(id).await?;
    assert_eq!(
        (current.project_id, current.issue_type_id, current.status_id),
        (project.id, bug.id, done.id)
    );
    assert_eq!(Project::find_or_fail(dest.id).await?.issue_counter, dest.issue_counter);
    assert!(
        !IssueKeyRedirect::query()
            .filter(IssueKeyRedirect::issue_id.eq(id))
            .exists()
            .await?
    );
    // In Progress is not even a node in the destination workflow.
    app.patch(&api)
        .token(&human)
        .json(json!({"status_id":progress.id}))
        .await
        .assert_ok();
    app.patch(&api)
        .token(&human)
        .json(json!({"issue_type_id":task.id}))
        .await
        .assert_unprocessable();
    app.post(&single)
        .acting_as(&owner)
        .json(target.clone())
        .await
        .assert_unprocessable();
    // Ordinary moves into an ungated initial status remain supported.
    app.patch(&api)
        .token(&human)
        .json(json!({"status_id":todo.id}))
        .await
        .assert_ok();
    app.patch(&api)
        .token(&human)
        .json(json!({"issue_type_id":task.id}))
        .await
        .assert_ok();
    app.patch(&api)
        .token(&human)
        .json(json!({"issue_type_id":bug.id}))
        .await
        .assert_ok();
    app.patch(&api)
        .token(&human)
        .json(json!({"status_id":progress.id}))
        .await
        .assert_ok();
    app.patch(&api)
        .token(&human)
        .json(json!({"issue_type_id":task.id,"status_id":todo.id}))
        .await
        .assert_ok();
    app.post(&single).acting_as(&owner).json(target).await.assert_ok();
    assert_eq!(Issue::find_or_fail(id).await?.project_id, dest.id);
    let mut back = bulk(json!({}));
    back["move"]["target_project_id"] = json!(project.id);
    let result: Value = app
        .post("/issues/bulk")
        .acting_as(&owner)
        .json(back)
        .await
        .assert_ok()
        .json();
    assert_eq!(result["succeeded_ids"], json!([id]));
    // The unreachable cycle cannot prove entry. A global route to Review
    // unlocks the path to Done only when it has no conditions.
    let mut alternate = create!(WorkflowTransition {
        workflow_id: strict["id"].as_u64().unwrap(),
        name: "Alternate",
        from_status_id: None::<u64>,
        to_status_id: review.id,
        conditions: json!([{"type":"assignee"}])
    })
    .await?;
    app.post("/api/v1/issues")
        .token(&human)
        .json(direct.clone())
        .await
        .assert_unprocessable();
    update!(alternate { conditions: json!([]) }).await?;
    let allowed: Value = app
        .post("/api/v1/issues")
        .token(&human)
        .json(direct)
        .await
        .assert_created()
        .json();
    assert_eq!(allowed["status_id"], done.id);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn board_columns_and_bulk_move_cannot_skip_workflow_requirements(app: Application) -> laravel::Result<()> {
    use app::models::{Status, StatusCategory, WorkflowTransition};
    use app::services::workflow_engine::{TransitionInput, WorkflowEngine};
    let (owner, _, _, org, project, human, _, _) = setup_workspace(&app).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"DEST","name":"Destination","template":"scrum"}))
        .await
        .assert_redirect();
    let dest = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("DEST"))
        .await?
        .unwrap();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let created: Value = app
        .post("/api/v1/issues")
        .token(&human)
        .json(json!({"project_id":project.id,"issue_type_id":task.id,"summary":"Release"}))
        .await
        .assert_created()
        .json();
    let issue = Issue::find_or_fail(created["id"].as_u64().unwrap()).await?;
    let workflow = WorkflowEngine::resolve_workflow(&dest, task.id).await?.unwrap();
    let gated = create!(Status {
        organization_id: org.id,
        name: "Quality Gate",
        slug: "quality-gate",
        category: StatusCategory::InProgress,
        is_system: false
    })
    .await?;
    let mut edge = create!(WorkflowTransition {
        workflow_id: workflow.id,
        from_status_id: Some(issue.status_id),
        to_status_id: gated.id,
        name: "Verify",
        validators: json!([{"type":"handoff","version":1,"outputs":["spec"]}])
    })
    .await?;
    app.post(format!("/projects/{}/board/columns", dest.id))
        .acting_as(&owner)
        .json(json!({"name":"Quality Gate"}))
        .await
        .assert_created();
    let incoming = WorkflowTransition::query()
        .filter(WorkflowTransition::workflow_id.eq(workflow.id) & WorkflowTransition::to_status_id.eq(gated.id))
        .get()
        .await?;
    assert_eq!(incoming.len(), 1);
    assert_eq!(incoming[0].id, edge.id);
    let mapping = |next: u64| json!({"operation":"move","issue_ids":[issue.id],"move":{"target_project_id":dest.id,"target_issue_type_id":task.id,"status_mapping":{(issue.status_id.to_string()):next}}});
    for validators in [
        edge.validators.clone(),
        json!([{"type":"required_comment"}]),
        json!([{"type":"required_fields","fields":["resolution_id"]}]),
    ] {
        update!(edge {
            validators: validators.clone()
        })
        .await?;
        let result: Value = app
            .post("/issues/bulk")
            .acting_as(&owner)
            .json(mapping(gated.id))
            .await
            .assert_ok()
            .json();
        assert_eq!(result["succeeded_ids"], json!([]));
        assert_eq!(result["failed"][0]["issue_id"], issue.id);
        let unchanged = Issue::find_or_fail(issue.id).await?;
        assert_eq!(unchanged.project_id, project.id);
        assert_eq!(unchanged.status_id, issue.status_id);
        assert_eq!(unchanged.key, issue.key);
        assert_eq!(Project::find_or_fail(dest.id).await?.issue_counter, dest.issue_counter);
    }
    let done = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("done"))
        .await?
        .unwrap();
    let result: Value = app
        .post("/issues/bulk")
        .acting_as(&owner)
        .json(mapping(done.id))
        .await
        .assert_ok()
        .json();
    assert_eq!(result["succeeded_ids"], json!([issue.id]));
    let moved = Issue::find_or_fail(issue.id).await?;
    assert_eq!(moved.project_id, dest.id);
    assert_eq!(moved.status_id, done.id);
    // A pre-move snapshot must not select an edge from the previous workflow.
    assert!(
        WorkflowEngine::execute_transition(
            issue.clone(),
            &owner,
            TransitionInput {
                to_status_id: Some(issue.status_id),
                ..Default::default()
            },
            0
        )
        .await
        .is_err()
    );
    assert_eq!(Issue::find_or_fail(issue.id).await?.status_id, done.id);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn handoff_contract_requires_distinct_live_issue_attachments(app: Application) -> laravel::Result<()> {
    use app::models::{IssueActivity, WorkflowTransition};
    let (owner, _, _, org, project, human, _, _) = setup_workspace(&app).await?;
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let mut issues = Vec::new();
    for title in ["Release", "Unrelated"] {
        let issue: Value = app
            .post("/api/v1/issues")
            .token(&human)
            .json(json!({"project_id":project.id,"issue_type_id":task.id,"summary":title}))
            .await
            .assert_created()
            .json();
        issues.push(issue);
    }
    let iid = issues[0]["id"].as_u64().unwrap();
    let path = format!("/api/v1/issues/{}", issues[0]["key"].as_str().unwrap());
    let transitions = format!("{path}/transitions");
    let available: Value = app.get(&transitions).token(&human).await.assert_ok().json();
    let target = available["transitions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["allowed"] == true && t["requires_screen"] == false && t["to_status_id"] != issues[0]["status_id"])
        .unwrap();
    let mut transition = WorkflowTransition::find_or_fail(target["id"].as_u64().unwrap()).await?;
    for bad in [json!([]), json!(["spec", "spec"]), json!(["url"])] {
        app.post("/organizations/workflows").acting_as(&owner).json(json!({"name":"Bad contract","transitions":[{
            "to_status_id":transition.to_status_id,"name":"Review","validators":[{"type":"handoff","version":1,"outputs":bad}]
        }]})).await.assert_unprocessable();
    }
    let rule = json!({"type":"handoff","version":1,"outputs":["spec","test_report"]});
    for malformed in [
        json!({"rules":[rule]}),
        json!(["handoff"]),
        json!([{"type":"handof"}]),
        json!([{"type":"required_fields","fields":"spec"}]),
        json!([rule, rule]),
    ] {
        app.patch(format!("/organizations/workflows/{}",transition.workflow_id)).acting_as(&owner)
            .json(json!({"transitions":[{"to_status_id":transition.to_status_id,"name":"Review","validators":malformed}]})).await.assert_unprocessable();
    }
    update!(transition {
        validators: json!([rule])
    })
    .await?;
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
        .await?
        .unwrap();
    let agent:Value = app.post(format!("/projects/{}/agents",project.id)).acting_as(&owner)
        .json(json!({"name":"Reviewer","project_role_id":role.id,"expires_in_days":1,"scopes":["read:issues","write:issues"]})).await.assert_created().json();
    let token = agent["plaintext_token"].as_str().unwrap();
    let view: Value = app.get(&transitions).token(token).await.assert_ok().json();
    let metadata = view["transitions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == transition.id)
        .unwrap();
    assert_eq!(
        metadata["handoff"],
        json!({"version":1,"outputs":["spec","test_report"]})
    );
    assert_eq!(metadata["requires_screen"], true);
    let mut files = Vec::new();
    for (index, name) in [(0, "spec.txt"), (0, "test.txt"), (0, "deleted.txt"), (1, "other.txt")] {
        let upload: Value = app
            .post(format!(
                "/api/v1/issues/{}/attachments",
                issues[index]["key"].as_str().unwrap()
            ))
            .token(&human)
            .attach("file", Attachment::from_data(name.as_bytes(), name))
            .await
            .assert_created()
            .json();
        files.push(upload["id"].as_u64().unwrap());
    }
    app.delete(format!("{path}/attachments/{}", files[2]))
        .token(&human)
        .await
        .assert_ok();
    let payload = |evidence: Value| json!({"transition_id":transition.id,"fields":{"handoff":evidence}});
    for invalid in [
        Value::Null,
        json!({"spec":files[0]}),
        json!({"spec":files[0],"test_report":files[0]}),
        json!({"spec":files[0],"test_report":files[2]}),
        json!({"spec":files[0],"test_report":files[3]}),
        json!({"spec":files[0],"test_report":"https://example.invalid"}),
    ] {
        app.post(&transitions)
            .token(&human)
            .json(payload(invalid))
            .await
            .assert_unprocessable();
    }
    assert_eq!(
        Issue::find_or_fail(iid).await?.status_id,
        issues[0]["status_id"].as_u64().unwrap()
    );
    let evidence = json!({"spec":files[0],"test_report":files[1]});
    app.post(&transitions)
        .token(token)
        .json(payload(evidence.clone()))
        .await
        .assert_status(403);
    app.post(&transitions)
        .token(&human)
        .json(payload(evidence.clone()))
        .await
        .assert_ok();
    assert_eq!(Issue::find_or_fail(iid).await?.status_id, transition.to_status_id);
    let history = IssueActivity::query()
        .filter(IssueActivity::issue_id.eq(iid) & IssueActivity::field_name.eq("handoff"))
        .get()
        .await?;
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].actor_id, Some(owner.id));
    assert_eq!(history[0].new_value.as_ref().unwrap()["attachments"], evidence);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn delivery_sweep_bounds_each_pass_and_skips_retained_prefix(app: Application) -> laravel::Result<()> {
    use app::models::{AgentDelivery, AgentSubscription};
    use laravel::db;
    let (owner, _, _, org, project, human, _, _) = setup_workspace(&app).await?;
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
        .await?
        .unwrap();
    let issued:Value = app.post(format!("/projects/{}/agents",project.id)).acting_as(&owner)
        .json(json!({"name":"Sweep","project_role_id":role.id,"expires_in_days":30,"scopes":["read:issues","work:events"]})).await.assert_created().json();
    let token = issued["plaintext_token"].as_str().unwrap();
    app.post("/api/v1/agent-events/subscriptions")
        .token(token)
        .json(json!({"event_kind":"issue.transitioned","enabled":true}))
        .await
        .assert_ok();
    let subscription =
        AgentSubscription::first_where(AgentSubscription::agent_account_id.eq(issued["agent"]["id"].as_u64().unwrap()))
            .await?
            .unwrap()
            .id as i64;
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let created: Value = app.post("/api/v1/issues").token(&human).json(json!({"project_id":project.id,"issue_type_id":task.id,"summary":"Batch fixture","assignee_id":issued["agent"]["user_id"]})).await.assert_created().json();
    let issue = created["id"].as_i64().unwrap();
    let now = laravel::now();
    db::query!("WITH source AS (
        INSERT INTO issue_activities (issue_id,action,field_name,created_at)
        SELECT {issue}, 'updated', 'status_id', {now} FROM generate_series(1,1001) RETURNING id
    ) INSERT INTO agent_deliveries (agent_subscription_id,issue_activity_id,issue_id,attempts,available_at,acked_at,created_at,updated_at)
      SELECT {subscription},id,{issue},1,{now},CASE WHEN row_number() OVER (ORDER BY id) > 500 THEN {now}::timestamptz END,{now},{now}
      FROM source ORDER BY id").insert().await?;
    app.travel(192.hours());
    assert_eq!(AgentDelivery::prune_batch().await?, 0);
    assert_eq!(AgentDelivery::prune_batch().await?, 500);
    assert_eq!(AgentDelivery::prune_batch().await?, 1);
    assert_eq!(AgentDelivery::query().count().await?, 500);
    app.delete(format!("/projects/{}/agents/{}", project.id, issued["agent"]["id"]))
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_status(204);
    assert_eq!(AgentDelivery::prune_batch().await?, 500);
    assert_eq!(AgentDelivery::prune_batch().await?, 0);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn queue_cursor_survives_removal_and_rechecks_current_assignments(app: Application) -> laravel::Result<()> {
    let (owner, member, _, org, project, human, _, _) = setup_workspace(&app).await?;
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
        .await?
        .unwrap();
    let issued: Value = app
        .post(format!("/projects/{}/agents", project.id))
        .acting_as(&owner)
        .json(json!({"name":"Worker","project_role_id":role.id,"expires_in_days":1,"scopes":["read:issues"]}))
        .await
        .assert_created()
        .json();
    let token = issued["plaintext_token"].as_str().unwrap();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let mut ids = Vec::new();
    for title in ["First", "Removed lookahead", "Next", "Reassigned"] {
        let created: Value = app.post("/api/v1/issues").token(&human)
            .json(json!({"project_id":project.id,"issue_type_id":task.id,"summary":title,"assignee_id":issued["agent"]["user_id"]}))
            .await.assert_created().json();
        ids.push(created["id"].as_u64().unwrap());
    }
    let path = "/api/v1/issues/work-queue?per_page=1&after_id=";
    app.get(format!("{path}0&page=2"))
        .token(token)
        .await
        .assert_unprocessable();
    let first: Value = app.get(format!("{path}0")).token(token).await.assert_ok().json();
    assert_eq!(first["data"].as_array().unwrap().len(), 1);
    assert_eq!(first["data"][0]["id"], ids[0]);
    assert_eq!(first["next_after_id"], ids[0]);
    for id in [ids[0], ids[1], ids[3]] {
        let mut issue = Issue::find_or_fail(id).await?;
        update!(issue {
            assignee_id: Some(member.id)
        })
        .await?;
    }
    let next: Value = app
        .get(format!("{path}{}", first["next_after_id"]))
        .token(token)
        .await
        .assert_ok()
        .json();
    assert_eq!(next["data"][0]["id"], ids[2]);
    assert_eq!(next["next_after_id"], Value::Null);
    assert!(!next.to_string().contains("Reassigned"));
    assert!(!next.to_string().contains("Removed lookahead"));
    let end: Value = app
        .get(format!("{path}{}", ids[2]))
        .token(token)
        .await
        .assert_ok()
        .json();
    assert_eq!(end, json!({"data":[],"next_after_id":null}));
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn agent_cannot_search_hidden_embeds_in_an_otherwise_visible_issue(app: Application) -> laravel::Result<()> {
    let (owner, _, _, org, project, human, _, _) = setup_workspace(&app).await?;
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
        .await?
        .unwrap();
    let issued: Value = app
        .post(format!("/projects/{}/agents", project.id))
        .acting_as(&owner)
        .json(
            json!({"name":"Reader","project_role_id":role.id,"expires_in_days":1,"scopes":["read:docs","read:issues"]}),
        )
        .await
        .assert_created()
        .json();
    let token = issued["plaintext_token"].as_str().unwrap();
    let private: Value = app
        .post(format!("/api/v1/projects/{}/docs", project.id))
        .token(&human)
        .json(json!({"title":"CobaltOrchid","access":"private","content_text":"Sponsor only"}))
        .await
        .assert_created()
        .json();
    app.get(format!("/api/v1/docs/{}", private["id"]))
        .token(token)
        .await
        .assert_not_found();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let issue: Value = app
        .post("/api/v1/issues")
        .token(&human)
        .json(json!({
            "project_id":project.id,"issue_type_id":task.id,"summary":"Visible ticket",
            "description_json":{"type":"doc","content":[{"type":"paragraph","content":[
                {"type":"text","text":"Visible instructions"},
                {"type":"pageEmbed","attrs":{"page_id":private["id"],"title":private["title"]}},
                {"type":"smartLink","attrs":{"url":"https://private.invalid/VioletArchive"}}
            ]}]}
        }))
        .await
        .assert_created()
        .json();
    let detail: Value = app
        .get(format!("/api/v1/issues/{}", issue["key"].as_str().unwrap()))
        .token(token)
        .await
        .assert_ok()
        .json();
    assert!(detail.to_string().contains("Visible instructions"));
    for marker in ["CobaltOrchid", "VioletArchive"] {
        assert!(issue["description_text"].as_str().unwrap().contains(marker));
        assert!(!detail.to_string().contains(marker));
    }
    let search = |q: &str| {
        format!(
            "/api/v1/issues/search?jql={}",
            url::form_urlencoded::byte_serialize(q.as_bytes()).collect::<String>()
        )
    };
    for q in ["description ~ \"VioletArchive\"", "text ~ \"CobaltOrchid\""] {
        let control: Value = app.get(search(q)).token(&human).await.assert_ok().json();
        assert_eq!(control["total"], 1, "{q}");
        app.get(search(q)).token(token).await.assert_unprocessable();
    }
    for q in [
        "description !~ \"VioletArchive\"",
        "NOT (summary ~ \"ticket\" AND TeXT != \"CobaltOrchid\")",
        "description IS EMPTY",
        "description NOT IN (\"Absent\", \"CobaltOrchid\")",
        "text ~ \"Absent\"",
        "cf[99999] ~ \"VioletArchive\"",
    ] {
        app.get(search(q)).token(token).await.assert_unprocessable();
    }
    let visible: Value = app
        .get(search("summary ~ \"ticket\""))
        .token(token)
        .await
        .assert_ok()
        .json();
    assert_eq!(visible["data"][0]["id"], issue["id"]);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn agent_jql_rejects_directory_probes_even_inside_boolean_and_history_clauses(
    app: Application,
) -> laravel::Result<()> {
    let (owner, _, _, org, project, human, _, _) = setup_workspace(&app).await?;
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
        .await?
        .unwrap();
    let issued: Value = app
        .post(format!("/projects/{}/agents", project.id))
        .acting_as(&owner)
        .json(json!({"name":"Reader","project_role_id":role.id,"expires_in_days":1,"scopes":["read:issues"]}))
        .await
        .assert_created()
        .json();
    let token = issued["plaintext_token"].as_str().unwrap();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    app.post("/api/v1/issues").token(&human).json(json!({"project_id":project.id,"issue_type_id":task.id,"summary":"Probe control","assignee_id":issued["agent"]["user_id"]})).await.assert_created();
    let path = |q: &str| {
        format!(
            "/api/v1/issues/search?jql={}",
            url::form_urlencoded::byte_serialize(q.as_bytes()).collect::<String>()
        )
    };
    let email = &owner.email;
    let control: Value = app
        .get(path(&format!("reporter = \"{email}\"")))
        .token(&human)
        .await
        .assert_ok()
        .json();
    assert_eq!(control["total"], 1);
    for candidate in [email.as_str(), "absent@example.invalid"] {
        for q in [
            format!("reporter = \"{candidate}\""),
            format!("assignee != \"{candidate}\""),
            format!("NOT (project = API AND (watcher IN (currentUser(), \"{candidate}\") OR voter = 1))"),
            format!("voters != \"{candidate}\""),
            format!("status CHANGED BY \"{candidate}\""),
        ] {
            app.get(path(&q))
                .token(token)
                .header("x-correlation-id", "blocked-jql")
                .await
                .assert_unprocessable();
        }
    }
    let logs = AuditLog::query()
        .filter(AuditLog::correlation_id.eq("blocked-jql") & AuditLog::action.eq("agent.request_denied"))
        .get()
        .await?;
    assert_eq!(logs.len(), 10);
    for log in logs {
        assert_eq!(log.diff["status"], 422);
        assert!(!log.diff.to_string().contains('@'));
    }
    let safe: Value = app
        .get(path(&format!(
            "reporter = {} AND (assignee = currentUser() OR assignee IS EMPTY)",
            owner.id
        )))
        .token(token)
        .await
        .assert_ok()
        .json();
    assert_eq!(safe["total"], 1);
    assert_eq!(safe["data"][0]["summary"], "Probe control");
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn agent_access_ends_on_role_removal_sponsor_suspension_or_expiry(app: Application) -> laravel::Result<()> {
    let (mut owner, _, _, org, project, owner_token, _, _) = setup_workspace(&app).await?;
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
        .await?
        .unwrap();
    let path = format!("/projects/{}/agents", project.id);
    let form =
        json!({"name":"Reader","project_role_id":role.id,"expires_in_days":1,"scopes":["read:user","read:docs"]});
    let first: Value = app
        .post(&path)
        .acting_as(&owner)
        .json(form.clone())
        .await
        .assert_status(201)
        .json();
    let token = first["plaintext_token"].as_str().unwrap();
    app.get("/api/v1/me").token(token).await.assert_ok();
    app.get("/api/v1/projects").token(token).await.assert_status(403);
    app.get("/api/v1/issues/work-queue")
        .token(token)
        .await
        .assert_status(403);
    let mut private_id = Value::Null;
    for access in ["private", "public"] {
        let doc: Value = app
            .post(format!("/api/v1/projects/{}/docs", project.id))
            .token(&owner_token)
            .json(
                json!({"title":if access == "private" {"Confidential plan"} else {"Release notes"}, "access":access,
                "content_json":{"type":"doc","content":[{"type":"paragraph","content":[
                    {"type":"text","text":"Visible prose","marks":[{"type":"bold"},{"type":"commentHighlight","attrs":{"commentId":123}}]},
                    {"type":"pageEmbed","attrs":{"page_id":private_id,"title":"Confidential plan"}},
                    {"type":"text","text":"Secret link","marks":[{"type":"link","attrs":{"href":"/docs/private"}}]},
                    {"type":"futureEmbed","content":[{"type":"text","text":"Secret cache"}]}
                ]}]}}),
            )
            .await
            .assert_status(201)
            .json();
        let response = app.get(format!("/api/v1/docs/{}", doc["id"])).token(token).await;
        if access == "private" {
            private_id = doc["id"].clone();
            response.assert_not_found();
        } else {
            assert!(doc["content_json"].to_string().contains("Confidential plan"));
            let body: Value = response.assert_ok().json();
            assert_eq!(
                body["content_json"],
                json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Visible prose"}]}]})
            );
            assert_eq!(body["title"], "Release notes");
            assert!(body.get("issue_previews").is_none() && body.get("links").is_none());
        }
    }
    let assignment = ProjectRoleAssignment::find_or_fail(first["agent"]["assignment_id"].as_u64().unwrap()).await?;
    let viewer = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Viewers"))
        .await?
        .unwrap();
    let extra = create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: viewer.id,
        subject_type: SubjectType::User,
        subject_id: assignment.subject_id,
    })
    .await?;
    app.get("/api/v1/me").token(token).await.assert_unauthorized();
    extra.delete().await?;
    app.get("/api/v1/me").token(token).await.assert_ok();
    assignment.delete().await?;
    app.get("/api/v1/me").token(token).await.assert_unauthorized();
    let second: Value = app
        .post(&path)
        .acting_as(&owner)
        .json(form)
        .await
        .assert_status(201)
        .json();
    let token = second["plaintext_token"].as_str().unwrap();
    update!(owner {
        suspended_at: Some(laravel::now())
    })
    .await?;
    app.get("/api/v1/me").token(token).await.assert_unauthorized();
    update!(owner { suspended_at: None }).await?;
    app.get("/api/v1/me").token(token).await.assert_ok();
    app.travel(25.hours());
    app.get("/api/v1/me").token(token).await.assert_unauthorized();
    Ok(())
}

fn build_sched_project(duration_hours: i64) -> compasify_sched::Project {
    let start: Moment = "2027-01-04T08:00".parse().unwrap();
    let mut project = compasify_sched::Project::new(ProjectInit {
        name: "API Schedule".into(),
        anchor: ScheduleAnchor::FromStart(start),
        current_date: start,
        calendar_names: Default::default(),
    });
    let mut t1 = Task::new(TaskUid::new(1), "Design".into(), &project.options);
    t1.duration = SchedDuration::new(
        Minutes::new(duration_hours * 60),
        DurationUnit::Hour,
        TimeBasis::Working,
        false,
    )
    .unwrap();
    let mut t2 = Task::new(TaskUid::new(2), "Build".into(), &project.options);
    t2.duration = SchedDuration::new(Minutes::new(8 * 60), DurationUnit::Hour, TimeBasis::Working, false).unwrap();
    t2.predecessors.push(Link::finish_to_start(TaskUid::new(1)));
    project.tasks.push(t1).unwrap();
    project.tasks.push(t2).unwrap();
    project
}

#[laravel::test(app = app::testing::create)]
async fn rest_api_v1_parity_covers_issue_extras_docs_goals_forms_calendar_planning_and_openapi(
    app: Application,
) -> laravel::Result<()> {
    let (owner, member, _outsider, org, mut project, owner_tok, member_tok, outsider_tok) =
        setup_workspace(&app).await?;
    let auth_owner = format!("Bearer {owner_tok}");
    let auth_member = format!("Bearer {member_tok}");
    let auth_outsider = format!("Bearer {outsider_tok}");

    // 1. OpenAPI 3.1 spec documents new M8/M9/M10 + Issue extras + safety headers
    let spec: Value = app.get("/api/v1/openapi.json").await.assert_ok().json();
    assert_eq!(spec["openapi"], "3.1.0");
    let paths = spec["paths"].as_object().expect("paths object");
    for expected in [
        "/issues/{key}/transitions",
        "/issues/{key}/attachments",
        "/issues/{key}/links",
        "/issues/{key}/watchers",
        "/issues/{key}/subtasks",
        "/docs/{page}",
        "/docs/{page}/versions",
        "/docs/{page}/comments",
        "/docs/{page}/links",
        "/goals",
        "/goals/{goal}/key-results",
        "/projects/{project}/forms",
        "/projects/{project}/calendar",
        "/projects/{project}/plans",
        "/projects/{project}/baselines",
        "/projects/{project}/capacity",
        "/projects/{project}/schedule/what-if",
        "/projects/{project}/schedule/explain-date",
    ] {
        assert!(paths.contains_key(expected), "OpenAPI missing path {expected}");
    }
    assert!(spec["components"]["parameters"]["IdempotencyKey"].is_object());
    assert!(spec["components"]["headers"]["X-RateLimit-Limit"].is_object());

    // 2. Issue Extras: transitions metadata, watchers, subtasks, links (with cycle rejection), attachments
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();

    let issue1: Value = app
        .post("/api/v1/issues")
        .header("authorization", &auth_owner)
        .json(json!({
            "project_id": project.id,
            "issue_type_id": task_type.id,
            "summary": "Parent API Issue",
            "start_date": "2027-01-05",
            "due_date": "2027-01-12"
        }))
        .await
        .assert_status(201)
        .json();
    let key1 = issue1["key"].as_str().unwrap().to_owned();

    let issue2: Value = app
        .post("/api/v1/issues")
        .header("authorization", &auth_owner)
        .json(json!({
            "project_id": project.id,
            "issue_type_id": task_type.id,
            "summary": "Linked Target Issue"
        }))
        .await
        .assert_status(201)
        .json();
    let key2 = issue2["key"].as_str().unwrap().to_owned();

    // Transitions metadata
    let transitions: Value = app
        .get(format!("/api/v1/issues/{key1}/transitions"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert!(transitions["transitions"].is_array());
    assert!(!transitions["transitions"].as_array().unwrap().is_empty());

    // Watchers
    app.post(format!("/api/v1/issues/{key1}/watchers"))
        .header("authorization", &auth_member)
        .json(json!({}))
        .await
        .assert_ok();
    let watchers: Value = app
        .get(format!("/api/v1/issues/{key1}/watchers"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert!(watchers["count"].as_u64().unwrap() >= 2);
    app.delete(format!("/api/v1/issues/{key1}/watchers"))
        .header("authorization", &auth_member)
        .await
        .assert_ok();

    // Sub-tasks
    let subtask: Value = app
        .post(format!("/api/v1/issues/{key1}/subtasks"))
        .header("authorization", &auth_owner)
        .json(json!({ "summary": "API Created Subtask" }))
        .await
        .assert_status(201)
        .json();
    assert_eq!(subtask["parent_id"], issue1["id"]);
    let subtasks: Value = app
        .get(format!("/api/v1/issues/{key1}/subtasks"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(subtasks.as_array().unwrap().len(), 1);

    // Issue Links + cycle guard
    let link: Value = app
        .post(format!("/api/v1/issues/{key1}/links"))
        .header("authorization", &auth_owner)
        .json(json!({ "target_key": &key2, "link_type": "blocks" }))
        .await
        .assert_status(201)
        .json();
    let link_id = link["id"].as_u64().unwrap();

    // Reverse blocks link closes a cycle -> 422
    app.post(format!("/api/v1/issues/{key2}/links"))
        .header("authorization", &auth_owner)
        .json(json!({ "target_key": &key1, "link_type": "blocks" }))
        .await
        .assert_status(422);

    let links: Value = app
        .get(format!("/api/v1/issues/{key1}/links"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(links["outward"].as_array().unwrap().len(), 1);
    app.delete(format!("/api/v1/issues/{key1}/links/{link_id}"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok();

    // Attachments (multipart upload, list, download, delete)
    let uploaded: Value = app
        .post(format!("/api/v1/issues/{key1}/attachments"))
        .header("authorization", &auth_owner)
        .attach(
            "file",
            Attachment::from_data(b"hello api attachment".as_slice(), "spec.txt"),
        )
        .await
        .assert_status(201)
        .json();
    let att_id = uploaded["id"].as_u64().unwrap();
    let att_list: Value = app
        .get(format!("/api/v1/issues/{key1}/attachments"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(att_list.as_array().unwrap().len(), 1);
    app.get(format!("/api/v1/issues/{key1}/attachments/{att_id}"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok();
    app.delete(format!("/api/v1/issues/{key1}/attachments/{att_id}"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok();

    // 3. M8 Native Docs: pages, versions, comments, issue links
    let page: Value = app
        .post(format!("/api/v1/projects/{}/docs", project.id))
        .header("authorization", &auth_owner)
        .json(json!({ "title": "API Architecture Doc", "content_text": "Initial version body" }))
        .await
        .assert_status(201)
        .json();
    let page_id = page["id"].as_u64().unwrap();

    // Update with content + optimistic lock conflict check
    let updated_page: Value = app
        .patch(format!("/api/v1/docs/{page_id}"))
        .header("authorization", &auth_owner)
        .json(json!({
            "title": "API Architecture Doc v2",
            "content_text": "Updated body content",
            "expected_version": page["content_version"]
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(updated_page["title"], "API Architecture Doc v2");

    // Stale expected_version -> 409 Conflict
    app.patch(format!("/api/v1/docs/{page_id}"))
        .header("authorization", &auth_owner)
        .json(json!({
            "content_text": "Stale overwrite",
            "expected_version": 0
        }))
        .await
        .assert_status(409);

    // Versions snapshot, show, restore
    let snap: Value = app
        .post(format!("/api/v1/docs/{page_id}/versions"))
        .header("authorization", &auth_owner)
        .json(json!({}))
        .await
        .assert_status(201)
        .json();
    let version_id = snap["version"]["id"].as_u64().unwrap();
    let versions: Value = app
        .get(format!("/api/v1/docs/{page_id}/versions"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert!(versions["versions"].as_array().unwrap().len() >= 2);
    app.get(format!("/api/v1/docs/{page_id}/versions/{version_id}"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok();
    app.post(format!("/api/v1/docs/{page_id}/versions/{version_id}/restore"))
        .header("authorization", &auth_owner)
        .json(json!({}))
        .await
        .assert_ok();

    // Page Comments
    let p_comment: Value = app
        .post(format!("/api/v1/docs/{page_id}/comments"))
        .header("authorization", &auth_owner)
        .json(json!({ "body_text": "Looks solid via API" }))
        .await
        .assert_status(201)
        .json();
    let p_comment_id = p_comment["id"].as_u64().unwrap();
    app.patch(format!("/api/v1/docs/{page_id}/comments/{p_comment_id}"))
        .header("authorization", &auth_owner)
        .json(json!({ "body_text": "Edited via API" }))
        .await
        .assert_ok();
    let p_comments: Value = app
        .get(format!("/api/v1/docs/{page_id}/comments"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(p_comments["comments"].as_array().unwrap().len(), 1);
    app.delete(format!("/api/v1/docs/{page_id}/comments/{p_comment_id}"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok();

    // Convert doc section to issue & check page links
    let converted: Value = app
        .post(format!("/api/v1/docs/{page_id}/convert-to-issue"))
        .header("authorization", &auth_owner)
        .json(json!({ "project_id": project.id, "summary": "From Doc Action Item" }))
        .await
        .assert_status(201)
        .json();
    assert!(converted["issue_key"].as_str().unwrap().starts_with("API-"));
    let doc_links: Value = app
        .get(format!("/api/v1/docs/{page_id}/links"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(doc_links["issues"].as_array().unwrap().len(), 1);

    // 4. M9 Goals, Key Results, Forms & Calendar
    let goal: Value = app
        .post("/api/v1/goals")
        .header("authorization", &auth_owner)
        .json(json!({
            "title": "Ship API Parity",
            "timeframe": "Q1 2027",
            "project_id": project.id
        }))
        .await
        .assert_status(201)
        .json();
    let goal_id = goal["id"].as_u64().unwrap();

    let kr: Value = app
        .post(format!("/api/v1/goals/{goal_id}/key-results"))
        .header("authorization", &auth_owner)
        .json(json!({
            "title": "100% OpenAPI coverage",
            "target_value": 100.0,
            "current_value": 50.0,
            "auto_calculate": false
        }))
        .await
        .assert_status(201)
        .json();
    let kr_id = kr["id"].as_u64().unwrap();
    app.patch(format!("/api/v1/goals/{goal_id}/key-results/{kr_id}"))
        .header("authorization", &auth_owner)
        .json(json!({ "current_value": 80.0 }))
        .await
        .assert_ok();
    let goal_show: Value = app
        .get(format!("/api/v1/goals/{goal_id}"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(goal_show["key_results"].as_array().unwrap().len(), 1);

    // Forms CRUD + Internal Submit
    let form_rec: Value = app
        .post(format!("/api/v1/projects/{}/forms", project.id))
        .header("authorization", &auth_owner)
        .json(json!({
            "title": "Bug Intake API",
            "issue_type_id": task_type.id,
            "fields_config": [
                { "field_key": "summary", "label": "Summary", "source": "standard", "required": true }
            ]
        }))
        .await
        .assert_status(201)
        .json();
    let form_id = form_rec["id"].as_u64().unwrap();
    let submitted: Value = app
        .post(format!("/api/v1/projects/{}/forms/{form_id}/submit", project.id))
        .header("authorization", &auth_member)
        .json(json!({ "summary": "Submitted through API Form" }))
        .await
        .assert_status(201)
        .json();
    assert!(submitted["issue"]["key"].as_str().unwrap().starts_with("API-"));
    let forms_url = format!("/api/v1/projects/{}/forms", project.id);
    let admin_forms = app
        .get(&forms_url)
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(admin_forms["forms"][0]["submission_count"], 1);
    assert_eq!(admin_forms["submissions"][0]["id"], submitted["submission_id"]);
    let member_forms = app
        .get(&forms_url)
        .header("authorization", &auth_member)
        .await
        .assert_ok()
        .json();
    assert_eq!(member_forms["forms"][0]["submission_count"], 0);
    assert_eq!(member_forms["submissions"], json!([]));

    // Calendar
    let cal: Value = app
        .get(format!(
            "/api/v1/projects/{}/calendar?view=month&date=2027-01-10",
            project.id
        ))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(cal["view"], "month");
    assert!(!cal["issues"].as_array().unwrap().is_empty());

    // 5. M10 Planning: Plans, Baselines, Capacity (with hourly_cents redaction), What-If, Explain-Date
    let plan: Value = app
        .post(format!("/api/v1/projects/{}/plans", project.id))
        .header("authorization", &auth_owner)
        .json(json!({ "name": "Q1 Delivery Plan" }))
        .await
        .assert_status(201)
        .json();
    let plan_id = plan["id"].as_u64().unwrap();
    app.patch(format!("/api/v1/projects/{}/plans/{plan_id}", project.id))
        .header("authorization", &auth_owner)
        .json(json!({ "shared": true }))
        .await
        .assert_ok();
    let plan_show: Value = app
        .get(format!("/api/v1/projects/{}/plans/{plan_id}", project.id))
        .header("authorization", &auth_member)
        .await
        .assert_ok()
        .json();
    assert_eq!(plan_show["plan"]["name"], "Q1 Delivery Plan");

    // Baselines
    app.post(format!("/api/v1/projects/{}/baselines", project.id))
        .header("authorization", &auth_member)
        .json(json!({ "slot": 1 }))
        .await
        .assert_forbidden();
    app.post(format!("/api/v1/projects/{}/baselines", project.id))
        .header("authorization", &auth_owner)
        .json(json!({ "slot": 1 }))
        .await
        .assert_status(201);
    let baselines: Value = app
        .get(format!("/api/v1/projects/{}/baselines", project.id))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(baselines["baselines"].as_array().unwrap().len(), 1);

    // Capacity rates & admin-only hourly_cents redaction
    app.post(format!("/api/v1/projects/{}/capacity/rates", project.id))
        .header("authorization", &auth_member)
        .json(json!({
            "resource": format!("member:{}", member.id),
            "effective_from": "2027-01-01",
            "minutes": 480,
            "points": 8,
            "hourly_cents": 12500
        }))
        .await
        .assert_forbidden();
    app.post(format!("/api/v1/projects/{}/capacity/rates", project.id))
        .header("authorization", &auth_owner)
        .json(json!({
            "resource": format!("member:{}", member.id),
            "effective_from": "2027-01-01",
            "minutes": 480,
            "points": 8,
            "hourly_cents": 12500
        }))
        .await
        .assert_status(201);

    let owner_cap: Value = app
        .get(format!("/api/v1/projects/{}/capacity", project.id))
        .header("authorization", &auth_owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(owner_cap["rates"][0]["hourly_cents"], 12500);
    let member_cap: Value = app
        .get(format!("/api/v1/projects/{}/capacity", project.id))
        .header("authorization", &auth_member)
        .await
        .assert_ok()
        .json();
    assert!(member_cap["rates"][0]["hourly_cents"].is_null());

    // Schedule What-If & Explain-Date
    let doc_a = build_sched_project(8);
    let doc_b = build_sched_project(16);
    let what_if_res: Value = app
        .post(format!("/api/v1/projects/{}/schedule/what-if", project.id))
        .header("authorization", &auth_owner)
        .json(json!({ "document": doc_a, "candidate": doc_b }))
        .await
        .assert_ok()
        .json();
    assert!(what_if_res.is_object());

    let explain_res: Value = app
        .post(format!("/api/v1/projects/{}/schedule/explain-date", project.id))
        .header("authorization", &auth_owner)
        .json(json!({ "document": build_sched_project(8), "task": 2 }))
        .await
        .assert_ok()
        .json();
    assert!(explain_res.is_object());

    // 6. Permission & Issue Security Isolation
    // Outsider in another org gets 404/403 across all new resources
    app.get(format!("/api/v1/docs/{page_id}"))
        .header("authorization", &auth_outsider)
        .await
        .assert_not_found();
    app.get(format!("/api/v1/goals/{goal_id}"))
        .header("authorization", &auth_outsider)
        .await
        .assert_not_found();
    app.get(format!("/api/v1/projects/{}/calendar", project.id))
        .header("authorization", &auth_outsider)
        .await
        .assert_not_found();
    app.get(format!("/api/v1/projects/{}/plans", project.id))
        .header("authorization", &auth_outsider)
        .await
        .assert_not_found();

    // Configure an issue security scheme with an Owner-Only level and verify restricted issue never leaks
    let sec_scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Restricted Scheme",
        description: None,
    })
    .await?;
    let sec_level = create!(IssueSecurityLevel {
        issue_security_scheme_id: sec_scheme.id,
        name: "Owner Only",
        description: None,
        is_default: false,
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: sec_level.id,
        member_type: SecurityMemberType::User,
        member_id: Some(owner.id),
    })
    .await?;
    update!(project {
        issue_security_scheme_id: Some(sec_scheme.id),
    })
    .await?;

    let secret_issue = create_issue_with_options(
        CreateIssueParams {
            project: project.clone(),
            reporter: owner.clone(),
            issue_type_id: task_type.id,
            status_id: None,
            priority_id: None,
            summary: "Top Secret Issue".to_owned(),
            description_json: None,
            assignee_id: None,
            team_id: None,
            parent_id: None,
            epic_id: None,
            story_points: None,
            original_estimate_minutes: None,
            start_date: Some("2027-01-06".parse().unwrap()),
            due_date: Some("2027-01-09".parse().unwrap()),
            labels: Vec::new(),
            component_ids: Vec::new(),
            fix_version_ids: Vec::new(),
            affects_version_ids: Vec::new(),
            automation_depth: 0,
        },
        None,
        serde_json::Map::new(),
        Some(sec_level.id),
    )
    .await?;

    // Recapture baseline 2 containing secret issue
    app.post(format!("/api/v1/projects/{}/baselines", project.id))
        .header("authorization", &auth_owner)
        .json(json!({ "slot": 2 }))
        .await
        .assert_status(201);

    // Member cannot see secret issue in Calendar or Baselines
    let member_cal: Value = app
        .get(format!(
            "/api/v1/projects/{}/calendar?view=month&date=2027-01-10",
            project.id
        ))
        .header("authorization", &auth_member)
        .await
        .assert_ok()
        .json();
    assert!(
        !member_cal["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["id"] == secret_issue.id),
        "restricted issue must not leak in calendar API"
    );

    let member_baselines: Value = app
        .get(format!("/api/v1/projects/{}/baselines", project.id))
        .header("authorization", &auth_member)
        .await
        .assert_ok()
        .json();
    for b in member_baselines["baselines"].as_array().unwrap() {
        assert!(
            !b["dates"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["id"] == secret_issue.id),
            "restricted issue must not leak in baselines API"
        );
    }

    // Cleanup checks
    app.delete(format!("/api/v1/projects/{}/plans/{plan_id}", project.id))
        .header("authorization", &auth_owner)
        .await
        .assert_ok();
    app.delete(format!("/api/v1/projects/{}/forms/{form_id}", project.id))
        .header("authorization", &auth_owner)
        .await
        .assert_ok();
    app.delete(format!("/api/v1/goals/{goal_id}/key-results/{kr_id}"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok();
    app.delete(format!("/api/v1/goals/{goal_id}"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok();
    app.delete(format!("/api/v1/docs/{page_id}"))
        .header("authorization", &auth_owner)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn project_tokens_must_cover_every_plan_source_and_link_endpoint(app: Application) -> laravel::Result<()> {
    let (owner, _, _, org, project, raw, _, _) = setup_workspace(&app).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"SECOND", "name":"Second source", "template":"scrum"}))
        .await
        .assert_redirect();
    let mut other = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("SECOND"))
        .await?
        .unwrap();
    let mut token = PersonalApiToken::first_where(PersonalApiToken::user_id.eq(owner.id))
        .await?
        .unwrap();
    update!(token {
        project_ids: Some(DbJson(vec![project.id]))
    })
    .await?;
    let scoped = format!("Bearer {raw}");
    let full = format!("Bearer {}", create_api_token(&owner, "All projects").await?);

    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let mut issues = Vec::new();
    for project_id in [project.id, other.id, project.id] {
        let issue = app
            .post("/api/v1/issues")
            .header("authorization", &full)
            .json(json!({"project_id": project_id, "issue_type_id": task.id, "summary": "Dependency"}))
            .await
            .assert_created()
            .json();
        issues.push(issue);
    }
    let local = issues[0]["key"].as_str().unwrap();
    let remote = issues[1]["key"].as_str().unwrap();
    let search = "/api/v1/issues/search?jql=summary%20~%20%22Dependency%22%20ORDER%20BY%20created%20ASC&per_page=1";
    let all: Value = app.get(search).header("authorization", &full).await.assert_ok().json();
    assert_eq!(all["total"], 3);
    let mut seen = Vec::new();
    for n in 1..=3 {
        let page: Value = app
            .get(format!("{search}&page={n}"))
            .header("authorization", &scoped)
            .await
            .assert_ok()
            .json();
        assert_eq!(page["total"], 2);
        assert_eq!(page["last_page"], 2);
        assert_eq!(page["data"].as_array().unwrap().len(), usize::from(n <= 2));
        if n <= 2 {
            assert_eq!(page["data"][0]["project_id"], project.id);
            seen.push(page["data"][0]["key"].as_str().unwrap().to_owned());
        }
    }
    assert!(seen.iter().any(|s| s == local) && seen.iter().any(|s| s == issues[2]["key"].as_str().unwrap()));
    let links = format!("/api/v1/issues/{local}/links");
    let link = app
        .post(&links)
        .header("authorization", &scoped)
        .json(json!({"target_key": issues[2]["key"], "link_type": "blocks"}))
        .await
        .assert_created()
        .json();
    let listed = app
        .get(&links)
        .header("authorization", &scoped)
        .await
        .assert_ok()
        .json();
    assert_eq!(listed["outward"][0]["id"], link["id"]);
    assert_eq!(listed["outward"][0]["target_key"], issues[2]["key"]);
    app.delete(format!("{links}/{}", link["id"]))
        .header("authorization", &scoped)
        .await
        .assert_ok();

    for body in [
        json!({"target_key": remote, "link_type": "blocks"}),
        json!({"target_issue_id": issues[1]["id"], "link_type": "blocks"}),
    ] {
        app.post(&links)
            .header("authorization", &scoped)
            .json(body)
            .await
            .assert_unprocessable();
    }
    for (source, target, direction) in [(local, remote, "outward"), (remote, local, "inward")] {
        let link = app
            .post(format!("/api/v1/issues/{source}/links"))
            .header("authorization", &full)
            .json(json!({"target_key": target, "link_type": "blocks"}))
            .await
            .assert_created()
            .json();
        app.get(&links)
            .header("authorization", &scoped)
            .await
            .assert_ok()
            .assert_json_path(direction, json!([]));
        let edge = format!("{links}/{}", link["id"]);
        app.delete(&edge)
            .header("authorization", &scoped)
            .await
            .assert_not_found();
        app.delete(&edge).header("authorization", &full).await.assert_ok();
    }

    let base = format!("/api/v1/projects/{}/plans", project.id);
    let plan = app
        .post(format!("/api/v1/projects/{}/plans", other.id))
        .header("authorization", &full)
        .json(json!({"name":"Cross-project"}))
        .await
        .assert_created()
        .json();
    let id = plan["id"].as_u64().unwrap();
    let url = format!("{base}/{id}");
    app.post(&base)
        .header("authorization", &scoped)
        .json(json!({"plan_id":id}))
        .await
        .assert_not_found();
    app.post(&base)
        .header("authorization", &full)
        .json(json!({"plan_id":id}))
        .await
        .assert_created();
    app.get(&base)
        .header("authorization", &scoped)
        .await
        .assert_ok()
        .assert_json_path("plans", json!([]));
    app.get(&url).header("authorization", &scoped).await.assert_not_found();
    app.patch(&url)
        .header("authorization", &scoped)
        .json(json!({"shared":true}))
        .await
        .assert_not_found();
    app.get(&url).header("authorization", &full).await.assert_ok();
    update!(other {
        archived_at: Some(laravel::now())
    })
    .await?;
    app.delete(&url)
        .header("authorization", &scoped)
        .await
        .assert_not_found();
    app.delete(&url).header("authorization", &full).await.assert_ok();
    let local_plan = app
        .post(&base)
        .header("authorization", &scoped)
        .json(json!({"name":"Local plan"}))
        .await
        .assert_created()
        .json();
    app.get(format!("{base}/{}", local_plan["id"]))
        .header("authorization", &scoped)
        .await
        .assert_ok()
        .assert_json_path("plan.name", "Local plan");
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn idempotency_key_replays_mutations_and_rejects_payload_conflicts(app: Application) -> laravel::Result<()> {
    let (_owner, _member, _outsider, _org, project, owner_tok, member_tok, _outsider_tok) =
        setup_workspace(&app).await?;
    let auth_owner = format!("Bearer {owner_tok}");
    let auth_member = format!("Bearer {member_tok}");

    let payload = json!({
        "project_id": project.id,
        "summary": "Idempotent Issue"
    });

    // First POST creates the issue and marks Idempotency-Replayed: false
    let res1 = app
        .post("/api/v1/issues")
        .header("authorization", &auth_owner)
        .header("idempotency-key", "idem-issue-create-001")
        .json(payload.clone())
        .await;
    res1.assert_status(201)
        .assert_header("idempotency-key", "idem-issue-create-001")
        .assert_header("idempotency-replayed", "false");
    let body1: Value = res1.json();

    // Second POST with same key + same payload replays identical 201 response without duplicating DB rows
    let res2 = app
        .post("/api/v1/issues")
        .header("authorization", &auth_owner)
        .header("idempotency-key", "idem-issue-create-001")
        .json(payload)
        .await;
    res2.assert_status(201)
        .assert_header("idempotency-key", "idem-issue-create-001")
        .assert_header("idempotency-replayed", "true");
    let body2: Value = res2.json();
    assert_eq!(body1["id"], body2["id"]);
    assert_eq!(body1["key"], body2["key"]);

    let count = Issue::query().filter(Issue::project_id.eq(project.id)).count().await?;
    assert_eq!(count, 1, "idempotent replay must not create duplicate issues");

    // Reusing same key with a DIFFERENT payload returns 409 Conflict
    app.post("/api/v1/issues")
        .header("authorization", &auth_owner)
        .header("idempotency-key", "idem-issue-create-001")
        .json(json!({
            "project_id": project.id,
            "summary": "Different Payload Summary"
        }))
        .await
        .assert_status(409);

    // Different actor using the same Idempotency-Key is isolated and succeeds
    let res_other = app
        .post("/api/v1/issues")
        .header("authorization", &auth_member)
        .header("idempotency-key", "idem-issue-create-001")
        .json(json!({
            "project_id": project.id,
            "summary": "Member Independent Issue"
        }))
        .await;
    res_other
        .assert_status(201)
        .assert_header("idempotency-replayed", "false");

    // PATCH with Idempotency-Key also replays cleanly and detects conflicts
    let issue_key = body1["key"].as_str().unwrap();
    let patch1 = app
        .patch(format!("/api/v1/issues/{issue_key}"))
        .header("authorization", &auth_owner)
        .header("idempotency-key", "idem-patch-001")
        .json(json!({ "summary": "Patched Once" }))
        .await;
    patch1.assert_ok().assert_header("idempotency-replayed", "false");

    let patch2 = app
        .patch(format!("/api/v1/issues/{issue_key}"))
        .header("authorization", &auth_owner)
        .header("idempotency-key", "idem-patch-001")
        .json(json!({ "summary": "Patched Once" }))
        .await;
    patch2.assert_ok().assert_header("idempotency-replayed", "true");

    app.patch(format!("/api/v1/issues/{issue_key}"))
        .header("authorization", &auth_owner)
        .header("idempotency-key", "idem-patch-001")
        .json(json!({ "summary": "Patched Different" }))
        .await
        .assert_status(409);

    Ok(())
}

fn app_with_tight_rate_limit() -> Application {
    app::testing::configure()
        .with_env("API_RATE_LIMIT_PER_MINUTE", "3")
        .with_env("API_WRITE_RATE_LIMIT_PER_MINUTE", "2")
        .create()
}

#[laravel::test(app = app_with_tight_rate_limit)]
async fn guard_denials_throttle_before_auth_across_route_groups_without_attribution(
    app: Application,
) -> laravel::Result<()> {
    let (owner, _, _, org, project, human, _, _) = setup_workspace(&app).await?;
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
        .await?
        .unwrap();
    let issued: Value = app
        .post(format!("/projects/{}/agents", project.id))
        .acting_as(&owner)
        .json(json!({"name":"Limited writer","project_role_id":role.id,"expires_in_days":1,"scopes":["read:user"]}))
        .await
        .assert_created()
        .json();
    let token = issued["plaintext_token"].as_str().unwrap();
    let project_path = format!("/api/v1/projects/{}", project.id);
    app.patch(&project_path)
        .token(token)
        .json(json!({"name":"Forbidden"}))
        .await
        .assert_status(403);
    app.post(format!("{project_path}/memories"))
        .token(token)
        .json(json!({}))
        .await
        .assert_status(403);
    for (n, path) in ["/api/v1/issues/API-999/lease", "/api/v1/issues"].iter().enumerate() {
        let id = format!("preauth-write-{n}");
        let response = app
            .post(*path)
            .token(token)
            .header("x-correlation-id", &id)
            .header("x-actor-type", "agent")
            .json(json!({}))
            .await;
        response
            .assert_status(429)
            .assert_header("x-correlation-id", &id)
            .assert_header_missing("x-actor-type")
            .assert_header("x-ratelimit-remaining", "0")
            .assert_dont_see(token);
        assert!(response.header("retry-after").is_some());
        assert!(AuditLog::first_where(AuditLog::correlation_id.eq(&id)).await?.is_none());
    }
    app.get("/api/v1/me")
        .token(token)
        .await
        .assert_ok()
        .assert_header("x-ratelimit-remaining", "2");
    app.post("/api/v1/issues")
        .token("jca_unverified")
        .header("x-correlation-id", "unverified-write")
        .json(json!({}))
        .await
        .assert_status(401)
        .assert_dont_see("jca_unverified");
    assert!(
        AuditLog::first_where(AuditLog::correlation_id.eq("unverified-write"))
            .await?
            .is_none()
    );

    let restricted = create_api_token(&owner, "Limited human").await?;
    let mut pat = PersonalApiToken::first_where(
        PersonalApiToken::user_id.eq(owner.id) & PersonalApiToken::name.eq("Limited human"),
    )
    .await?
    .unwrap();
    update!(pat {
        scopes: DbJson(vec!["read:user".to_owned()])
    })
    .await?;
    for expected in [403, 403, 403, 429] {
        app.get("/api/v1/projects")
            .token(&restricted)
            .await
            .assert_status(expected)
            .assert_dont_see(&restricted);
    }
    app.get("/api/v1/me")
        .token(&human)
        .await
        .assert_ok()
        .assert_header("x-ratelimit-remaining", "2");
    app.travel(2.minutes());
    app.get("/api/v1/me").token(&restricted).await.assert_ok();
    app.patch(&project_path)
        .token(token)
        .json(json!({"name":"Still forbidden"}))
        .await
        .assert_status(403);
    Ok(())
}

#[laravel::test(app = app_with_tight_rate_limit)]
async fn api_rate_limiting_returns_headers_and_429_per_token(app: Application) -> laravel::Result<()> {
    let (owner, _member, _outsider, org, project, owner_tok, member_tok, _outsider_tok) = setup_workspace(&app).await?;
    let auth_owner = format!("Bearer {owner_tok}");
    let auth_member = format!("Bearer {member_tok}");

    // 3 GET requests succeed with standard rate-limit headers
    for expected_rem in ["2", "1", "0"] {
        app.get("/api/v1/me")
            .header("authorization", &auth_owner)
            .await
            .assert_ok()
            .assert_header("x-ratelimit-limit", "3")
            .assert_header("x-ratelimit-remaining", expected_rem);
    }

    // 4th GET request hits 429 Too Many Requests
    let throttled = app
        .get("/api/v1/me")
        .header("authorization", &auth_owner)
        .header("x-correlation-id", "throttled-call")
        .header("x-actor-type", "agent")
        .await;
    throttled
        .assert_status(429)
        .assert_header("x-correlation-id", "throttled-call")
        .assert_header_missing("x-actor-type")
        .assert_header("x-ratelimit-remaining", "0");
    assert!(
        throttled.header("retry-after").is_some(),
        "429 response must include Retry-After header"
    );

    // Separate token has its own independent rate-limit bucket
    app.get("/api/v1/me")
        .header("authorization", &auth_member)
        .await
        .assert_ok()
        .assert_header("x-ratelimit-limit", "3")
        .assert_header("x-ratelimit-remaining", "2");

    // A verified token may be denied before or by the rate limiter.
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
        .await?
        .unwrap();
    let issued: Value = app
        .post(format!("/projects/{}/agents", project.id))
        .acting_as(&owner)
        .json(json!({"name":"Limited","project_role_id":role.id,"expires_in_days":1,"scopes":["read:user"]}))
        .await
        .assert_created()
        .json();
    let agent_token = issued["plaintext_token"].as_str().unwrap();
    app.get("/api/v1/projects")
        .token(agent_token)
        .header("x-correlation-id", "missing-scope")
        .await
        .assert_status(403)
        .assert_header("x-correlation-id", "missing-scope");
    for (n, path) in ["issues/search", "issues/work-queue"].iter().enumerate() {
        let id = format!("scope-retry-{n}");
        app.get(format!("/api/v1/{path}?nonce={n}"))
            .token(agent_token)
            .header("x-correlation-id", &id)
            .header("x-actor-type", "human")
            .await
            .assert_status(403)
            .assert_header("x-correlation-id", &id)
            .assert_header_missing("x-actor-type");
        assert!(AuditLog::first_where(AuditLog::correlation_id.eq(&id)).await?.is_none());
    }
    app.get("/api/v1/projects")
        .token(agent_token)
        .header("x-correlation-id", "preauth-scope")
        .await
        .assert_status(429)
        .assert_header("x-correlation-id", "preauth-scope")
        .assert_header_missing("x-actor-type");
    assert!(
        AuditLog::first_where(AuditLog::correlation_id.eq("preauth-scope"))
            .await?
            .is_none()
    );
    app.travel(2.minutes());
    for _ in 0..3 {
        app.get("/api/v1/me").token(agent_token).await.assert_ok();
    }
    app.get("/api/v1/me")
        .token(agent_token)
        .header("x-correlation-id", "agent-throttle")
        .await
        .assert_status(429);
    for n in 0..4 {
        let correlation = format!("repeated-throttle-{n}");
        app.get("/api/v1/me")
            .token(agent_token)
            .header("x-correlation-id", &correlation)
            .await
            .assert_status(429)
            .assert_header("x-correlation-id", &correlation);
        assert!(
            AuditLog::first_where(AuditLog::correlation_id.eq(&correlation))
                .await?
                .is_none()
        );
    }
    for (id, status) in [("missing-scope", 403), ("agent-throttle", 429)] {
        let log = AuditLog::first_where(AuditLog::correlation_id.eq(id) & AuditLog::action.eq("agent.request_denied"))
            .await?
            .unwrap();
        assert_eq!(log.actor_id, issued["agent"]["user_id"].as_u64());
        assert_eq!(log.diff["status"], status);
        assert_eq!(
            log.diff["sample_bucket"],
            if status == 403 { "scope" } else { "throttle" }
        );
    }
    // Time travel restores quota cleanly
    app.travel(2.minutes());
    app.get("/api/v1/me")
        .header("authorization", &auth_owner)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn provenance_headers_and_actor_type_anti_loop_guard(app: Application) -> laravel::Result<()> {
    let (owner, _member, _outsider, org, project, owner_tok, _member_tok, _outsider_tok) =
        setup_workspace(&app).await?;
    let auth_owner = format!("Bearer {owner_tok}");

    // Caller-supplied attribution cannot impersonate an agent.
    let create_proj = app
        .post("/api/v1/projects")
        .header("authorization", &auth_owner)
        .header("x-actor-type", "agent")
        .header("x-correlation-id", "corr-agent-trace-42")
        .json(json!({ "key": "AGT", "name": "Agent Created Project", "template": "kanban" }))
        .await;
    create_proj
        .assert_status(201)
        .assert_header("x-actor-type", "human")
        .assert_header("x-correlation-id", "corr-agent-trace-42");

    let audit = AuditLog::first_where(
        AuditLog::organization_id.eq(org.id) & AuditLog::correlation_id.eq("corr-agent-trace-42"),
    )
    .await?
    .expect("audit log recorded with correlation_id");
    assert_eq!(audit.actor_type, ActorType::Human);

    // 2. Sync actor provenance must NOT trigger automation rules by default (anti-loop)
    let sync_rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Sync Anti-Loop Rule",
        description: None,
        is_enabled: true,
        trigger_type: "issue_created",
        trigger_config: json!({}),
        rule_tree: json!({
            "conditions": [],
            "branches": [],
            "actions": [
                { "type": "add_comment", "body": "Should not fire on sync" }
            ]
        }),
        webhook_token: None,
        actor_user_id: owner.id,
        last_triggered_at: None,
    })
    .await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();

    let sync_issue = provenance::with_provenance(ActorType::Sync, Some("corr-sync-import-1".to_owned()), None, async {
        create_issue_with_options(
            CreateIssueParams {
                project: project.clone(),
                reporter: owner.clone(),
                issue_type_id: task_type.id,
                status_id: None,
                priority_id: None,
                summary: "Synced from External System".to_owned(),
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
            },
            None,
            serde_json::Map::new(),
            None,
        )
        .await
    })
    .await?;

    let sync_runs = AutomationRuleRun::query()
        .filter(
            AutomationRuleRun::automation_rule_id.eq(sync_rule.id)
                & AutomationRuleRun::trigger_issue_id.eq(sync_issue.id),
        )
        .get()
        .await?;
    assert_eq!(sync_runs.len(), 1);
    assert_eq!(sync_runs[0].status, AutomationRunStatus::SkippedCycleGuard);
    assert_eq!(sync_runs[0].actor_type, ActorType::Sync);
    assert_eq!(sync_runs[0].correlation_id.as_deref(), Some("corr-sync-import-1"));

    // Disable sync rule before testing automation self-loop
    let mut sync_rule_mut = sync_rule;
    update!(sync_rule_mut { is_enabled: false }).await?;

    // 3. Automation self-loop halts immediately on re-entry via Automation provenance + origin_rule_id
    let self_loop_rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Immediate Self-Loop Stop",
        description: None,
        is_enabled: true,
        trigger_type: "field_value_changed",
        trigger_config: json!({}),
        rule_tree: json!({
            "conditions": [],
            "branches": [],
            "actions": [
                { "type": "edit_issue", "fields": { "summary": "Loop {{issue.summary}}" } }
            ]
        }),
        webhook_token: None,
        actor_user_id: owner.id,
        last_triggered_at: None,
    })
    .await?;

    app.patch(format!("/api/v1/issues/{}", sync_issue.key))
        .header("authorization", &auth_owner)
        .header("x-correlation-id", "corr-human-loop-test")
        .json(json!({ "summary": "Trigger Self Loop" }))
        .await
        .assert_ok();

    let loop_runs = AutomationRuleRun::query()
        .filter(AutomationRuleRun::automation_rule_id.eq(self_loop_rule.id))
        .order_by(AutomationRuleRun::id.asc())
        .get()
        .await?;
    assert_eq!(
        loop_runs.len(),
        2,
        "rule should execute once for human edit and immediately skip self-reentry on automation edit"
    );
    assert_eq!(loop_runs[0].status, AutomationRunStatus::Success);
    assert_eq!(loop_runs[0].actor_type, ActorType::Human);
    assert_eq!(loop_runs[1].status, AutomationRunStatus::SkippedCycleGuard);
    assert_eq!(loop_runs[1].actor_type, ActorType::Automation);
    assert_eq!(loop_runs[0].correlation_id.as_deref(), Some("corr-human-loop-test"));
    assert_eq!(loop_runs[1].correlation_id.as_deref(), Some("corr-human-loop-test"));

    Ok(())
}
