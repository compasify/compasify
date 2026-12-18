use std::collections::HashMap;

use laravel::http::{Created, Response};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::http::handlers::planning::evm::{compute_project_evm, parse_status_date};
use crate::models::{
    CapacityRate, Issue, JobRole, OrganizationMember, Project, ProjectBudget, ProjectBudgetItem, ProjectPolicy,
    ScheduleBaseline, Team, User, UserSummary, Worklog, prorate_hourly_cents,
};
use crate::services::issue_security::IssueSecurityService;

#[laravel::input]
#[validate(authenticated)]
pub struct UpsertRateCardInput {
    #[validate(required, max_length(32))]
    pub resource: String, // "member:{id}" | "team:{id}"
    #[validate(required, max_length(32))]
    pub effective_from: String,
    #[serde(default = "default_daily_minutes")]
    pub minutes: i32,
    #[serde(default)]
    pub points: i32,
    pub cost_rate_cents: Option<i32>,
    pub bill_rate_cents: Option<i32>,
    #[validate(max_length(8))]
    pub currency_code: Option<String>,
    pub job_role_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreProjectBudgetInput {
    #[validate(required, max_length(160))]
    pub name: String,
    #[validate(max_length(8))]
    pub currency_code: Option<String>,
    #[validate(max_length(32))]
    pub budget_type: Option<String>, // time_and_materials | fixed_price | capex | opex
    #[serde(default)]
    pub planned_labor_cents: i64,
    #[serde(default)]
    pub planned_non_labor_cents: i64,
    #[serde(default = "default_thresholds")]
    pub alert_threshold_pcts: Vec<i32>,
    pub fiscal_year: Option<i32>,
    #[validate(max_length(2000))]
    pub notes: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreBudgetItemInput {
    #[validate(required, max_length(24))]
    pub category: String, // labor | material | fixed | unit
    #[validate(max_length(16))]
    pub cost_class: Option<String>, // capex | opex
    #[validate(required, max_length(240))]
    pub description: String,
    #[serde(default = "default_one_f64")]
    pub quantity: f64,
    #[serde(default)]
    pub unit_cost_cents: i64,
    #[serde(default)]
    pub planned_cents: i64,
    #[serde(default)]
    pub actual_cents: i64,
    pub incurred_on: Option<String>,
}

fn default_daily_minutes() -> i32 {
    480
}

fn default_one_f64() -> f64 {
    1.0
}

fn default_thresholds() -> Vec<i32> {
    vec![75, 90, 100]
}

fn parse_date(raw: &str) -> laravel::Result<Date> {
    raw.trim()
        .parse::<Date>()
        .map_err(|_| laravel::abort_with(422, "Invalid date format (expected YYYY-MM-DD)."))
}

/// Deterministic Monte Carlo PERT forecast (200 seeded iterations using triangular/PERT sampling)
/// returning P10, P50, P80, P90 total remaining workdays plus top uncertainty drivers.
fn compute_monte_carlo_pert(issues: &[Issue]) -> Value {
    let mut tasks: Vec<(&str, &str, f64, f64, f64)> = Vec::new();
    for iss in issues {
        if iss.resolved_at.is_some() {
            continue;
        }
        let rem_mins = iss
            .remaining_estimate_minutes
            .or(iss.original_estimate_minutes)
            .unwrap_or(480)
            .max(60) as f64;
        let most_likely_days = rem_mins / 480.0;
        let optimistic = (most_likely_days * 0.75).max(0.25);
        let pessimistic = most_likely_days * 1.5;
        tasks.push((&iss.key, &iss.summary, optimistic, most_likely_days, pessimistic));
    }

    if tasks.is_empty() {
        return json!({
            "sample_count": 0,
            "open_tasks": 0,
            "p10_days": 0.0,
            "p50_days": 0.0,
            "p80_days": 0.0,
            "p90_days": 0.0,
            "drivers": [],
        });
    }

    let iterations = 200usize;
    let mut totals = Vec::with_capacity(iterations);
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next_unit = || -> f64 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 11) as f64) / ((1u64 << 53) as f64)
    };

    for _ in 0..iterations {
        let mut sum = 0.0;
        for &(_, _, o, m, p) in &tasks {
            let u = next_unit();
            let fc = (m - o) / (p - o).max(0.0001);
            let sample = if u < fc {
                o + (u * (p - o) * (m - o)).sqrt()
            } else {
                p - ((1.0 - u) * (p - o) * (p - m)).sqrt()
            };
            sum += sample;
        }
        totals.push((sum * 10.0).round() / 10.0);
    }

    totals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let pct = |p: usize| totals[((p * (totals.len() - 1)) / 100).min(totals.len() - 1)];

    let mut drivers: Vec<Value> = tasks
        .iter()
        .map(|&(key, summary, o, m, p)| {
            let spread = ((p - o) * 10.0).round() / 10.0;
            json!({
                "key": key,
                "summary": summary,
                "optimistic_days": (o * 10.0).round() / 10.0,
                "most_likely_days": (m * 10.0).round() / 10.0,
                "pessimistic_days": (p * 10.0).round() / 10.0,
                "spread_days": spread,
            })
        })
        .collect();
    drivers.sort_by(|a, b| {
        b["spread_days"]
            .as_f64()
            .unwrap_or(0.0)
            .partial_cmp(&a["spread_days"].as_f64().unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    drivers.truncate(5);

    json!({
        "sample_count": iterations,
        "open_tasks": tasks.len(),
        "p10_days": pct(10),
        "p50_days": pct(50),
        "p80_days": pct(80),
        "p90_days": pct(90),
        "drivers": drivers,
    })
}

pub struct ComputedProjectFinancials {
    pub currency_code: String,
    pub planned_labor_cents: i64,
    pub planned_non_labor_cents: i64,
    pub planned_total_cents: i64,
    pub actual_labor_cost_cents: i64,
    pub actual_billable_revenue_cents: i64,
    pub actual_non_labor_cents: i64,
    pub actual_total_cost_cents: i64,
    pub gross_margin_cents: i64,
    pub gross_margin_pct: i64,
    pub burn_rate_pct: i64,
    pub triggered_alerts: Vec<i32>,
    pub logged_minutes: i64,
    pub billable_minutes: i64,
}

/// Exact integer-cent financial calculation for a single project (zero float drift).
pub async fn compute_project_financials(project: &Project) -> laravel::Result<ComputedProjectFinancials> {
    let budgets = ProjectBudget::query()
        .filter(ProjectBudget::project_id.eq(project.id))
        .order_by(ProjectBudget::id.asc())
        .get()
        .await?;

    let mut currency_code = budgets
        .first()
        .map(|b| b.currency_code.clone())
        .unwrap_or_else(|| "USD".to_owned());

    let mut planned_labor_cents = 0i64;
    let mut planned_non_labor_cents = 0i64;
    let mut actual_non_labor_cents = 0i64;

    for b in &budgets {
        planned_labor_cents = planned_labor_cents.saturating_add(b.planned_labor_cents);
        planned_non_labor_cents = planned_non_labor_cents.saturating_add(b.planned_non_labor_cents);

        let items = ProjectBudgetItem::query()
            .filter(ProjectBudgetItem::project_budget_id.eq(b.id))
            .get()
            .await?;
        for it in &items {
            if it.category != "labor" {
                actual_non_labor_cents = actual_non_labor_cents.saturating_add(it.actual_cents);
            }
        }
    }

    let issues = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::deleted_at.is_null())
        .get()
        .await?;
    let issue_ids_vec: Vec<u64> = issues.iter().map(|i| i.id).collect();

    let rates = CapacityRate::query()
        .filter(CapacityRate::project_id.eq(project.id))
        .order_by(CapacityRate::effective_from.asc())
        .get()
        .await?;
    let mut rates_by_resource: HashMap<String, Vec<&CapacityRate>> = HashMap::new();
    for r in &rates {
        rates_by_resource.entry(r.resource.clone()).or_default().push(r);
    }

    let worklogs = if issue_ids_vec.is_empty() {
        Vec::new()
    } else {
        Worklog::query()
            .filter(Worklog::issue_id.is_in(issue_ids_vec))
            .get()
            .await?
    };
    let mut actual_labor_cost_cents = 0i64;
    let mut actual_billable_revenue_cents = 0i64;
    let mut logged_minutes = 0i64;
    let mut billable_minutes = 0i64;

    for w in &worklogs {
        let mins = i64::from(w.time_spent_minutes);
        logged_minutes = logged_minutes.saturating_add(mins);
        if w.is_billable {
            billable_minutes = billable_minutes.saturating_add(mins);
        }

        let date = w
            .started_at
            .in_tz("UTC")
            .map(|z| z.date())
            .unwrap_or_else(|_| laravel::now().date());

        let (cost_rate, bill_rate) = if w.cost_rate_cents.is_some() || w.bill_rate_cents.is_some() {
            (
                i64::from(w.cost_rate_cents.unwrap_or(0)),
                i64::from(w.bill_rate_cents.unwrap_or(0)),
            )
        } else {
            let member_key = format!("member:{}", w.author_id);
            let matched = rates_by_resource
                .get(&member_key)
                .and_then(|list| list.iter().rfind(|r| r.effective_from <= date).copied());
            match matched {
                Some(r) => {
                    if currency_code == "USD" && !r.currency_code.is_empty() {
                        currency_code = r.currency_code.clone();
                    }
                    (
                        i64::from(r.cost_rate_cents.or(r.hourly_cents).unwrap_or(0)),
                        i64::from(r.bill_rate_cents.or(r.hourly_cents).unwrap_or(0)),
                    )
                }
                None => (0, 0),
            }
        };

        actual_labor_cost_cents = actual_labor_cost_cents.saturating_add(prorate_hourly_cents(mins, cost_rate));
        if w.is_billable {
            actual_billable_revenue_cents =
                actual_billable_revenue_cents.saturating_add(prorate_hourly_cents(mins, bill_rate));
        }
    }

    let planned_total_cents = planned_labor_cents.saturating_add(planned_non_labor_cents);
    let actual_total_cost_cents = actual_labor_cost_cents.saturating_add(actual_non_labor_cents);
    let gross_margin_cents = actual_billable_revenue_cents.saturating_sub(actual_total_cost_cents);
    let gross_margin_pct = if actual_billable_revenue_cents > 0 {
        (gross_margin_cents.saturating_mul(100)) / actual_billable_revenue_cents
    } else {
        0
    };
    let burn_rate_pct = if planned_total_cents > 0 {
        (actual_total_cost_cents.saturating_mul(100)) / planned_total_cents
    } else {
        0
    };

    let mut triggered_alerts = Vec::new();
    for mut b in budgets {
        let thresholds: Vec<i32> = b
            .alert_threshold_pcts
            .as_array()
            .map(|arr| arr.iter().filter_map(|v| v.as_i64().map(|x| x as i32)).collect())
            .unwrap_or_else(default_thresholds);
        let mut highest_crossed = b.last_alert_pct;
        for t in thresholds {
            if burn_rate_pct >= i64::from(t) {
                if !triggered_alerts.contains(&t) {
                    triggered_alerts.push(t);
                }
                if t > highest_crossed {
                    highest_crossed = t;
                }
            }
        }
        if highest_crossed > b.last_alert_pct {
            let _ = update!(b {
                last_alert_pct: highest_crossed,
            })
            .await;
        }
    }
    triggered_alerts.sort();

    Ok(ComputedProjectFinancials {
        currency_code,
        planned_labor_cents,
        planned_non_labor_cents,
        planned_total_cents,
        actual_labor_cost_cents,
        actual_billable_revenue_cents,
        actual_non_labor_cents,
        actual_total_cost_cents,
        gross_margin_cents,
        gross_margin_pct,
        burn_rate_pct,
        triggered_alerts,
        logged_minutes,
        billable_minutes,
    })
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let can_admin = user.can(ProjectPolicy::administer, &project).await?;

    let summary = compute_project_financials(&project).await?;
    let budgets = ProjectBudget::query()
        .filter(ProjectBudget::project_id.eq(project.id))
        .order_by(ProjectBudget::id.desc())
        .get()
        .await?;

    let mut budget_dtos = Vec::new();
    for b in &budgets {
        let items = ProjectBudgetItem::query()
            .filter(ProjectBudgetItem::project_budget_id.eq(b.id))
            .order_by(ProjectBudgetItem::id.asc())
            .get()
            .await?;
        budget_dtos.push(json!({
            "budget": b,
            "items": items,
        }));
    }

    let rate_cards = if can_admin {
        CapacityRate::query()
            .filter(CapacityRate::project_id.eq(project.id))
            .order_by(CapacityRate::effective_from.desc())
            .get()
            .await?
    } else {
        Vec::new()
    };

    let job_roles = JobRole::query()
        .filter(JobRole::organization_id.eq(project.organization_id))
        .order_by(JobRole::name.asc())
        .get()
        .await?;

    let org_members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(project.organization_id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let members: Vec<UserSummary> = org_members.into_iter().map(|m| m.user.to_summary()).collect();

    let teams = Team::query()
        .filter(Team::organization_id.eq(project.organization_id))
        .order_by(Team::name.asc())
        .get()
        .await?;

    let baselines = ScheduleBaseline::query()
        .filter(ScheduleBaseline::project_id.eq(project.id))
        .order_by(ScheduleBaseline::slot.asc())
        .get()
        .await?;

    let evm_report = if can_admin && let Some(first_bl) = baselines.first() {
        if let Ok(status_date) = parse_status_date(None) {
            compute_project_evm(&user, &project, first_bl.slot, status_date)
                .await
                .ok()
        } else {
            None
        }
    } else {
        None
    };

    let raw_issues = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::deleted_at.is_null() & Issue::archived_at.is_null())
        .get()
        .await?;
    let mut visible_issues = Vec::with_capacity(raw_issues.len());
    for iss in raw_issues {
        if IssueSecurityService::can_view(&user, &iss).await? {
            visible_issues.push(iss);
        }
    }
    let monte_carlo = compute_monte_carlo_pert(&visible_issues);

    let payload = json!({
        "can_admin": can_admin,
        "summary": {
            "currency_code": summary.currency_code,
            "planned_labor_cents": summary.planned_labor_cents,
            "planned_non_labor_cents": summary.planned_non_labor_cents,
            "planned_total_cents": summary.planned_total_cents,
            "actual_labor_cost_cents": if can_admin { summary.actual_labor_cost_cents } else { 0 },
            "actual_billable_revenue_cents": summary.actual_billable_revenue_cents,
            "actual_non_labor_cents": summary.actual_non_labor_cents,
            "actual_total_cost_cents": if can_admin { summary.actual_total_cost_cents } else { 0 },
            "gross_margin_cents": if can_admin { summary.gross_margin_cents } else { 0 },
            "gross_margin_pct": if can_admin { summary.gross_margin_pct } else { 0 },
            "burn_rate_pct": summary.burn_rate_pct,
            "triggered_alerts": summary.triggered_alerts,
            "logged_minutes": summary.logged_minutes,
            "billable_minutes": summary.billable_minutes,
        },
        "budgets": budget_dtos,
        "rate_cards": rate_cards,
        "job_roles": job_roles,
        "members": members,
        "teams": teams,
        "evm": evm_report,
        "monte_carlo": monte_carlo,
    });

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(payload).into_response());
    }

    Ok(inertia::render(
        "Projects/Financials",
        props! {
            "project" => project,
            "financials" => payload,
        },
    )
    .into_response())
}

pub async fn upsert_rate_card(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<UpsertRateCardInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let effective_from = parse_date(&input.effective_from)?;
    let currency = input
        .currency_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("USD");
    let hourly_fallback = input.cost_rate_cents.or(input.bill_rate_cents);

    let existing = CapacityRate::first_where(
        CapacityRate::project_id.eq(project.id)
            & CapacityRate::resource.eq(input.resource.trim())
            & CapacityRate::effective_from.eq(effective_from),
    )
    .await?;

    let rate = match existing {
        Some(mut r) => {
            update!(r {
                minutes: input.minutes.clamp(0, 1440),
                points: input.points.max(0),
                hourly_cents: hourly_fallback,
                cost_rate_cents: input.cost_rate_cents,
                bill_rate_cents: input.bill_rate_cents,
                currency_code: currency,
                job_role_id: input.job_role_id,
            })
            .await?;
            r
        }
        None => {
            create!(CapacityRate {
                project_id: project.id,
                resource: input.resource.trim(),
                effective_from,
                minutes: input.minutes.clamp(0, 1440),
                points: input.points.max(0),
                hourly_cents: hourly_fallback,
                cost_rate_cents: input.cost_rate_cents,
                bill_rate_cents: input.bill_rate_cents,
                currency_code: currency,
                job_role_id: input.job_role_id,
            })
            .await?
        }
    };

    Ok(Created(json!({ "rate_card": rate })))
}

pub async fn store_budget(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<StoreProjectBudgetInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let budget_type = match input.budget_type.as_deref() {
        Some("fixed_price") => "fixed_price",
        Some("capex") => "capex",
        Some("opex") => "opex",
        _ => "time_and_materials",
    };
    let currency = input
        .currency_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("USD");

    let budget = create!(ProjectBudget {
        organization_id: project.organization_id,
        project_id: project.id,
        name: input.name.trim(),
        currency_code: currency,
        budget_type,
        planned_labor_cents: input.planned_labor_cents.max(0),
        planned_non_labor_cents: input.planned_non_labor_cents.max(0),
        alert_threshold_pcts: json!(input.alert_threshold_pcts),
        last_alert_pct: 0,
        fiscal_year: input.fiscal_year,
        notes: input.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        created_by: Some(user.id),
    })
    .await?;

    Ok(Created(json!({ "budget": budget })))
}

pub async fn store_budget_item(
    Authenticated(user): Authenticated<User>,
    project: Project,
    budget: ProjectBudget,
    Valid(input): Valid<StoreBudgetItemInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    laravel::abort_unless(budget.project_id == project.id, 404)?;

    let category = match input.category.as_str() {
        "labor" => "labor",
        "fixed" => "fixed",
        "unit" => "unit",
        _ => "material",
    };
    let cost_class = match input.cost_class.as_deref() {
        Some("capex") => "capex",
        _ => "opex",
    };
    let incurred_on = match input.incurred_on.as_deref() {
        Some(raw) if !raw.trim().is_empty() => Some(parse_date(raw)?),
        _ => None,
    };

    let planned = if input.planned_cents > 0 {
        input.planned_cents
    } else {
        (input.quantity * (input.unit_cost_cents as f64)).round() as i64
    };

    let item = create!(ProjectBudgetItem {
        project_budget_id: budget.id,
        category,
        cost_class,
        description: input.description.trim(),
        quantity: input.quantity.max(0.0),
        unit_cost_cents: input.unit_cost_cents.max(0),
        planned_cents: planned.max(0),
        actual_cents: input.actual_cents.max(0),
        incurred_on,
        created_by: Some(user.id),
    })
    .await?;

    let summary = compute_project_financials(&project).await?;

    Ok(Created(json!({
        "item": item,
        "burn_rate_pct": summary.burn_rate_pct,
        "triggered_alerts": summary.triggered_alerts,
    })))
}

/// Executive Portfolio Financial Rollup across all active projects in the organization.
pub async fn portfolio_summary(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let projects = Project::query()
        .filter(Project::organization_id.eq(org.id) & Project::archived_at.is_null())
        .order_by(Project::name.asc())
        .get()
        .await?;

    let mut total_planned_cents = 0i64;
    let mut total_actual_cost_cents = 0i64;
    let mut total_billable_revenue_cents = 0i64;
    let mut rows = Vec::new();

    for p in &projects {
        if !user.can(ProjectPolicy::administer, p).await? {
            continue;
        }
        let s = compute_project_financials(p).await?;
        total_planned_cents = total_planned_cents.saturating_add(s.planned_total_cents);
        total_actual_cost_cents = total_actual_cost_cents.saturating_add(s.actual_total_cost_cents);
        total_billable_revenue_cents = total_billable_revenue_cents.saturating_add(s.actual_billable_revenue_cents);
        rows.push(json!({
            "project_id": p.id,
            "project_key": p.key,
            "project_name": p.name,
            "currency_code": s.currency_code,
            "planned_total_cents": s.planned_total_cents,
            "actual_total_cost_cents": s.actual_total_cost_cents,
            "actual_billable_revenue_cents": s.actual_billable_revenue_cents,
            "gross_margin_cents": s.gross_margin_cents,
            "gross_margin_pct": s.gross_margin_pct,
            "burn_rate_pct": s.burn_rate_pct,
            "triggered_alerts": s.triggered_alerts,
        }));
    }

    let total_margin_cents = total_billable_revenue_cents.saturating_sub(total_actual_cost_cents);
    let total_margin_pct = if total_billable_revenue_cents > 0 {
        (total_margin_cents.saturating_mul(100)) / total_billable_revenue_cents
    } else {
        0
    };
    let total_burn_pct = if total_planned_cents > 0 {
        (total_actual_cost_cents.saturating_mul(100)) / total_planned_cents
    } else {
        0
    };

    Ok(Json(json!({
        "portfolio": {
            "total_planned_cents": total_planned_cents,
            "total_actual_cost_cents": total_actual_cost_cents,
            "total_billable_revenue_cents": total_billable_revenue_cents,
            "total_gross_margin_cents": total_margin_cents,
            "total_gross_margin_pct": total_margin_pct,
            "total_burn_rate_pct": total_burn_pct,
        },
        "projects": rows,
    })))
}
