#![cfg(feature = "agent-runtime")]

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{IssueType, PersonalApiToken, Project, ProjectMemory, ProjectRole, User};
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
        app.post(&cmd_path)
            .token(token)
            .json(command.clone())
            .await
            .assert_status(423);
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
            .filter(|e| e["reason_code"] == "execution_disabled")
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

    let unchanged: Value = app.get(&path).token(&owner_token).await.assert_ok().json();
    assert_eq!(unchanged["summary"], "Original");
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
