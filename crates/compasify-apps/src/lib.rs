#![cfg_attr(feature = "wasm-apps", recursion_limit = "256")]

pub mod actions;
pub mod console;
pub mod host;
pub mod http;
pub mod jobs;

pub use compasify_core::{config, models, services, support};
pub use host::{AppsHost, IssueAccessRef, register as register_host};

use std::sync::OnceLock;

/// Built-in SDK apps are not legacy plugins. Each node resolves executable
/// identity from its own binary, never a value claimed by another node.
pub fn native_registry() -> &'static [native_apps::Registration] {
    static BUILT: OnceLock<Vec<native_apps::Registration>> = OnceLock::new();
    BUILT.get_or_init(native_apps::register_all)
}

static LEGACY_PLUGIN_CHECK: OnceLock<fn(&str) -> bool> = OnceLock::new();

pub fn register_legacy_plugin_check(f: fn(&str) -> bool) {
    let _ = LEGACY_PLUGIN_CHECK.set(f);
}

pub(crate) fn is_legacy_plugin_id(id: &str) -> bool {
    if let Some(f) = LEGACY_PLUGIN_CHECK.get() {
        return f(id);
    }
    matches!(
        id,
        "ldap-directory"
            | "oidc-sso"
            | "oauth2-apps"
            | "dev-github"
            | "gitlab-cicd"
            | "outbound-webhooks"
            | "confluence-cloud-dc"
            | "chatops"
            | "mail-ingest"
    )
}
