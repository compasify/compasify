//! Web routes owned by this crate. Registering them here compiles their handlers with the crate,
//! in parallel with the others, instead of all together in the application crate.

use laravel::prelude::*;

use crate::http::handlers::automation_rules;

/// Automation page of a project. Mount inside the group that blocks guests.
pub fn project_settings(route: &mut Router) {
    route.get(
        "/projects/{project}/automation/audit-log",
        automation_rules::project_audit_log,
    );
}

/// Automation rules and their builder. Mount inside the group that blocks guests.
pub fn workspace(route: &mut Router) {
    // Automation Rules, Dev Integrations, Jira Importer, Audit Log & Webhooks
    route.get("/projects/{project}/automation", automation_rules::project_index);
    route.get(
        "/projects/{project}/automation/builder",
        automation_rules::project_create_builder,
    );
    route.post("/projects/{project}/automation", automation_rules::project_store);
    route.get(
        "/projects/{project}/automation/{automation_rule}/edit",
        automation_rules::project_edit_builder,
    );
    route.patch(
        "/projects/{project}/automation/{automation_rule}",
        automation_rules::project_update,
    );
    route.delete(
        "/projects/{project}/automation/{automation_rule}",
        automation_rules::project_destroy,
    );
    route.get(
        "/projects/{project}/automation/{automation_rule}/runs",
        automation_rules::project_runs,
    );

    route.get("/admin/automation", automation_rules::admin_index);
    route.get("/admin/automation/builder", automation_rules::admin_create_builder);
    route.post("/admin/automation", automation_rules::admin_store);
    route.get(
        "/admin/automation/{automation_rule}/edit",
        automation_rules::admin_edit_builder,
    );
    route.patch("/admin/automation/{automation_rule}", automation_rules::admin_update);
    route.delete("/admin/automation/{automation_rule}", automation_rules::admin_destroy);
    route.get("/admin/automation/{automation_rule}/runs", automation_rules::admin_runs);
}

/// Manual trigger buttons and runs shown on an issue. Mount inside the group that blocks guests.
pub fn manual_triggers(route: &mut Router) {
    // Manual Trigger Buttons & Issue Runs (Automation)
    route.get(
        "/projects/{project}/automation/buttons",
        automation_rules::manual_buttons,
    );
    route.post(
        "/automation-rules/{automation_rule}/trigger",
        automation_rules::manual_trigger,
    );
    route.get("/issues/{issue}/automation-runs", automation_rules::issue_runs);
}

/// Dry runs of an automation rule. Mount inside the group that blocks guests.
pub fn rule_previews(route: &mut Router) {
    route.post(
        "/projects/{project}/automation/preview",
        automation_rules::preview::project_store,
    );

    route.post("/admin/automation/preview", automation_rules::preview::admin_store);
}
