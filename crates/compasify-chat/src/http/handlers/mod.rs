pub mod attachments;
pub mod conversations;
pub mod members;
pub mod messages;
pub mod previews;
pub mod project_channels;
pub mod search;

use compasify_core::models::{Organization, User};
use compasify_core::services::org_context::ensure_user_has_organization;

/// The organization the person is working in. Agents have no part in conversations.
async fn organization(user: &mut User) -> laravel::Result<Organization> {
    if user.is_agent() {
        return Err(laravel::abort(403));
    }
    ensure_user_has_organization(user).await
}
