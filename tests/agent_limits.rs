use app::services::agent_limits::{Admission, Outcome, reserve, settle};
use laravel::testing::prelude::*;

#[laravel::test(app = app::testing::create)]
async fn upper_bound_is_reserved_for_account_and_project_and_settled_once(_app: Application) -> laravel::Result<()> {
    assert_eq!(reserve(512, 10, "first", 40_000).await?, Admission::Reserved);
    assert_eq!(reserve(512, 10, "first", 40_000).await?, Admission::AlreadyReserved);
    assert_eq!(reserve(512, 11, "blocked", 10_001).await?, Admission::BudgetExhausted);
    assert!(settle(512, 10, "first", Outcome::Success { actual: 900 }).await?);
    assert!(!settle(512, 10, "first", Outcome::Success { actual: 0 }).await?);
    assert_eq!(reserve(512, 11, "second", 49_100).await?, Admission::Reserved);
    assert!(settle(512, 11, "second", Outcome::Unknown).await?);
    assert_eq!(
        reserve(512, 12, "unknown-retained", 1).await?,
        Admission::BudgetExhausted
    );
    assert_eq!(reserve(513, 11, "independent", 1).await?, Admission::Reserved);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn five_consecutive_failed_steps_open_the_account_circuit(_app: Application) -> laravel::Result<()> {
    for n in 1..=5 {
        let operation = format!("failure-{n}");
        assert_eq!(reserve(515, 15, &operation, 100).await?, Admission::Reserved);
        assert!(settle(515, 15, &operation, Outcome::Failed { actual: Some(0) }).await?);
    }
    assert_eq!(reserve(515, 15, "sixth", 100).await?, Admission::CircuitOpen);
    assert_eq!(reserve(515, 16, "different-account", 100).await?, Admission::Reserved);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn external_recovery_does_not_close_the_provider_breaker(app: Application) -> laravel::Result<()> {
    use app::services::agent_limits::admit_consumer;
    for n in 1..=5 {
        let operation = format!("timeout-{n}");
        assert_eq!(reserve(518, 16, &operation, 100).await?, Admission::Reserved);
        assert!(settle(518, 16, &operation, Outcome::Unknown).await?);
    }
    assert_eq!(admit_consumer(518, 16).await.unwrap_err().status().as_u16(), 429);
    app.travel(61.seconds());
    // This account has no active built-in subscription to supply a probe.
    admit_consumer(518, 16).await?;
    assert_eq!(reserve(518, 16, "probe", 100).await?, Admission::Reserved);
    assert_eq!(reserve(518, 16, "concurrent", 100).await?, Admission::CircuitOpen);
    assert_eq!(admit_consumer(518, 16).await.unwrap_err().status().as_u16(), 429);
    assert!(settle(518, 16, "probe", Outcome::Success { actual: 100 }).await?);
    assert_eq!(reserve(518, 16, "after-close", 100).await?, Admission::Reserved);
    Ok(())
}

#[cfg(feature = "agent-runtime")]
#[laravel::test(app = app::testing::create)]
async fn last_retry_redrive_runner_expiry_and_retention_use_the_same_terminal_clock(
    app: Application,
) -> laravel::Result<()> {
    use app::actions::organizations::bootstrap::create_organization_with_defaults;
    use app::models::{AgentDelivery, IssueType, PersonalApiToken, Project, ProjectRole, User};
    use laravel::db;
    use laravel::model::create;
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};

    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Delivery lifecycle", None).await?;
    let key = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(key.as_bytes()));
    create!(PersonalApiToken {
        user_id: owner.id,
        name: "Delivery fixture",
        token_prefix: &key[..12],
        token_hash: hash,
        scopes: db::Json(vec!["read".to_owned(), "write".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"DLQ","name":"Delivery lifecycle","template":"scrum"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("DLQ"))
        .await?
        .unwrap();
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
        .await?
        .unwrap();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let agent: Value = app
        .post(format!("/projects/{}/agents", project.id))
        .acting_as(&owner)
        .json(
            json!({"name":"Consumer","project_role_id":role.id,"skills":[],"expires_in_days":30,
            "scopes":["work:events","read:issues"]}),
        )
        .await
        .assert_created()
        .json();
    let token = agent["plaintext_token"].as_str().unwrap();
    app.post("/api/v1/agent-events/subscriptions")
        .token(token)
        .json(json!({"event_kind":"issue.assigned","enabled":true}))
        .await
        .assert_ok();
    app.post("/api/v1/issues").token(&key).json(json!({
        "project_id":project.id,"issue_type_id":task.id,"summary":"One attempt","assignee_id":agent["agent"]["user_id"]
    })).await.assert_created();
    let ready = "/api/v1/agent-events/ready";
    let claim = "/api/v1/agent-events/claim";
    let data: Value = app.get(ready).token(token).await.assert_ok().json();
    let id = data["data"][0]["delivery_id"].as_i64().unwrap();
    db::query!("UPDATE agent_deliveries SET attempt_cap = 1 WHERE id = {id}")
        .update()
        .await?;
    let first: Value = app
        .post(claim)
        .token(token)
        .json(json!({"delivery_id":id,"attempts":0}))
        .await
        .assert_ok()
        .json();
    app.post("/api/v1/agent-events/settle")
        .token(token)
        .json(json!({"delivery_id":id,"receipt":first["receipt"],"outcome":"retry"}))
        .await
        .assert_status(409);
    let dead = AgentDelivery::find_or_fail(id as u64).await?;
    assert_eq!(dead.terminal_reason.as_deref(), Some("last_retry"));
    assert!(dead.terminal_at.is_some() && dead.receipt_hash.is_none());
    assert_eq!(AgentDelivery::sweep_exhausted().await?, 0);
    let path = format!("/projects/{}/agent-runs/dead-letters/{id}/redrive", project.id);
    let body = json!({"attempts":1,"reason":"Reviewed the exhausted delivery"});
    app.post(&path).acting_as(&owner).json(body).await.assert_redirect();
    assert_eq!(
        db::query!("SELECT COUNT(*) FROM agent_delivery_redrive_audit WHERE delivery_id = {id}")
            .scalar::<i64>()
            .await?,
        Some(1)
    );
    let redriven = AgentDelivery::find_or_fail(id as u64).await?;
    assert_eq!(redriven.attempt_base, 1);
    assert!(redriven.terminal_at.is_none());

    // Simulate a lost worker at the cap. No provider, network or live credentials.
    let now = laravel::now().timestamp().as_second();
    db::query!("UPDATE agent_deliveries SET attempts = attempts + 1 WHERE id = {id}")
        .update()
        .await?;
    db::query!(
        "INSERT INTO agent_runner_steps (delivery_id,subscription_id,project_id,account_id,credential_id,work_lease_id,
         delivery_attempt,settings_project_generation,settings_sponsor_generation,binding_version,issue_revision,phase,started_at)
         SELECT d.id,d.agent_subscription_id,a.project_id,a.id,a.token_id,0,d.attempts,0,0,1,'fixture','reserved',{now}
         FROM agent_deliveries d JOIN agent_subscriptions s ON s.id = d.agent_subscription_id
         JOIN agent_accounts a ON a.id = s.agent_account_id WHERE d.id = {id}"
    ).insert().await?;
    app.post(claim)
        .token(token)
        .json(json!({"delivery_id":id,"attempts":2}))
        .await
        .assert_status(409);
    assert_eq!(AgentDelivery::sweep_exhausted().await?, 1);
    assert_eq!(AgentDelivery::sweep_exhausted().await?, 0);
    let unknown = AgentDelivery::find_or_fail(id as u64).await?;
    assert_eq!(unknown.terminal_reason.as_deref(), Some("runner_unknown"));
    db::query!("UPDATE agent_runner_steps SET phase = 'unknown' WHERE delivery_id = {id}")
        .update()
        .await?;
    app.travel(696.hours());
    assert_eq!(AgentDelivery::prune_batch().await?, 0);
    app.travel(48.hours());
    assert_eq!(AgentDelivery::prune_batch().await?, 1);
    assert_eq!(
        db::query!("SELECT COUNT(*) FROM agent_delivery_terminal_audit WHERE delivery_id = {id}")
            .scalar::<i64>()
            .await?,
        Some(2)
    );
    Ok(())
}

#[cfg(feature = "agent-runtime")]
#[laravel::test(app = app::testing::create)]
async fn worker_loss_recover_unknown_dead_letters_delivery_and_settles_orphan_reservation(
    app: Application,
) -> laravel::Result<()> {
    use app::actions::organizations::bootstrap::create_organization_with_defaults;
    use app::models::{AgentDelivery, IssueType, PersonalApiToken, Project, ProjectRole, User};
    use app::services::agent_limits::settle_unknown_batch;
    use laravel::db;
    use laravel::model::create;
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};

    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Worker loss recovery", None).await?;
    let key = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(key.as_bytes()));
    create!(PersonalApiToken {
        user_id: owner.id,
        name: "Worker loss fixture",
        token_prefix: &key[..12],
        token_hash: hash,
        scopes: db::Json(vec!["read".to_owned(), "write".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"WLOSS","name":"Worker Loss","template":"scrum"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("WLOSS"))
        .await?
        .unwrap();
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
        .await?
        .unwrap();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let agent: Value = app
        .post(format!("/projects/{}/agents", project.id))
        .acting_as(&owner)
        .json(json!({
            "name":"Worker loss agent","project_role_id":role.id,"skills":[],"expires_in_days":30,
            "scopes":["work:events","work:runs","read:issues","write:issues"]
        }))
        .await
        .assert_created()
        .json();
    let token = agent["plaintext_token"].as_str().unwrap();
    let account_id = agent["agent"]["id"].as_i64().unwrap();
    app.post("/api/v1/agent-events/subscriptions")
        .token(token)
        .json(json!({"event_kind":"issue.assigned","enabled":true}))
        .await
        .assert_ok();
    app.post("/api/v1/issues").token(&key).json(json!({
        "project_id":project.id,"issue_type_id":task.id,"summary":"Lost worker","assignee_id":agent["agent"]["user_id"]
    })).await.assert_created();

    let delivery_id = db::query!(
        "SELECT d.id FROM agent_deliveries d JOIN agent_subscriptions s ON s.id = d.agent_subscription_id
         WHERE s.agent_account_id = {account_id}"
    )
    .scalar::<i64>()
    .await?
    .unwrap();

    // Reserve budget and simulate an in-flight worker step whose worker crashed before finish().
    let op = format!("runner-delivery-{delivery_id}");
    assert_eq!(
        reserve(project.id as i64, account_id, &op, 4_096).await?,
        Admission::Reserved
    );
    let now = laravel::now().timestamp().as_second();
    db::query!("UPDATE agent_deliveries SET attempts = 1, receipt_hash = NULL WHERE id = {delivery_id}")
        .update()
        .await?;
    db::query!(
        "INSERT INTO agent_runner_steps (delivery_id,subscription_id,project_id,account_id,credential_id,work_lease_id,
         delivery_attempt,settings_project_generation,settings_sponsor_generation,binding_version,issue_revision,phase,started_at)
         SELECT d.id,d.agent_subscription_id,a.project_id,a.id,a.token_id,0,1,0,0,1,'fixture','reserved',{now}
         FROM agent_deliveries d JOIN agent_subscriptions s ON s.id = d.agent_subscription_id
         JOIN agent_accounts a ON a.id = s.agent_account_id WHERE d.id = {delivery_id}"
    )
    .insert()
    .await?;

    // Advance past 180s recovery window, recover unknown runner step, then advance past 600s orphan settlement window.
    app.travel(185.seconds());
    app::services::agent_runner::recover_unknown().await?;
    let phase = db::query!("SELECT phase FROM agent_runner_steps WHERE delivery_id = {delivery_id}")
        .scalar::<String>()
        .await?;
    assert_eq!(phase.as_deref(), Some("unknown"));
    let dead = AgentDelivery::find_or_fail(delivery_id as u64).await?;
    assert_eq!(dead.terminal_reason.as_deref(), Some("runner_unknown"));
    assert!(dead.terminal_at.is_some());

    app.travel(420.seconds());
    settle_unknown_batch().await?;
    let pid = project.id as i64;
    let settled = db::query!(
        "SELECT outcome FROM agent_budget_reservations WHERE project_id = {pid} AND account_id = {account_id} AND operation_key = {op}"
    )
    .scalar::<String>()
    .await?;
    assert_eq!(settled.as_deref(), Some("unknown"));
    Ok(())
}
