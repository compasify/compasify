# Redmine cutover: target write fence and recovery

The PostgreSQL target is the recovery boundary. This procedure does not provision
hosts, put Redmine into read-only mode, or authorize a production cutover.
Keep Redmine authoritative until the operator has reconciled the import and
approved the switch.

## Preconditions and scope

- Use the original mirror connection only if it has **never** been enrolled
  in bidirectional exchange. Downgrading to mirror preserves journal receipts
  outside the graph ledger. Cutover rejects prior enrollment, including
  queued retries. Do not remove receipts or recreate the namespace.
- Run the regular target migrations first. Use PostgreSQL READ COMMITTED on the
  primary. Verify `SELECT guarded FROM sync_snapshot_ready` is true. Do not
  apply DDL or run maintenance, privileged trigger overrides, or independent
  object-store writes during a cutover. Restrict DDL and access to the control
  tables to trusted operators and the cutover service. Triggers do not protect
  against a database administrator changing the fence itself.
- The fence covers the approved projects' issue counters, issues, collaboration
  and history, links at both ends, file records, components, versions and
  sprints; the pinned connection's graph, mirror inventory, staging rows,
  ledger, results and cursors; and shared organization data. The shared scope
  includes wiki pages and their assets (pages can be unbound or shared),
  custom fields, issue bootstrap definitions and synchronization audit rows.
  Allow only one cutover per organization. Other tenants and the issue data
  of unrelated projects remain writable. User and membership changes are
  not frozen; the worker checks authorization again.
- The supported file disk is `sync-blob`, with bytes encrypted inside the
  same database transaction. **Any existing non-transactional attachment
  in the target projects, or even one local/S3 page asset anywhere in this
  organization, blocks the freeze.** Missing blob records also block it.
  This procedure does not back up external storage. Native attachment and
  page uploads must join the writer drain before storing bytes.
- Reserve capacity for the scoped before-image, WAL and temporary query space.
  `sync_snapshot_backup` contains private row images as stored, including
  encrypted file and staging payloads. Restrict it like the original data;
  never export images, file contents, credentials or private journal bodies
  into diagnostics. This short-lived recovery point does not replace normal
  encrypted database backups or point-in-time recovery.

## Rehearse in an isolated copy

1. Start with synthetic fixtures or an approved isolated copy only. Verify
   there are no active mirror/send leases. Stop further source writes and
   confirm the snapshot represents the approved instance at the freeze.
2. Run the dedicated PostgreSQL suite `cargo test --target-dir target-tests
   --test project_sync snapshot_fence` against the isolated Laravel test pool.
   It verifies a real prior writer through `pg_blocking_pids`, a competing
   statement before freeze commit, refusal between worker transactions,
   independent native writes during apply, an intentionally failed recovery
   check, subsequent verified rollback, and reopening. Also exercise a complete
   successful snapshot import and compare source identities, timestamps,
   journal detail, file bytes and final counts before authorizing rollout.
3. The freezer updates persistent scope slots. This waits for transactions
   holding shared writer locks. Only after the drain does a fresh statement
   capture the complete scoped image. The operation and backup commit together.
4. The worker locks the running operation and claims its slots with its
   PostgreSQL transaction ID. It verifies the image before applying. All
   projection writes occur inside a savepoint. The worker may release on
   successful reconciliation only, in the same transaction as completion.
5. On import error PostgreSQL rolls back the savepoint. Compare both multisets
   of (scope, relation, SHA-256 of the row image), including duplicates and
   encrypted bytes. Only a verified match permits release and a `restored`
   operation. Sequence numbers may have gaps; never reset global sequences.

## Resuming the same upload

Discovery verifies the connection and reads an existing operation's immutable
approval without locking its row. Each chunk and finalization locks the operation
before checking the connection, as do dispatch and execution. Concurrent resumes
share one operation and count persisted rows under that lock. A changed state
or lost permission can still stop a stale request. Check the current operation
and resume the same verified upload only while staging; never create a second
namespace or infer approval from a completed upload.

## Interruption or mismatch

For a committed freeze interrupted before completion, keep the source
authoritative. Re-dispatch only the same approved operation and seal. A lost
worker transaction rolls back its writes and claim, **not** the freeze.
A failed verification leaves the operation running with the fence and
backup intact. Do not delete slots, mark the run complete, copy the whole
database over other tenants, or switch traffic. Inspect counts by operation
and relation without exposing images. Escalate a persistent mismatch to the
recovery owner for investigation in an isolated copy; retry only after the
discrepancy is resolved. There is no automatic timeout or unverified unlock.
