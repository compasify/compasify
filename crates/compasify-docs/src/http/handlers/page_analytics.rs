use laravel::http::Response;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::http::handlers::pages::wants_json;
use crate::models::{PagePolicy, PageSpacePolicy, User};
use crate::services::docs_governance::{self, RetentionPolicyInput};
use crate::services::{docs_analytics, docs_spaces};
use compasify_core::services::org_context::ensure_user_has_organization;

#[laravel::query]
pub struct AnalyticsQuery {
    pub days: Option<i64>,
    pub stale_days: Option<i64>,
    /// Project key or ID, or `GENERAL`.
    pub project: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateRetentionPolicyInput {
    #[serde(default)]
    pub is_enabled: bool,
    pub trash_retention_days: Option<i32>,
    pub draft_retention_days: Option<i32>,
    pub archive_stale_days: Option<i32>,
}

async fn ensure_non_guest_org(user: &mut User) -> laravel::Result<crate::models::Organization> {
    let org = ensure_user_has_organization(user).await?;
    let Some(member) = PagePolicy::membership(user, org.id).await? else {
        return Err(laravel::abort(404));
    };
    if member.role.is_guest() {
        return Err(laravel::abort_with(
            403,
            "External guests cannot access workspace analytics.",
        ));
    }
    Ok(org)
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<AnalyticsQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_non_guest_org(&mut user).await?;
    let space = if let Some(ref key_or_id) = query.project
        && !key_or_id.trim().is_empty()
    {
        let sp = docs_spaces::resolve_space(org.id, key_or_id).await?.or_abort(404)?;
        user.authorize(PageSpacePolicy::view, &sp).await?;
        Some(sp)
    } else {
        None
    };

    let range_days = query.days.unwrap_or(30).clamp(1, 365);
    let stale_days = query.stale_days.unwrap_or(90).clamp(1, 3650);
    let payload =
        docs_analytics::build_analytics_payload(&user, org.id, space.as_ref(), range_days, stale_days).await?;

    if wants_json(&request) {
        return Ok(Json(payload).into_response());
    }
    Ok(inertia::render("Docs/Analytics", props! { "docs" => payload }).into_response())
}

pub async fn space_index(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
    Query(query): Query<AnalyticsQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_non_guest_org(&mut user).await?;
    let space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    user.authorize(PageSpacePolicy::view, &space).await?;

    let range_days = query.days.unwrap_or(30).clamp(1, 365);
    let stale_days = query.stale_days.unwrap_or(90).clamp(1, 3650);
    let payload = docs_analytics::build_analytics_payload(&user, org.id, Some(&space), range_days, stale_days).await?;

    if wants_json(&request) {
        return Ok(Json(payload).into_response());
    }
    Ok(inertia::render("Docs/Analytics", props! { "docs" => payload }).into_response())
}

pub async fn show_retention(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
) -> laravel::Result<Response> {
    let org = ensure_non_guest_org(&mut user).await?;
    let space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    user.authorize(PageSpacePolicy::manage_retention, &space).await?;

    let policy = docs_governance::get_retention_policy(&space).await?;
    Ok(Json(json!({
        "policy": docs_governance::retention_policy_dto(&space, policy.as_ref()),
    }))
    .into_response())
}

pub async fn update_retention(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
    input: ValidRequest<UpdateRetentionPolicyInput>,
) -> laravel::Result<Response> {
    let org = ensure_non_guest_org(&mut user).await?;
    let space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    user.authorize(PageSpacePolicy::manage_retention, &space).await?;

    let (form, request) = input.into_parts();
    let policy = docs_governance::upsert_retention_policy(
        &user,
        &space,
        RetentionPolicyInput {
            is_enabled: form.is_enabled,
            trash_retention_days: form.trash_retention_days,
            draft_retention_days: form.draft_retention_days,
            archive_stale_days: form.archive_stale_days,
        },
        Some(&request),
    )
    .await?;

    let dto = docs_governance::retention_policy_dto(&space, Some(&policy));
    if wants_json(&request) {
        return Ok(Json(json!({ "policy": dto })).into_response());
    }
    inertia::flash("toast", "Retention policy saved.")?;
    Ok(Redirect::back().into_response())
}
