#![cfg(feature = "agent-runtime")]

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{IssueType, PersonalApiToken, Project, ProjectMemory, ProjectRole, User, WorkflowTransition};
use laravel::db::Json as DbJson;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

#[laravel::test(app = app::testing::create)]
async fn assigned_agent_run_binds_lease_and_keeps_domain_execution_closed(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Run Ledger Org", None).await?;
    let owner_token = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(owner_token.as_bytes()));
    create!(PersonalApiToken {
        user_id: owner.id,
        name: "Run ledger owner test token",
        token_prefix: &owner_token[..12],
        token_hash: &hash,
        scopes: DbJson(vec!["read".to_owned(), "write".to_owned(), "work:runs".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"RUN","name":"Run Ledger","template":"scrum"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("RUN"))
        .await?
        .unwrap();
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
        .await?
        .unwrap();
    let issue_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let agent: Value = app
        .post(format!("/projects/{}/agents", project.id))
        .acting_as(&owner)
        .json(
            json!({"name":"Ledger agent","project_role_id":role.id,"skills":[],"expires_in_days":30,
            "scopes":["work:runs","read:issues","read:projects","write:issues"]}),
        )
        .await
        .assert_status(201)
        .json();
    let token = agent["plaintext_token"].as_str().unwrap();
    let issue: Value = app
        .post("/api/v1/issues")
        .token(&owner_token)
        .json(json!({"project_id":project.id,"issue_type_id":issue_type.id,
            "summary":"Original","assignee_id":agent["agent"]["user_id"]}))
        .await
        .assert_status(201)
        .json();
    let path = format!("/api/v1/issues/{}", issue["key"].as_str().unwrap());
    let lease: Value = app
        .post(format!("{path}/lease"))
        .token(token)
        .json(json!({"lease_ttl":3600}))
        .await
        .assert_ok()
        .json();
    let start = json!({"issue_id":issue["id"],"lease_id":lease["id"]});
    app.post("/api/v1/agent-runs")
        .token(&owner_token)
        .json(start.clone())
        .await
        .assert_status(403);
    let run: Value = app
        .post("/api/v1/agent-runs")
        .token(token)
        .json(start.clone())
        .await
        .assert_ok()
        .json();
    let replay: Value = app
        .post("/api/v1/agent-runs")
        .token(token)
        .json(start)
        .await
        .assert_ok()
        .json();
    assert_eq!(replay["id"], run["id"]);
    let run_path = format!("/api/v1/agent-runs/{}", run["id"]);
    let cmd_path = format!("{run_path}/commands");

    let mut memory = create!(ProjectMemory {
        project_id: project.id,
        author_id: Some(owner.id),
        category: "runbook",
        content: "Approved context",
        source_ref: "test",
        confidence: 100,
        version: 1,
        state: "approved",
        pinned: false,
        expires_at: None,
    })
    .await?;
    let context_path = format!("{run_path}/memories/{}", memory.id);
    let context: Value = app.get(&context_path).token(token).await.assert_ok().json();
    assert_eq!(context["content"], "Approved context");
    let before_revoke: Value = app.get(&run_path).token(token).await.assert_ok().json();
    assert_eq!(before_revoke["events"][0]["reference_id"], memory.id);
    update!(memory {
        source_ref: format!("issue:{}", issue["id"])
    })
    .await?;
    app.get(&context_path).token(token).await.assert_ok();

    // Stored issue keys cannot prove identity, even to reviewers.
    update!(memory {
        source_ref: format!("issue:{}", issue["key"].as_str().unwrap())
    })
    .await?;
    app.get(&context_path).token(token).await.assert_not_found();
    let hidden: Value = app.get(&run_path).token(token).await.assert_ok().json();
    assert!(
        hidden["events"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["event_kind"] != "memory_read")
    );
    let console: Value = app
        .get(format!("/projects/{}/agent-runs?focus_run={}", project.id, run["id"]))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(console["events"], hidden["events"]);

    // A readable page still needs the agent's explicit read:docs grant.
    let page: Value = app
        .post(format!("/projects/{}/docs", project.id))
        .acting_as(&owner)
        .json(json!({"title":"Run source","access":"private"}))
        .await
        .assert_created()
        .json();
    app.post(format!("/docs/{}/shares", page["id"]))
        .acting_as(&owner)
        .json(json!({"subject_type":"project_role","subject_id":role.id,"role":"viewer"}))
        .await
        .assert_ok();
    update!(memory {
        source_ref: format!("doc:{}", page["id"])
    })
    .await?;
    app.get(&context_path).token(token).await.assert_not_found();
    let hidden_doc: Value = app.get(&run_path).token(token).await.assert_ok().json();
    assert_eq!(hidden_doc["events"], hidden["events"]);
    let visible_doc: Value = app
        .get(format!("/projects/{}/agent-runs?focus_run={}", project.id, run["id"]))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(visible_doc["events"][0]["reference_id"], memory.id);

    update!(memory {
        source_ref: "test",
        state: "revoked"
    })
    .await?;
    app.get(&context_path).token(token).await.assert_not_found();

    let command = json!({"operation_key":"summary-1","expected_revision":run["issue_revision"],
        "action":{"kind":"summary","summary":"Never store this command body"}});
    let preview: Value = app
        .post(&cmd_path)
        .token(token)
        .json(command.clone())
        .await
        .assert_ok()
        .json();
    assert_eq!(preview["code"], "preview");
    assert_eq!(preview["preview"]["before"], "Original");
    for target in [Value::Null, agent["agent"]["id"].clone()] {
        app.patch(format!("/projects/{}/agent-runs/policy", project.id))
            .acting_as(&owner)
            .json(json!({"agent_account_id":target,"action":"summary","mode":"automatic","version":0}))
            .await
            .assert_redirect();
    }
    for _ in 0..2 {
        let applied: Value = app
            .post(&cmd_path)
            .token(token)
            .json(command.clone())
            .await
            .assert_ok()
            .json();
        assert_eq!(applied["code"], "applied");
    }
    let mut changed = command.clone();
    changed["action"]["summary"] = json!("Different summary");
    app.post(&cmd_path).token(token).json(changed).await.assert_status(409);
    let mut comment = command.clone();
    comment["action"] = json!({"kind":"comment","body":"No comment scope"});
    app.post(&cmd_path).token(token).json(comment).await.assert_status(403);
    let detail: Value = app.get(&run_path).token(token).await.assert_ok().json();
    assert_eq!(
        detail["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["reason_code"] == "applied")
            .count(),
        1
    );
    assert!(!detail.to_string().contains("Never store this command body"));
    let visible = detail["events"].as_array().unwrap();
    assert!(visible.iter().all(|event| event["event_kind"] != "memory_read"));
    assert_eq!(visible[0]["sequence"], visible.len());
    let timeline: Value = app
        .get(format!("/projects/{}/agent-runs?focus_run={}", project.id, run["id"]))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(timeline["events"], detail["events"]);

    // Make the last row of the page a memory read, then revoke its source.
    let run_id = run["id"].as_i64().unwrap();
    let reference = memory.id as i64;
    update!(memory { state: "approved" }).await?;
    laravel::db::query!("INSERT INTO agent_run_events(run_id,sequence,event_kind,reference_id,created_at)
        SELECT {run_id},base+n,CASE WHEN n=1 THEN 'memory_read' ELSE 'tool_result' END,
        CASE WHEN n=1 THEN {reference}::bigint END,stamp FROM generate_series(1,25) n
        CROSS JOIN (SELECT max(sequence) base,max(created_at) stamp FROM agent_run_events WHERE run_id={run_id}) last_event")
        .statement().await?;
    let url = format!("/projects/{}/agent-runs?focus_run={run_id}", project.id);
    let first: Value = app
        .get(url.clone())
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(first["events"][24]["reference_id"], memory.id);
    let cursor = first["eventNext"].as_i64().unwrap();
    update!(memory { state: "revoked" }).await?;
    let older: Value = app
        .get(format!("{url}&event_before={cursor}"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(older["events"], timeline["events"]);

    let child: Value = app
        .post(format!("{path}/subtasks"))
        .token(&owner_token)
        .json(json!({"summary":"Explicitly assigned subtask","assignee_id":agent["agent"]["user_id"]}))
        .await
        .assert_status(201)
        .json();
    let sublease: Value = app
        .post(format!("/api/v1/issues/{}/lease", child["key"].as_str().unwrap()))
        .token(token)
        .json(json!({"lease_ttl":180}))
        .await
        .assert_ok()
        .json();
    app.post("/api/v1/agent-runs")
        .token(token)
        .json(json!({"issue_id":child["id"],"lease_id":sublease["id"]}))
        .await
        .assert_ok();

    let updated: Value = app.get(&path).token(&owner_token).await.assert_ok().json();
    assert_eq!(updated["summary"], "Never store this command body");
    let project_preference = format!("/projects/{}/settings/agent-runtime", project.id);
    app.patch(&project_preference)
        .acting_as(&owner)
        .json(json!({"enabled":false}))
        .await
        .assert_redirect();
    app.get(&run_path).token(token).await.assert_status(403);
    app.patch("/profile/agent-runtime")
        .acting_as(&owner)
        .json(json!({"enabled":true}))
        .await
        .assert_redirect();
    app.post(&cmd_path)
        .token(token)
        .json(command.clone())
        .await
        .assert_status(403);
    app.patch(&project_preference)
        .acting_as(&owner)
        .json(json!({"enabled":true}))
        .await
        .assert_redirect();
    let historic: Value = app.get(&run_path).token(token).await.assert_ok().json();
    assert_eq!(historic["admission_current"], false);
    app.post(&cmd_path)
        .token(token)
        .json(command.clone())
        .await
        .assert_status(409);

    app.patch("/profile/agent-runtime")
        .acting_as(&owner)
        .json(json!({"enabled":false}))
        .await
        .assert_redirect();
    app.get(&run_path).token(token).await.assert_status(403);
    app.patch("/profile/agent-runtime")
        .acting_as(&owner)
        .json(json!({"enabled":true}))
        .await
        .assert_redirect();
    app.post(&cmd_path)
        .token(token)
        .json(command.clone())
        .await
        .assert_status(409);

    app.patch(format!("{path}/lease"))
        .token(token)
        .json(json!({"lease_ttl":0,"lease_id":lease["id"]}))
        .await
        .assert_ok();
    app.post(&cmd_path).token(token).json(command).await.assert_status(409);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn automatic_comment_transition_and_summary_rollback_enforce_scopes_and_revision(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Exec Org", None).await?;
    let owner_token = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(owner_token.as_bytes()));
    create!(PersonalApiToken {
        user_id: owner.id,
        name: "Exec owner token",
        token_prefix: &owner_token[..12],
        token_hash: &hash,
        scopes: DbJson(vec!["read".to_owned(), "write".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"EXEC","name":"Exec Project","template":"scrum"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("EXEC"))
        .await?
        .unwrap();
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
        .await?
        .unwrap();
    let issue_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let agent: Value = app
        .post(format!("/projects/{}/agents", project.id))
        .acting_as(&owner)
        .json(json!({
            "name":"Exec agent","project_role_id":role.id,"skills":[],"expires_in_days":30,
            "scopes":["work:runs","read:issues","write:issues","write:comments"]
        }))
        .await
        .assert_status(201)
        .json();
    let token = agent["plaintext_token"].as_str().unwrap();

    for action in ["summary", "comment", "transition"] {
        for target in [Value::Null, agent["agent"]["id"].clone()] {
            app.patch(format!("/projects/{}/agent-runs/policy", project.id))
                .acting_as(&owner)
                .json(json!({"agent_account_id":target,"action":action,"mode":"automatic","version":0}))
                .await
                .assert_redirect();
        }
    }

    let issue: Value = app
        .post("/api/v1/issues")
        .token(&owner_token)
        .json(json!({
            "project_id":project.id,"issue_type_id":issue_type.id,
            "summary":"Initial summary","assignee_id":agent["agent"]["user_id"]
        }))
        .await
        .assert_status(201)
        .json();
    let issue_key = issue["key"].as_str().unwrap();
    let issue_path = format!("/api/v1/issues/{issue_key}");
    let lease: Value = app
        .post(format!("{issue_path}/lease"))
        .token(token)
        .json(json!({"lease_ttl":3600}))
        .await
        .assert_ok()
        .json();
    let run: Value = app
        .post("/api/v1/agent-runs")
        .token(token)
        .json(json!({"issue_id":issue["id"],"lease_id":lease["id"]}))
        .await
        .assert_ok()
        .json();
    let run_id = run["id"].as_i64().unwrap();
    let cmd_path = format!("/api/v1/agent-runs/{run_id}/commands");

    // 1. Summary edit + rollback
    let applied: Value = app
        .post(&cmd_path)
        .token(token)
        .json(json!({
            "operation_key":"sum-1","expected_revision":run["issue_revision"],
            "action":{"kind":"summary","summary":"Updated by agent"}
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(applied["code"], "applied");
    let current: Value = app.get(&issue_path).token(&owner_token).await.assert_ok().json();
    assert_eq!(current["summary"], "Updated by agent");

    // Rollback restores original summary; second rollback conflicts.
    app.post(format!("/projects/{}/agent-runs/{run_id}/rollback-summary", project.id))
        .acting_as(&owner)
        .await
        .assert_redirect();
    let restored: Value = app.get(&issue_path).token(&owner_token).await.assert_ok().json();
    assert_eq!(restored["summary"], "Initial summary");
    app.post(format!("/projects/{}/agent-runs/{run_id}/rollback-summary", project.id))
        .acting_as(&owner)
        .await
        .assert_status(409);

    // 2. Comment + idempotent replay
    let refreshed: Value = app
        .get(format!("/api/v1/agent-runs/{run_id}"))
        .token(token)
        .await
        .assert_ok()
        .json();
    for _ in 0..2 {
        let res: Value = app
            .post(&cmd_path)
            .token(token)
            .json(json!({
                "operation_key":"cmt-1","expected_revision":refreshed["issue_revision"],
                "action":{"kind":"comment","body":"Automated triage note"}
            }))
            .await
            .assert_ok()
            .json();
        assert_eq!(res["code"], "applied");
    }
    let issue_id = issue["id"].as_i64().unwrap();
    assert_eq!(
        laravel::db::query!("SELECT COUNT(*) FROM comments WHERE issue_id = {issue_id}")
            .scalar::<i64>()
            .await?,
        Some(1)
    );

    // 3. Transition (rejects transitions with post-functions, executes clean transition)
    let refreshed: Value = app
        .get(format!("/api/v1/agent-runs/{run_id}"))
        .token(token)
        .await
        .assert_ok()
        .json();
    let transitions_res: Value = app
        .get(format!("{issue_path}/transitions"))
        .token(token)
        .await
        .assert_ok()
        .json();
    let transition = transitions_res["transitions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| {
            t["allowed"] == true
                && t["requires_screen"] == false
                && t["requires_comment"] == false
                && t["handoff"].is_null()
        })
        .unwrap();
    let tid = transition["id"].as_u64().unwrap();
    let target_status = transition["to_status_id"].as_u64().unwrap();
    // Default bootstrap transition has post_functions and must be rejected (422).
    app.post(&cmd_path)
        .token(token)
        .json(json!({
            "operation_key":"tr-postfn","expected_revision":refreshed["issue_revision"],
            "action":{"kind":"transition","transition_id":tid}
        }))
        .await
        .assert_status(422);
    let mut stored_transition = WorkflowTransition::find_or_fail(tid).await?;
    update!(stored_transition {
        post_functions: json!([])
    })
    .await?;
    let res: Value = app
        .post(&cmd_path)
        .token(token)
        .json(json!({
            "operation_key":"tr-1","expected_revision":refreshed["issue_revision"],
            "action":{"kind":"transition","transition_id":tid}
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(res["code"], "applied");
    let transitioned: Value = app.get(&issue_path).token(&owner_token).await.assert_ok().json();
    assert_eq!(transitioned["status_id"].as_u64(), Some(target_status));
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn lease_takeover_and_concurrent_revocation_fail_closed(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Takeover Org", None).await?;
    let owner_token = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(owner_token.as_bytes()));
    create!(PersonalApiToken {
        user_id: owner.id,
        name: "Takeover owner token",
        token_prefix: &owner_token[..12],
        token_hash: &hash,
        scopes: DbJson(vec!["read".to_owned(), "write".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"TKV","name":"Takeover","template":"scrum"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("TKV"))
        .await?
        .unwrap();
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
        .await?
        .unwrap();
    let issue_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let agent: Value = app
        .post(format!("/projects/{}/agents", project.id))
        .acting_as(&owner)
        .json(json!({
            "name":"Takeover agent","project_role_id":role.id,"skills":[],"expires_in_days":30,
            "scopes":["work:runs","work:events","read:issues","write:issues"]
        }))
        .await
        .assert_status(201)
        .json();
    let token = agent["plaintext_token"].as_str().unwrap();
    let account_id = agent["agent"]["id"].as_i64().unwrap();
    for target in [Value::Null, agent["agent"]["id"].clone()] {
        app.patch(format!("/projects/{}/agent-runs/policy", project.id))
            .acting_as(&owner)
            .json(json!({"agent_account_id":target,"action":"summary","mode":"automatic","version":0}))
            .await
            .assert_redirect();
    }

    let issue: Value = app
        .post("/api/v1/issues")
        .token(&owner_token)
        .json(json!({
            "project_id":project.id,"issue_type_id":issue_type.id,
            "summary":"Takeover base","assignee_id":agent["agent"]["user_id"]
        }))
        .await
        .assert_status(201)
        .json();
    let issue_key = issue["key"].as_str().unwrap();
    let lease_url = format!("/api/v1/issues/{issue_key}/lease");

    // 1. Lease takeover: competing lease is blocked while active; after expiry a new run supersedes R1.
    let lease1: Value = app
        .post(&lease_url)
        .token(token)
        .json(json!({"lease_ttl":60}))
        .await
        .assert_ok()
        .json();
    app.post(&lease_url)
        .token(token)
        .json(json!({"lease_ttl":60}))
        .await
        .assert_status(409);
    let r1: Value = app
        .post("/api/v1/agent-runs")
        .token(token)
        .json(json!({"issue_id":issue["id"],"lease_id":lease1["id"]}))
        .await
        .assert_ok()
        .json();
    app.travel(61.seconds());
    let lease2: Value = app
        .post(&lease_url)
        .token(token)
        .json(json!({"lease_ttl":300}))
        .await
        .assert_ok()
        .json();
    let r2: Value = app
        .post("/api/v1/agent-runs")
        .token(token)
        .json(json!({"issue_id":issue["id"],"lease_id":lease2["id"]}))
        .await
        .assert_ok()
        .json();
    assert_ne!(r1["id"], r2["id"]);
    assert_eq!(r2["root_run_id"], r1["root_run_id"]);
    app.assert_database_has("agent_runs", json!({"id":r1["id"], "state":"stopped"}))
        .await;
    app.post(format!("/api/v1/agent-runs/{}/commands", r1["id"]))
        .token(token)
        .json(json!({
            "operation_key":"stale-r1","expected_revision":r1["issue_revision"],
            "action":{"kind":"summary","summary":"Should not apply"}
        }))
        .await
        .assert_status(409);

    // 2. Concurrent account revocation vs command & event claim
    app.post("/api/v1/agent-events/subscriptions")
        .token(token)
        .json(json!({"event_kind":"issue.assigned","enabled":true}))
        .await
        .assert_ok();
    let issue2: Value = app
        .post("/api/v1/issues")
        .token(&owner_token)
        .json(json!({
            "project_id":project.id,"issue_type_id":issue_type.id,
            "summary":"Concurrent target","assignee_id":agent["agent"]["user_id"]
        }))
        .await
        .assert_status(201)
        .json();
    let ready: Value = app
        .get("/api/v1/agent-events/ready")
        .token(token)
        .await
        .assert_ok()
        .json();
    let delivery_id = ready["data"][0]["delivery_id"].as_i64().unwrap();

    let revoke_req = app
        .delete(format!("/projects/{}/agents/{account_id}", project.id))
        .acting_as(&owner);
    let cmd_req = app
        .post(format!("/api/v1/agent-runs/{}/commands", r2["id"]))
        .token(token)
        .json(json!({
            "operation_key":"race-cmd","expected_revision":r2["issue_revision"],
            "action":{"kind":"summary","summary":"Race summary"}
        }));
    let claim_req = app
        .post("/api/v1/agent-events/claim")
        .token(token)
        .json(json!({"delivery_id":delivery_id,"attempts":0}));

    let (revoke_res, cmd_res, claim_res) = tokio::join!(revoke_req, cmd_req, claim_req);
    revoke_res.assert_status(204);
    assert!(matches!(cmd_res.status().as_u16(), 200 | 401 | 403 | 404 | 409));
    assert!(matches!(claim_res.status().as_u16(), 200 | 401 | 403 | 404 | 409));
    if cmd_res.status().as_u16() != 200 {
        let unchanged: Value = app
            .get(format!("/api/v1/issues/{issue_key}"))
            .token(&owner_token)
            .await
            .assert_ok()
            .json();
        assert_eq!(unchanged["summary"], "Takeover base");
    }
    // After revocation commits, all token calls and runs must fail closed.
    app.assert_database_has("agent_runs", json!({"id":r2["id"], "state":"stopped"}))
        .await;
    app.post(format!("/api/v1/agent-runs/{}/commands", r2["id"]))
        .token(token)
        .json(json!({
            "operation_key":"after-revoke","expected_revision":r2["issue_revision"],
            "action":{"kind":"summary","summary":"After revoke"}
        }))
        .await
        .assert_status(401);
    app.post("/api/v1/agent-events/claim")
        .token(token)
        .json(json!({"delivery_id":delivery_id,"attempts":0}))
        .await
        .assert_status(401);
    assert_eq!(issue2["summary"], "Concurrent target");
    Ok(())
}

struct EnvRestore(Vec<(&'static str, Option<String>)>);

impl EnvRestore {
    fn set(vars: &[(&'static str, &str)]) -> Self {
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

#[laravel::test(app = app::testing::create)]
async fn mcp_http_enforces_headers_origins_and_cross_tenant_denials(app: Application) -> laravel::Result<()> {
    let _env = EnvRestore::set(&[
        ("COMPASIFY_MCP_HTTP_ENABLED", "1"),
        ("COMPASIFY_MCP_LOOPBACK_HTTP", "1"),
        ("COMPASIFY_MCP_ALLOWED_ORIGINS", "https://allowed.example"),
    ]);

    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "MCP Org", None).await?;
    let owner_token = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(owner_token.as_bytes()));
    create!(PersonalApiToken {
        user_id: owner.id,
        name: "MCP owner token",
        token_prefix: &owner_token[..12],
        token_hash: &hash,
        scopes: DbJson(vec!["read".to_owned(), "write".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"MCPA","name":"Project A","template":"scrum"}))
        .await
        .assert_redirect();
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"MCPB","name":"Project B","template":"scrum"}))
        .await
        .assert_redirect();
    let project_a = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("MCPA"))
        .await?
        .unwrap();
    let project_b = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("MCPB"))
        .await?
        .unwrap();
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
        .await?
        .unwrap();
    let issue_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();

    let agent_a: Value = app
        .post(format!("/projects/{}/agents", project_a.id))
        .acting_as(&owner)
        .json(json!({
            "name":"MCP Agent A","project_role_id":role.id,"skills":[],"expires_in_days":30,
            "scopes":["work:runs","read:issues","write:issues"]
        }))
        .await
        .assert_status(201)
        .json();
    let token_a = agent_a["plaintext_token"].as_str().unwrap();

    let agent_b: Value = app
        .post(format!("/projects/{}/agents", project_b.id))
        .acting_as(&owner)
        .json(json!({
            "name":"MCP Agent B","project_role_id":role.id,"skills":[],"expires_in_days":30,
            "scopes":["work:runs","read:issues","write:issues"]
        }))
        .await
        .assert_status(201)
        .json();
    let token_b = agent_b["plaintext_token"].as_str().unwrap();

    let issue_b: Value = app
        .post("/api/v1/issues")
        .token(&owner_token)
        .json(json!({
            "project_id":project_b.id,"issue_type_id":issue_type.id,
            "summary":"Cross-tenant B","assignee_id":agent_b["agent"]["user_id"]
        }))
        .await
        .assert_status(201)
        .json();
    let lease_b: Value = app
        .post(format!("/api/v1/issues/{}/lease", issue_b["key"].as_str().unwrap()))
        .token(token_b)
        .json(json!({"lease_ttl":120}))
        .await
        .assert_ok()
        .json();
    let run_b: Value = app
        .post("/api/v1/agent-runs")
        .token(token_b)
        .json(json!({"issue_id":issue_b["id"],"lease_id":lease_b["id"]}))
        .await
        .assert_ok()
        .json();

    let init_body = json!({
        "jsonrpc":"2.0","id":1,"method":"initialize",
        "params":{"protocolVersion":"2025-06-18"}
    });

    // GET /mcp -> 405 Allow: POST
    app.get("/mcp")
        .header("host", "localhost")
        .await
        .assert_status(405)
        .assert_header("allow", "POST");

    // Disallowed Origin -> 403
    app.post("/mcp")
        .token(token_a)
        .header("host", "localhost")
        .header("origin", "https://evil.example")
        .header("accept", "application/json, text/event-stream")
        .header("content-type", "application/json")
        .body(init_body.to_string())
        .await
        .assert_status(403);

    // Missing text/event-stream in Accept -> 406
    app.post("/mcp")
        .token(token_a)
        .header("host", "localhost")
        .header("origin", "https://allowed.example")
        .header("accept", "application/json")
        .header("content-type", "application/json")
        .body(init_body.to_string())
        .await
        .assert_status(406);

    // Query string or Mcp-Session-Id -> 400
    app.post("/mcp?session=1")
        .token(token_a)
        .header("host", "localhost")
        .header("origin", "https://allowed.example")
        .header("accept", "application/json, text/event-stream")
        .header("content-type", "application/json")
        .body(init_body.to_string())
        .await
        .assert_status(400);
    app.post("/mcp")
        .token(token_a)
        .header("host", "localhost")
        .header("origin", "https://allowed.example")
        .header("mcp-session-id", "abc")
        .header("accept", "application/json, text/event-stream")
        .header("content-type", "application/json")
        .body(init_body.to_string())
        .await
        .assert_status(400);

    // Missing Mcp-Protocol-Version on tools/list -> 400
    app.post("/mcp")
        .token(token_a)
        .header("host", "localhost")
        .header("origin", "https://allowed.example")
        .header("accept", "application/json, text/event-stream")
        .header("content-type", "application/json")
        .body(json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}).to_string())
        .await
        .assert_status(400);

    // Valid initialize + tools/list
    let init_res: Value = app
        .post("/mcp")
        .token(token_a)
        .header("host", "localhost")
        .header("origin", "https://allowed.example")
        .header("accept", "application/json, text/event-stream")
        .header("content-type", "application/json")
        .body(init_body.to_string())
        .await
        .assert_ok()
        .json();
    assert_eq!(init_res["result"]["protocolVersion"], "2025-06-18");

    // Cross-tenant tool calls: Agent A cannot read or start Project B run/issue.
    let cross_status: Value = app
        .post("/mcp")
        .token(token_a)
        .header("host", "localhost")
        .header("origin", "https://allowed.example")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-06-18")
        .header("content-type", "application/json")
        .body(
            json!({
                "jsonrpc":"2.0","id":3,"method":"tools/call",
                "params":{"name":"agent_run_status","arguments":{"run_id":run_b["id"]}}
            })
            .to_string(),
        )
        .await
        .assert_ok()
        .json();
    assert_eq!(cross_status["result"]["isError"], true);

    let cross_start: Value = app
        .post("/mcp")
        .token(token_a)
        .header("host", "localhost")
        .header("origin", "https://allowed.example")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-06-18")
        .header("content-type", "application/json")
        .body(
            json!({
                "jsonrpc":"2.0","id":4,"method":"tools/call",
                "params":{"name":"agent_run_start","arguments":{"issue_id":issue_b["id"],"lease_id":lease_b["id"]}}
            })
            .to_string(),
        )
        .await
        .assert_ok()
        .json();
    assert_eq!(cross_start["result"]["isError"], true);
    Ok(())
}
