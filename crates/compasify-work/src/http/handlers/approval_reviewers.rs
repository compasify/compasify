use compasify_approvals::SubjectRef;
use compasify_approvals::engine::{self, Target};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::http::handlers::approvals::pmo_request;
use crate::models::{ApprovalRequest, User};
use crate::support::approval_access::{self, ENTITY_TYPES};
use crate::support::approval_adapter::Item;

const RESULTS: usize = 20;

#[laravel::query]
pub struct ReviewerSearch {
    /// The open request whose reviewers are being changed.
    pub approval_id: Option<u64>,
    /// The item about to be sent, when there is no request yet.
    pub entity_type: Option<String>,
    pub entity_id: Option<u64>,
    #[default]
    pub q: String,
    /// Ids, separated by commas, of people not to offer.
    #[default]
    pub exclude: String,
}

/// The people who can be asked to review an item: for whoever may send it, manage its request,
/// or pass on their own part of it.
pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    Query(search): Query<ReviewerSearch>,
) -> laravel::Result<Json<Value>> {
    let users = if let Some(approval_id) = search.approval_id {
        let request = ApprovalRequest::find(approval_id).await?.or_abort(404)?;
        let request = pmo_request(&mut user, request).await?;
        if request.requester_id != Some(user.id)
            && !approval_access::administers_request(&user, &request).await?
            && !engine::can_hand_over(&user, &request).await?
        {
            laravel::abort_unless(approval_access::can_view_request(&user, &request).await?, 404)?;
            return Err(laravel::abort(403));
        }
        engine::eligible_reviewers(
            Target::Request(&request),
            request.organization_id,
            &search.q,
            &search.exclude,
            RESULTS,
        )
        .await?
    } else {
        let (Some(entity_type), Some(entity_id)) = (search.entity_type, search.entity_id) else {
            invalid!(entity_type => "Name the item to be approved.");
        };
        if !ENTITY_TYPES.contains(&entity_type.as_str()) {
            return Err(laravel::abort_with(422, "Unsupported approval entity_type."));
        }
        let org = ensure_user_has_organization(&mut user).await?;
        let subject = SubjectRef::new(entity_type, entity_id);
        let item = Item::find(&subject)
            .await?
            .filter(|item| item.organization_id() == org.id)
            .or_abort(404)?;
        laravel::abort_unless(item.can_view(&user).await?, 404)?;
        laravel::abort_unless(item.can_submit(&user).await?, 403)?;
        engine::eligible_reviewers(
            Target::Item(&subject, &user),
            org.id,
            &search.q,
            &search.exclude,
            RESULTS,
        )
        .await?
    };

    Ok(Json(json!({ "users": users })))
}
