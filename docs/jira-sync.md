# Jira → Compasify: read-only pilot

## CSV and JSON archives

The file importer checks the operator and all destination projects before writing import data. A project installation covers only that project. An archive containing another unauthorized destination is rejected in full. Creating a project requires an active organization installation and project creation permission. Existing projects require browse and administration rights. Imported users and issue types still use the organization directory and catalog.

The worker checks the Jira scope revision saved at submission. After a Jira scope change in the organization, resubmit pending archives. A missing file ends the job as failed. Check the import history before retrying.

## Live connector

**Not enabled by default.** This is an operator-provisioned import into one pre-existing project. It is not a migration sign-off, cutover, background scheduler, replacement for the archive importer, or permission to write upstream. No Cloud, Data Center or Server site has been accepted. See [adapter contracts and version matrix](jira-sync-adapter.md).

## Installation and recovery (M13)

Follow the [opt-in and preflight steps](connector-catalog.md#m13-opt-in-before-using-a-connector) for **one** `sync-jira` app across Cloud, Data Center and Server. Install, verify, grant `sync:read` and explicitly enable in Apps & Integrations → Sync. The local `mapping.project_id`, not Jira's `settings.project_id`, determines access. A configured profile alone does not appear in the wizard. An unrelated user, organization, alias or blocked destination cannot select that profile by URL. Jira CSV/JSON file import is separate.

Disable to invalidate old approvals. After re-enabling or reinstalling in the same scope, the original authorized operator must validate the profile, credentials, site and mapping and choose **Verify, relink and preview**. A new full read must succeed before the replacement link is recorded; a failed verification leaves it inactive. Review and apply the new full preview before incremental reads. Keep the prior ledger and IDs. This installation relink does not approve any adoption of imported issues described below.

## Scope and provisioning

Use an isolated target with a reviewed membership list. Before enabling a profile, the operator must independently confirm that **every** listed local account may receive project-visible data from this specific Jira project. The application requires an exact match against the locked organization membership, not just the operator's ability to browse the project. Use an otherwise empty organization if necessary. Never add a reader merely to make an error disappear. Restrict subsequent membership changes: imported native issues remain governed by local access controls after a run. A person who can browse the destination may see a native summary.

Provision an application key for encryption and approvals. Supply `SYNC_JIRA_SOURCES` through a protected deployment secret, as an array of the following shape (illustrative IDs and placeholders only). No profile, site URL, token or raw rows are accepted from the browser. Do not commit populated configuration, export credentials with reports or log source bodies.

```json
[{
  "alias": "pilot",
  "organization_id": 100,
  "actor_id": 101,
  "settings": {
    "variant": "cloud",
    "base_url": "https://example.atlassian.net",
    "project_id": 700,
    "username": "operator@example.org",
    "token": "<secret>"
  },
  "mapping": {
    "project_id": 200,
    "tracker_id": 201,
    "epic_tracker_id": 202,
    "priority_id": 203,
    "statuses": {"31": 204, "32": 205},
    "readers": [101]
  }
}]
```

- `actor_id` names one active human org owner/admin authorized for this project. `settings.project_id` and the status **keys** are numeric Jira IDs, not display keys. Mapping values are current target IDs: regular type (hierarchy level 1), epic type (level 2), default priority for new issues and workflow statuses. Unknown mappings or a forbidden transition block the transaction.
- Aliases use `[a-z][a-z0-9-]{0,47}`. Server and Data Center use `server` / `data_center`, a canonical HTTPS public destination with optional context path, and `username: null`. Multiple authorized projects on the same site in one organization, reassignment, reparenting, mapping changes after import and automatic reader expansion are **not** supported. An attempted change blocks rather than silently opening another stream for the same site. On reviewed membership changes update the approved reader set through the operator, then run a new full preview and approval before using deltas again. Changing the Jira read principal also requires a new full scan. Never drop mappings to force a remap.
- Run the repository's forward migrations, including catalog and private Jira import evidence tables. Store the application encryption key with the normal isolated database backup. Losing the key blocks readback and reconciliation. Disable a profile by removing it from the deployment secret and revoking provider access; disabling does not delete imported data.

## Wizard and recovery

1. In **Admin → Sync wizard → Jira**, choose the reviewed profile and verify both project IDs. A full scan is required first. The preview registers a read-only connection if needed, but does not create target issues, receipts or checkpoints. No source secret or private body is returned.
2. Review changes, conflicts and any legacy issue pairs. Preview approval is authenticated against the actor, mapping, project, audience, source snapshot, adoption evidence and destination versions. Apply re-reads Jira, locks and verifies local state again. A changed or stale approval needs a new preview; resolve conflicts on their merits, never force overwrite. Source clocks must fit PostgreSQL microseconds exactly. Older clocks conflict even for identical content; a missing previously known clock cannot advance a run.
3. Commit is atomic for one bounded inventory (at most 10,000 canonical nodes including aliases, 50,000 edges, plus lower adapter budgets). A partial page, lost permission, failed write or reconciliation failure leaves the last successful checkpoint intact. Re-preview from that boundary; a failed page is fetched again, not acknowledged. No webhook, notification, account creation, membership grant or provider mutation is required.
4. After a complete scan containing issues, use incremental reads for subsequent changes. The high water mark is the greatest committed issue timestamp, never moved backwards. Every read compares a full thin ID/key inventory; only the overlapping changed interval hydrates details in delta mode. A missing previously known issue, changed timestamp on a skipped issue, or vanished child of a re-read issue blocks, never deletes. Repeat full scans regularly: an update not reflected in Jira's issue timestamp can be missed by a delta. Missing previously mapped graph records on a full scan require reconciliation.
5. Save the JSON report. Counts describe **records**, not issue totals. Delta counts cover that batch including the full alias inventory, not global parity. Evidence uses the independently acquired canonical manifest, authenticated readback, native issue checks and the shared comparison routine. A failed comparison aborts the transaction; no success report is persisted. A clean report says nothing about objects Jira hid from the API user.

## What is imported

| Data | Target representation |
|---|---|
| Project | Existing project binding plus encrypted source metadata. No project rename or grants. |
| Issue / epic | Native issue with mapped type, summary, approved status, configured initial priority and technical reporter on creation. Existing local edits cause conflicts. No inferred author or assignment. |
| Display keys | Separate alias record per immutable Jira issue ID. A project-key rename does not create another issue or change its local key. |
| Description, hierarchy, labels, custom fields, sprints and directed links | Canonical typed fields and relations in encrypted, project-bound graph records; **not** native field, hierarchy, label, sprint or link edits. |
| Comments, worklogs, attachments | Encrypted graph metadata/content in the supported adapter subset. No native posting or time booking. Attachment **metadata only**, no binary fetches. |

The JSON/CSV reader and `ImportJiraArchive` are separate, not invoked by live sync. A private receipt can be captured at file import when the issue self URL and numeric IDs identify both exact site and project. URL text is never followed. The job's display-key map alone cannot prove identity. An exact unclaimed local issue still needs matching type/status/summary, current access, an unambiguous completed job and explicit admin confirmation. A stale/missing key, ambiguous prior import or competing mapping blocks rather than duplicating. Historical key-only jobs cannot be auto-upgraded; preserve evidence and resolve offline before importing.

## Remaining evidence

Separately for each profile obtain an approved sandbox, operator-confirmed audience, supported field catalog, independent source count and a complete permission-loss / interruption / replay / key-change exercise. Verify the real browser flow and saved report. Treat unsupported objects and missing fields as gaps, not successful migration. No release should infer conditional write capability or attachment fidelity from this read path. Phase 7 Redmine acceptance remains independent and open.
