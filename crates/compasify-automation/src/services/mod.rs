pub mod docs_automation;
pub mod smart_values;

pub use compasify_core::services::{audit_logger, dev_mailbox, url_safety};
pub use compasify_docs::services::{docs, docs_cql, docs_spaces, docs_templates, page_search};
pub use compasify_integrations::services::{enterprise_integrations, plugin_registry};
pub use compasify_richtext::tiptap;
pub use compasify_work_core::services::{cql_executor, issue_security, permissions, workflow_engine};
