pub use compasify_docs::services::docs::*;
use serde_json::Value;

pub use crate::bridges::docs::{
    issue_preview_model as issue_preview, resolve_issue_keys_models as resolve_issue_keys,
};
pub use crate::bridges::docs_confluence::{promote_confluence_batch, promote_confluence_draft};
use crate::models::{Issue, User};

pub async fn linked_docs_for_issue(user: &User, issue: &Issue) -> laravel::Result<Vec<Value>> {
    compasify_docs::services::docs::linked_docs_for_issue_id(user, issue.organization_id, issue.id).await
}
