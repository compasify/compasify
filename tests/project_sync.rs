// Laravel test wrappers plus the native storage adapter exceed 128 nested future layouts.
#![recursion_limit = "256"]

#[path = "project_sync/sync_apps.rs"]
mod sync_apps;

#[path = "project_sync/ledger.rs"]
mod ledger;

#[path = "project_sync/wizard.rs"]
mod wizard;

#[path = "project_sync/redmine.rs"]
mod redmine;

#[path = "project_sync/staged_import.rs"]
mod staged_import;

#[path = "project_sync/graph.rs"]
mod graph;
#[path = "project_sync/graph_content.rs"]
mod graph_content;
#[path = "project_sync/graph_relations.rs"]
mod graph_relations;
#[path = "project_sync/snapshot.rs"]
mod snapshot;
#[path = "project_sync/snapshot_fence.rs"]
mod snapshot_fence;

#[path = "project_sync/conflicts.rs"]
mod conflicts;

#[path = "project_sync/redmine_acceptance.rs"]
mod redmine_acceptance;

#[path = "project_sync/jira_live.rs"]
mod jira_live;
#[path = "project_sync/jira_relink.rs"]
mod jira_live_relink;

#[path = "project_sync/collaboration_sync.rs"]
mod collaboration_sync;

#[path = "project_sync/catalog_sync.rs"]
mod catalog_sync;

#[path = "project_sync/live_sync.rs"]
mod live_sync;
