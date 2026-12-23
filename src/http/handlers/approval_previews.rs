//! Who would be asked to approve an item, for any kind of item that can be sent for approval.

use compasify_approvals::SubjectRef;
use compasify_approvals::resolver::{self, Choices};
use laravel::prelude::*;
use serde_json::Value;

use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct PreviewApprovalInput {
    #[validate(required, max_length(32))]
    pub entity_type: String,
    pub entity_id: u64,
    /// Reviewers picked so far, by step number.
    #[serde(default)]
    pub approver_choices: Choices,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<PreviewApprovalInput>,
) -> laravel::Result<Json<Value>> {
    let subject = SubjectRef::new(input.entity_type, input.entity_id);
    Ok(Json(resolver::preview(&user, &subject, &input.approver_choices).await?))
}
