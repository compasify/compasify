//! Durable, fail-closed cutover fence. The job owns the two transaction
//! boundaries; only the apply body belongs inside the rollback savepoint.
use laravel::{abort_unless, db, prelude::*};

/// Called last in the freeze transaction. The next statement after draining
/// must see edits committed by writers we just waited for.
pub async fn acquire(org: i64, connection: i64, operation: i64, projects: &[i64]) -> laravel::Result<()> {
    abort_unless(!projects.is_empty(), 422)?;
    db::transaction(async |_| {
        check_session(org, connection, operation).await?;
        let n = db::query!(
            "UPDATE sync_snapshot_slots SET operation_id={operation}
            WHERE operation_id IS NULL AND (
                (kind='shared' AND target={org}) OR (kind='connection' AND target={connection})
                OR (kind='project' AND target IN ({...projects})))"
        )
        .update()
        .await?;
        abort_unless(n == projects.len() as u64 + 2, 409)?;
        // Re-check tenancy after the drain; never snapshot an unapproved project,
        // a different organization or a graph spanning an omitted destination.
        db::query!(
            "SELECT 1::bigint WHERE
            (SELECT count(*) FROM projects WHERE organization_id={org} AND id IN ({...projects}))
              = (SELECT count(*) FROM sync_snapshot_slots WHERE operation_id={operation} AND kind='project')
            AND NOT EXISTS(SELECT FROM sync_graph_projects WHERE connection_id={connection}
                AND project_id NOT IN ({...projects}))"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        check_files(operation).await?;
        db::query!(
            "INSERT INTO sync_snapshot_backup(operation_id,kind,target,relation,image)
            SELECT operation_id,kind,target,relation,image FROM sync_snapshot_image WHERE operation_id={operation}"
        )
        .statement()
        .await?;
        Ok(())
    })
    .await
}

/// Claim all and only the committed operation's slots on this backend's
/// top-level xid. Neither a client-provided run ID nor a session flag is a pass.
pub async fn enter(org: i64, connection: i64, operation: i64) -> laravel::Result<Guard> {
    let xid = check_session(org, connection, operation).await?;
    let claimed = db::query!(
        "UPDATE sync_snapshot_slots SET writer=pg_current_xact_id()
        WHERE operation_id={operation} AND writer IS NULL AND pg_current_xact_id()::text={xid}
            AND ((kind='shared' AND target={org}) OR (kind='connection' AND target={connection})
                OR (kind='project' AND target IN (SELECT id FROM projects WHERE organization_id={org})))"
    )
    .update()
    .await?;
    abort_unless(claimed >= 3, 409)?;
    let guard = Guard { operation, claimed };
    guard.check_image().await?;
    Ok(guard)
}

async fn check_session(org: i64, connection: i64, operation: i64) -> laravel::Result<String> {
    db::query!("SET LOCAL TIME ZONE 'UTC'").statement().await?;
    db::query!(
        "SELECT pg_current_xact_id()::text FROM sync_snapshot_runs r
        JOIN sync_connections c ON (c.id,c.organization_id)=(r.connection_id,r.organization_id)
        WHERE r.id={operation} AND r.connection_id={connection} AND r.organization_id={org}
          AND r.state='running' AND c.provider='redmine' AND r.instance_fingerprint=c.instance_fingerprint
          AND current_setting('transaction_isolation')='read committed' AND (SELECT guarded FROM sync_snapshot_ready)
        FOR UPDATE OF r"
    )
    .scalar::<String>()
    .await?
    .or_abort(409)
}

// An external object store is not transactional with the target. Never take
// a metadata-only "backup" of files we cannot restore under this fence.
async fn check_files(operation: i64) -> laravel::Result<()> {
    db::query!("SELECT 1::bigint WHERE NOT EXISTS(
        SELECT FROM attachments a JOIN issues i ON i.id=a.issue_id
        JOIN sync_snapshot_slots s ON s.kind='project' AND s.target=i.project_id
        LEFT JOIN sync_graph_blobs b ON b.attachment_id=a.id AND b.storage_path=a.storage_path
        WHERE s.operation_id={operation} AND (a.storage_disk<>'sync-blob' OR b.payload_cipher IS NULL OR b.payload_cipher='')
        UNION ALL
        SELECT FROM page_assets a JOIN sync_snapshot_slots s ON s.kind='shared' AND s.target=a.organization_id
        LEFT JOIN sync_graph_blobs b ON b.asset_id=a.id AND b.storage_path=a.storage_path
        WHERE s.operation_id={operation} AND (a.storage_disk<>'sync-blob' OR b.payload_cipher IS NULL OR b.payload_cipher='')
    )").scalar::<i64>().await?.or_abort(409)?;
    Ok(())
}

#[must_use = "release only after reconciliation or verified rollback"]
pub struct Guard {
    operation: i64,
    claimed: u64,
}

impl Guard {
    /// Called only after the apply savepoint has rolled back. Errors must
    /// propagate out of the worker transaction, keeping the durable freeze.
    pub async fn verify_restored(self) -> laravel::Result<()> {
        self.check_image().await?;
        self.finish().await
    }

    async fn check_image(&self) -> laravel::Result<()> {
        let operation = self.operation;
        // Compare both multisets, including absent/new rows and duplicate
        // counts. Only fixed-size hashes enter the sort, never file payloads.
        db::query!(
            "WITH expected AS MATERIALIZED (
                SELECT kind,target,relation,sha256(convert_to(image::text,'UTF8')) FROM sync_snapshot_backup
                    WHERE operation_id={operation}
            ), actual AS MATERIALIZED (
                SELECT kind,target,relation,sha256(convert_to(image::text,'UTF8')) FROM sync_snapshot_image
                    WHERE operation_id={operation}
            )
            SELECT 1::bigint WHERE EXISTS(SELECT FROM expected WHERE relation='sync_snapshot_runs')
            AND NOT EXISTS(
                (TABLE expected EXCEPT ALL TABLE actual) UNION ALL (TABLE actual EXCEPT ALL TABLE expected)
            ) AND NOT EXISTS(SELECT FROM sync_snapshot_slots WHERE operation_id={operation}
                AND writer IS DISTINCT FROM pg_current_xact_id())"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        Ok(())
    }

    /// Success path: the caller has already verified the complete graph.
    /// Both deletion and release are atomic with the terminal operation state.
    pub async fn finish(self) -> laravel::Result<()> {
        let operation = self.operation;
        let n = db::query!(
            "UPDATE sync_snapshot_slots SET operation_id=NULL, writer=NULL, released_at=clock_timestamp()
            WHERE operation_id={operation} AND writer=pg_current_xact_id()
              AND (SELECT guarded FROM sync_snapshot_ready)
              AND EXISTS(SELECT FROM sync_snapshot_runs WHERE id={operation} AND state='running')"
        )
        .update()
        .await?;
        abort_unless(n == self.claimed, 409)?;
        let deleted = db::query!("DELETE FROM sync_snapshot_backup WHERE operation_id={operation}")
            .delete()
            .await?;
        abort_unless(deleted > 0, 409)
    }
}

// External storage writes precede the native INSERT. Join the normal writer
// drain *before* touching a disk and keep the owner in that scope until commit.
pub(crate) async fn issue_file(issue: &crate::models::Issue) -> laravel::Result<()> {
    let id = issue.id as i64;
    let project = issue.project_id as i64;
    let org = issue.organization_id as i64;
    db::query!(
        "SELECT i.id FROM issues i JOIN sync_snapshot_slots s ON s.kind='project' AND s.target=i.project_id
        WHERE i.id={id} AND i.project_id={project} AND i.organization_id={org}
          AND s.operation_id IS NULL AND (s.released_at IS NULL OR s.released_at<statement_timestamp())
          FOR SHARE OF s SKIP LOCKED FOR SHARE OF i"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)?;
    Ok(())
}

pub(crate) async fn page_file(page: &crate::models::Page) -> laravel::Result<()> {
    let id = page.id as i64;
    let org = page.organization_id as i64;
    db::query!(
        "SELECT p.id FROM pages p JOIN sync_snapshot_slots s ON s.kind='shared' AND s.target=p.organization_id
        WHERE p.id={id} AND p.organization_id={org}
          AND s.operation_id IS NULL AND (s.released_at IS NULL OR s.released_at<statement_timestamp())
          FOR SHARE OF s SKIP LOCKED FOR SHARE OF p"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)?;
    Ok(())
}
