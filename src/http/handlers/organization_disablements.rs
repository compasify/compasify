use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::json;

use crate::actions::organizations::lifecycle::{self, DELETION_GRACE_DAYS};
use crate::models::{Organization, OrganizationPolicy, User};
use crate::services::audit_logger::AuditLogger;

#[derive(Serialize, db::FromRow)]
struct DisabledOrganization {
    id: i64,
    name: String,
    slug: String,
    disabled_at: Timestamp,
    deletion_due_at: Option<Timestamp>,
}

/// The disabled organizations this person owns.
pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let user_id = user.id as i64;
    let organizations = db::query!(
        "SELECT o.id, o.name, o.slug, o.disabled_at, o.deletion_due_at FROM organizations o
         JOIN organization_memberships m ON m.organization_id = o.id
         WHERE m.user_id = {user_id} AND m.role = 'owner' AND o.disabled_at IS NOT NULL
         ORDER BY o.name, o.id"
    )
    .select_as::<DisabledOrganization>()
    .await?;

    Ok(inertia::render(
        "Organizations/Disabled",
        props! {
            "organizations" => organizations,
            "deletionGraceDays" => DELETION_GRACE_DAYS,
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    mut organization: Organization,
    request: Request,
) -> laravel::Result<Redirect> {
    user.authorize(OrganizationPolicy::manage_lifecycle, &organization)
        .await?;
    lifecycle::disable(&mut organization).await?;
    record(&request, &user, &organization, "organization.disabled", "disabled").await?;

    inertia::flash("toast", format!("{} is disabled.", organization.name))?;
    Ok(after_leaving(&request))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    mut organization: Organization,
    request: Request,
) -> laravel::Result<Redirect> {
    user.authorize(OrganizationPolicy::manage_lifecycle, &organization)
        .await?;
    lifecycle::restore(&mut organization).await?;
    record(&request, &user, &organization, "organization.restored", "restored").await?;

    inertia::flash("toast", format!("{} is available again.", organization.name))?;
    Ok(Redirect::back())
}

pub(super) async fn record(
    request: &Request,
    user: &User,
    organization: &Organization,
    action: &str,
    verb: &str,
) -> laravel::Result<()> {
    AuditLogger::record_from_request(
        request,
        organization.id,
        user.id,
        "organization",
        action,
        Some("organization"),
        Some(organization.id),
        format!("Organization '{}' {verb}", organization.name),
        json!({
            "disabled_at": organization.disabled_at,
            "deletion_due_at": organization.deletion_due_at,
        }),
    )
    .await?;
    Ok(())
}

/// The settings page the request came from belongs to an organization that is now closed.
pub(super) fn after_leaving(request: &Request) -> Redirect {
    let from_system = request
        .header("referer")
        .is_some_and(|referer| referer.contains("/admin/system/overview"));
    if from_system {
        Redirect::back()
    } else {
        Redirect::to("/organizations/disabled")
    }
}
