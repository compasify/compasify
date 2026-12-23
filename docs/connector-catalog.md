# M12 connector catalog: evidence and operating limits

**Status: read-only pilots, not a release.** No live provider, sandbox, cutover or production rollout has been accepted. Redmine remains the required migration milestone. Permission to develop phases 8–10 does not waive any acceptance gate.

## M13: opt in before using a connector

Migration `2026_12_14_000032` registers twelve approved native releases, **no installations**. Each source is a separate app. Jira editions share an app; the seven adapters in `sync-catalog` do not share a grant.

| Operator path | App IDs |
|---|---|
| [Redmine](REDMINE_ACCEPTANCE.md) | `sync-redmine` |
| [Jira](jira-sync.md) | `sync-jira` |
| [Collaboration](collaboration-sync.md) | `sync-linear`, `sync-github`, `sync-gitlab` |
| Catalog below | `sync-trello`, `sync-asana`, `sync-clickup`, `sync-monday`, `sync-youtrack`, `sync-openproject`, `sync-plane` |

1. Before deploying, stop old workers and run `SELECT count(*) FROM sync_connections WHERE provider <> 'sample';`. Expected: zero on the first upgrade. If nonzero, **do not enable**. Keep credentials, ledgers, mappings and receipts intact and have the Org Admin reconcile unlinked connections. There is no automatic claim, backfill or job resumption.
2. The Org Admin chooses **Apps & Integrations → Sync** (`/admin/integrations?tab=sync`), the app and the destination organization or **local** project. A bundled read-only source has one **Turn on** button that installs it, records the administrator's confirmation and enables it. For every other app, **Install** is inert. Verify the source, destination and audience before confirming `source_verified=true`, granting `sync:read` and choosing **Enable**. This confirmation is not a live acceptance test. Operator profiles and environment variables do not confer permission. Project blocks or dedicated installs override inheritance unless a required system policy applies.
3. Reopen the wizard. A profile-backed source requires the matching actor, organization, alias and authorized destination. Redmine requires an explicit installation before discovery. File imports, the sample wizard and GitLab SCM are separate. Sync grants do not permit upstream writes, exporting secrets through tools or bypassing a provider's acceptance gates.
4. Disable before revocation or removal. Queued work, prior previews and leases lose authority even after re-enabling. Uninstall does not purge imported records, operators' profiles, checkpoints or receipts. Reinstall in the same scope if needed, reconfigure, grant and enable; the original authorized owner must verify and relink the same source and destination, then review a fresh preview. Do not delete a connection to clear a pending receipt. Never roll back to a worker that ignores installation state.

The host owns storage, approvals, scheduling and the ledger. The bundled native adapters still ship in the binary. The stable `scan-v1` → `report-v1` contract prepares for later package work; this phase does not ship a WASM connector or authorize changing to an unready release.

### M13 acceptance: verify installation separately from provider access

**Open, not a release.** The [Phase 03 record](../plans/261214-0336-m13-app-platform-and-opt-in-sync/reports/phase-03-sync-apps.md) has no runtime pass for either `project_sync sync_apps` or the complete `project_sync` binary. A successful type check, standalone SQL rehearsal or wizard unit test cannot close either gap. Record the revision and actual command results against [Phase 09, checks 15–16](../plans/261214-0336-m13-app-platform-and-opt-in-sync/phase-09-acceptance-rollout.md). Keep Redmine live acceptance and every other source's M12 limits below separate, even after the installation checks pass.

Use an isolated copy of the candidate with `APP_ENV=testing`, a disposable PostgreSQL cluster and a test-only role allowed to create test databases. Rehearse backup and restore first. Use synthetic fixtures only, without operator credentials or production data. Run serially; the first command is a subset of the second, not extra coverage:

```sh
ak host gate -- cargo test --locked --target-dir target-tests -p compasify --test project_sync sync_apps -- --test-threads=1
ak host gate -- cargo test --locked --target-dir target-tests -p compasify --test project_sync -- --test-threads=1
npx vp test run resources/js/lib/__tests__/syncWizard.test.ts
```

- **Opt-in:** Start with two organizations and two local projects. In one project install all twelve apps; none is enabled, no link or job starts and no credentials are created. In the fixture, configure and enable each source explicitly. Check access from the other organization and sibling project remains absent. Disable and remove one app at a time; other authorized installations, generations and selections remain unchanged. The wizard shows only eligible grants and matching profiles, not necessarily twelve choices.
- **Revocation:** With two synthetic Redmine snapshot connections, remove and reinstall one app. The new installation must not inherit the old link or run. Relink only to the same project under the original owner. The stale mapping and lease must still fail, a fresh mapping can start, and the sibling can finish without a duplicate connection. Verify the browser and server paths independently; the wizard test stubs the authorization response.
- **Runtime change:** The native sync releases remain pinned. Test Cases parity and rejection of incompatible Trello releases are not a successful native-to-Wasm sync migration. Keep that gate open until a separately reviewed, signed, compatible test connector can switch and roll back without changing installation identity, approved scope, settings or data, while advancing generation and refusing stale work. Do not change a real connector to demonstrate this.

## Scope and evidence

A fixture is not an authoritative provider inventory. The report links below refer to independent **synthetic expectations**: a typed SHA-256 manifest, directed-edge count, totals and replay baseline. They contain no real tenant, user, access token or issue body. The application suite checks the reports saved in a disposable PostgreSQL database against those expectations, not the reverse. An implementation status is not a passing test.

| Source / target API profile | Mode implemented | Scope and evidence | Open gates |
|---|---|---|---|
| Redmine REST, actual version and plugins unknown | Read path; simulated conditional exchange only | [Phase 7 A](REDMINE_ACCEPTANCE.md) and [offline evidence](../plans/261213-1134-m12-redmine-sync-migration-hub/phase-07-redmine-acceptance.md) | Authorized instance, independent complete inventory, real conditional writes and recovery |
| Redmine normalized PostgreSQL/MySQL export + same-point files | Isolated snapshot rehearsal | [Phase 7 B](REDMINE_ACCEPTANCE.md) | Verified source/schema, authors, lock, recovery, file and history parity, replay after mirror |
| Jira Cloud v3 | Full and overlapping delta pilot | [Cloud](jira-sync-adapter.md), synthetic tests | Sandbox, file content, fidelity, writes |
| Jira Data Center 10.x REST v2 | Full and overlapping delta pilot | [DC](jira-sync-adapter.md), synthetic tests | Version, permissions, sandbox, file content, writes |
| Jira Server 9.12.x REST v2 | Legacy read pilot | [Server](jira-sync-adapter.md), synthetic tests | Authorized legacy site, compatibility, file content, writes |
| Linear GraphQL | Initial import and manual mirror | [Team subset](linear-sync-adapter.md), [11 records](../crates/sync-linear/tests/fixtures/expected-report.json) | Real reads, files, all three live return groups |
| GitHub.com GraphQL / Projects v2 | Initial import and manual mirror | [Public issue and project item subset](github-sync-adapter.md), [10 records](../crates/sync-github/tests/fixtures/expected-report.json) | Real reads, field fidelity, all three live return groups |
| GitLab.com GraphQL / Work Items | Initial import and manual mirror | [Public issues and epics](gitlab-sync-adapter.md), [8 records](../crates/sync-gitlab/tests/fixtures/expected-report.json) | Real reads, field fidelity, all three live return groups |

The [Phase 9 field exchange](collaboration-sync.md) uses in-memory copies under an explicit test flag. No production transport can write back. The seven additional profiles below **cannot enroll even in that rehearsal**.

### Seven bounded source profiles

Each adapter declares read capability and no write capability. Each has a separate settings list, wire decoder, malformed-data tests, normalized fixture, application test, wizard option and export. All support an initial import and manually requested one-way mirror. All need independent, authorized sandbox and browser evidence. A provider-specific failure does not disable other providers.

| Provider and target API | Mapping boundary | Synthetic baseline |
|---|---|---|
| [Trello REST v1](trello-sync-adapter.md) | One board and its lists; a card ID remains stable when it moves. A new list ID maps to a local workflow status. | [4 records, 3 links](../crates/sync-catalog/tests/fixtures/trello/expected-report.json) |
| [Asana REST 1.0](asana-sync-adapter.md) | Selected projects in one workspace. One task ID per task even when shared. Preserve memberships and subtask hierarchy. | [5 records, 6 links](../crates/sync-catalog/tests/fixtures/asana/expected-report.json) |
| [ClickUp REST v2](clickup-sync-adapter.md) | Workspace, space, optional folder and one home list. Retain supported typed field definitions and values. | [10 records, 18 links](../crates/sync-catalog/tests/fixtures/clickup/expected-report.json) |
| [monday.com GraphQL 2026-10](monday-sync-adapter.md) | One classic board, its groups, the designated status column and items. Group and column identities are board-scoped. | [6 records, 7 links](../crates/sync-catalog/tests/fixtures/monday/expected-report.json) |
| [YouTrack Cloud REST](youtrack-sync-adapter.md) | One project. Explicit state field, typed public fields and directed links; no implicit mapping by display name. | [3 records, 3 links](../crates/sync-catalog/tests/fixtures/youtrack/expected-report.json) |
| [OpenProject hosted API v3, workspaces profile](openproject-sync-adapter.md) | Work packages in one active project. Preserve parent evidence and directed relations, including linked work packages. | [3 records, 4 links](../crates/sync-catalog/tests/fixtures/openproject/expected-report.json) |
| [Plane Cloud API v2](plane-sync-adapter.md) | One workspace/project. Work item, cycle and module identities remain separate; preserve memberships. | [6 records, 10 links](../crates/sync-catalog/tests/fixtures/plane/expected-report.json) |

The linked contracts describe the actual field allowlists, required scopes and unsupported records. No profile imports everything. Supported item summaries, type and mapped status become native issues with the configured initial priority and technical reporter. Project containers, hierarchy, members, extra columns, custom field values, memberships and links **when supported** stay in the encrypted catalog; they are not new local projects, grants, labels, native issue links or assignments. No binary download, history reconstruction, background scheduler or deletion propagation.

### What the fixture suites exercise

**Independent verification, 2026-12-14:** The seven adapters passed the bounded read-only review and offline test gate. All seven synthetic reports matched the independently calculated SHA-256 baselines: 37 records and 51 directed links in total, zero missing, extra or duplicate records, no new records on replay. No live site or real browser was exercised. The [Phase 10 run summary](../plans/261213-1134-m12-redmine-sync-migration-hub/phase-10-connector-catalog.md#kiểm-chứng-độc-lập-trên-máy-dot) records 36 adapter tests, 67 PostgreSQL integration tests (including eight catalog cases), 31 mocked and server-rendered UI tests, plus two separate Phase 5 profiles not rerun. Redmine Phase 7 remains open.

These are test scenarios, not provider acceptance. Each source has two layers. The adapter suite checks fixed wire responses against a golden graph, rejects unstable or partial reads and restarts the failed scan **from the beginning**. The matching `project_sync catalog_sync` case separately starts with that graph in PostgreSQL. It performs a dry-run, rejects a partial batch without a checkpoint, imports, checks the stored report and stable native ID, blocks an equal-clock edit, interrupts a newer edit, retries from the last committed batch and replays without duplication. Each case verifies that revoked access and attempted return enrollment fail. A separate configuration test checks that an unreadable ClickUp profile does not break Trello discovery.

| Source | Specific wire edit and boundary | Interruption and recovery exercise |
|---|---|---|
| Trello | Move one card across lists, retaining the card ID; the PostgreSQL case also updates the mapped status and list edge on that same issue. | Interrupt the bounded card census, compare list membership with the board and reject an ambiguous result cap. No page-resume claim. |
| Asana | Change one task shared by two projects. Reject one-sided edits and preserve both memberships. | Fail a later offset read and restart the entire selected project inventory. |
| ClickUp | Edit a typed drop-down option by immutable ID. Check foldered and direct list membership. | Fail the final task page with denial, timeout or rate limit and repeat the complete inventory. |
| monday.com | Change an item’s status and group, verify the status is stable under label reordering. | Fail the last cursor response with denial, timeout or rate limit, then read the board again. |
| YouTrack | Change a summary and typed numeric value. Retain one logical edge for two observations of a directed link. | Interrupt the next offset and restart; reject duplicate rows. |
| OpenProject | Edit a child work package. Cross-check parent and relation evidence. | Interrupt a second HAL page, restart the collection and reject a one-sided link. |
| Plane | Move a work item out of a cycle while retaining multiple module links. | Fail a second offset page, restart from the first and reject an inconsistent previous offset. |

## Configuring a profile

1. Use a private, pre-existing target with the application key and current migrations. Independently verify the entitlement of every target reader for every selected source object. Prefer an isolated organization. Do not grant access to pass a check. The application checks the exact organization membership plus actor and target project permissions. It cannot prove a person's identity across unrelated systems. Restrict subsequent local membership changes: native titles and statuses remain visible according to local access rules.
2. Provision a JSON array per source through protected server configuration. Use the [same outer profile](collaboration-sync.md#approved-scope): `alias`, `organization_id`, `actor_id`, `mapping` and `settings`. The mapping has `project_id`, `tracker_id`, `epic_tracker_id`, `priority_id`, `statuses` and `readers`. Map each allowed source status to an actual workflow status in this organization. Never paste populated credentials into an issue, report, log, source tree or browser.
3. Use only the reviewed, fixed API host or allowed hosted tenant. Bind one account and source scope per provider instance and target organization. Removing the configuration and revoking credentials prevents future reads but does not erase imported content. A changed reader set requires a fresh full approval. Do not change the meaning of a stable mapping or erase ledger rows to force reassignment.
4. The following table lists required `settings` properties **in addition to** the protected `token`. IDs are strings unless noted; a tenant is a single hosted subdomain label, not a URL.

| Deployment secret | Additional settings | Keys of `mapping.statuses` |
|---|---|---|
| `SYNC_TRELLO_SOURCES` | `member_id`, `workspace_id`, `board_id`, protected API `key` | Immutable list ID |
| `SYNC_ASANA_SOURCES` | `user_gid`, `workspace_gid`, array `project_gids` | `open` and `completed` |
| `SYNC_CLICKUP_SOURCES` | `workspace_id`, `viewer_id`, `space_id`, `list_id` | Status ID |
| `SYNC_MONDAY_SOURCES` | `account_id`, `viewer_id`, `board_id`, `status_column_id` | `board_id:status_column_id:label_id` |
| `SYNC_YOUTRACK_SOURCES` | `tenant`, `viewer_id`, `project_id`, `state_field_id` | State value ID |
| `SYNC_OPENPROJECT_SOURCES` | `tenant`, positive integers `viewer_id` and `project_id` | Decimal status ID string |
| `SYNC_PLANE_SOURCES` | `user_id`, `application_id`, `workspace_id`, `workspace_slug`, `project_id` | State UUID |

## Running the wizard safely

1. Open **Admin → Project synchronization**. Select the provider and a reviewed profile. Verify the destination project. Discovery does not contact the provider. Never provide raw API bodies or credentials in a web request.
2. Preview and check the counts, including empty types. A preview may register a read-only connection; it does not create destination issues or advance a checkpoint. Reads enforce a fixed origin, TLS and DNS checks, no redirects, local reauthorization, page bounds, and two equal normalized inventories. The shared budget per acquisition is 120 seconds, 512 requests, 4 MiB per response and 32 MiB in total across both passes, with stricter source-specific rules. A complete batch has at most 10,000 nodes and 50,000 edges. Stable repeated scans cannot prove that a provider never hid data.
3. Confirm only when every mapping and the visible target audience are approved and no conflict or error remains. Apply repeats acquisition and revalidates the signed preview, including source records, typed edges, versions, target versions, operator and destination. A mismatched seal, missing prior identity, incomplete data, loss of permission or failed comparison aborts the batch. The seven readers reject negative timestamps and source clocks finer than PostgreSQL microseconds. An older or missing previously recorded clock conflicts even when the payload matches. An equal clock is accepted only for unchanged content. This includes a relationship change when the provider did not advance its owner timestamp.
4. For an interrupted read, restore access or wait for the provider's retry window and preview again. A new scan re-fetches the complete scope. The checkpoint is the last committed **batch**, never a transient page cursor. On mirror, only approved differences modify local records. Never infer a delete from absence. A workflow transition that cannot be safely applied also rolls back.
5. Download the JSON report. Review its run ID, scope, digest and per-type totals against an independently authorized source export. Each typed graph checksum includes directed links; the destination comparison uses decrypted readback and native projections. A non-matching report does not commit. A visible subset with zero missing, extra and duplicate IDs is still **not a full migration**.

## Remaining release criteria

For each source separately, record the actual version, approved instance, principal and membership, field inventory, permission changes, a moved or edited record, an interrupted acquisition, a completed retry and a replay with zero new records. Verify the browser workflow and downloaded report. Save sanitized actual evidence independently of these fixtures; do not replace a failing baseline with target-derived numbers. Keep the [Redmine acceptance checklist](REDMINE_ACCEPTANCE.md), [Jira gates](jira-sync.md) and [Phase 9 live field gates](collaboration-sync.md) open until their own evidence exists. A passing offline test never grants permission to access, write or roll out a live service.
