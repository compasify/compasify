use std::collections::HashMap;

use compasify_agents::models::AgentDelivery;
use compasify_core::services::org_context::ensure_user_has_organization;
use compasify_docs::models::{Page, PageAccess, PageScope, ProjectPage};
use compasify_richtext::tiptap;
use compasify_work_core::actions::issues::create::{CreateIssueParams, create_issue};
use compasify_work_core::actions::projects::create::{CreateProjectParams, create_project};
use compasify_work_core::models::{
    CustomerAccount, DefaultAssignee, Issue, IssueType, OrganizationMember, Priority, Project, ProjectBlueprint,
    ProjectBudget, ProjectMemory, ProjectTemplate, User,
};
use laravel::db;
use laravel::http::{Created, Response};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan, civil::Date};
use laravel::validation::Sometimes;
use serde_json::{Value, json};

use crate::models::{
    CrmActivity, CrmContact, CrmDeal, CrmDealLineItem, CrmLead, CrmPipeline, CrmPipelineStage, CrmProduct,
    CrmWorkspaceSetting,
};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateCrmSettingsInput {
    pub is_enabled: bool,
    #[validate(max_length(8))]
    pub default_currency: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreCrmContactInput {
    pub customer_account_id: Option<u64>,
    #[validate(required, max_length(100))]
    pub first_name: String,
    #[validate(max_length(100))]
    pub last_name: Option<String>,
    #[validate(max_length(255))]
    pub email: Option<String>,
    #[validate(max_length(60))]
    pub phone: Option<String>,
    #[validate(max_length(120))]
    pub job_title: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreCrmLeadInput {
    #[validate(required, max_length(200))]
    pub title: String,
    pub customer_account_id: Option<u64>,
    pub contact_id: Option<u64>,
    #[validate(max_length(60))]
    pub source: Option<String>,
    #[serde(default)]
    pub expected_value_cents: i64,
    #[validate(max_length(8))]
    pub currency_code: Option<String>,
    #[validate(max_length(4000))]
    pub notes: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ConvertLeadInput {
    pub pipeline_id: Option<u64>,
    pub stage_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreCrmProductInput {
    #[validate(max_length(60))]
    pub sku: Option<String>,
    #[validate(required, max_length(160))]
    pub name: String,
    #[validate(max_length(2000))]
    pub description: Option<String>,
    #[serde(default)]
    pub unit_price_cents: i64,
    #[validate(max_length(8))]
    pub currency_code: Option<String>,
    #[validate(max_length(24))]
    pub billing_cycle: Option<String>, // one_time | monthly | annual
    pub blueprint_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreCrmDealInput {
    pub pipeline_id: Option<u64>,
    pub stage_id: Option<u64>,
    pub customer_account_id: Option<u64>,
    pub contact_id: Option<u64>,
    #[validate(required, max_length(200))]
    pub title: String,
    #[serde(default)]
    pub value_cents: i64,
    #[validate(max_length(8))]
    pub currency_code: Option<String>,
    pub expected_close_date: Option<String>,
    pub delivery_blueprint_id: Option<u64>,
    #[validate(max_length(4000))]
    pub notes: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateCrmDealInput {
    pub stage_id: Sometimes<u64>,
    pub value_cents: Sometimes<i64>,
    pub status: Sometimes<String>,
    pub lost_reason: Sometimes<Option<String>>,
    pub notes: Sometimes<Option<String>>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreDealLineItemInput {
    pub product_id: Option<u64>,
    #[validate(required, max_length(240))]
    pub description: String,
    #[serde(default = "default_one")]
    pub quantity: f64,
    #[serde(default)]
    pub unit_price_cents: i64,
    #[serde(default)]
    pub discount_pct: f64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreCrmActivityInput {
    pub deal_id: Option<u64>,
    pub lead_id: Option<u64>,
    pub customer_account_id: Option<u64>,
    #[validate(max_length(24))]
    pub kind: Option<String>, // call | meeting | demo | email | follow_up
    #[validate(required, max_length(200))]
    pub subject: String,
    pub due_at: Option<Timestamp>,
    #[validate(max_length(2000))]
    pub notes: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct GenerateSmartDocInput {
    #[validate(max_length(200))]
    pub title: Option<String>,
    #[validate(max_length(8000))]
    pub template_body: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct WinDealInput {
    #[validate(max_length(10))]
    pub project_key: Option<String>,
    #[validate(max_length(120))]
    pub project_name: Option<String>,
    pub blueprint_id: Option<u64>,
}

fn escape_html(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn default_one() -> f64 {
    1.0
}

async fn require_crm_enabled(org_id: u64) -> laravel::Result<()> {
    let enabled = CrmWorkspaceSetting::first_where(CrmWorkspaceSetting::organization_id.eq(org_id))
        .await?
        .is_some_and(|s| s.is_enabled);
    if !enabled {
        return Err(laravel::abort_with(
            422,
            "CRM module is not enabled for this organization.",
        ));
    }
    Ok(())
}

fn parse_opt_date(raw: Option<&str>) -> laravel::Result<Option<Date>> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => s
            .parse::<Date>()
            .map(Some)
            .map_err(|_| laravel::abort_with(422, "Invalid date format (expected YYYY-MM-DD).")),
        None => Ok(None),
    }
}

async fn ensure_default_pipeline(org_id: u64, currency: &str) -> laravel::Result<(CrmPipeline, Vec<CrmPipelineStage>)> {
    if let Some(p) = CrmPipeline::first_where(CrmPipeline::organization_id.eq(org_id)).await? {
        let stages = CrmPipelineStage::query()
            .filter(CrmPipelineStage::pipeline_id.eq(p.id))
            .order_by(CrmPipelineStage::stage_order.asc())
            .get()
            .await?;
        return Ok((p, stages));
    }

    let p = create!(CrmPipeline {
        organization_id: org_id,
        name: "Primary Sales Pipeline",
        currency_code: currency,
        is_default: true,
    })
    .await?;

    let defaults = [
        ("Lead", 1, 10, Some(7)),
        ("Qualified", 2, 25, Some(10)),
        ("Demo", 3, 50, Some(14)),
        ("Proposal", 4, 75, Some(14)),
        ("Negotiation", 5, 90, Some(7)),
    ];
    let mut stages = Vec::new();
    for (name, order, prob, rot) in defaults {
        let s = create!(CrmPipelineStage {
            pipeline_id: p.id,
            name,
            stage_order: order,
            win_probability: prob,
            rotting_days: rot,
        })
        .await?;
        stages.push(s);
    }

    Ok((p, stages))
}

fn render_smart_doc_template(template: &str, account_name: &str, deal: &CrmDeal, items: &[CrmDealLineItem]) -> String {
    let formatted_value = format!("{} {:.2}", deal.currency_code, (deal.value_cents as f64) / 100.0);
    let mut lines_md = String::new();
    for it in items {
        lines_md.push_str(&format!(
            "- {} (qty {:.1} × {} {:.2}) = {} {:.2}\n",
            it.description,
            it.quantity,
            deal.currency_code,
            (it.unit_price_cents as f64) / 100.0,
            deal.currency_code,
            (it.total_cents as f64) / 100.0,
        ));
    }
    if lines_md.is_empty() {
        lines_md.push_str("- Standard delivery package\n");
    }

    template
        .replace("{{account.name}}", account_name)
        .replace("{{deal.title}}", &deal.title)
        .replace("{{deal.value}}", &formatted_value)
        .replace("{{deal.currency}}", &deal.currency_code)
        .replace("{{deal.line_items}}", &lines_md)
}

/// Enable / configure Opt-In CRM workspace module.
pub async fn update_settings(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<UpdateCrmSettingsInput>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    .or_abort(403)?;
    laravel::abort_unless(member.role.is_admin(), 403)?;

    let currency = input
        .default_currency
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("USD");

    let setting = match CrmWorkspaceSetting::first_where(CrmWorkspaceSetting::organization_id.eq(org.id)).await? {
        Some(mut s) => {
            update!(s {
                is_enabled: input.is_enabled,
                default_currency: currency,
                updated_by: Some(user.id),
            })
            .await?;
            s
        }
        None => {
            create!(CrmWorkspaceSetting {
                organization_id: org.id,
                is_enabled: input.is_enabled,
                default_currency: currency,
                updated_by: Some(user.id),
            })
            .await?
        }
    };

    if setting.is_enabled {
        let _ = ensure_default_pipeline(org.id, currency).await?;
    }

    Ok(Json(json!({ "settings": setting })))
}

/// Main Pipedrive-inspired CRM Workspace view (Kanban Pipeline, Weighted Forecast, Rotting & Next Activity indicators).
pub async fn index(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let current_member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?;
    let is_admin = current_member.is_some_and(|m| m.role.is_admin());
    let setting = CrmWorkspaceSetting::first_where(CrmWorkspaceSetting::organization_id.eq(org.id)).await?;
    let is_enabled = setting.as_ref().is_some_and(|s| s.is_enabled);
    let default_currency = setting
        .as_ref()
        .map(|s| s.default_currency.clone())
        .unwrap_or_else(|| "USD".to_owned());

    let (pipeline, stages) = if is_enabled {
        let (p, st) = ensure_default_pipeline(org.id, &default_currency).await?;
        (Some(p), st)
    } else {
        (None, Vec::new())
    };
    let stage_map: HashMap<u64, &CrmPipelineStage> = stages.iter().map(|s| (s.id, s)).collect();

    let deals = if is_enabled {
        CrmDeal::query()
            .filter(CrmDeal::organization_id.eq(org.id))
            .order_by(CrmDeal::id.desc())
            .get()
            .await?
    } else {
        Vec::new()
    };

    let leads = if is_enabled {
        CrmLead::query()
            .filter(CrmLead::organization_id.eq(org.id))
            .order_by(CrmLead::id.desc())
            .get()
            .await?
    } else {
        Vec::new()
    };

    let products = if is_enabled {
        CrmProduct::query()
            .filter(CrmProduct::organization_id.eq(org.id) & CrmProduct::is_active.eq(true))
            .order_by(CrmProduct::name.asc())
            .get()
            .await?
    } else {
        Vec::new()
    };

    let accounts = CustomerAccount::query()
        .filter(CustomerAccount::organization_id.eq(org.id))
        .order_by(CustomerAccount::name.asc())
        .get()
        .await?;
    let account_map: HashMap<u64, &CustomerAccount> = accounts.iter().map(|a| (a.id, a)).collect();

    let activities = if is_enabled {
        CrmActivity::query()
            .filter(CrmActivity::organization_id.eq(org.id))
            .order_by(CrmActivity::due_at.asc())
            .get()
            .await?
    } else {
        Vec::new()
    };

    let contacts = if is_enabled {
        CrmContact::query()
            .filter(CrmContact::organization_id.eq(org.id))
            .order_by(CrmContact::id.desc())
            .get()
            .await?
    } else {
        Vec::new()
    };

    let deal_ids: Vec<u64> = deals.iter().map(|d| d.id).collect();
    let line_items = if is_enabled && !deal_ids.is_empty() {
        CrmDealLineItem::query()
            .filter(CrmDealLineItem::deal_id.is_in(&deal_ids))
            .order_by(CrmDealLineItem::id.asc())
            .get()
            .await?
    } else {
        Vec::new()
    };

    let blueprints: Vec<Value> = if is_enabled {
        ProjectBlueprint::query()
            .filter(ProjectBlueprint::organization_id.eq(org.id))
            .order_by(ProjectBlueprint::name.asc())
            .get()
            .await?
            .into_iter()
            .map(|b| json!({ "id": b.id, "name": b.name, "template": b.template }))
            .collect()
    } else {
        Vec::new()
    };

    let now_sec = laravel::now().timestamp().as_second();
    let mut open_value_cents = 0i64;
    let mut weighted_forecast_cents = 0i64;
    let mut won_value_cents = 0i64;
    let mut rotting_deals_count = 0usize;
    let mut missing_activity_count = 0usize;

    let deal_dtos: Vec<Value> = deals
        .iter()
        .map(|d| {
            let st = stage_map.get(&d.stage_id).copied();
            let prob = st.map(|s| s.win_probability).unwrap_or(0);
            let days_in_stage = ((now_sec - d.stage_entered_at.as_second()).max(0)) / 86_400;
            let is_rotting = d.status == "open"
                && st
                    .and_then(|s| s.rotting_days)
                    .is_some_and(|threshold| days_in_stage >= i64::from(threshold));

            let open_acts: Vec<&CrmActivity> = activities
                .iter()
                .filter(|a| a.deal_id == Some(d.id) && a.completed_at.is_none())
                .collect();
            let next_act = open_acts.first().copied();
            let activity_health = if d.status != "open" {
                "closed"
            } else if let Some(act) = next_act {
                if act.due_at.as_second() < now_sec {
                    "overdue"
                } else {
                    "scheduled"
                }
            } else {
                "missing"
            };

            if d.status == "open" {
                open_value_cents = open_value_cents.saturating_add(d.value_cents);
                weighted_forecast_cents =
                    weighted_forecast_cents.saturating_add((d.value_cents.saturating_mul(i64::from(prob))) / 100);
                if is_rotting {
                    rotting_deals_count += 1;
                }
                if activity_health == "missing" {
                    missing_activity_count += 1;
                }
            } else if d.status == "won" {
                won_value_cents = won_value_cents.saturating_add(d.value_cents);
            }

            json!({
                "id": d.id,
                "pipeline_id": d.pipeline_id,
                "stage_id": d.stage_id,
                "stage_name": st.map(|s| s.name.as_str()).unwrap_or(""),
                "win_probability": prob,
                "title": d.title,
                "value_cents": d.value_cents,
                "weighted_value_cents": (d.value_cents.saturating_mul(i64::from(prob))) / 100,
                "currency_code": d.currency_code,
                "status": d.status,
                "customer_account_id": d.customer_account_id,
                "customer_account_name": d.customer_account_id.and_then(|aid| account_map.get(&aid)).map(|a| a.name.as_str()),
                "delivery_project_id": d.delivery_project_id,
                "smart_doc_page_id": d.smart_doc_page_id,
                "days_in_stage": days_in_stage,
                "is_rotting": is_rotting,
                "activity_health": activity_health,
                "next_activity": next_act.map(|a| json!({ "id": a.id, "kind": a.kind, "subject": a.subject, "due_at": a.due_at })),
            })
        })
        .collect();

    let payload = json!({
        "is_enabled": is_enabled,
        "is_admin": is_admin,
        "default_currency": default_currency,
        "pipeline": pipeline,
        "stages": stages,
        "deals": deal_dtos,
        "leads": leads,
        "products": products,
        "accounts": accounts,
        "contacts": contacts,
        "activities": activities,
        "line_items": line_items,
        "blueprints": blueprints,
        "summary": {
            "open_value_cents": open_value_cents,
            "weighted_forecast_cents": weighted_forecast_cents,
            "won_value_cents": won_value_cents,
            "rotting_deals_count": rotting_deals_count,
            "missing_activity_count": missing_activity_count,
        }
    });

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(payload).into_response());
    }

    Ok(inertia::render(
        "Workspace/Crm",
        props! {
            "organization" => json!({ "id": org.id, "name": org.name }),
            "crm" => payload,
        },
    )
    .into_response())
}

pub async fn store_contact(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreCrmContactInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    require_crm_enabled(org.id).await?;
    if let Some(aid) = input.customer_account_id {
        let acc = CustomerAccount::find_or_fail(aid).await?;
        laravel::abort_unless(acc.organization_id == org.id, 404)?;
    }
    let contact = create!(CrmContact {
        organization_id: org.id,
        customer_account_id: input.customer_account_id,
        first_name: input.first_name.trim(),
        last_name: input.last_name.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        email: input.email.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        phone: input.phone.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        job_title: input.job_title.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        owner_id: Some(user.id),
    })
    .await?;
    Ok(Created(json!({ "contact": contact })))
}

pub async fn store_lead(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreCrmLeadInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    require_crm_enabled(org.id).await?;
    if let Some(aid) = input.customer_account_id {
        let acc = CustomerAccount::find_or_fail(aid).await?;
        laravel::abort_unless(acc.organization_id == org.id, 404)?;
    }
    if let Some(cid) = input.contact_id {
        let c = CrmContact::find_or_fail(cid).await?;
        laravel::abort_unless(c.organization_id == org.id, 404)?;
    }
    let lead = create!(CrmLead {
        organization_id: org.id,
        title: input.title.trim(),
        customer_account_id: input.customer_account_id,
        contact_id: input.contact_id,
        source: input
            .source
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("inbound"),
        expected_value_cents: input.expected_value_cents.max(0),
        currency_code: input
            .currency_code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("USD"),
        status: "new",
        owner_id: Some(user.id),
        notes: input.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()),
    })
    .await?;
    Ok(Created(json!({ "lead": lead })))
}

pub async fn convert_lead(
    Authenticated(mut user): Authenticated<User>,
    mut lead: CrmLead,
    Valid(input): Valid<ConvertLeadInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    require_crm_enabled(org.id).await?;
    laravel::abort_unless(lead.organization_id == org.id, 404)?;

    let (pipeline, stages) = ensure_default_pipeline(org.id, &lead.currency_code).await?;
    let pipeline_id = input.pipeline_id.unwrap_or(pipeline.id);
    let stage_id = input.stage_id.or_else(|| stages.first().map(|s| s.id)).or_abort(422)?;

    let deal = create!(CrmDeal {
        organization_id: org.id,
        pipeline_id,
        stage_id,
        customer_account_id: lead.customer_account_id,
        contact_id: lead.contact_id,
        title: &lead.title,
        value_cents: lead.expected_value_cents,
        currency_code: &lead.currency_code,
        status: "open",
        stage_entered_at: laravel::now(),
        owner_id: lead.owner_id.or(Some(user.id)),
        notes: lead.notes.as_deref(),
    })
    .await?;

    update!(lead {
        status: "qualified",
        converted_deal_id: Some(deal.id),
    })
    .await?;

    Ok(Created(json!({ "lead": lead, "deal": deal })))
}

pub async fn store_product(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreCrmProductInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    require_crm_enabled(org.id).await?;
    if let Some(bp_id) = input.blueprint_id {
        let bp = ProjectBlueprint::find_or_fail(bp_id).await?;
        laravel::abort_unless(bp.organization_id == org.id, 404)?;
    }
    let cycle = match input.billing_cycle.as_deref() {
        Some("monthly") => "monthly",
        Some("annual") => "annual",
        _ => "one_time",
    };
    let product = create!(CrmProduct {
        organization_id: org.id,
        sku: input.sku.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        name: input.name.trim(),
        description: input.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        unit_price_cents: input.unit_price_cents.max(0),
        currency_code: input
            .currency_code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("USD"),
        billing_cycle: cycle,
        blueprint_id: input.blueprint_id,
        is_active: true,
    })
    .await?;
    Ok(Created(json!({ "product": product })))
}

pub async fn store_deal(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreCrmDealInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    require_crm_enabled(org.id).await?;
    let currency = input
        .currency_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("USD");
    let (pipeline, stages) = ensure_default_pipeline(org.id, currency).await?;
    let pipeline_id = if let Some(pid) = input.pipeline_id {
        let p = CrmPipeline::find_or_fail(pid).await?;
        laravel::abort_unless(p.organization_id == org.id, 404)?;
        p.id
    } else {
        pipeline.id
    };
    let stage_id = if let Some(sid) = input.stage_id {
        let st = CrmPipelineStage::find_or_fail(sid).await?;
        laravel::abort_unless(st.pipeline_id == pipeline_id, 422)?;
        st.id
    } else {
        stages.first().map(|s| s.id).or_abort(422)?
    };
    if let Some(aid) = input.customer_account_id {
        let acc = CustomerAccount::find_or_fail(aid).await?;
        laravel::abort_unless(acc.organization_id == org.id, 404)?;
    }
    if let Some(cid) = input.contact_id {
        let c = CrmContact::find_or_fail(cid).await?;
        laravel::abort_unless(c.organization_id == org.id, 404)?;
    }
    if let Some(bp_id) = input.delivery_blueprint_id {
        let bp = ProjectBlueprint::find_or_fail(bp_id).await?;
        laravel::abort_unless(bp.organization_id == org.id, 404)?;
    }

    let deal = create!(CrmDeal {
        organization_id: org.id,
        pipeline_id,
        stage_id,
        customer_account_id: input.customer_account_id,
        contact_id: input.contact_id,
        title: input.title.trim(),
        value_cents: input.value_cents.max(0),
        currency_code: currency,
        status: "open",
        expected_close_date: parse_opt_date(input.expected_close_date.as_deref())?,
        stage_entered_at: laravel::now(),
        owner_id: Some(user.id),
        delivery_blueprint_id: input.delivery_blueprint_id,
        notes: input.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()),
    })
    .await?;

    Ok(Created(json!({ "deal": deal })))
}

pub async fn update_deal(
    Authenticated(mut user): Authenticated<User>,
    mut deal: CrmDeal,
    Valid(input): Valid<UpdateCrmDealInput>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    require_crm_enabled(org.id).await?;
    laravel::abort_unless(deal.organization_id == org.id, 404)?;

    if let Sometimes::Present(sid) = input.stage_id
        && sid != deal.stage_id
    {
        let st = CrmPipelineStage::find_or_fail(sid).await?;
        laravel::abort_unless(st.pipeline_id == deal.pipeline_id, 422)?;
        let now: Timestamp = laravel::now().into();
        update!(deal {
            stage_id: sid,
            stage_entered_at: now,
        })
        .await?;
    }
    if let Sometimes::Present(val) = input.value_cents {
        update!(deal {
            value_cents: val.max(0)
        })
        .await?;
    }
    if let Sometimes::Present(st) = input.status {
        let valid = match st.as_str() {
            "won" => "won",
            "lost" => "lost",
            _ => "open",
        };
        update!(deal { status: valid }).await?;
    }
    if let Sometimes::Present(reason) = input.lost_reason {
        update!(deal { lost_reason: reason }).await?;
    }
    if let Sometimes::Present(notes) = input.notes {
        update!(deal { notes }).await?;
    }

    Ok(Json(json!({ "deal": deal })))
}

pub async fn store_line_item(
    Authenticated(mut user): Authenticated<User>,
    mut deal: CrmDeal,
    Valid(input): Valid<StoreDealLineItemInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    require_crm_enabled(org.id).await?;
    laravel::abort_unless(deal.organization_id == org.id, 404)?;

    let mut unit_price = input.unit_price_cents.max(0);
    if let Some(pid) = input.product_id {
        let prod = CrmProduct::find_or_fail(pid).await?;
        laravel::abort_unless(prod.organization_id == org.id, 404)?;
        if unit_price == 0 {
            unit_price = prod.unit_price_cents;
        }
        if deal.delivery_blueprint_id.is_none() && prod.blueprint_id.is_some() {
            update!(deal {
                delivery_blueprint_id: prod.blueprint_id,
            })
            .await?;
        }
    }

    let qty = input.quantity.max(0.0);
    let disc = input.discount_pct.clamp(0.0, 100.0);
    let total_cents = ((qty * (unit_price as f64)) * (1.0 - disc / 100.0)).round() as i64;

    let item = create!(CrmDealLineItem {
        deal_id: deal.id,
        product_id: input.product_id,
        description: input.description.trim(),
        quantity: qty,
        unit_price_cents: unit_price,
        discount_pct: disc,
        total_cents: total_cents.max(0),
        created_at: laravel::now(),
    })
    .await?;

    let all_items = CrmDealLineItem::query()
        .filter(CrmDealLineItem::deal_id.eq(deal.id))
        .get()
        .await?;
    let next_value: i64 = all_items.iter().map(|x| x.total_cents).sum();
    update!(deal {
        value_cents: next_value
    })
    .await?;

    Ok(Created(json!({ "line_item": item, "deal": deal })))
}

pub async fn store_activity(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreCrmActivityInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    require_crm_enabled(org.id).await?;
    if let Some(did) = input.deal_id {
        let d = CrmDeal::find_or_fail(did).await?;
        laravel::abort_unless(d.organization_id == org.id, 404)?;
    }
    if let Some(lid) = input.lead_id {
        let l = CrmLead::find_or_fail(lid).await?;
        laravel::abort_unless(l.organization_id == org.id, 404)?;
    }
    if let Some(aid) = input.customer_account_id {
        let acc = CustomerAccount::find_or_fail(aid).await?;
        laravel::abort_unless(acc.organization_id == org.id, 404)?;
    }
    let kind = match input.kind.as_deref() {
        Some("meeting") => "meeting",
        Some("demo") => "demo",
        Some("email") => "email",
        Some("follow_up") => "follow_up",
        _ => "call",
    };
    let act = create!(CrmActivity {
        organization_id: org.id,
        deal_id: input.deal_id,
        lead_id: input.lead_id,
        customer_account_id: input.customer_account_id,
        kind,
        subject: input.subject.trim(),
        due_at: input.due_at.unwrap_or_else(|| laravel::now().into()),
        owner_id: Some(user.id),
        notes: input.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()),
    })
    .await?;
    Ok(Created(json!({ "activity": act })))
}

pub async fn complete_activity(
    Authenticated(mut user): Authenticated<User>,
    mut act: CrmActivity,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    require_crm_enabled(org.id).await?;
    laravel::abort_unless(act.organization_id == org.id, 404)?;
    let now: Timestamp = laravel::now().into();
    update!(act {
        completed_at: Some(now)
    })
    .await?;
    Ok(Json(json!({ "activity": act })))
}

/// Smart Docs: renders a Proposal / Quote into M8 Native Docs (`pages`) with live Deal/Account/Line-Item variables!
pub async fn generate_smart_doc(
    Authenticated(mut user): Authenticated<User>,
    mut deal: CrmDeal,
    Valid(input): Valid<GenerateSmartDocInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    require_crm_enabled(org.id).await?;
    laravel::abort_unless(deal.organization_id == org.id, 404)?;

    let account_name = match deal.customer_account_id {
        Some(aid) => CustomerAccount::find(aid)
            .await?
            .map(|a| a.name)
            .unwrap_or_else(|| "Valued Customer".to_owned()),
        None => "Valued Customer".to_owned(),
    };
    let items = CrmDealLineItem::query()
        .filter(CrmDealLineItem::deal_id.eq(deal.id))
        .get()
        .await?;

    let default_tpl = "Proposal for {{account.name}}\nDeal: {{deal.title}}\nTotal Value: {{deal.value}}\n\nScope & Line Items:\n{{deal.line_items}}";
    let rendered = render_smart_doc_template(
        input.template_body.as_deref().unwrap_or(default_tpl),
        &account_name,
        &deal,
        &items,
    );

    let title = input
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("Proposal: {}", deal.title));
    let slug = format!("proposal-deal-{}-{}", deal.id, laravel::now().timestamp().as_second());

    let page = create!(Page {
        organization_id: org.id,
        owned_by_id: user.id,
        created_by_id: user.id,
        title: &title,
        slug: &slug,
        access: PageAccess::Public,
        scope: PageScope::Workspace,
        content_json: tiptap::plain_text_to_doc(&rendered),
        content_html: format!("<p>{}</p>", escape_html(&rendered).replace('\n', "<br/>")),
        content_stripped: Some(rendered.as_str()),
    })
    .await?;

    update!(deal {
        smart_doc_page_id: Some(page.id),
    })
    .await?;

    Ok(Created(json!({
        "page": { "id": page.id, "title": page.title, "slug": page.slug, "rendered_text": rendered },
        "deal": deal,
    })))
}

/// Zero-Friction Atomic & Idempotent Sales-to-Delivery Handoff:
/// 1. Marks Deal Won (idempotent: re-calling returns existing handoff artifacts without double-counting ARR/Budgets)
/// 2. Creates Delivery Project
/// 3. Links/copies Smart Doc Proposal into the Delivery Project's Native Docs
/// 4. Seeds Project Memory with customer commitments & scope
/// 5. Initializes Project Budget from exact integer-cent Deal value
/// 6. Updates Customer Account ARR (feeding Product Discovery)
/// 7. Enqueues `AgentDelivery::enqueue_deal_won` for Delivery/PM Agents.
pub async fn win_deal(
    Authenticated(mut user): Authenticated<User>,
    mut deal: CrmDeal,
    Valid(input): Valid<WinDealInput>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    require_crm_enabled(org.id).await?;
    laravel::abort_unless(deal.organization_id == org.id, 404)?;

    // Idempotency guard: if already Won & handed off, return existing artifacts without double-counting!
    if deal.status == "won"
        && let Some(pid) = deal.delivery_project_id
    {
        let project = Project::find_or_fail(pid).await?;
        let budget = ProjectBudget::first_where(ProjectBudget::project_id.eq(project.id)).await?;
        let mem = ProjectMemory::first_where(ProjectMemory::project_id.eq(project.id)).await?;
        return Ok(Json(json!({
            "deal": deal,
            "delivery_project": { "id": project.id, "key": project.key, "name": project.name },
            "budget": budget,
            "memory_id": mem.map(|m| m.id),
            "smart_doc_page_id": deal.smart_doc_page_id,
            "already_handed_off": true,
        })));
    }

    let now: Timestamp = laravel::now().into();
    let blueprint_id = input.blueprint_id.or(deal.delivery_blueprint_id);
    if let Some(bid) = blueprint_id {
        let bp = ProjectBlueprint::find_or_fail(bid).await?;
        laravel::abort_unless(bp.organization_id == org.id, 404)?;
    }

    let (deal_out, project, budget, memory_id, handoff_page_id, blueprint_tasks_created) =
        db::transaction(async |_| {
            let project = match deal.delivery_project_id {
                Some(pid) => Project::find_or_fail(pid).await?,
                None => {
                    let key = input
                        .project_key
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_uppercase())
                        .unwrap_or_else(|| format!("DL{}", deal.id));
                    let name = input
                        .project_name
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("Delivery: {}", deal.title));

                    create_project(CreateProjectParams {
                        organization: &org,
                        creator: &user,
                        key: &key,
                        name: &name,
                        description: deal.notes.as_deref(),
                        template: ProjectTemplate::Scrum,
                        lead_id: Some(user.id),
                        default_assignee: DefaultAssignee::Unassigned,
                        avatar_color: None,
                        permission_scheme_id: None,
                        category_id: None,
                        notification_scheme_id: None,
                    })
                    .await?
                }
            };

            let blueprint = match blueprint_id {
                Some(bid) => ProjectBlueprint::find(bid).await?,
                None => None,
            };
            let blueprint_name = blueprint.as_ref().map(|b| b.name.clone());

            // Instantiate blueprint tasks into the newly created Delivery Project when a blueprint is linked!
            let mut blueprint_tasks_created = 0usize;
            if let Some(ref bp) = blueprint
                && let Some(tasks_arr) = bp.staging_data.get("tasks").and_then(Value::as_array)
                && !tasks_arr.is_empty()
            {
                let issue_types = IssueType::query()
                    .filter(IssueType::organization_id.eq(org.id))
                    .order_by(IssueType::id.asc())
                    .get()
                    .await?;
                let priorities = Priority::query()
                    .filter(Priority::organization_id.eq(org.id))
                    .get()
                    .await?;
                let default_type_id = issue_types
                    .iter()
                    .find(|t| !t.is_subtask)
                    .or_else(|| issue_types.first())
                    .map(|t| t.id);
                if let Some(default_tid) = default_type_id {
                    let launch_date = laravel::now().date();
                    let mut ref_to_issue: HashMap<String, Issue> = HashMap::new();
                    for task_val in tasks_arr.iter().take(100) {
                        let Some(summary) = task_val
                            .get("summary")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                        else {
                            continue;
                        };
                        let issue_type_id = task_val
                            .get("issue_type_slug")
                            .and_then(Value::as_str)
                            .and_then(|slug| {
                                issue_types
                                    .iter()
                                    .find(|t| t.slug.eq_ignore_ascii_case(slug))
                                    .map(|t| t.id)
                            })
                            .unwrap_or(default_tid);
                        let priority_id = task_val.get("priority_slug").and_then(Value::as_str).and_then(|slug| {
                            priorities
                                .iter()
                                .find(|p| p.slug.eq_ignore_ascii_case(slug))
                                .map(|p| p.id)
                        });
                        let offset_days = task_val.get("offset_days").and_then(Value::as_i64).unwrap_or(0);
                        let start_date = launch_date.checked_add(offset_days.days()).ok();
                        let due_date = match (start_date, task_val.get("duration_days").and_then(Value::as_i64)) {
                            (Some(s), Some(dur)) if dur >= 0 => s.checked_add(dur.days()).ok(),
                            (Some(s), None) => Some(s),
                            _ => None,
                        };
                        let parent_id = task_val
                            .get("parent_ref")
                            .and_then(Value::as_str)
                            .and_then(|pref| ref_to_issue.get(pref).map(|i| i.id));
                        let description_json = task_val
                            .get("description")
                            .and_then(Value::as_str)
                            .map(tiptap::plain_text_to_doc);
                        let created = create_issue(CreateIssueParams {
                            project: project.clone(),
                            reporter: user.clone(),
                            issue_type_id,
                            status_id: None,
                            priority_id,
                            summary: summary.to_owned(),
                            description_json,
                            assignee_id: None,
                            team_id: None,
                            parent_id,
                            epic_id: None,
                            story_points: None,
                            original_estimate_minutes: None,
                            start_date,
                            due_date,
                            labels: Vec::new(),
                            component_ids: Vec::new(),
                            fix_version_ids: Vec::new(),
                            affects_version_ids: Vec::new(),
                            automation_depth: 0,
                        })
                        .await?;
                        if let Some(ref_key) = task_val.get("ref_key").and_then(Value::as_str) {
                            ref_to_issue.insert(ref_key.to_owned(), created);
                        }
                        blueprint_tasks_created += 1;
                    }
                }
            }

            let mut handoff_page_id = deal.smart_doc_page_id;
            if let Some(pid) = handoff_page_id {
                let _ = create!(ProjectPage {
                    organization_id: org.id,
                    project_id: project.id,
                    page_id: pid,
                })
                .await;
            } else {
                let text = format!(
                    "Delivery Kickoff & Scope for '{}'\nDeal Value: {} {:.2}\nNotes: {}",
                    deal.title,
                    deal.currency_code,
                    (deal.value_cents as f64) / 100.0,
                    deal.notes.as_deref().unwrap_or("Standard scope")
                );
                let slug = format!("kickoff-deal-{}-{}", deal.id, now.as_second());
                let page = create!(Page {
                    organization_id: org.id,
                    owned_by_id: user.id,
                    created_by_id: user.id,
                    title: &format!("Kickoff Scope: {}", deal.title),
                    slug: &slug,
                    access: PageAccess::Public,
                    scope: PageScope::Project,
                    content_json: tiptap::plain_text_to_doc(&text),
                    content_html: format!("<p>{}</p>", escape_html(&text).replace('\n', "<br/>")),
                    content_stripped: Some(text.as_str()),
                })
                .await?;
                let _ = create!(ProjectPage {
                    organization_id: org.id,
                    project_id: project.id,
                    page_id: page.id,
                })
                .await;
                handoff_page_id = Some(page.id);
            }

            let memory = create!(ProjectMemory {
                project_id: project.id,
                author_id: Some(user.id),
                category: "commitment",
                content: &format!(
                    "CRM Deal Won: '{}' (value: {} {:.2}{}). {}",
                    deal.title,
                    deal.currency_code,
                    (deal.value_cents as f64) / 100.0,
                    blueprint_name
                        .as_deref()
                        .map(|b| format!(", blueprint: {b}"))
                        .unwrap_or_default(),
                    deal.notes.as_deref().unwrap_or("No additional notes.")
                ),
                source_ref: &format!("crm_deal:{}", deal.id),
                confidence: 100,
                version: 1,
                state: "approved",
                pinned: true,
            })
            .await?;

            let budget = create!(ProjectBudget {
                organization_id: org.id,
                project_id: project.id,
                name: &format!("Initial Budget — {}", deal.title),
                currency_code: &deal.currency_code,
                budget_type: "fixed_price",
                planned_labor_cents: deal.value_cents,
                planned_non_labor_cents: 0,
                alert_threshold_pcts: json!([75, 90, 100]),
                last_alert_pct: 0,
                notes: Some("Auto-initialized from CRM Deal Won handoff"),
                created_by: Some(user.id),
            })
            .await?;

            if let Some(aid) = deal.customer_account_id
                && let Some(mut acc) = CustomerAccount::find(aid).await?
                && acc.organization_id == org.id
            {
                let next_arr = acc.arr_cents.saturating_add(deal.value_cents);
                update!(acc { arr_cents: next_arr }).await?;
            }

            update!(deal {
                status: "won",
                won_at: Some(now),
                delivery_project_id: Some(project.id),
                delivery_blueprint_id: blueprint_id,
                smart_doc_page_id: handoff_page_id,
            })
            .await?;

            Ok::<_, laravel::Error>((
                deal,
                project,
                budget,
                memory.id,
                handoff_page_id,
                blueprint_tasks_created,
            ))
        })
        .await?;

    let _ = AgentDelivery::enqueue_deal_won(
        org.id,
        project.id,
        deal_out.id,
        &deal_out.title,
        deal_out.value_cents,
        json!({
            "currency_code": deal_out.currency_code,
            "customer_account_id": deal_out.customer_account_id,
            "budget_id": budget.id,
            "memory_id": memory_id,
            "smart_doc_page_id": handoff_page_id,
            "blueprint_tasks_created": blueprint_tasks_created,
        }),
    )
    .await;

    Ok(Json(json!({
        "deal": deal_out,
        "delivery_project": { "id": project.id, "key": project.key, "name": project.name },
        "budget": budget,
        "memory_id": memory_id,
        "smart_doc_page_id": handoff_page_id,
        "blueprint_tasks_created": blueprint_tasks_created,
        "already_handed_off": false,
    })))
}
