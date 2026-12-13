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
            "scopes":["read:issues","work:runs","write:issues"]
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
    let blocked = laravel::db::query!("SELECT COUNT(*) FROM agent_run_continuations WHERE state = 'blocked'")
        .scalar::<i64>()
        .await?;
    assert_eq!(blocked, Some(1));
    let unchanged: Value = app.get(&issue_path).token(&owner_token).await.assert_ok().json();
    assert_eq!(unchanged["summary"], "Before");
    Ok(())
}
