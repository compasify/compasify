use laravel::model::model;
use laravel::time::{Timestamp, civil::Date};
use serde_json::Value;

#[model]
pub struct ActivityType {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    #[default]
    pub is_billable_default: bool,
    #[default]
    pub is_active: bool,
    #[default]
    pub position: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct TimesheetPeriod {
    pub id: u64,
    pub organization_id: u64,
    pub user_id: u64,
    pub period_start: Date,
    pub period_end: Date,
    #[default]
    pub status: String,
    pub submitted_at: Option<Timestamp>,
    pub reviewed_by: Option<u64>,
    pub reviewed_at: Option<Timestamp>,
    pub review_note: Option<String>,
    pub locked_at: Option<Timestamp>,
    #[default]
    pub total_minutes: i32,
    #[default]
    pub billable_minutes: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct WorklogTimer {
    pub id: u64,
    pub organization_id: u64,
    pub user_id: u64,
    pub issue_id: u64,
    pub activity_type_id: Option<u64>,
    #[default]
    pub is_billable: bool,
    pub description: Option<String>,
    #[default]
    pub started_at: Timestamp,
    pub stopped_at: Option<Timestamp>,
    #[default]
    pub created_at: Timestamp,
}

#[model]
pub struct JobRole {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    #[default]
    pub default_cost_rate_cents: i64,
    #[default]
    pub default_bill_rate_cents: i64,
    #[default]
    pub currency_code: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct PlaceholderUser {
    pub id: u64,
    pub organization_id: u64,
    pub job_role_id: Option<u64>,
    pub name: String,
    #[default]
    pub skills: Value,
    #[default]
    pub daily_capacity_minutes: i32,
    pub replaced_by_user_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ResourceBooking {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub user_id: Option<u64>,
    pub placeholder_user_id: Option<u64>,
    pub job_role_id: Option<u64>,
    #[default]
    pub booking_type: String,
    #[default]
    pub allocation_mode: String,
    pub start_date: Date,
    pub end_date: Date,
    #[default]
    pub total_minutes: i32,
    #[default]
    pub daily_minutes: Value,
    pub notes: Option<String>,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ProjectBudget {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub name: String,
    #[default]
    pub currency_code: String,
    #[default]
    pub budget_type: String,
    #[default]
    pub planned_labor_cents: i64,
    #[default]
    pub planned_non_labor_cents: i64,
    #[default]
    pub alert_threshold_pcts: Value,
    #[default]
    pub last_alert_pct: i32,
    pub fiscal_year: Option<i32>,
    pub notes: Option<String>,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ProjectBudgetItem {
    pub id: u64,
    pub project_budget_id: u64,
    #[default]
    pub category: String,
    #[default]
    pub cost_class: String,
    pub description: String,
    #[default]
    pub quantity: f64,
    #[default]
    pub unit_cost_cents: i64,
    #[default]
    pub planned_cents: i64,
    #[default]
    pub actual_cents: i64,
    pub incurred_on: Option<Date>,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Exact integer-cent prorating: `round(minutes * hourly_cents / 60)` without floating-point drift.
pub fn prorate_hourly_cents(minutes: i64, hourly_cents: i64) -> i64 {
    if minutes <= 0 || hourly_cents <= 0 {
        return 0;
    }
    let numerator = minutes.saturating_mul(hourly_cents);
    (numerator.saturating_add(30)) / 60
}
