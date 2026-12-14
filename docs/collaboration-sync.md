# Linear, GitHub and GitLab → Compasify: read-only pilots

These are operator-provisioned, bounded catalog imports. No profile is installed by default. They do **not** attest full migration, live availability, bidirectional support, browser acceptance or rollout. Phase 7 Redmine and Phase 8 Jira acceptance are separate and still open.

## Installation and recovery (M13)

Use [Apps & Integrations → Sync](connector-catalog.md#m13-opt-in-before-using-a-connector) to install, configure and enable the specific app: `sync-linear`, `sync-github` or `sync-gitlab`. The same procedure applies independently to each of the seven other catalog sources. Grant `sync:read` only after checking the operator profile and local target. Enabling Trello does not grant Asana or Plane; disabling GitLab Sync does not disable GitLab SCM. A profile is selected by actor, organization, provider, alias and local `mapping.project_id` before a driver can run.

Disabling invalidates the old preview even if access is restored immediately. Removal preserves operator-managed profiles, imported work and evidence. After a same-scope reinstall or re-enable, verify the same source identity, audience and target. The original authorized operator chooses **Verify, relink and preview**. Only a successful full read and fresh preview can replace a stale link. Review the preview before applying; previously saved approvals cannot be replayed. This is not a return-write grant or proof of live provider acceptance.

## Approved scope

Provision an isolated destination organization and existing project, an application encryption key and the catalog migrations before configuring a pilot. The server operator must separately verify that **every** target reader is entitled to the selected source data. The application checks the exact organization membership list as a conservative upper bound, plus current sync, project administration, browse and create policies. It cannot infer a cross-site identity or prove that a local person should see a Linear team. Do not broaden access to satisfy a check. Control future membership too: imported titles and statuses become native data.

Store each provider’s JSON array in a separate deployment secret. Never paste tokens into the wizard, an issue, a report or source control. Example shape with fictitious IDs and a non-working placeholder for GitHub:

```json
[{
  "alias": "pilot",
  "organization_id": 100,
  "actor_id": 101,
  "mapping": {
    "project_id": 42, "tracker_id": 5, "epic_tracker_id": 6, "priority_id": 8,
    "statuses": {"OPEN": 11, "CLOSED": 12}, "readers": [101]
  },
  "settings": {
    "viewer_id": "U_example", "repository_ids": ["R_example"],
    "project_ids": ["P_example"], "token": "<read-only>"
  }
}]
```

Each alias starts with a lowercase ASCII letter, followed by up to 47 lowercase letters, digits or hyphens. Bind one operator and target mapping per provider instance and organization. The server takes the origin from the adapter; arbitrary URLs, source bodies and grants are never browser inputs. Use the immutable status IDs or lifecycle values below, not translated names. Choose valid workflow destinations; an unsupported transition, missing mapping or fallback to a different status blocks the batch. Removing the deployment profile and revoking its credential stops subsequent imports, not access to already imported data.

| Deployment secret | Settings and status keys | Visible subset, identity and omissions |
|---|---|---|
| `SYNC_LINEAR_SOURCES` | `workspace_id`, `viewer_id`, `team_ids` (UUIDs), read-only personal `token`; state UUIDs | [Linear](linear-sync-adapter.md): active member of selected non-private teams. Team/project membership, workflow, issue hierarchy, labels, user references, comments, directed links and attachment **metadata**. An archived issue blocks the batch rather than creating an active task. No authenticated asset fetch, private teams, document import or cross-scope hierarchy. |
| `SYNC_GITHUB_SOURCES` | As above; opaque GraphQL node IDs and `OPEN` / `CLOSED` | [GitHub.com](github-sync-adapter.md): public repositories and selected public Projects v2. Preserve project item identities independently of issue memberships, including multiple projects per issue. Repository-local numbers never identify issues. No private repos, pull request migration, drafts or redacted items. |
| `SYNC_GITLAB_SOURCES` | Numeric `user_id`, `group` and `projects` with `id` and `full_path`, read-only `token`; `OPEN` / `CLOSED` | [GitLab.com](gitlab-sync-adapter.md): public group epics and direct project issues, scoped cross-project hierarchy, labels and eligible comments. Requires equivalent authenticated and anonymous inventories. No confidential/internal items, subgroups, development events or duplication of the existing GitLab development integration. |

The linked adapters document exact fields, permissions, cursor rules, bounds and failure cases. Unrequested fields are **not audited**. Arbitrary custom fields, binary files, full histories and unobserved or hidden objects are not covered. Do not use this path to cut over a project.

## Preview, apply and repeat

1. In **Admin → Project synchronization**, choose a provider and the reviewed profile. Validate the displayed destination against the authorized source mapping. Changing approved readers requires a new preview and complete approved mirror before even a test session may enroll. Do not repurpose an existing profile for a changed scope. Discovery returns only safe profile data. Preview registers the scoped read-only connection if necessary, not destination issues or a checkpoint.
2. Review the counts, including zero-count types. Only issue and epic summaries, mapped types and approved statuses project to native work items, with the configured initial priority and technical reporter. Other supported fields, project memberships, hierarchy, label associations, comments and edges are encrypted catalog evidence. No accounts, permissions, native labels/comments or external events are created. Live **status, label and comment return paths are all locked**.
3. Confirm only a clean preview. Apply reacquires a complete, stable inventory. A signed approval covers actor, target, mapping, audience, typed records, edges, prior revision, decisions and local versions. A partial page, scope loss, disappearance of a mapped key, duplicate identity, dangling edge, local conflict or stale approval blocks completion, never implies deletion. Reconcile the source and target before retrying. Never remove mappings to force a retry.
4. Repeat through **Rescan and preview changes**. Every mirror cycle reads the full allowed scope to catch child-only changes, with a limit of 10,000 nodes and 50,000 edges plus lower provider budgets. It applies only the approved differences. Interrupted scans restart at the last **completed batch**; there is no partial page acknowledgement or background polling.
5. Save the aggregate JSON report. The stored report records the SHA-256 digest of the typed source inventory, provider, run and per-kind comparison, including empty kinds. Checksums bind typed values and directed edges; approval also includes source versions. Target evidence is independently decrypted and checked against the native issue projection and reverse identity. Any failed comparison rolls back the entire transaction. A match means parity **inside this catalog**, not all fields or objects at the provider. Keep reports with the separately approved source inventory.

Every node update clock used for ledger ordering must be representable exactly in PostgreSQL microseconds. Timestamps inside typed edge evidence, such as GitLab’s `link_updated_at`, are not ordering clocks. A finer clock blocks preview and apply; do not round it to force an import. A clock older than the last recorded value, or a missing clock where one was previously known, triggers a preview conflict even if content is unchanged. An equal clock is safe for replay only when content also matches.

## Conditional field rehearsal, not a writer

Only an isolated test application with `APP_ENV=testing` and `SYNC_COLLABORATION_REHEARSAL=sync-fixture-conditional-v1` can create an in-memory session against an imported fixture. There is no HTTP endpoint or live transport for it. Each session checks a current, unique native issue mapping, reversible status and synthetic label dictionaries, and exact reader equivalence. Status, label set and new public plain-text comments have separate switches, initially off. Comments are append-only after enrollment; historical comments are not replayed. Conditional revision checks, mode generations, receipt verification, conflict review and echo suppression apply only to those copies. A simulated request count or receipt is not evidence of real provider semantics.

Run the three adapter suites and `cargo test --test project_sync collaboration_sync` with a disposable test database. The app tests consume three independently checked-in manifests; provider tests compare those expectations with fixed synthetic API responses. Test data contains no live credentials.

| Synthetic baseline | Records | Directed edges | Unchanged on replay |
|---|---:|---:|---:|
| [Linear](../crates/sync-linear/tests/fixtures/expected-report.json) | 11 | 23 | 11 |
| [GitHub](../crates/sync-github/tests/fixtures/expected-report.json) | 10 | 9 | 10 |
| [GitLab](../crates/sync-gitlab/tests/fixtures/expected-report.json) | 8 | 13 | 8 |

These static expectations are derived from the synthetic sources separately from the Rust projection. PostgreSQL tests compare them against actual saved reports and replay decisions. Test databases are disposable, not live evidence stores. Do not rewrite expectations from observed results to make a failing comparison pass.

Before enabling **any** actual write, require a separately approved sandbox per provider, least-privilege authorization, verified field-level inverse mappings and loss handling, authoritative visibility, an atomic provider-side precondition and idempotent receipt recovery across process restarts. Prove all three groups independently under revocation, timeout and concurrent edits; browser and live acceptance remain separate. Do not infer write authority from a successful import.
