use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;
use serde_json::json;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{ExternalIdentity, OrganizationMember, OrganizationPolicy, User};
use crate::services::audit_logger::AuditLogger;

pub async fn store(
    Authenticated(mut actor): Authenticated<User>,
    mut target: User,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut actor).await?;
    actor.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let is_member = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(target.id))
        .exists()
        .await?;
    laravel::abort_unless(is_member, 404)?;

    if target.id == actor.id {
        return Err(laravel::abort_with(422, "You cannot suspend your own account."));
    }
    if target.is_super_admin {
        return Err(laravel::abort_with(
            422,
            "Break-glass super-admin accounts cannot be suspended.",
        ));
    }

    let now = laravel::now();
    update!(target {
        suspended_at: Some(now),
    })
    .await?;

    let identities = ExternalIdentity::query()
        .filter(ExternalIdentity::organization_id.eq(org.id) & ExternalIdentity::user_id.eq(target.id))
        .get()
        .await?;
    for mut ei in identities {
        update!(ei {
            suspended_by_directory: false,
        })
        .await?;
    }

    let _ = AuditLogger::record_from_request(
        &request,
        org.id,
        actor.id,
        "users",
        "user.suspended",
        Some("User"),
        Some(target.id),
        format!("Manually suspended user '{}'", target.email),
        json!({ "suspended_by_directory": false }),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "suspended": true, "user_id": target.id })).into_response());
    }

    inertia::flash("toast", format!("Suspended '{}'.", target.email))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(mut actor): Authenticated<User>,
    mut target: User,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut actor).await?;
    actor.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let is_member = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(target.id))
        .exists()
        .await?;
    laravel::abort_unless(is_member, 404)?;

    update!(target { suspended_at: None }).await?;

    let identities = ExternalIdentity::query()
        .filter(ExternalIdentity::organization_id.eq(org.id) & ExternalIdentity::user_id.eq(target.id))
        .get()
        .await?;
    for mut ei in identities {
        update!(ei {
            suspended_by_directory: false,
        })
        .await?;
    }

    let _ = AuditLogger::record_from_request(
        &request,
        org.id,
        actor.id,
        "users",
        "user.unsuspended",
        Some("User"),
        Some(target.id),
        format!("Unsuspended user '{}'", target.email),
        json!({}),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "suspended": false, "user_id": target.id })).into_response());
    }

    inertia::flash("toast", format!("Reactivated '{}'.", target.email))?;
    Ok(Redirect::back().into_response())
}
