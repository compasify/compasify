use std::collections::HashMap;

use laravel::db;
use laravel::http::{Created, Response};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::Sometimes;
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{Issue, JobRole, OrganizationMember, PlaceholderUser, Project, ResourceBooking, User, Worklog};
use crate::services::permissions::PermissionService;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreJobRoleInput {
    #[validate(required, max_length(100))]
    pub name: String,
    #[serde(default)]
    pub default_cost_rate_cents: i64,
    #[serde(default)]
    pub default_bill_rate_cents: i64,
    #[validate(max_length(8))]
    pub currency_code: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StorePlaceholderInput {
    #[validate(required, max_length(120))]
    pub name: String,
    pub job_role_id: Option<u64>,
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default = "default_capacity_minutes")]
    pub daily_capacity_minutes: i32,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SwapPlaceholderInput {
    pub user_id: u64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreResourceBookingInput {
    pub project_id: u64,
    pub user_id: Option<u64>,
    pub placeholder_user_id: Option<u64>,
    pub job_role_id: Option<u64>,
    pub booking_type: Option<String>,    // soft | hard
    pub allocation_mode: Option<String>, // basic | daily | flexible
    #[validate(required, max_length(32))]
    pub start_date: String,
    #[validate(required, max_length(32))]
    pub end_date: String,
    #[serde(default)]
    pub total_minutes: i32,
    #[serde(default)]
    pub daily_minutes: Value,
    #[validate(max_length(1000))]
    pub notes: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateResourceBookingInput {
    pub booking_type: Sometimes<String>,
    pub allocation_mode: Sometimes<String>,
    pub start_date: Sometimes<String>,
    pub end_date: Sometimes<String>,
    pub total_minutes: Sometimes<i32>,
    pub daily_minutes: Sometimes<Value>,
    pub notes: Sometimes<Option<String>>,
}

fn default_capacity_minutes() -> i32 {
    480
}

fn parse_date(raw: &str) -> laravel::Result<Date> {
    raw.trim()
        .parse::<Date>()
        .map_err(|_| laravel::abort_with(422, "Invalid date format (expected YYYY-MM-DD)."))
}

pub async fn index(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id))
        .with(OrganizationMember::user)
        .get()
        .await?;

    let job_roles = JobRole::query()
        .filter(JobRole::organization_id.eq(org.id))
        .order_by(JobRole::name.asc())
        .get()
        .await?;

    let placeholders = PlaceholderUser::query()
        .filter(PlaceholderUser::organization_id.eq(org.id))
        .order_by(PlaceholderUser::id.desc())
        .get()
        .await?;

    let bookings = ResourceBooking::query()
        .filter(ResourceBooking::organization_id.eq(org.id))
        .order_by(ResourceBooking::start_date.asc())
        .get()
        .await?;

    let projects = PermissionService::browsable_projects(&user, org.id).await?;
    let project_ids: Vec<u64> = projects.iter().map(|p| p.id).collect();
    let project_map: HashMap<u64, &Project> = projects.iter().map(|p| (p.id, p)).collect();

    // Cross-project utilization comparison: Planned Bookings vs Assigned Issue Effort vs Logged Timesheets!
    let issues = if project_ids.is_empty() {
        Vec::new()
    } else {
        Issue::query()
            .filter(
                Issue::organization_id.eq(org.id)
                    & Issue::project_id.is_in(project_ids)
                    & Issue::deleted_at.is_null()
                    & Issue::archived_at.is_null(),
            )
            .get()
            .await?
    };
    let issue_ids_vec: Vec<u64> = issues.iter().map(|i| i.id).collect();

    let mut assigned_effort_by_user: HashMap<u64, i64> = HashMap::new();
    for iss in &issues {
        if let Some(uid) = iss.assignee_id {
            let mins = i64::from(iss.original_estimate_minutes.unwrap_or(0));
            *assigned_effort_by_user.entry(uid).or_insert(0) += mins;
        }
    }

    let mut logged_by_user: HashMap<u64, i64> = HashMap::new();
    let worklogs = if issue_ids_vec.is_empty() {
        Vec::new()
    } else {
        Worklog::query()
            .filter(Worklog::issue_id.is_in(issue_ids_vec))
            .get()
            .await?
    };
    for w in &worklogs {
        *logged_by_user.entry(w.author_id).or_insert(0) += i64::from(w.time_spent_minutes);
    }

    let mut soft_booking_by_user: HashMap<u64, i64> = HashMap::new();
    let mut hard_booking_by_user: HashMap<u64, i64> = HashMap::new();
    let mut booking_by_placeholder: HashMap<u64, i64> = HashMap::new();

    for b in &bookings {
        if let Some(uid) = b.user_id {
            if b.booking_type == "soft" {
                *soft_booking_by_user.entry(uid).or_insert(0) += i64::from(b.total_minutes);
            } else {
                *hard_booking_by_user.entry(uid).or_insert(0) += i64::from(b.total_minutes);
            }
        }
        if let Some(pid) = b.placeholder_user_id {
            *booking_by_placeholder.entry(pid).or_insert(0) += i64::from(b.total_minutes);
        }
    }

    // 40h/week (2400 min) baseline reference per active member for utilization percentage
    let utilization: Vec<Value> = members
        .iter()
        .map(|m| {
            let uid = m.user_id;
            let hard_mins = *hard_booking_by_user.get(&uid).unwrap_or(&0);
            let soft_mins = *soft_booking_by_user.get(&uid).unwrap_or(&0);
            let planned_mins = hard_mins + soft_mins;
            let assigned_mins = *assigned_effort_by_user.get(&uid).unwrap_or(&0);
            let logged_mins = *logged_by_user.get(&uid).unwrap_or(&0);
            let weekly_capacity = 2400i64;
            let utilization_pct = ((planned_mins * 100) / weekly_capacity.max(1)).min(999);
            json!({
                "resource_kind": "user",
                "user_id": uid,
                "name": m.user.name,
                "email": m.user.email,
                "hard_booking_minutes": hard_mins,
                "soft_booking_minutes": soft_mins,
                "planned_booking_minutes": planned_mins,
                "assigned_effort_minutes": assigned_mins,
                "logged_timesheet_minutes": logged_mins,
                "utilization_pct": utilization_pct,
                "overallocated": planned_mins > weekly_capacity || assigned_mins > weekly_capacity,
            })
        })
        .collect();

    let booking_dtos: Vec<Value> = bookings
        .iter()
        .map(|b| {
            json!({
                "id": b.id,
                "project_id": b.project_id,
                "project_name": project_map.get(&b.project_id).map(|p| p.name.as_str()).unwrap_or(""),
                "user_id": b.user_id,
                "placeholder_user_id": b.placeholder_user_id,
                "job_role_id": b.job_role_id,
                "booking_type": b.booking_type,
                "allocation_mode": b.allocation_mode,
                "start_date": b.start_date.to_string(),
                "end_date": b.end_date.to_string(),
                "total_minutes": b.total_minutes,
                "daily_minutes": b.daily_minutes,
                "notes": b.notes,
            })
        })
        .collect();

    let is_admin = members.iter().any(|m| m.user_id == user.id && m.role.is_admin());

    let payload = json!({
        "is_admin": is_admin,
        "job_roles": job_roles,
        "placeholders": placeholders.iter().map(|p| json!({
            "id": p.id,
            "name": p.name,
            "job_role_id": p.job_role_id,
            "skills": p.skills,
            "daily_capacity_minutes": p.daily_capacity_minutes,
            "replaced_by_user_id": p.replaced_by_user_id,
            "planned_booking_minutes": booking_by_placeholder.get(&p.id).copied().unwrap_or(0),
        })).collect::<Vec<_>>(),
        "bookings": booking_dtos,
        "utilization": utilization,
        "projects": projects.iter().map(|p| json!({ "id": p.id, "key": p.key, "name": p.name })).collect::<Vec<_>>(),
        "members": members.iter().map(|m| m.user.to_summary()).collect::<Vec<_>>(),
    });

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(payload).into_response());
    }

    Ok(inertia::render(
        "Workspace/ResourcePlanner",
        props! {
            "organization" => json!({ "id": org.id, "name": org.name }),
            "planner" => payload,
        },
    )
    .into_response())
}

pub async fn store_job_role(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreJobRoleInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    .or_abort(403)?;
    laravel::abort_unless(member.role.is_admin(), 403)?;
    let role = create!(JobRole {
        organization_id: org.id,
        name: input.name.trim(),
        default_cost_rate_cents: input.default_cost_rate_cents.max(0),
        default_bill_rate_cents: input.default_bill_rate_cents.max(0),
        currency_code: input
            .currency_code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("USD"),
    })
    .await?;

    Ok(Created(json!({ "job_role": role })))
}

pub async fn store_placeholder(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StorePlaceholderInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    .or_abort(403)?;
    laravel::abort_unless(member.role.is_admin(), 403)?;
    let placeholder = create!(PlaceholderUser {
        organization_id: org.id,
        job_role_id: input.job_role_id,
        name: input.name.trim(),
        skills: json!(input.skills),
        daily_capacity_minutes: input.daily_capacity_minutes.clamp(60, 1440),
    })
    .await?;

    Ok(Created(json!({ "placeholder": placeholder })))
}

/// 1-click bulk swap: converts all ResourceBookings referencing `placeholder` to `input.user_id`.
pub async fn swap_placeholder(
    Authenticated(mut user): Authenticated<User>,
    mut placeholder: PlaceholderUser,
    Valid(input): Valid<SwapPlaceholderInput>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let actor_member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    .or_abort(403)?;
    laravel::abort_unless(actor_member.role.is_admin(), 403)?;
    laravel::abort_unless(placeholder.organization_id == org.id, 404)?;

    let target_member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(input.user_id),
    )
    .await?;
    laravel::abort_unless(target_member.is_some(), 422)?;

    let pid = placeholder.id as i64;
    let uid = input.user_id as i64;
    let moved_bookings = db::query!(
        "UPDATE resource_bookings
         SET user_id = {uid}, placeholder_user_id = NULL, updated_at = clock_timestamp()
         WHERE placeholder_user_id = {pid}"
    )
    .update()
    .await?;

    update!(placeholder {
        replaced_by_user_id: Some(input.user_id),
    })
    .await?;

    Ok(Json(json!({
        "placeholder": placeholder,
        "swapped_bookings_count": moved_bookings,
    })))
}

pub async fn store_booking(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreResourceBookingInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let actor_member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    .or_abort(403)?;
    laravel::abort_unless(actor_member.role.is_admin(), 403)?;
    let project = Project::find_or_fail(input.project_id).await?;
    laravel::abort_unless(project.organization_id == org.id, 404)?;
    laravel::abort_unless(input.user_id.is_some() || input.placeholder_user_id.is_some(), 422)?;

    let start_date = parse_date(&input.start_date)?;
    let end_date = parse_date(&input.end_date)?;
    laravel::abort_unless(end_date >= start_date, 422)?;

    let booking_type = match input.booking_type.as_deref() {
        Some("soft") => "soft",
        _ => "hard",
    };
    let allocation_mode = match input.allocation_mode.as_deref() {
        Some("daily") => "daily",
        Some("flexible") => "flexible",
        _ => "basic",
    };

    let daily_minutes = if input.daily_minutes.is_object() {
        input.daily_minutes
    } else {
        json!({})
    };

    let computed_total = if input.total_minutes > 0 {
        input.total_minutes
    } else if let Some(map) = daily_minutes.as_object() {
        map.values().filter_map(|v| v.as_i64()).sum::<i64>() as i32
    } else {
        480
    };

    let booking = create!(ResourceBooking {
        organization_id: org.id,
        project_id: project.id,
        user_id: input.user_id,
        placeholder_user_id: input.placeholder_user_id,
        job_role_id: input.job_role_id,
        booking_type,
        allocation_mode,
        start_date,
        end_date,
        total_minutes: computed_total,
        daily_minutes,
        notes: input.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        created_by: Some(user.id),
    })
    .await?;

    Ok(Created(json!({ "booking": booking })))
}

pub async fn update_booking(
    Authenticated(mut user): Authenticated<User>,
    mut booking: ResourceBooking,
    Valid(input): Valid<UpdateResourceBookingInput>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let actor_member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    .or_abort(403)?;
    laravel::abort_unless(actor_member.role.is_admin(), 403)?;
    laravel::abort_unless(booking.organization_id == org.id, 404)?;

    if let Sometimes::Present(bt) = input.booking_type {
        let bt = if bt == "soft" { "soft" } else { "hard" };
        update!(booking { booking_type: bt }).await?;
    }
    if let Sometimes::Present(mode) = input.allocation_mode {
        let mode = match mode.as_str() {
            "daily" => "daily",
            "flexible" => "flexible",
            _ => "basic",
        };
        update!(booking { allocation_mode: mode }).await?;
    }
    if let Sometimes::Present(sd) = input.start_date {
        let start_date = parse_date(&sd)?;
        update!(booking { start_date }).await?;
    }
    if let Sometimes::Present(ed) = input.end_date {
        let end_date = parse_date(&ed)?;
        update!(booking { end_date }).await?;
    }
    if let Sometimes::Present(mins) = input.total_minutes {
        update!(booking {
            total_minutes: mins.max(0)
        })
        .await?;
    }
    if let Sometimes::Present(dm) = input.daily_minutes
        && dm.is_object()
    {
        update!(booking { daily_minutes: dm }).await?;
    }
    if let Sometimes::Present(notes) = input.notes {
        update!(booking { notes }).await?;
    }

    Ok(Json(json!({ "booking": booking })))
}

pub async fn destroy_booking(
    Authenticated(mut user): Authenticated<User>,
    booking: ResourceBooking,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let actor_member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    .or_abort(403)?;
    laravel::abort_unless(actor_member.role.is_admin(), 403)?;
    laravel::abort_unless(booking.organization_id == org.id, 404)?;
    booking.delete().await?;
    Ok(Json(json!({ "deleted": true })))
}
