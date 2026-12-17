use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::projects::create::{CreateProjectParams, create_project};
use app::models::{DefaultAssignee, Issue, IssueType, Organization, Project, ProjectTemplate, User};
use laravel::testing::prelude::*;
use serde_json::json;

async fn setup_org_project_issue(key: &str, name: &str, summary: &str) -> laravel::Result<(User, Project, Issue)> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "PMO Financials Org", None).await?;
    let org_loaded = Organization::find_or_fail(org.id).await?;
    let project = create_project(CreateProjectParams {
        organization: &org_loaded,
        creator: &owner,
        key,
        name,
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

    let issue_type = IssueType::query()
        .filter(IssueType::organization_id.eq(org.id) & IssueType::is_subtask.eq(false))
        .order_by(IssueType::id.asc())
        .first()
        .await?
        .expect("default issue type");

    let issue = create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: owner.clone(),
        issue_type_id: issue_type.id,
        status_id: None,
        priority_id: None,
        summary: summary.to_owned(),
        description_json: None,
        assignee_id: Some(owner.id),
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: Some(5.0),
        original_estimate_minutes: Some(480),
        start_date: None,
        due_date: None,
        labels: Vec::new(),
        component_ids: Vec::new(),
        fix_version_ids: Vec::new(),
        affects_version_ids: Vec::new(),
        automation_depth: 0,
    })
    .await?;

    Ok((owner, project, issue))
}

#[laravel::test(app = app::testing::create)]
async fn live_timer_weekly_timesheet_submit_approve_lock_and_retroactive_guard_work(
    app: Application,
) -> laravel::Result<()> {
    let (owner, project, issue) = setup_org_project_issue("FIN", "Financials Project", "Implement billing").await?;

    // 1. Create Activity Type & Dual Rate Card ($100/h cost, $250/h bill)
    let act_res = app
        .post("/activity-types")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Engineering",
            "is_billable_default": true,
            "position": 1
        }))
        .await;
    act_res.assert_status(201);
    let activity_type_id = act_res.json()["activity_type"]["id"].as_u64().unwrap();

    let rc_res = app
        .post(&format!("/projects/{}/rate-cards", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "resource": format!("member:{}", owner.id),
            "effective_from": "2020-01-01",
            "minutes": 480,
            "points": 8,
            "cost_rate_cents": 10000,
            "bill_rate_cents": 25000,
            "currency_code": "USD"
        }))
        .await;
    rc_res.assert_status(201);

    // 2. Start & Stop Live Timer (90m billable -> exact $150 cost / $375 bill)
    let start_res = app
        .post("/timers/start")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "issue_id": issue.id,
            "activity_type_id": activity_type_id,
            "is_billable": true,
            "description": "Core ledger work"
        }))
        .await;
    start_res.assert_status(201);
    let timer_id = start_res.json()["timer"]["id"].as_u64().unwrap();

    let stop_res = app
        .post(&format!("/timers/{timer_id}/stop"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "override_minutes": 90 }))
        .await;
    stop_res.assert_status(200);
    let worklog_id = stop_res.json()["worklog"]["id"].as_u64().unwrap();
    assert_eq!(stop_res.json()["worklog"]["cost_rate_cents"], 10000);
    assert_eq!(stop_res.json()["worklog"]["bill_rate_cents"], 25000);

    // 3. Log non-billable entry on today's date via Timesheet Grid API (60m -> $100 cost / $0 bill)
    let today = laravel::now().date().to_string();
    let entry_res = app
        .post("/timesheets/entries")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "issue_id": issue.id,
            "entry_date": today,
            "minutes": 60,
            "activity_type_id": activity_type_id,
            "is_billable": false,
            "description": "Internal sync"
        }))
        .await;
    entry_res.assert_status(201);

    // 4. Verify Timesheet Grid totals & CSV export
    let grid_res = app
        .get(&format!("/timesheets?period_start={today}&period_end={today}"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await;
    grid_res.assert_status(200);
    let grid = grid_res.json();
    assert_eq!(grid["summary"]["total_minutes"], 150);
    assert_eq!(grid["summary"]["billable_minutes"], 90);
    assert_eq!(grid["summary"]["total_cost_cents"], 25000);
    assert_eq!(grid["summary"]["total_bill_cents"], 37500);

    let csv_res = app
        .get(&format!("/timesheets/export?period_start={today}&period_end={today}"))
        .acting_as(&owner)
        .await;
    csv_res.assert_status(200);
    csv_res.assert_see(&issue.key);

    // 5. Submit -> Approve -> Lock Period
    let sub_res = app
        .post("/timesheets/submit")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "period_start": today, "period_end": today }))
        .await;
    sub_res.assert_status(201);
    let period_id = sub_res.json()["period"]["id"].as_u64().unwrap();
    assert_eq!(sub_res.json()["period"]["status"], "submitted");

    let rev_res = app
        .post(&format!("/timesheets/{period_id}/review"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "decision": "approved", "review_note": "Looks accurate" }))
        .await;
    rev_res.assert_status(200);
    assert_eq!(rev_res.json()["period"]["status"], "approved");

    let lock_res = app
        .post(&format!("/timesheets/{period_id}/lock"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({}))
        .await;
    lock_res.assert_status(200);
    assert_eq!(lock_res.json()["period"]["status"], "locked");

    // 6. Overlapping timesheet submission against a locked period MUST be blocked (422)
    app.post("/timesheets/submit")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "period_start": today, "period_end": today }))
        .await
        .assert_status(422);

    // Retroactive entry and deletion inside locked period MUST be blocked (422)
    let retro_res = app
        .post("/timesheets/entries")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "issue_id": issue.id,
            "entry_date": today,
            "minutes": 30,
            "is_billable": true
        }))
        .await;
    retro_res.assert_status(422);

    let del_res = app
        .delete(&format!("/issues/{}/worklogs/{worklog_id}", issue.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await;
    del_res.assert_status(422);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn org_resource_planner_placeholder_swap_budgets_alerts_evm_and_portfolio_margin_work(
    app: Application,
) -> laravel::Result<()> {
    let (owner, project, issue) = setup_org_project_issue("PMO", "Enterprise Delivery", "Architecture").await?;

    // 1. Job Role + Placeholder User + Soft Booking + 1-click Swap to Real User
    let role_res = app
        .post("/job-roles")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Staff Rust Engineer",
            "default_cost_rate_cents": 10000,
            "default_bill_rate_cents": 25000,
            "currency_code": "USD"
        }))
        .await;
    role_res.assert_status(201);
    let role_id = role_res.json()["job_role"]["id"].as_u64().unwrap();

    let ph_res = app
        .post("/placeholder-users")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "TBD Rust Lead",
            "job_role_id": role_id,
            "skills": ["Rust", "PostgreSQL"],
            "daily_capacity_minutes": 480
        }))
        .await;
    ph_res.assert_status(201);
    let placeholder_id = ph_res.json()["placeholder"]["id"].as_u64().unwrap();

    let book_res = app
        .post("/resource-bookings")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "project_id": project.id,
            "placeholder_user_id": placeholder_id,
            "job_role_id": role_id,
            "booking_type": "soft",
            "allocation_mode": "basic",
            "start_date": "2026-12-21",
            "end_date": "2026-12-25",
            "total_minutes": 2400,
            "notes": "Presales staffing"
        }))
        .await;
    book_res.assert_status(201);

    let swap_res = app
        .post(&format!("/placeholder-users/{placeholder_id}/swap"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "user_id": owner.id }))
        .await;
    swap_res.assert_status(200);
    assert_eq!(swap_res.json()["swapped_bookings_count"], 1);
    assert_eq!(swap_res.json()["placeholder"]["replaced_by_user_id"], owner.id);

    let planner_res = app
        .get("/resource-planner")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await;
    planner_res.assert_status(200);
    let planner = planner_res.json();
    let owner_row = planner["utilization"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["user_id"] == owner.id)
        .unwrap();
    assert_eq!(owner_row["soft_booking_minutes"], 2400);
    assert_eq!(owner_row["utilization_pct"], 100);

    // 2. Dual Rate Card + Project Budget ($300 planned = $200 labor + $100 non-labor)
    app.post(&format!("/projects/{}/rate-cards", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "resource": format!("member:{}", owner.id),
            "effective_from": "2020-01-01",
            "minutes": 480,
            "points": 8,
            "cost_rate_cents": 10000,
            "bill_rate_cents": 25000,
            "currency_code": "USD",
            "job_role_id": role_id
        }))
        .await
        .assert_status(201);

    let budget_res = app
        .post(&format!("/projects/{}/budgets", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "FY27 Implementation Budget",
            "currency_code": "USD",
            "budget_type": "time_and_materials",
            "planned_labor_cents": 20000,
            "planned_non_labor_cents": 10000,
            "alert_threshold_pcts": [75, 90, 100],
            "fiscal_year": 2027
        }))
        .await;
    budget_res.assert_status(201);
    let budget_id = budget_res.json()["budget"]["id"].as_u64().unwrap();

    // Log 120m billable work ($200 cost, $500 revenue) + $50 CAPEX material -> $250 total cost (83% burn -> 75% alert!)
    let today = laravel::now().date().to_string();
    app.post("/timesheets/entries")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "issue_id": issue.id,
            "entry_date": today,
            "minutes": 120,
            "is_billable": true
        }))
        .await
        .assert_status(201);

    let item1 = app
        .post(&format!("/projects/{}/budgets/{budget_id}/items", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "category": "material",
            "cost_class": "capex",
            "description": "Cloud staging cluster",
            "quantity": 1,
            "unit_cost_cents": 5000,
            "planned_cents": 5000,
            "actual_cents": 5000
        }))
        .await;
    item1.assert_status(201);
    assert_eq!(item1.json()["burn_rate_pct"], 83);
    assert_eq!(item1.json()["triggered_alerts"], json!([75]));

    // Add $30 OPEX item -> $280 total cost (93% burn -> [75, 90] alerts!)
    let item2 = app
        .post(&format!("/projects/{}/budgets/{budget_id}/items", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "category": "fixed",
            "cost_class": "opex",
            "description": "Compliance audit fee",
            "actual_cents": 3000
        }))
        .await;
    item2.assert_status(201);
    assert_eq!(item2.json()["burn_rate_pct"], 93);
    assert_eq!(item2.json()["triggered_alerts"], json!([75, 90]));

    // 3. Verify Project Financials (exact cents margin + Monte Carlo PERT) & Portfolio Rollup
    let fin_res = app
        .get(&format!("/projects/{}/financials", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await;
    fin_res.assert_status(200);
    let fin = fin_res.json();
    assert_eq!(fin["summary"]["planned_total_cents"], 30000);
    assert_eq!(fin["summary"]["actual_labor_cost_cents"], 20000);
    assert_eq!(fin["summary"]["actual_non_labor_cents"], 8000);
    assert_eq!(fin["summary"]["actual_total_cost_cents"], 28000);
    assert_eq!(fin["summary"]["actual_billable_revenue_cents"], 50000);
    assert_eq!(fin["summary"]["gross_margin_cents"], 22000);
    assert_eq!(fin["summary"]["gross_margin_pct"], 44);
    assert!(fin["monte_carlo"]["p50_days"].as_f64().unwrap() > 0.0);

    let port_res = app
        .get("/portfolio/financials")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await;
    port_res.assert_status(200);
    let port = port_res.json();
    assert_eq!(port["portfolio"]["total_planned_cents"], 30000);
    assert_eq!(port["portfolio"]["total_actual_cost_cents"], 28000);
    assert_eq!(port["portfolio"]["total_billable_revenue_cents"], 50000);
    assert_eq!(port["portfolio"]["total_gross_margin_cents"], 22000);

    Ok(())
}
