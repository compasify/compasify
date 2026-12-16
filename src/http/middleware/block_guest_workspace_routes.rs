use laravel::http::{Next, Request, Response, middleware};
use laravel::prelude::*;

use crate::actions::organizations::bootstrap::find_user_active_organization;
use crate::models::{OrganizationMember, User};

#[middleware]
pub async fn block_guest_workspace_routes(request: Request, next: Next) -> laravel::Result<Response> {
    let user: Option<User> = request.user().await?;
    if let Some(ref u) = user
        && let Some(org) = find_user_active_organization(u).await?
        && let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(u.id),
        )
        .await?
        && member.role.is_guest()
    {
        if request.wants_json() || request.path().starts_with("/api/") {
            return Ok((
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({
                    "message": "External guests do not have access to this workspace resource."
                })),
            )
                .into_response());
        }
        return Err(laravel::abort(403));
    }

    Ok(next.run(request).await)
}
