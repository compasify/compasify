#![cfg(feature = "agent-runtime")]

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    IssueType, OrgRole, OrganizationMember, PersonalApiToken, Project, ProjectRole, ProjectRoleAssignment, SubjectType,
    User,
};
use laravel::db::Json as DbJson;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

#[laravel::test(app = app::testing::create)]
async fn approval_requires_independent_reviewer_and_only_queues_one_continuation(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let reviewer = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Approval gate org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: reviewer.id,
        role: OrgRole::Admin,
        joined_at: laravel::now(),
    })
    .await?;
    let owner_token = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(owner_token.as_bytes()));
    create!(PersonalApiToken {
        user_id: owner.id,
        name: "Approval gate owner",
        token_prefix: &owner_token[..12],
        token_hash: &hash,
        scopes: DbJson(vec!["read".to_owned(), "write".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"GATE","name":"Approval gate","template":"scrum"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("GATE"))
        .await?
        .unwrap();
    let developers =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    let administrators =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Administrators"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: administrators.id,
        subject_type: SubjectType::User,
        subject_id: reviewer.id,
    })
    .await?;
    let issue_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let issued: Value = app
        .post(format!("/projects/{}/agents", project.id))
        .acting_as(&owner)
        .json(json!({
            "name":"Approval agent","project_role_id":developers.id,"skills":[],"expires_in_days":30,
            "scopes":["read:issues","work:runs","work:events","write:issues"]
        }))
        .await
        .assert_status(201)
        .json();
    let agent_token = issued["plaintext_token"].as_str().unwrap();
    let issue: Value = app.post("/api/v1/issues").token(&owner_token).json(json!({
        "project_id":project.id,"issue_type_id":issue_type.id,"summary":"Before","assignee_id":issued["agent"]["user_id"]
    })).await.assert_status(201).json();
    let issue_path = format!("/api/v1/issues/{}", issue["key"].as_str().unwrap());
    let console = format!("/projects/{}/agent-runs", project.id);
    for agent in [Value::Null, issued["agent"]["id"].clone()] {
        app.patch(format!("{console}/policy"))
            .acting_as(&owner)
            .json(json!({
                "agent_account_id":agent,"action":"summary","mode":"approval","version":0
            }))
            .await
            .assert_redirect();
    }
    let lease: Value = app
        .post(format!("{issue_path}/lease"))
        .token(agent_token)
        .json(json!({"lease_ttl":180}))
        .await
        .assert_ok()
        .json();
    let run: Value = app
        .post("/api/v1/agent-runs")
        .token(agent_token)
        .json(json!({"issue_id":issue["id"],"lease_id":lease["id"]}))
        .await
        .assert_ok()
        .json();
    let cmd = format!("/api/v1/agent-runs/{}/commands", run["id"]);
    let payload = json!({"operation_key":"rename","expected_revision":run["issue_revision"],
        "action":{"kind":"summary","summary":"After"}});
    let proposed: Value = app
        .post(&cmd)
        .token(agent_token)
        .json(payload.clone())
        .await
        .assert_status(202)
        .json();
    let replay: Value = app
        .post(&cmd)
        .token(agent_token)
        .json(payload)
        .await
        .assert_status(202)
        .json();
    assert_eq!(proposed["approval_id"], replay["approval_id"]);
    let decision_url = format!("{console}/approvals/{}", proposed["approval_id"]);
    let decision = json!({"version":1,"decision":"approved","reason":"Reviewed the proposed summary"});
    app.post(&decision_url)
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(decision.clone())
        .await
        .assert_not_found();
    for _ in 0..2 {
        let accepted: Value = app
            .post(&decision_url)
            .acting_as(&reviewer)
            .header("accept", "application/json")
            .json(decision.clone())
            .await
            .assert_ok()
            .json();
        assert_eq!(accepted["state"], "approved");
    }
    let blocked = laravel::db::query!("SELECT COUNT(*) FROM agent_run_continuations WHERE state = 'ready'")
        .scalar::<i64>()
        .await?;
    assert_eq!(blocked, Some(1));
    let unchanged: Value = app.get(&issue_path).token(&owner_token).await.assert_ok().json();
    assert_eq!(unchanged["summary"], "Before");
    // An unused approval must not hold the issue forever. The next start
    // retires expired work even if the scheduler is not running.
    let approval = proposed["approval_id"].as_i64().unwrap();
    let now = laravel::now().timestamp().as_second();
    laravel::db::query!(
        "UPDATE agent_run_approvals SET opened_at = {now} - 100, expires_at = {now} - 1 WHERE id = {approval}"
    )
    .update()
    .await?;
    let next_lease: Value = app
        .post(format!("{issue_path}/lease"))
        .token(agent_token)
        .json(json!({"lease_ttl":180}))
        .await
        .assert_ok()
        .json();
    let next: Value = app
        .post("/api/v1/agent-runs")
        .token(agent_token)
        .json(json!({"issue_id":issue["id"],"lease_id":next_lease["id"]}))
        .await
        .assert_ok()
        .json();
    assert_ne!(next["id"], run["id"]);
    assert_eq!(next["root_run_id"], run["root_run_id"]);
    app.assert_database_has("agent_run_approvals", json!({"id":approval, "state":"expired"}))
        .await;
    app.assert_database_missing("agent_run_approval_payloads", json!({"approval_id":approval}))
        .await;
    app.assert_database_has(
        "agent_run_continuations",
        json!({"run_id":run["id"], "state":"cancelled"}),
    )
    .await;

    // Seed only the trusted lineage, as issue effects are intentionally not enabled.
    app.post("/api/v1/agent-events/subscriptions")
        .token(agent_token)
        .json(json!({"event_kind":"issue.assigned","enabled":true}))
        .await
        .assert_ok();
    let target: Value = app.post("/api/v1/issues").token(&owner_token).json(json!({
        "project_id":project.id,"issue_type_id":issue_type.id,"summary":"Handoff","assignee_id":issued["agent"]["user_id"]
    })).await.assert_status(201).json();
    let ready: Value = app
        .get("/api/v1/agent-events/ready")
        .token(agent_token)
        .await
        .assert_ok()
        .json();
    let delivery = ready["data"][0]["delivery_id"].as_i64().unwrap();
    let root = next["root_run_id"].as_i64().unwrap();
    let parent = next["id"].as_i64().unwrap();
    laravel::db::query!(
        "INSERT INTO agent_run_delivery_lineage(delivery_id,activity_id,root_run_id,parent_run_id,hop)
         SELECT id,issue_activity_id,{root},{parent},1 FROM agent_deliveries WHERE id = {delivery}"
    )
    .insert()
    .await?;
    let claimed: Value = app
        .post("/api/v1/agent-events/claim")
        .token(agent_token)
        .json(json!({"delivery_id":delivery,"attempts":0}))
        .await
        .assert_ok()
        .json();
    let path = format!("/api/v1/issues/{}/lease", target["key"].as_str().unwrap());
    let lease: Value = app
        .post(&path)
        .token(agent_token)
        .json(json!({"lease_ttl":180}))
        .await
        .assert_ok()
        .json();
    let handoff: Value = app
        .post("/api/v1/agent-runs")
        .token(agent_token)
        .json(json!({"issue_id":target["id"],"lease_id":lease["id"],
                    "delivery":{"id":delivery,"receipt":claimed["receipt"]}}))
        .await
        .assert_ok()
        .json();
    let commands = format!("/api/v1/agent-runs/{}/commands", handoff["id"]);
    let mut body = json!({"operation_key":"handoff-edit","expected_revision":handoff["issue_revision"],
        "action":{"kind":"summary","summary":"Proposal"}});
    let first: Value = app
        .post(&commands)
        .token(agent_token)
        .json(body.clone())
        .await
        .assert_status(202)
        .json();
    let second: Value = app
        .post(&commands)
        .token(agent_token)
        .json(body.clone())
        .await
        .assert_status(202)
        .json();
    assert_eq!(first, second);
    body["action"]["summary"] = json!("Different payload");
    app.post(&commands)
        .token(agent_token)
        .json(body)
        .await
        .assert_status(409);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn approved_continuation_executes_under_fresh_lease_and_rejects_stale_drift(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let reviewer = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Continuation Exec Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: reviewer.id,
        role: OrgRole::Admin,
        joined_at: laravel::now(),
    })
    .await?;
    let owner_token = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(owner_token.as_bytes()));
    create!(PersonalApiToken {
        user_id: owner.id,
        name: "Continuation owner",
        token_prefix: &owner_token[..12],
        token_hash: &hash,
        scopes: DbJson(vec!["read".to_owned(), "write".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"CONT","name":"Continuation Exec","template":"scrum"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("CONT"))
        .await?
        .unwrap();
    let developers =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    let administrators =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Administrators"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: administrators.id,
        subject_type: SubjectType::User,
        subject_id: reviewer.id,
    })
    .await?;
    let issue_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let issued: Value = app
        .post(format!("/projects/{}/agents", project.id))
        .acting_as(&owner)
        .json(json!({
            "name":"Cont agent","project_role_id":developers.id,"skills":[],"expires_in_days":30,
            "scopes":["read:issues","work:runs","work:events","write:issues","write:comments"]
        }))
        .await
        .assert_status(201)
        .json();
    let agent_token = issued["plaintext_token"].as_str().unwrap();
    let console = format!("/projects/{}/agent-runs", project.id);
    for action in ["summary", "comment", "transition"] {
        for target in [Value::Null, issued["agent"]["id"].clone()] {
            app.patch(format!("{console}/policy"))
                .acting_as(&owner)
                .json(json!({"agent_account_id":target,"action":action,"mode":"approval","version":0}))
                .await
                .assert_redirect();
        }
    }

    // 1. Delivery-backed Approval -> Approve -> Fresh Lease -> Claim -> Execute -> Idempotent Replay
    app.post("/api/v1/agent-events/subscriptions")
        .token(agent_token)
        .json(json!({"event_kind":"issue.assigned","enabled":true}))
        .await
        .assert_ok();
    let issue: Value = app
        .post("/api/v1/issues")
        .token(&owner_token)
        .json(json!({
            "project_id":project.id,"issue_type_id":issue_type.id,
            "summary":"Needs approval","assignee_id":issued["agent"]["user_id"]
        }))
        .await
        .assert_status(201)
        .json();
    let issue_key = issue["key"].as_str().unwrap();
    let issue_path = format!("/api/v1/issues/{issue_key}");
    let ready: Value = app
        .get("/api/v1/agent-events/ready")
        .token(agent_token)
        .await
        .assert_ok()
        .json();
    let delivery_id = ready["data"][0]["delivery_id"].as_i64().unwrap();
    let event_claim: Value = app
        .post("/api/v1/agent-events/claim")
        .token(agent_token)
        .json(json!({"delivery_id":delivery_id,"attempts":0}))
        .await
        .assert_ok()
        .json();

    // Seed trusted lineage so delivery-backed run starts cleanly.
    let seed_lease: Value = app
        .post(format!("{issue_path}/lease"))
        .token(agent_token)
        .json(json!({"lease_ttl":180}))
        .await
        .assert_ok()
        .json();
    let seed_run: Value = app
        .post("/api/v1/agent-runs")
        .token(agent_token)
        .json(json!({"issue_id":issue["id"],"lease_id":seed_lease["id"]}))
        .await
        .assert_ok()
        .json();
    let root_id = seed_run["root_run_id"].as_i64().unwrap();
    let parent_id = seed_run["id"].as_i64().unwrap();
    laravel::db::query!(
        "INSERT INTO agent_run_delivery_lineage(delivery_id,activity_id,root_run_id,parent_run_id,hop)
         SELECT id,issue_activity_id,{root_id},{parent_id},1 FROM agent_deliveries WHERE id = {delivery_id}"
    )
    .insert()
    .await?;
    app.patch(format!("{issue_path}/lease"))
        .token(agent_token)
        .json(json!({"lease_ttl":0,"lease_id":seed_lease["id"]}))
        .await
        .assert_ok();

    let lease1: Value = app
        .post(format!("{issue_path}/lease"))
        .token(agent_token)
        .json(json!({"lease_ttl":180}))
        .await
        .assert_ok()
        .json();
    let run: Value = app
        .post("/api/v1/agent-runs")
        .token(agent_token)
        .json(json!({
            "issue_id":issue["id"],"lease_id":lease1["id"],
            "delivery":{"id":delivery_id,"receipt":event_claim["receipt"]}
        }))
        .await
        .assert_ok()
        .json();
    let run_id = run["id"].as_i64().unwrap();
    let cmd_url = format!("/api/v1/agent-runs/{run_id}/commands");
    let command = json!({
        "operation_key":"op-approved-summary",
        "expected_revision":run["issue_revision"],
        "action":{"kind":"summary","summary":"Approved summary"}
    });
    let proposed: Value = app
        .post(&cmd_url)
        .token(agent_token)
        .json(command.clone())
        .await
        .assert_status(202)
        .json();
    let approval_id = proposed["approval_id"].as_i64().unwrap();

    // Independent admin approves
    let decision: Value = app
        .post(format!("{console}/approvals/{approval_id}"))
        .acting_as(&reviewer)
        .header("accept", "application/json")
        .json(json!({"version":1,"decision":"approved","reason":"Looks good"}))
        .await
        .assert_ok()
        .json();
    assert_eq!(decision["state"], "approved");

    // Before claiming continuation, command replay still returns 202 and does not mutate issue.
    app.post(&cmd_url)
        .token(agent_token)
        .json(command.clone())
        .await
        .assert_status(202);
    let before: Value = app.get(&issue_path).token(&owner_token).await.assert_ok().json();
    assert_eq!(before["summary"], "Needs approval");

    // Claim continuation with fresh lease -> execution_enabled: true
    let cont_list: Value = app
        .get("/api/v1/agent-runs/continuations")
        .token(agent_token)
        .await
        .assert_ok()
        .json();
    assert_eq!(cont_list["data"][0]["run_id"], run_id);
    let fresh_lease: Value = app
        .post(format!("{issue_path}/lease"))
        .token(agent_token)
        .json(json!({"lease_ttl":180}))
        .await
        .assert_ok()
        .json();
    let claimed: Value = app
        .post(format!("/api/v1/agent-runs/{run_id}/continuation"))
        .token(agent_token)
        .json(json!({"lease_id":fresh_lease["id"],"observed_claims":0}))
        .await
        .assert_ok()
        .json();
    assert_eq!(claimed["execution_enabled"], true);

    // Execute approved command + duplicate idempotent replay
    for _ in 0..2 {
        let res: Value = app
            .post(&cmd_url)
            .token(agent_token)
            .json(command.clone())
            .await
            .assert_ok()
            .json();
        assert_eq!(res["code"], "applied");
    }
    let after: Value = app.get(&issue_path).token(&owner_token).await.assert_ok().json();
    assert_eq!(after["summary"], "Approved summary");
    app.assert_database_has("agent_run_continuations", json!({"run_id":run_id,"state":"consumed"}))
        .await;
    app.assert_database_missing("agent_run_controls", json!({"run_id":run_id}))
        .await;
    app.assert_database_missing("agent_run_approval_payloads", json!({"approval_id":approval_id}))
        .await;
    let acked = laravel::db::query!(
        "SELECT acked_at IS NOT NULL AND parked_run_id IS NULL FROM agent_deliveries WHERE id = {delivery_id}"
    )
    .scalar::<bool>()
    .await?;
    assert_eq!(acked, Some(true));

    // 2. Non-approval pause -> resume -> claim continuation -> execute comment
    app.patch(format!("{issue_path}/lease"))
        .token(agent_token)
        .json(json!({"lease_ttl":0,"lease_id":fresh_lease["id"]}))
        .await
        .assert_ok();
    let pause_lease: Value = app
        .post(format!("{issue_path}/lease"))
        .token(agent_token)
        .json(json!({"lease_ttl":180}))
        .await
        .assert_ok()
        .json();
    let run2: Value = app
        .post("/api/v1/agent-runs")
        .token(agent_token)
        .json(json!({"issue_id":issue["id"],"lease_id":pause_lease["id"]}))
        .await
        .assert_ok()
        .json();
    let run2_id = run2["id"].as_i64().unwrap();
    let run2_version = run2["version"].as_i64().unwrap();
    let cmd2_url = format!("/api/v1/agent-runs/{run2_id}/commands");
    app.post(format!("{console}/{run2_id}/control"))
        .acting_as(&reviewer)
        .json(json!({"version":run2_version,"command":"pause"}))
        .await
        .assert_redirect();
    app.post(format!("{console}/{run2_id}/control"))
        .acting_as(&reviewer)
        .json(json!({"version":run2_version + 1,"command":"resume"}))
        .await
        .assert_redirect();
    let resume_lease: Value = app
        .post(format!("{issue_path}/lease"))
        .token(agent_token)
        .json(json!({"lease_ttl":180}))
        .await
        .assert_ok()
        .json();
    let resumed: Value = app
        .post(format!("/api/v1/agent-runs/{run2_id}/continuation"))
        .token(agent_token)
        .json(json!({"lease_id":resume_lease["id"],"observed_claims":0}))
        .await
        .assert_ok()
        .json();
    assert_eq!(resumed["execution_enabled"], true);
    let comment_prop: Value = app
        .post(&cmd2_url)
        .token(agent_token)
        .json(json!({
            "operation_key":"op-approved-comment",
            "expected_revision":run2["issue_revision"],
            "action":{"kind":"comment","body":"Resumed and approved comment"}
        }))
        .await
        .assert_status(202)
        .json();
    let comment_aid = comment_prop["approval_id"].as_i64().unwrap();
    app.post(format!("{console}/approvals/{comment_aid}"))
        .acting_as(&reviewer)
        .header("accept", "application/json")
        .json(json!({"version":1,"decision":"approved","reason":"Approve comment"}))
        .await
        .assert_ok();
    let comment_lease: Value = app
        .post(format!("{issue_path}/lease"))
        .token(agent_token)
        .json(json!({"lease_ttl":180}))
        .await
        .assert_ok()
        .json();
    app.post(format!("/api/v1/agent-runs/{run2_id}/continuation"))
        .token(agent_token)
        .json(json!({"lease_id":comment_lease["id"],"observed_claims":0}))
        .await
        .assert_ok();
    let applied_comment: Value = app
        .post(&cmd2_url)
        .token(agent_token)
        .json(json!({
            "operation_key":"op-approved-comment",
            "expected_revision":run2["issue_revision"],
            "action":{"kind":"comment","body":"Resumed and approved comment"}
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(applied_comment["code"], "applied");

    // 3. Stale drift between claim_continuation and commands must fail closed and retire the approval.
    let drift_issue: Value = app
        .post("/api/v1/issues")
        .token(&owner_token)
        .json(json!({
            "project_id":project.id,"issue_type_id":issue_type.id,
            "summary":"Before drift","assignee_id":issued["agent"]["user_id"]
        }))
        .await
        .assert_status(201)
        .json();
    let drift_key = drift_issue["key"].as_str().unwrap();
    let drift_lease1: Value = app
        .post(format!("/api/v1/issues/{drift_key}/lease"))
        .token(agent_token)
        .json(json!({"lease_ttl":180}))
        .await
        .assert_ok()
        .json();
    let drift_run: Value = app
        .post("/api/v1/agent-runs")
        .token(agent_token)
        .json(json!({"issue_id":drift_issue["id"],"lease_id":drift_lease1["id"]}))
        .await
        .assert_ok()
        .json();
    let drift_run_id = drift_run["id"].as_i64().unwrap();
    let drift_cmd = json!({
        "operation_key":"drift-edit",
        "expected_revision":drift_run["issue_revision"],
        "action":{"kind":"summary","summary":"After drift"}
    });
    let drift_prop: Value = app
        .post(format!("/api/v1/agent-runs/{drift_run_id}/commands"))
        .token(agent_token)
        .json(drift_cmd.clone())
        .await
        .assert_status(202)
        .json();
    let drift_aid = drift_prop["approval_id"].as_i64().unwrap();
    app.post(format!("{console}/approvals/{drift_aid}"))
        .acting_as(&reviewer)
        .header("accept", "application/json")
        .json(json!({"version":1,"decision":"approved","reason":"Approve before drift"}))
        .await
        .assert_ok();
    let drift_lease2: Value = app
        .post(format!("/api/v1/issues/{drift_key}/lease"))
        .token(agent_token)
        .json(json!({"lease_ttl":180}))
        .await
        .assert_ok()
        .json();
    app.post(format!("/api/v1/agent-runs/{drift_run_id}/continuation"))
        .token(agent_token)
        .json(json!({"lease_id":drift_lease2["id"],"observed_claims":0}))
        .await
        .assert_ok();

    // Change policy version after claim -> commands rejects with 409 and marks approval stale.
    app.patch(format!("{console}/policy"))
        .acting_as(&owner)
        .json(json!({"agent_account_id":null,"action":"summary","mode":"automatic","version":1}))
        .await
        .assert_redirect();
    app.post(format!("/api/v1/agent-runs/{drift_run_id}/commands"))
        .token(agent_token)
        .json(drift_cmd)
        .await
        .assert_status(409);
    app.assert_database_has("agent_run_approvals", json!({"id":drift_aid,"state":"stale"}))
        .await;
    app.assert_database_has("agent_runs", json!({"id":drift_run_id,"state":"stopped"}))
        .await;
    let drift_after: Value = app
        .get(format!("/api/v1/issues/{drift_key}"))
        .token(&owner_token)
        .await
        .assert_ok()
        .json();
    assert_eq!(drift_after["summary"], "Before drift");
    Ok(())
}

struct EnvRestore(Vec<(&'static str, Option<String>)>);

impl EnvRestore {
    fn set(vars: &[(&'static str, String)]) -> Self {
        let prev = vars.iter().map(|(k, _)| (*k, std::env::var(k).ok())).collect();
        for (k, v) in vars {
            // SAFETY: test binary runs with --test-threads=1.
            unsafe { std::env::set_var(k, v) };
        }
        Self(prev)
    }
}

impl Drop for EnvRestore {
    fn drop(&mut self) {
        for (k, prev) in &self.0 {
            // SAFETY: test binary runs with --test-threads=1.
            unsafe {
                match prev {
                    Some(v) => std::env::set_var(k, v),
                    None => std::env::remove_var(k),
                }
            }
        }
    }
}

async fn spawn_ollama_suggestion_server(body: Value) -> (u16, tokio::task::JoinHandle<()>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let json_body = serde_json::to_string(&body).unwrap();
    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let payload = json_body.clone();
            tokio::spawn(async move {
                let mut buf = [0_u8; 4096];
                let _ = socket.read(&mut buf).await;
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    payload.len(),
                    payload
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    (port, handle)
}

#[laravel::test(app = app::testing::create)]
async fn runner_suggestion_handoff_routes_through_approval_automatic_and_preview_inbox(
    app: Application,
) -> laravel::Result<()> {
    let ollama_response = json!({
        "done": true,
        "message": {"content": r#"{"command":{"kind":"summary","summary":"Runner refined summary"}}"#},
        "prompt_eval_count": 20,
        "eval_count": 10
    });
    let (port, server) = spawn_ollama_suggestion_server(ollama_response).await;
    let _env = EnvRestore::set(&[
        ("COMPASIFY_AGENT_RUNNER_ENABLED", "1".to_owned()),
        ("COMPASIFY_OLLAMA_PORT", port.to_string()),
    ]);

    let owner = User::factory().create().await?;
    let reviewer = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Runner Handoff Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: reviewer.id,
        role: OrgRole::Admin,
        joined_at: laravel::now(),
    })
    .await?;
    let owner_token = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(owner_token.as_bytes()));
    create!(PersonalApiToken {
        user_id: owner.id,
        name: "Runner handoff owner",
        token_prefix: &owner_token[..12],
        token_hash: &hash,
        scopes: DbJson(vec!["read".to_owned(), "write".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"RHND","name":"Runner Handoff","template":"scrum"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("RHND"))
        .await?
        .unwrap();
    let developers =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    let administrators =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Administrators"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: administrators.id,
        subject_type: SubjectType::User,
        subject_id: reviewer.id,
    })
    .await?;
    let issue_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();

    let issued: Value = app
        .post(format!("/projects/{}/agents", project.id))
        .acting_as(&owner)
        .json(json!({
            "name":"Runner agent","project_role_id":developers.id,"skills":[],"expires_in_days":30,
            "scopes":["read:issues","work:runs","work:events","write:issues"]
        }))
        .await
        .assert_status(201)
        .json();
    let agent_token = issued["plaintext_token"].as_str().unwrap();
    let agent_account_id = issued["agent"]["id"].as_i64().unwrap();
    let agent_user_id = issued["agent"]["user_id"].as_u64().unwrap();

    app.post("/api/v1/agent-events/subscriptions")
        .token(agent_token)
        .json(json!({"event_kind":"issue.assigned","enabled":true}))
        .await
        .assert_ok();
    let sub_id = laravel::db::query!(
        "SELECT id FROM agent_subscriptions WHERE agent_account_id = {agent_account_id} AND event_kind = 'issue.assigned'"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    app.patch(format!("/projects/{}/settings/agent-runtime/runner", project.id))
        .acting_as(&owner)
        .header("host", "localhost")
        .json(json!({
            "subscription_id":sub_id,"enabled":true,"provider":"ollama","model":"llama3.2","expected_version":0
        }))
        .await
        .assert_redirect();

    let console = format!("/projects/{}/agent-runs", project.id);

    // 1. Preview mode: issue untouched, suggestion visible in console & dismissible.
    let preview_issue: Value = app
        .post("/api/v1/issues")
        .token(&owner_token)
        .json(json!({
            "project_id":project.id,"issue_type_id":issue_type.id,
            "summary":"Preview draft issue","assignee_id":agent_user_id
        }))
        .await
        .assert_status(201)
        .json();
    app::services::agent_runner::tick().await?;
    let preview_check: Value = app
        .get(format!("/api/v1/issues/{}", preview_issue["key"].as_str().unwrap()))
        .token(&owner_token)
        .await
        .assert_ok()
        .json();
    assert_eq!(preview_check["summary"], "Preview draft issue");
    let inbox: Value = app
        .get(&console)
        .acting_as(&reviewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(inbox["suggestions"].as_array().unwrap().len(), 1);
    assert_eq!(inbox["suggestions"][0]["issue_key"], preview_issue["key"]);
    assert_eq!(inbox["suggestions"][0]["payload"]["summary"], "Runner refined summary");
    let preview_delivery_id = inbox["suggestions"][0]["delivery_id"].as_i64().unwrap();
    app.post(format!("{console}/suggestions/{preview_delivery_id}/dismiss"))
        .acting_as(&reviewer)
        .header("accept", "application/json")
        .await
        .assert_ok();
    let after_dismiss: Value = app
        .get(&console)
        .acting_as(&reviewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(after_dismiss["suggestions"].as_array().unwrap().is_empty());

    // 2. Approval mode: suggestion -> agent_run_approvals -> independent approve -> tick() executes as agent!
    for target in [Value::Null, issued["agent"]["id"].clone()] {
        app.patch(format!("{console}/policy"))
            .acting_as(&owner)
            .json(json!({"agent_account_id":target,"action":"summary","mode":"approval","version":0}))
            .await
            .assert_redirect();
    }
    let approval_issue: Value = app
        .post("/api/v1/issues")
        .token(&owner_token)
        .json(json!({
            "project_id":project.id,"issue_type_id":issue_type.id,
            "summary":"Approval runner issue","assignee_id":agent_user_id
        }))
        .await
        .assert_status(201)
        .json();
    let approval_key = approval_issue["key"].as_str().unwrap();
    app::services::agent_runner::tick().await?;
    let still_original: Value = app
        .get(format!("/api/v1/issues/{approval_key}"))
        .token(&owner_token)
        .await
        .assert_ok()
        .json();
    assert_eq!(still_original["summary"], "Approval runner issue");
    let queue: Value = app
        .get(&console)
        .acting_as(&reviewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(queue["approvals"].as_array().unwrap().len(), 1);
    let approval_id = queue["approvals"][0]["id"].as_i64().unwrap();
    // Sponsor cannot approve their own runner proposal.
    app.post(format!("{console}/approvals/{approval_id}"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({"version":1,"decision":"approved","reason":"Self approval"}))
        .await
        .assert_not_found();
    // Independent reviewer approves.
    app.post(format!("{console}/approvals/{approval_id}"))
        .acting_as(&reviewer)
        .header("accept", "application/json")
        .json(json!({"version":1,"decision":"approved","reason":"Approved runner proposal"}))
        .await
        .assert_ok();
    app::services::agent_runner::tick().await?;
    let applied_issue: Value = app
        .get(format!("/api/v1/issues/{approval_key}"))
        .token(&owner_token)
        .await
        .assert_ok()
        .json();
    assert_eq!(applied_issue["summary"], "Runner refined summary");
    let approval_issue_id = approval_issue["id"].as_u64().unwrap();
    app.assert_database_has("agent_runs", json!({"issue_id":approval_issue_id,"state":"stopped"}))
        .await;

    // 3. Approval mode + rejection stops run without mutating issue.
    let reject_issue: Value = app
        .post("/api/v1/issues")
        .token(&owner_token)
        .json(json!({
            "project_id":project.id,"issue_type_id":issue_type.id,
            "summary":"Reject runner issue","assignee_id":agent_user_id
        }))
        .await
        .assert_status(201)
        .json();
    app::services::agent_runner::tick().await?;
    let reject_queue: Value = app
        .get(&console)
        .acting_as(&reviewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let reject_aid = reject_queue["approvals"][0]["id"].as_i64().unwrap();
    app.post(format!("{console}/approvals/{reject_aid}"))
        .acting_as(&reviewer)
        .header("accept", "application/json")
        .json(json!({"version":1,"decision":"rejected","reason":"Not needed"}))
        .await
        .assert_ok();
    app::services::agent_runner::tick().await?;
    let rejected_check: Value = app
        .get(format!("/api/v1/issues/{}", reject_issue["key"].as_str().unwrap()))
        .token(&owner_token)
        .await
        .assert_ok()
        .json();
    assert_eq!(rejected_check["summary"], "Reject runner issue");

    // 4. Automatic mode: runner executes immediately under ActorType::Agent.
    for target in [Value::Null, issued["agent"]["id"].clone()] {
        app.patch(format!("{console}/policy"))
            .acting_as(&owner)
            .json(json!({"agent_account_id":target,"action":"summary","mode":"automatic","version":1}))
            .await
            .assert_redirect();
    }
    let auto_issue: Value = app
        .post("/api/v1/issues")
        .token(&owner_token)
        .json(json!({
            "project_id":project.id,"issue_type_id":issue_type.id,
            "summary":"Auto runner issue","assignee_id":agent_user_id
        }))
        .await
        .assert_status(201)
        .json();
    app::services::agent_runner::tick().await?;
    let auto_check: Value = app
        .get(format!("/api/v1/issues/{}", auto_issue["key"].as_str().unwrap()))
        .token(&owner_token)
        .await
        .assert_ok()
        .json();
    assert_eq!(auto_check["summary"], "Runner refined summary");

    server.abort();
    Ok(())
}
