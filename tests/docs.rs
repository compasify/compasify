#![recursion_limit = "256"]

#[cfg(feature = "agent-runtime")]
pub(crate) static MCP_ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[path = "docs/adversarial_boundary_probes.rs"]
mod adversarial_boundary_probes;
#[path = "docs/adversarial_probes.rs"]
mod adversarial_probes;
#[path = "docs/agent_security_probes.rs"]
mod agent_security_probes;
#[path = "docs/ai_and_automation_probes.rs"]
mod ai_and_automation_probes;
#[path = "docs/api_markdown_confluence.rs"]
mod api_markdown_confluence;
#[path = "docs/api_v1_parity.rs"]
mod api_v1_parity;
#[path = "docs/approval_before_publishing.rs"]
mod approval_before_publishing;
#[path = "docs/approval_revisions.rs"]
mod approval_revisions;
#[path = "docs/approvals_verified_analytics.rs"]
mod approvals_verified_analytics;
#[path = "docs/automation_and_webhooks.rs"]
mod automation_and_webhooks;
#[path = "docs/change_requests_and_git_sync.rs"]
mod change_requests_and_git_sync;
#[path = "docs/content_types_and_publish.rs"]
mod content_types_and_publish;
#[path = "docs/crdt_and_suggestions.rs"]
mod crdt_and_suggestions;
#[path = "docs/databases_synced_openapi.rs"]
mod databases_synced_openapi;
#[path = "docs/designs.rs"]
mod designs;
#[path = "docs/export_bundles.rs"]
mod export_bundles;
#[path = "docs/freshness.rs"]
mod freshness;
#[path = "docs/import_and_security.rs"]
mod import_and_security;
#[path = "docs/interfaces.rs"]
mod interfaces;
#[path = "docs/jql_and_previews.rs"]
mod jql_and_previews;
#[path = "docs/m8_docs_lifecycle_and_backlinks.rs"]
mod m8_docs_lifecycle_and_backlinks;
#[path = "docs/m8_docs_versions_comments_export.rs"]
mod m8_docs_versions_comments_export;
#[path = "docs/m8_pages_policy_and_search.rs"]
mod m8_pages_policy_and_search;
#[path = "docs/macros_security.rs"]
mod macros_security;
#[path = "docs/mcp_agent_tools.rs"]
mod mcp_agent_tools;
#[path = "docs/move_redirects.rs"]
mod move_redirects;
#[path = "docs/presentations.rs"]
mod presentations;
#[path = "docs/public_links_and_guests.rs"]
mod public_links_and_guests;
#[path = "docs/semantic_ai_rag.rs"]
mod semantic_ai_rag;
#[path = "docs/spaces_and_permissions.rs"]
mod spaces_and_permissions;
#[path = "docs/spreadsheets.rs"]
mod spreadsheets;
#[path = "docs/version_diff_and_trash.rs"]
mod version_diff_and_trash;
#[path = "docs/vietnamese_cql_search.rs"]
mod vietnamese_cql_search;
#[path = "docs/watchers_mentions_tasks.rs"]
mod watchers_mentions_tasks;
#[path = "docs/whiteboards.rs"]
mod whiteboards;

/// A project made for documents that everyone in the organization can open, with these docs settings.
/// Takes `key`, `name`, and anything the docs settings accept.
pub(crate) async fn docs_project(
    app: &laravel::prelude::Application,
    owner: &app::models::User,
    details: serde_json::Value,
) -> serde_json::Value {
    use laravel::testing::prelude::*;

    let key = details["key"].as_str().expect("key").to_owned();
    app.post("/projects")
        .acting_as(owner)
        .json(serde_json::json!({ "key": key, "name": details["name"], "blueprint_key": "documents" }))
        .await
        .assert_redirect();
    let grants: Vec<_> = ["view_space", "create_edit_pages", "export_pages", "comment_pages"]
        .into_iter()
        .map(|permission| serde_json::json!({ "subject_type": "org_members", "subject_id": 0, "permission": permission }))
        .collect();
    app.put(format!("/docs/projects/{key}/permissions"))
        .acting_as(owner)
        .header("accept", "application/json")
        .json(serde_json::json!({ "grants": grants }))
        .await
        .assert_ok();
    app.patch(format!("/docs/projects/{key}"))
        .acting_as(owner)
        .header("accept", "application/json")
        .json(details)
        .await
        .assert_ok()
        .json()
}
