use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{CustomerAccount, Project, ProjectBudget, ProjectMemory, User};
use laravel::db;
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test(app = app::testing::create)]
async fn crm_pipeline_rotting_activity_smart_doc_and_atomic_deal_won_handoff_work(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Sales Delivery Org", None).await?;

    // 1. Enable Opt-In CRM module -> auto-seeds Primary Sales Pipeline (5 stages)
    let set_res = app
        .patch("/crm/settings")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "is_enabled": true, "default_currency": "USD" }))
        .await;
    set_res.assert_status(200);
    assert_eq!(set_res.json()["settings"]["is_enabled"], true);

    // 2. Create Customer Account + Contact + Product + Lead -> Convert Lead to Deal
    let acc_res = app
        .post("/customer-accounts")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "name": "Nova Enterprise", "domain": "nova.io", "tier": "enterprise", "arr_cents": 100000 }))
        .await;
    acc_res.assert_status(201);
    let account_id = acc_res.json()["account"]["id"].as_u64().unwrap();

    let contact_res = app
        .post("/crm/contacts")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "customer_account_id": account_id,
            "first_name": "Elena",
            "last_name": "Vance",
            "email": "elena@nova.io",
            "job_title": "VP Engineering"
        }))
        .await;
    contact_res.assert_status(201);
    let contact_id = contact_res.json()["contact"]["id"].as_u64().unwrap();

    let prod_res = app
        .post("/crm/products")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "sku": "ENT-IMPL",
            "name": "Enterprise Implementation Package",
            "unit_price_cents": 500000,
            "billing_cycle": "one_time"
        }))
        .await;
    prod_res.assert_status(201);
    let product_id = prod_res.json()["product"]["id"].as_u64().unwrap();

    let lead_res = app
        .post("/crm/leads")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "title": "Nova Enterprise Rollout",
            "customer_account_id": account_id,
            "contact_id": contact_id,
            "expected_value_cents": 500000
        }))
        .await;
    lead_res.assert_status(201);
    let lead_id = lead_res.json()["lead"]["id"].as_u64().unwrap();

    let conv_res = app
        .post(&format!("/crm/leads/{lead_id}/convert"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({}))
        .await;
    conv_res.assert_status(201);
    let deal_id = conv_res.json()["deal"]["id"].as_u64().unwrap();

    // 3. Add Line Item (2 × $5,000 = $10,000 = 1,000,000 cents) -> auto-updates deal.value_cents!
    let li_res = app
        .post(&format!("/crm/deals/{deal_id}/line-items"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "product_id": product_id,
            "description": "Enterprise Implementation (2 waves)",
            "quantity": 2.0,
            "unit_price_cents": 500000
        }))
        .await;
    li_res.assert_status(201);
    assert_eq!(li_res.json()["deal"]["value_cents"], 1_000_000);

    // 4. Verify Activity-Based Selling ("missing") + Deal Rotting detection
    let did = deal_id as i64;
    db::query!("UPDATE crm_deals SET stage_entered_at = clock_timestamp() - interval '20 days' WHERE id = {did}")
        .update()
        .await?;

    let board1 = app
        .get("/crm")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await;
    board1.assert_status(200);
    let d1 = &board1.json()["deals"][0];
    assert_eq!(d1["is_rotting"], true);
    assert_eq!(d1["activity_health"], "missing");
    assert_eq!(board1.json()["summary"]["weighted_forecast_cents"], 100_000); // 10% Lead stage × 1,000,000

    // Schedule next activity -> activity_health transitions from missing -> scheduled
    let future_ts = laravel::now().plus(laravel::time::ToSpan::hours(24)).timestamp();
    app.post("/crm/activities")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "deal_id": deal_id,
            "kind": "demo",
            "subject": "Architecture walkthrough",
            "due_at": future_ts
        }))
        .await
        .assert_status(201);

    let board2 = app
        .get("/crm")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await;
    board2.assert_status(200);
    assert_eq!(board2.json()["deals"][0]["activity_health"], "scheduled");

    // 5. Generate Smart Doc Proposal into M8 Native Docs
    let doc_res = app
        .post(&format!("/crm/deals/{deal_id}/smart-doc"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({}))
        .await;
    doc_res.assert_status(201);
    let rendered = doc_res.json()["page"]["rendered_text"].as_str().unwrap().to_owned();
    assert!(rendered.contains("Nova Enterprise"));
    assert!(rendered.contains("10000.00"));

    // 6. Atomic Deal Won -> Delivery Project + M8 Docs + M11 Memory + PM-P4 Budget + Customer ARR!
    let win_res = app
        .post(&format!("/crm/deals/{deal_id}/win"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "project_key": "NOVA",
            "project_name": "Nova Enterprise Delivery"
        }))
        .await;
    win_res.assert_status(200);
    let win = win_res.json();
    let delivery_project_id = win["delivery_project"]["id"].as_u64().unwrap();
    assert_eq!(win["deal"]["status"], "won");
    assert_eq!(win["budget"]["planned_labor_cents"], 1_000_000);

    // Verify all cross-module artifacts exist cleanly in PostgreSQL!
    let proj = Project::find_or_fail(delivery_project_id).await?;
    assert_eq!(proj.key, "NOVA");

    // 7. Calling /win a second time MUST be idempotent (returns same project, does NOT double ARR!)
    let acc_after_first = app::models::CustomerAccount::find_or_fail(
        win["deal"]["customer_account_id"].as_u64().unwrap(),
    )
    .await?;
    let win_again = app
        .post(&format!("/crm/deals/{deal_id}/win"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "project_key": "NOVA2",
            "project_name": "Duplicate Attempt"
        }))
        .await;
    win_again.assert_status(200);
    assert_eq!(win_again.json()["already_handed_off"], true);
    assert_eq!(win_again.json()["delivery_project"]["id"], delivery_project_id);
    let acc_after_second = app::models::CustomerAccount::find_or_fail(acc_after_first.id).await?;
    assert_eq!(acc_after_second.arr_cents, acc_after_first.arr_cents);
    let budget = ProjectBudget::first_where(ProjectBudget::project_id.eq(delivery_project_id))
        .await?
        .expect("project budget initialized from deal");
    assert_eq!(budget.planned_labor_cents, 1_000_000);
    let mem = ProjectMemory::first_where(ProjectMemory::project_id.eq(delivery_project_id))
        .await?
        .expect("project memory seeded from deal");
    assert!(mem.content.contains("Nova Enterprise Rollout"));
    let updated_acc = CustomerAccount::find_or_fail(account_id).await?;
    assert_eq!(updated_acc.arr_cents, 1_100_000); // 100k + 1,000k

    // Ensure org_id is used
    assert_eq!(proj.organization_id, org.id);
    Ok(())
}
