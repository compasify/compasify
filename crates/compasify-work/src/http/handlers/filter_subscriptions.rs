use laravel::http::Created;
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::{Value, json};

use crate::jobs::send_filter_subscription::{compute_next_run_at, parse_cron_expr};
use crate::models::{
    FilterSubscription, SavedFilter, SavedFilterPolicy, SubscriptionFrequency, SubscriptionRecipientType, User,
};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreSubscriptionInput {
    #[serde(default)]
    pub frequency: SubscriptionFrequency,
    #[validate(max_length(100))]
    pub cron_expr: Option<String>,
    #[serde(default = "default_recipient_type")]
    pub recipient_type: String,
    #[serde(default = "empty_array")]
    pub recipient_ids: Value,
    #[serde(default)]
    pub email_when_empty: bool,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateSubscriptionInput {
    pub subscription_id: Option<u64>,
    pub frequency: Sometimes<SubscriptionFrequency>,
    pub cron_expr: Sometimes<Option<String>>,
    pub recipient_type: Sometimes<String>,
    pub recipient_ids: Sometimes<Value>,
    pub email_when_empty: Sometimes<bool>,
    pub is_active: Sometimes<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DestroySubscriptionInput {
    pub subscription_id: u64,
}

fn default_recipient_type() -> String {
    "self".to_owned()
}

fn empty_array() -> Value {
    json!([])
}

fn default_true() -> bool {
    true
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    filter: SavedFilter,
    input: ValidRequest<StoreSubscriptionInput>,
) -> laravel::Result<Response> {
    user.authorize(SavedFilterPolicy::view, &filter).await?;
    let (form, request) = input.into_parts();

    let Some(rtype) = SubscriptionRecipientType::from_wire(&form.recipient_type) else {
        invalid!(recipient_type => "Invalid recipient type.");
    };

    let normalized_cron = form
        .cron_expr
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if form.frequency == SubscriptionFrequency::Cron {
        let Some(ref expr) = normalized_cron else {
            invalid!(cron_expr => "Cron expression is required when frequency is cron.");
        };
        if let Err(err) = parse_cron_expr(expr) {
            invalid!(cron_expr => format!("Invalid cron expression: {err}"));
        }
    }

    let now = laravel::now().timestamp();
    let next_run_at = compute_next_run_at(form.frequency, normalized_cron.as_deref(), now);

    let sub = create!(FilterSubscription {
        saved_filter_id: filter.id,
        created_by: user.id,
        frequency: form.frequency,
        cron_expr: normalized_cron.as_deref(),
        recipient_type: rtype.as_wire(),
        recipient_ids: form.recipient_ids,
        email_when_empty: form.email_when_empty,
        next_run_at: Some(next_run_at),
        is_active: form.is_active,
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(sub).into_response());
    }

    inertia::flash("toast", "Filter subscription created.")?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    filter: SavedFilter,
    input: ValidRequest<UpdateSubscriptionInput>,
) -> laravel::Result<Response> {
    user.authorize(SavedFilterPolicy::view, &filter).await?;
    let (form, request) = input.into_parts();

    let mut sub = if let Some(sid) = form.subscription_id {
        FilterSubscription::first_where(
            FilterSubscription::id.eq(sid) & FilterSubscription::saved_filter_id.eq(filter.id),
        )
        .await?
        .or_abort(404)?
    } else {
        FilterSubscription::first_where(
            FilterSubscription::saved_filter_id.eq(filter.id) & FilterSubscription::created_by.eq(user.id),
        )
        .await?
        .or_abort(404)?
    };

    if sub.created_by != user.id && !user.can(SavedFilterPolicy::update, &filter).await? {
        return Err(laravel::abort(403));
    }

    let next_freq = match form.frequency {
        Sometimes::Present(freq) => freq,
        Sometimes::Missing => sub.frequency,
    };
    let next_cron: Option<String> = match &form.cron_expr {
        Sometimes::Present(c) => c.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned),
        Sometimes::Missing => sub.cron_expr.clone(),
    };

    if next_freq == SubscriptionFrequency::Cron {
        let Some(ref expr) = next_cron else {
            invalid!(cron_expr => "Cron expression is required when frequency is cron.");
        };
        if let Err(err) = parse_cron_expr(expr) {
            invalid!(cron_expr => format!("Invalid cron expression: {err}"));
        }
    }

    if form.frequency.present().is_some() || form.cron_expr.present().is_some() {
        let next = compute_next_run_at(next_freq, next_cron.as_deref(), laravel::now().timestamp());
        update!(sub {
            frequency: next_freq,
            cron_expr: next_cron.as_deref(),
            next_run_at: Some(next),
        })
        .await?;
    }
    if let Sometimes::Present(ref rt) = form.recipient_type {
        let Some(parsed) = SubscriptionRecipientType::from_wire(rt) else {
            invalid!(recipient_type => "Invalid recipient type.");
        };
        update!(sub {
            recipient_type: parsed.as_wire(),
        })
        .await?;
    }
    if let Sometimes::Present(rids) = form.recipient_ids {
        update!(sub { recipient_ids: rids }).await?;
    }
    if let Sometimes::Present(ewe) = form.email_when_empty {
        update!(sub { email_when_empty: ewe }).await?;
    }
    if let Sometimes::Present(active) = form.is_active {
        update!(sub { is_active: active }).await?;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(sub).into_response());
    }

    inertia::flash("toast", "Subscription updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    filter: SavedFilter,
    input: ValidRequest<DestroySubscriptionInput>,
) -> laravel::Result<Response> {
    user.authorize(SavedFilterPolicy::view, &filter).await?;
    let (form, request) = input.into_parts();

    let sub = FilterSubscription::first_where(
        FilterSubscription::id.eq(form.subscription_id) & FilterSubscription::saved_filter_id.eq(filter.id),
    )
    .await?
    .or_abort(404)?;

    if sub.created_by != user.id && !user.can(SavedFilterPolicy::update, &filter).await? {
        return Err(laravel::abort(403));
    }

    sub.delete().await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", "Subscription deleted.")?;
    Ok(Redirect::back().into_response())
}

pub async fn update_by_id(
    Authenticated(user): Authenticated<User>,
    Params((_filter_id, sub_id)): Params<(u64, u64)>,
    filter: SavedFilter,
    input: ValidRequest<UpdateSubscriptionInput>,
) -> laravel::Result<Response> {
    user.authorize(SavedFilterPolicy::view, &filter).await?;
    let (form, request) = input.into_parts();

    let mut sub = FilterSubscription::first_where(
        FilterSubscription::id.eq(sub_id) & FilterSubscription::saved_filter_id.eq(filter.id),
    )
    .await?
    .or_abort(404)?;

    if sub.created_by != user.id && !user.can(SavedFilterPolicy::update, &filter).await? {
        return Err(laravel::abort(403));
    }

    let next_freq = match form.frequency {
        Sometimes::Present(freq) => freq,
        Sometimes::Missing => sub.frequency,
    };
    let next_cron: Option<String> = match &form.cron_expr {
        Sometimes::Present(c) => c.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned),
        Sometimes::Missing => sub.cron_expr.clone(),
    };

    if next_freq == SubscriptionFrequency::Cron {
        let Some(ref expr) = next_cron else {
            invalid!(cron_expr => "Cron expression is required when frequency is cron.");
        };
        if let Err(err) = parse_cron_expr(expr) {
            invalid!(cron_expr => format!("Invalid cron expression: {err}"));
        }
    }

    if form.frequency.present().is_some() || form.cron_expr.present().is_some() {
        let next = compute_next_run_at(next_freq, next_cron.as_deref(), laravel::now().timestamp());
        update!(sub {
            frequency: next_freq,
            cron_expr: next_cron.as_deref(),
            next_run_at: Some(next),
        })
        .await?;
    }
    if let Sometimes::Present(ref rt) = form.recipient_type {
        let Some(parsed) = SubscriptionRecipientType::from_wire(rt) else {
            invalid!(recipient_type => "Invalid recipient type.");
        };
        update!(sub {
            recipient_type: parsed.as_wire(),
        })
        .await?;
    }
    if let Sometimes::Present(rids) = form.recipient_ids {
        update!(sub { recipient_ids: rids }).await?;
    }
    if let Sometimes::Present(ewe) = form.email_when_empty {
        update!(sub { email_when_empty: ewe }).await?;
    }
    if let Sometimes::Present(active) = form.is_active {
        update!(sub { is_active: active }).await?;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(sub).into_response());
    }

    inertia::flash("toast", "Subscription updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy_by_id(
    Authenticated(user): Authenticated<User>,
    Params((_filter_id, sub_id)): Params<(u64, u64)>,
    filter: SavedFilter,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(SavedFilterPolicy::view, &filter).await?;

    let sub = FilterSubscription::first_where(
        FilterSubscription::id.eq(sub_id) & FilterSubscription::saved_filter_id.eq(filter.id),
    )
    .await?
    .or_abort(404)?;

    if sub.created_by != user.id && !user.can(SavedFilterPolicy::update, &filter).await? {
        return Err(laravel::abort(403));
    }

    sub.delete().await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", "Subscription deleted.")?;
    Ok(Redirect::back().into_response())
}
