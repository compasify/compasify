use laravel::db;

use super::lifecycle::holds_app_data;
use crate::http::handlers::projects::custom_background_file;
use crate::services::file_storage;

/// Rows that no cascade removes, or not in a working order. Children first.
const ROWS_BEFORE_CASCADE: &[&str] = &[
    "DELETE FROM app_http_calls WHERE run_id IN (SELECT id FROM app_runs WHERE org = $1)",
    "DELETE FROM app_runs WHERE org = $1",
    "DELETE FROM app_wasm_receipts WHERE region IN (SELECT id FROM app_regions WHERE org = $1)",
    "DELETE FROM sync_app_links WHERE connection_id IN (SELECT id FROM sync_connections WHERE organization_id = $1)
        OR installation IN (SELECT installation FROM app_executions WHERE org = $1)",
    "DELETE FROM app_bindings WHERE org = $1",
    "DELETE FROM app_retention_requests WHERE org = $1",
    "DELETE FROM app_executions WHERE org = $1",
    "DELETE FROM app_regions WHERE org = $1",
    "DELETE FROM app_scopes WHERE org = $1",
    "DELETE FROM app_rollout WHERE org = $1",
    "DELETE FROM app_events WHERE org = $1",
    "DELETE FROM app_dev_audit WHERE org = $1",
    // Stop offering the app: without a target it would otherwise reach every organization.
    "UPDATE app_products SET distributing = false, target_org = NULL WHERE target_org = $1",
    "DELETE FROM sync_absence_reviews WHERE operation IN (
        SELECT i.id FROM sync_exchange_intents i JOIN sync_connections c ON c.id = i.connection_id
        WHERE c.organization_id = $1)",
    "DELETE FROM sync_snapshot_backup WHERE operation_id IN (
        SELECT id FROM sync_snapshot_runs WHERE organization_id = $1)",
    "DELETE FROM sync_historical_authors WHERE organization_id = $1",
    "DELETE FROM external_entity_mappings WHERE organization_id = $1",
    "DELETE FROM agent_runner_suggestions WHERE delivery_id IN (
        SELECT delivery_id FROM agent_runner_steps
        WHERE project_id IN (SELECT id FROM projects WHERE organization_id = $1))
        OR run_id IN (SELECT id FROM agent_runs WHERE organization_id = $1)",
    "DELETE FROM agent_runner_steps WHERE project_id IN (SELECT id FROM projects WHERE organization_id = $1)",
    "DELETE FROM agent_run_continuations WHERE run_id IN (SELECT id FROM agent_runs WHERE organization_id = $1)",
    "DELETE FROM agent_run_approvals WHERE run_id IN (SELECT id FROM agent_runs WHERE organization_id = $1)",
    "DELETE FROM agent_run_events WHERE run_id IN (SELECT id FROM agent_runs WHERE organization_id = $1)",
    "DELETE FROM agent_run_effect_origins WHERE run_id IN (SELECT id FROM agent_runs WHERE organization_id = $1)",
    "DELETE FROM agent_run_delivery_lineage WHERE root_run_id IN (
        SELECT id FROM agent_runs WHERE organization_id = $1)",
    "DELETE FROM agent_run_blocked_handoffs WHERE root_run_id IN (
        SELECT id FROM agent_runs WHERE organization_id = $1)",
    "DELETE FROM agent_run_commands WHERE run_id IN (SELECT id FROM agent_runs WHERE organization_id = $1)",
    "DELETE FROM agent_run_controls WHERE run_id IN (SELECT id FROM agent_runs WHERE organization_id = $1)",
    "DELETE FROM agent_summary_compensations WHERE run_id IN (SELECT id FROM agent_runs WHERE organization_id = $1)",
    "DELETE FROM agent_logical_delivery_runs WHERE run_id IN (SELECT id FROM agent_runs WHERE organization_id = $1)",
    "DELETE FROM agent_runs WHERE organization_id = $1",
    "DELETE FROM agent_delivery_terminal_audit WHERE organization_id = $1",
    "DELETE FROM agent_delivery_redrive_audit WHERE project_id IN (SELECT id FROM projects WHERE organization_id = $1)",
    "DELETE FROM agent_budget_reservations WHERE project_id IN (SELECT id FROM projects WHERE organization_id = $1)",
    "DELETE FROM agent_budget_windows WHERE project_id IN (SELECT id FROM projects WHERE organization_id = $1)",
    "DELETE FROM agent_circuit_audit WHERE project_id IN (SELECT id FROM projects WHERE organization_id = $1)",
    "DELETE FROM agent_circuits WHERE project_id IN (SELECT id FROM projects WHERE organization_id = $1)",
    "DELETE FROM jira_import_evidence WHERE project_id IN (SELECT id FROM projects WHERE organization_id = $1)",
    // These would follow the cascade, but point at rows that it may remove before them.
    "DELETE FROM sync_exchange_intents WHERE connection_id IN (SELECT id FROM sync_connections WHERE organization_id = $1)",
    "DELETE FROM sync_exchange_modes WHERE connection_id IN (SELECT id FROM sync_connections WHERE organization_id = $1)",
    "DELETE FROM sync_graph_projects WHERE connection_id IN (SELECT id FROM sync_connections WHERE organization_id = $1)",
    "DELETE FROM sync_snapshot_runs WHERE organization_id = $1",
    "DELETE FROM sync_connections WHERE organization_id = $1",
    "DELETE FROM recurring_task_rules WHERE organization_id = $1",
    "DELETE FROM project_forms WHERE organization_id = $1",
    "DELETE FROM service_request_types WHERE issue_type_id IN (SELECT id FROM issue_types WHERE organization_id = $1)",
    "DELETE FROM crm_deals WHERE organization_id = $1",
    "DELETE FROM workflow_scheme_entries WHERE workflow_id IN (SELECT id FROM workflows WHERE organization_id = $1)",
    "DELETE FROM issues WHERE organization_id = $1",
    "DELETE FROM projects WHERE organization_id = $1",
    "UPDATE users SET active_organization_id = NULL WHERE active_organization_id = $1",
];

#[derive(db::FromRow)]
struct Due {
    id: i64,
}

#[derive(db::FromRow)]
struct StoredFile {
    disk: Option<String>,
    path: String,
}

/// Permanently removes every organization whose restore period has passed. One that cannot be
/// removed now, such as during a running sync snapshot, is tried again on the next run;
/// the others still go, and the run then reports the failure.
pub async fn purge_due() -> laravel::Result<()> {
    let due = db::query!("SELECT id FROM organizations WHERE deletion_due_at <= now() ORDER BY deletion_due_at, id")
        .select_as::<Due>()
        .await?;
    let mut failure = None;
    for Due { id } in due {
        if holds_app_data(id as u64).await? {
            tracing::warn!(
                organization_id = id,
                "Organization not removed: an app still holds data for it"
            );
            continue;
        }
        match purge(id).await {
            Ok(Some(files)) => {
                tracing::info!(organization_id = id, files = files.len(), "Organization removed");
                delete_files(files).await;
            }
            Ok(None) => {}
            Err(error) => {
                tracing::error!(organization_id = id, %error, "Failed to remove an organization");
                failure = Some(error);
            }
        }
    }
    failure.map_or(Ok(()), Err)
}

/// Removes the rows and returns the files they pointed to, or `None` when the organization was
/// restored in the meantime.
async fn purge(id: i64) -> laravel::Result<Option<Vec<StoredFile>>> {
    db::transaction(async |tx| {
        let claimed = db::query!(
            tx,
            "SELECT id FROM organizations WHERE id = {id} AND deletion_due_at <= now() FOR UPDATE"
        )
        .scalar::<i64>()
        .await?;
        if claimed.is_none() {
            return Ok(None);
        }

        let files = stored_files(id).await?;
        // Ends with the transaction. Append-only tables refuse every other delete.
        db::query!(tx, "SELECT set_config('compasify.purging_organization', 'on', true)")
            .scalar::<String>()
            .await?;
        for statement in ROWS_BEFORE_CASCADE {
            tx.query(*statement).bind(id).statement().await?;
        }
        db::query!(tx, "DELETE FROM organizations WHERE id = {id}")
            .delete()
            .await?;
        Ok(Some(files))
    })
    .await
}

/// A row without a disk holds a reference that names its own disk.
async fn stored_files(id: i64) -> laravel::Result<Vec<StoredFile>> {
    let mut files = db::query!(
        "SELECT a.storage_disk AS disk, a.storage_path AS path
             FROM attachments a JOIN issues i ON i.id = a.issue_id WHERE i.organization_id = {id}
         UNION SELECT v.storage_disk, v.storage_path FROM attachment_versions v
             JOIN attachments a ON a.id = v.attachment_id JOIN issues i ON i.id = a.issue_id
             WHERE i.organization_id = {id}
         UNION SELECT f.storage_disk, f.storage_path FROM chat_attachments f
             JOIN chat_conversations c ON c.id = f.conversation_id WHERE c.organization_id = {id}
         UNION SELECT storage_disk, storage_path FROM page_assets WHERE organization_id = {id}
         UNION SELECT storage_disk, storage_path FROM design_brand_files WHERE organization_id = {id}
         UNION SELECT storage_disk, storage_path FROM page_interfaces WHERE organization_id = {id}
         UNION SELECT storage_disk, thumbnail_path FROM page_interfaces
             WHERE organization_id = {id} AND thumbnail_path IS NOT NULL
         UNION SELECT staged_storage_disk, staged_storage_path FROM page_import_batches
             WHERE organization_id = {id} AND staged_storage_path IS NOT NULL
         UNION SELECT NULL, file_path FROM import_jobs WHERE organization_id = {id} AND file_path <> ''
         UNION SELECT NULL, icon_path FROM organizations WHERE id = {id} AND icon_path IS NOT NULL
         UNION SELECT NULL, avatar_path FROM projects WHERE organization_id = {id} AND avatar_path IS NOT NULL"
    )
    .select_as::<StoredFile>()
    .await?;

    let backgrounds = db::query!(
        "SELECT NULL::text AS disk, background AS path FROM projects
         WHERE organization_id = {id} AND background LIKE 'custom:%'"
    )
    .select_as::<StoredFile>()
    .await?;
    files.extend(
        backgrounds
            .into_iter()
            .filter_map(|row| custom_background_file(Some(&row.path)).map(|path| StoredFile { disk: None, path })),
    );
    Ok(files)
}

async fn delete_files(files: Vec<StoredFile>) {
    for StoredFile { disk, path } in files {
        let deleted = match &disk {
            Some(disk) => file_storage::delete_stored(disk, &path).await,
            None => file_storage::delete_reference(&path).await,
        };
        if let Err(error) = deleted {
            tracing::warn!(path, %error, "Failed to delete a file of a removed organization");
        }
    }
}
