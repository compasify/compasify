use laravel::model::model;
use laravel::time::{Timestamp, civil::Date};
use serde_json::Value;

#[model]
pub struct CrmWorkspaceSetting {
    pub id: u64,
    pub organization_id: u64,
    #[default]
    pub is_enabled: bool,
    #[default]
    pub default_currency: String,
    pub updated_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct CrmContact {
    pub id: u64,
    pub organization_id: u64,
    pub customer_account_id: Option<u64>,
    pub first_name: String,
    pub last_name: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub job_title: Option<String>,
    pub owner_id: Option<u64>,
    #[default]
    pub metadata: Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct CrmPipeline {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    #[default]
    pub currency_code: String,
    #[default]
    pub is_default: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct CrmPipelineStage {
    pub id: u64,
    pub pipeline_id: u64,
    pub name: String,
    #[default]
    pub stage_order: i32,
    #[default]
    pub win_probability: i32,
    pub rotting_days: Option<i32>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct CrmProduct {
    pub id: u64,
    pub organization_id: u64,
    pub sku: Option<String>,
    pub name: String,
    pub description: Option<String>,
    #[default]
    pub unit_price_cents: i64,
    #[default]
    pub currency_code: String,
    #[default]
    pub billing_cycle: String,
    pub blueprint_id: Option<u64>,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct CrmDeal {
    pub id: u64,
    pub organization_id: u64,
    pub pipeline_id: u64,
    pub stage_id: u64,
    pub customer_account_id: Option<u64>,
    pub contact_id: Option<u64>,
    pub title: String,
    #[default]
    pub value_cents: i64,
    #[default]
    pub currency_code: String,
    #[default]
    pub status: String,
    pub lost_reason: Option<String>,
    pub expected_close_date: Option<Date>,
    #[default]
    pub stage_entered_at: Timestamp,
    pub won_at: Option<Timestamp>,
    pub owner_id: Option<u64>,
    pub delivery_project_id: Option<u64>,
    pub delivery_blueprint_id: Option<u64>,
    pub smart_doc_page_id: Option<u64>,
    pub notes: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct CrmLead {
    pub id: u64,
    pub organization_id: u64,
    pub title: String,
    pub customer_account_id: Option<u64>,
    pub contact_id: Option<u64>,
    #[default]
    pub source: String,
    #[default]
    pub expected_value_cents: i64,
    #[default]
    pub currency_code: String,
    #[default]
    pub status: String,
    pub owner_id: Option<u64>,
    pub converted_deal_id: Option<u64>,
    pub notes: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct CrmDealLineItem {
    pub id: u64,
    pub deal_id: u64,
    pub product_id: Option<u64>,
    pub description: String,
    #[default]
    pub quantity: f64,
    #[default]
    pub unit_price_cents: i64,
    #[default]
    pub discount_pct: f64,
    #[default]
    pub total_cents: i64,
    #[default]
    pub created_at: Timestamp,
}

#[model]
pub struct CrmActivity {
    pub id: u64,
    pub organization_id: u64,
    pub deal_id: Option<u64>,
    pub lead_id: Option<u64>,
    pub customer_account_id: Option<u64>,
    #[default]
    pub kind: String,
    pub subject: String,
    pub due_at: Timestamp,
    pub completed_at: Option<Timestamp>,
    pub owner_id: Option<u64>,
    pub notes: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
