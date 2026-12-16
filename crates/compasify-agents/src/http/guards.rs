use std::sync::{Arc, OnceLock};

pub use compasify_work_core::http::guards::{
    TokenScopeContext, check_token_epic_project, check_token_inherited_epic, scope_issue_hierarchy_projects,
    token_allowed_project_ids,
};

use crate::models::AgentAccount;

/// Per-request proof for the outer audit middleware, even if authorization aborts.
#[derive(Clone, Default)]
pub struct VerifiedAgent {
    account: Arc<OnceLock<AgentAccount>>,
    guard_result: Arc<OnceLock<Option<&'static str>>>,
}

impl VerifiedAgent {
    pub fn account(&self) -> Option<&AgentAccount> {
        self.account.get()
    }

    pub fn set_account(&self, account: AgentAccount) {
        let _ = self.account.get_or_init(|| account);
    }

    pub fn set_guard_result(&self, result: Option<&'static str>) {
        let _ = self.guard_result.get_or_init(|| result);
    }

    pub fn guard_denial(&self) -> Option<&'static str> {
        // A new early exit after authentication must also be sampled.
        self.guard_result.get().copied().unwrap_or(Some("guard"))
    }
}
