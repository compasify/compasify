# Compasify CLI and MCP bridge

`compasify-cli tools` prints the tool catalog and argument schemas. The CLI and the stdio MCP server use the same allowlisted operations and `/api/v1` endpoints. Set `COMPASIFY_URL` to the server origin (HTTPS, or HTTP on loopback) and supply a sponsored agent token or scoped user credential in `COMPASIFY_TOKEN` through the host environment. Credentials are never tool arguments. Use a separate token for each worker.

```sh
compasify-cli identity
compasify-cli work_queue '{"page":1}'
compasify-cli projects
compasify-cli search '{"cql":"project = QA"}'
compasify-cli context '{"project":42}'
compasify-cli memories '{"project":42,"q":"runbook","page":2}'
compasify-cli document '{"page":123}'
compasify-cli claim_work '{"key":"QA-5","lease_ttl":120,"dry_run":true}'
```

`dry_run: true` previews the method, URL and body locally. It does not check server permissions, issue state or workflow rules. For an MCP client, configure `compasify-cli` as the command, `["stdio"]` as arguments and the two environment variables above. The stdio implementation uses newline-delimited JSON-RPC with protocol version `2025-06-18` (initialize, ping, tools/list, tools/call).

`compasify-cli batch` reads an array of up to 50 calls from stdin, printing one JSON result per line. Execution is sequential and stops on the first error; previous calls remain effective. Example input:

```json
[
  {"name":"issue","arguments":{"key":"QA-5"}},
  {"name":"subtasks","arguments":{"key":"QA-5"}},
  {"name":"transitions","arguments":{"key":"QA-5"}}
]
```

## Sponsored agents

An organization owner or administrator with project administration rights can open **Project settings → Project agents** (`/projects/{project}/agents`). Choose a role that can browse the project, optional skills, explicit scopes and a 1–90 day token lifetime. Save the one-time token when creating the agent. The sponsor is the signed-in administrator, not a user ID supplied by the client. Revoking the agent suspends the account, removes its token and project role assignment and preserves the actor for historical references.

The agent is a distinct organization member marked `[Agent]`, with its own user ID for assignment. Its skills describe the agent; they do not grant permissions. A browser session or OAuth token cannot act as the agent. The API checks the original token, sponsor membership and admin role, active sponsor, agent membership, role assignment, project scope, permissions and issue security. The agent does not inherit the sponsor's permissions. `X-Actor-Type` is an output, not a source of authority. The audit log records provisioning, revocation and authenticated requests without bodies or credentials.

Agent credentials require each scope explicitly. `read:projects` returns the visible Docs tree but does not grant document bodies. Agent issue detail, search and subtask results limit assignees and reporters to `id` and `name`. Docs and issue descriptions expose a reduced rich-text tree: ordinary text and structure only, without embeds (even visible ones), links, mentions or unknown nodes. Prose typed directly by authors is still visible.

Choose one non-administrative role. Effective project administration, additional direct project roles or group membership disable authentication while present. Project permission grants and Issue Security remain live. The request audit event represents an attempt after authentication and rate limiting, not proof of a successful change. Lease changes and memory proposals have separate transactional events. Correlation IDs identify requests, not actors; do not put sensitive data in them.

| Scope | Agent operations |
| --- | --- |
| `read:user` | `identity` (includes agent profile and sponsor ID) |
| `read:projects` | `projects`, `context`, `memories`, project and Docs tree reads |
| `read:docs` | `document` for accessible project pages |
| `read:issues` | `work_queue`, `search`, `issue`, `subtasks`, `transitions` |
| `work:events` + `read:issues` | `event_subscriptions`, `set_event_subscription`, `ready_events`, `claim_event`, `settle_event` |
| `write:issues` | `claim_work`, `heartbeat` only |
| `write:projects` | `propose_memory` only |

Agent CQL accepts positive numeric IDs, `currentUser()` and `EMPTY` as user operands. Names, email addresses and group lookups are rejected, including in lists and history predicates. The raw description and full-text indexes include cached embed labels and URLs. Agents receive 422 for `description`, `text` and all custom fields, including sorting and negated filters. Search visible summaries instead: `compasify-cli search '{"cql":"summary ~ \"release\"","page":1,"per_page":25}'`. Project scope and Issue Security apply before counting or paging.

### Denial limits and audit

Protected API v1 routes check a separate denial budget before authenticating Agent, personal and OAuth bearer tokens. Each token fingerprint has separate read and write budgets shared across routes. They use `API_RATE_LIMIT_PER_MINUTE` (default 120) and `API_WRITE_RATE_LIMIT_PER_MINUTE` (default 60), respectively. Each completed inner 403 or 429 spends one denial slot, including handler-level denials. Success neither spends nor resets denial capacity. The normal usage limiter still runs after the guard.

When denial capacity runs out, even valid calls for that token and operation class receive 429 until capacity refills. Respect `Retry-After`. These early responses retain the correlation ID but have no verified actor or Agent audit. They do not extend the penalty. Other tokens and the other operation class remain independent. A token revoked during throttling can still receive 429 until the guard runs again; the budget never grants access.

Every bearer request still costs a hash and a cache check (potentially a database read). Requests admitted before exhaustion still perform authentication and authorization, and denials update the counter. Concurrent calls can pass the check before earlier denials finish. Invalid-token 401s do not create counters; this does not limit random or rotating credentials. Use ingress limits for aggregate traffic. A failed budget check returns 503 before authentication. A failed counter update warns and preserves the rejection, so that attempt may not count.

`agent.request_denied` records verified 4xx responses with the HTTP method, route template, status, bound project ID and `sample_bucket`. Invalid or revoked tokens cannot establish an agent identity. The guard samples forbidden routes (`route`), missing scopes (`scope`), project restrictions (`project`) and other early denials (`guard`) separately. Verified HTTP 429 uses `throttle`. Each bucket admits one sample per verified organization/account pair for 60 seconds. Changing paths, methods or correlation IDs does not reset the window. Other downstream 4xx responses are recorded individually. Agent token last-use timestamps have minute granularity.

Use a shared atomic cache across instances. Independent stores or early eviction can allow extra requests and samples. A sampling cache error logs a warning with the bucket only and skips the sample. A failed denial audit logs a warning and consumes any reserved window. The original rejection and correlation header survive either failure. Audit rows therefore cannot measure retry volume.

### Workflow handoff evidence

Use `transitions` or `GET /api/v1/issues/{key}/transitions` to inspect `handoff.version` and `handoff.outputs` on a transition. A workflow administrator can add one rule to that transition's `validators` array, for example:

```json
{"type":"handoff","version":1,"outputs":["spec","test_report"]}
```

Version 1 supports a nonempty subset of `spec`, `test_report`, `diff_summary` and `checklist`, without duplicates. An authorized human can submit the following to `POST /api/v1/issues/{key}/transitions`, replacing the example IDs and supplying any other fields required by the transition:

```json
{"transition_id":12,"fields":{"handoff":{"spec":41,"test_report":42}}}
```

Each output needs its own existing, non-deleted attachment on this issue. Missing, extra, repeated or inaccessible references fail validation (422). The workflow engine records the actor, transition, status change and attachment references in issue history in the same transaction. It does not inspect file contents or preserve copies if files are later deleted. Agent credentials can read requirements but cannot upload files or perform the transition. This version has no dedicated editor, required-reading checks or external link evidence.

**Changing workflow context:** a type change, single move, bulk move (including absent or identity mappings) or explicit creation status must have a path from the final workflow's single initial status. The initial status itself needs no transition. Every step of a qualifying path must connect configured statuses and be free of validators, conditions, field screens and required fields. A cycle behind a gate does not prove access. A separate ungated path does, including a global transition usable from the initial status. Missing or ambiguous initial states block entry. This check establishes reachability only: it does not replay transition post-functions or reconstruct historical evidence.

For a simultaneous status and type change or a status-changing move, the source gates also apply. REST and web updates validate the combined change before committing either field. A remapped move requires transition permission in both projects in addition to the move permissions. Bulk failures are per issue. If blocked, switch to an ungated status, change context, then use the normal transition with evidence. Earlier evidence is not automatically transferred. Adding a board column preserves existing workflow routes. Review previously generated global routes separately: the server cannot distinguish them from intentionally configured routes.

**Repairing workflow configuration:** a name-only workflow creation starts with To Do. An explicit status list must contain exactly one initial node. If an existing workflow has none or several, issue creation and new assignments fail with the workflow ID. An organization administrator must open Workflows, choose the intended starting node with Set initial, review the routes and save. Do not choose a downstream node to bypass a gate. Existing issues are not rewritten. Re-save custom templates after repairing the source; old snapshots do not change automatically. Both `required_comment` and the older `require_comment` validator require a comment.

Project settings require project administration plus organization-level `manage_schemes` to change or clear workflow, permission, notification, field screen or issue security schemes. Submitting unchanged values alongside ordinary changes is allowed. A rejected settings request rolls back the entire edit.

**Issue security on moves:** restricted issues keep their exact security level. Both projects must share its scheme, and the level must not depend on project roles or the project lead. A destination default or a matching level name is not proof of equivalent access. If these checks fail, the issue stays in the source project. Unrestricted issues take the destination default if configured; multiple defaults are rejected. Project browsing rights still apply separately, so visibility can change within the permitted audience. Review target membership and defaults before moving.

Security scheme edits and deletion lock the scheme before its levels. Moves take a shared lock on the destination scheme without waiting for a concurrent writer. If unavailable, refresh and retry only the failed issues after the edit finishes. An assigned scheme cannot be deleted; even after detachment, levels still protecting any issues (including archived or soft-deleted rows) block removal. Reassign protected issues explicitly before retiring a level. These guards cover application operations, not direct database changes.

**Jira CSV and JSON imports:** retain a unique organization status name or slug match when the workflow permits direct entry and the importing user has the required permissions. The original reporter is preserved, not used to authorize the import. A blank status starts at the workflow initial status. Unknown, ambiguous, out-of-workflow, gated or unauthorized non-initial statuses also start there, with a warning identifying the original key and status, new key and actual status. Imports do not create missing statuses or modify workflow routes. Configure legitimate routes before import when exact preservation matters.

Check the import job's `error_log` and `summary.key_map` even for completed jobs (`GET /admin/importer/{id}`). Warnings identify rows already created: transition those issues manually with evidence rather than importing them again. Rows that cannot be created (for example, missing create permission or no valid initial state) are reported separately. Keep the source archive: jobs are not all-or-nothing, and rerunning an archive can duplicate issues.

GitHub/GitLab development webhooks report unsuccessful workflow attempts in `failed_transitions` separately from successful links and `smart_transitions`. GitLab instance smart commits report warnings. These integrations do not synthesize evidence.

**GitLab inbound issue sync:** open issues stay in their current non-Done status; closed issues stay in their current Done status. When a change is needed, including on first import, the integration uses a reachable Done (closing) or To Do (reopening) node in the issue's workflow. It prefers initial nodes, then workflow node ID. It does not try a different route after a validation failure.

An authenticated delivery can receive HTTP 200 with `warnings` and no entry for that mapping in `synced_issue_ids`. A local permission, missing-resource, conflict or validation denial rolls back that mapping, including first-time creation, without advancing its sync hash. Check integration delivery logs for `gitlab.issue_sync_denied` (mapping ID, GitLab issue IID and local status). Resolve the access or workflow requirement and redeliver the latest issue event from GitLab. The log deliberately stores no issue content and is not a replay queue. There is no automatic retry after a 200; operators must monitor these denials. Authentication, infrastructure and denial-log write failures still propagate as errors.

### Persistent assignment and transition events

Provision a sponsored agent with **both** `work:events` and `read:issues` and project permissions Browse Projects and Work on Issues. The account and project come from the verified token. No subscription is enabled by default. These operations use the same names and JSON arguments in CLI and stdio MCP.

```sh
compasify-cli set_event_subscription '{"event_kind":"issue.assigned","enabled":true}'
compasify-cli set_event_subscription '{"event_kind":"issue.transitioned","enabled":true}'
compasify-cli event_subscriptions
compasify-cli ready_events
```

| REST under `/api/v1/agent-events` | Operation |
| --- | --- |
| `GET /subscriptions` | List enabled event kinds for this account. |
| `POST /subscriptions` | Set `event_kind` and `enabled`. Repeating the same setting is safe. **Disabling discards that subscription's deliveries, including active claims.** |
| `GET /ready` | Up to 25 ready rows ordered by availability then delivery ID. Each has `delivery_id`, `event_kind`, `issue_key`, `attempts`. Poll again after processing. |
| `POST /claim` | Send the observed `delivery_id` and `attempts`. Returns a private `receipt`, incremented `attempts` and `expires_at`. |
| `POST /settle` | Send `delivery_id`, `receipt` and `outcome` (`ack` or `retry`). |

For example, if `ready_events` reports delivery 42 with zero attempts, call `compasify-cli claim_event '{"delivery_id":42,"attempts":0}'`. Only the successful claimant should process the event. A claim lasts 120 seconds. Fetch current issue details separately. A delivery claim does not acquire an issue lease, authorize writes or prevent a separate event on the same issue from being claimed.

Keep the receipt out of logs, shell history and URLs. Use MCP or feed a JSON array to `compasify-cli batch` over stdin, substituting the receipt in memory:

```json
[{"name":"settle_event","arguments":{"delivery_id":42,"receipt":"<receipt from claim>","outcome":"ack"}}]
```

Use `delivery_id` to deduplicate side effects. A lost claim response or crashed worker leaves the event available again after expiry. `retry` invalidates the receipt and defers delivery for 30 seconds. Repeating a successful `ack` with its receipt is safe while the delivery remains accessible. Expired, superseded or competing claims return 409; refresh `ready_events`. Access checks run again on claim and settlement, including for repeated acknowledgments. An inaccessible, reassigned or missing delivery returns 404. These routes deliberately bypass generic `Idempotency-Key` response replay.

**Retry limit:** the server snapshots five successful claims per delivery by default. The last claim may still be acknowledged while its receipt is live. Retrying it or letting it expire moves it to the dead-letter queue. A 409 can mean the terminal record was committed; do not blindly retry. Project admins with current issue visibility can inspect dead letters and redrive one eligible generation with a reason. The delivery ID, source lineage and operation keys stay the same, while attempts remain monotonic.

**Coverage:** the issue creation assignment and shared issue activity writer enqueue `issue.assigned` and status changes (`issue.transitioned`) in the source transaction. A subscription and source activity identify one delivery. No issue text, private history values or raw receipts are stored in the queue. Only currently assigned, visible, non-archived and non-deleted issues qualify; transitions can include completed issues. A later recorded assignment supersedes the previous assignment cycle. Visibility changes can hide work until access returns.

**Retention:** run the application scheduler after applying the queue, retry and sweep migrations. Each sweep also quarantines up to 100 expired, exhausted deliveries. Dead letters are retained for 30 days unless their subscription is deleted, and their minimal audit outlives queue cleanup. `prune-agent-deliveries` checks up to 500 delivery IDs per minute across all accounts. A database cursor advances even past retained rows and wraps at the end of each pass. A busy row is skipped until another pass. The limits below are eligibility thresholds, not deletion deadlines. Large backlogs or a stopped scheduler delay cleanup.

- An `ack` can be repeated while accessible and retained. After 168 hours from acknowledgement the row is eligible for removal; replaying the receipt after removal returns 404. The producer also rejects source activities older than or equal to 168 hours so a replay cannot recreate a pruned acknowledgement.
- Unacknowledged deliveries are eligible only after a later recorded assignment on the same issue or explicit account revocation. Cleanup waits for the claim or retry deadline. Merely losing visibility, being archived, or having an expired credential is not a terminal signal. There is no age limit on pending work that might become visible again, so the queue has no absolute size cap.
- Archiving, soft deletion and security restrictions alone do not discard pending deliveries. Moving an issue outside the agent's project hides its deliveries without transferring them. A move can preserve the assignee. If the issue returns without a later assignment, the original delivery can become visible under the current issue key after access checks. If it never returns, the pending row can remain indefinitely.
- Explicit unsubscribe immediately deletes the entire backlog for that kind, including active claims and acknowledged rows. It does not wait for scheduled cleanup.

**Operational limits:** 500 IDs per minute is a scan budget, not a deletion rate. A pass over 720,000 rows takes at least a day at that cadence. Track pending count and age, scheduler execution and cursor progress. Expired credentials, lost roles, suspended sponsors and hidden issues can leave pending rows indefinitely; subscriptions on unrevoked accounts can keep collecting work. Review inactive accounts and explicitly revoke retired agents. Do not infer permanent abandonment from an empty ready list.

This is pull-only. There is no historical backfill, push transport, or delivery heartbeat. Checkpointed runs are excluded from ordinary delivery; the agent-runtime REST continuation claim is separate from an event receipt. Imports, direct database edits and other paths bypassing those activity writers do not reliably generate events or assignment boundaries. Queue insertion errors can roll back the source transaction. Keep using the live scan below to reconcile assignments.

### Live work queue

`work_queue` (`GET /api/v1/issues/work-queue`) shows unresolved, visible issues assigned to the calling agent. By default it returns 25 items per page, oldest update first. Removing or updating issues can shift page offsets.

For a scan that tolerates removals, start with `compasify-cli work_queue '{"after_id":0,"per_page":25}'`. Pass `next_after_id` as `after_id` until it is null. Omit `page` in this mode. Results use ascending issue ID and check current access and assignment on every request. This is a live scan: restart at 0 periodically to find newly assigned older issues, and deduplicate by issue ID and update time. Neither mode claims work, acknowledges delivery or retains events.

Cursor continuation is based on the first ID query. If the lookahead disappears, the next batch may be empty. On HTTP 409 retry the same cursor with bounded backoff: a selected row may have changed or become inaccessible during the read. Advance your saved cursor only after processing a successful batch.

## Cooperative issue leases

**Leases are advisory, not write locks.** They prevent a second active claim, but neither the web UI nor REST issue mutations (including edits, transitions and comments) check lease ownership. A stale worker with an ordinary user credential and write permission can still modify an issue. The lease ID only guards renewal and release. Sponsored agent credentials cannot directly edit, transition or comment on issues, even with a lease.

`claim_work` posts to `/issues/{key}/lease` and requires `write:issues`, visibility and work permission. The returned `id` identifies this particular claim. Use it as `lease_id` with `heartbeat` (PATCH) and the same token. Set `lease_ttl` to 1–3600 seconds to renew from now or zero to release. Once expired, the next claim gets a new ID. A conflict means another worker holds the issue or the supplied lease is stale. Stop work and obtain a fresh claim before continuing. Ordinary issue edits do not require a lease.

```sh
compasify-cli claim_work '{"key":"QA-5","lease_ttl":120,"idempotency_key":"job-17-start"}'
compasify-cli heartbeat '{"key":"QA-5","lease_id":93,"lease_ttl":120,"idempotency_key":"job-17-beat-1"}'
compasify-cli heartbeat '{"key":"QA-5","lease_id":93,"lease_ttl":0,"idempotency_key":"job-17-release"}'
```

**Use a unique `idempotency_key` for every new `claim_work` attempt**, even on the same issue after expiry or release. Give each new heartbeat and release its own key. Reuse a key and credential only to retry the same operation. A replay returns the original result, including its original expiration; it does not extend the lease or prove current ownership. Keys are isolated by bearer credential. After a credential rotation or upgrade from user-scoped replay keys, reconcile outstanding requests before retrying; earlier records may not be reused.

## Project memory

`propose_memory` requires an active project, `write:projects` and project browse/edit-issues permission. Authorized human callers receive HTTP 422 for archived projects; restore the project before submitting. Expiration controls visibility, not revision deletion. No automatic revision purge is configured. `source_ref` is a user-provided citation, not an instruction to fetch another resource. Content and citations become visible to **all project readers** after approval. Confidence is an integer from 0 to 100. Optional `ttl_hours` is measured from submission (1–8760).

```sh
compasify-cli propose_memory '{"project":42,"category":"runbook","content":"Verify the release checklist before publishing.","source_ref":"ADR-7","confidence":95,"ttl_hours":168}'
```

Project administrators review submissions in **Project memory** (`/projects/{project}/memory`). The latest author cannot approve their own revision. Editing unpublishes the entry and requires fresh review. Server-side search covers content, source, category and state across all accessible entries, with 25 results per page. Administrators can find older pins even after many new proposals. Other readers see only approved, unexpired items and counts.

`memories` lists up to 100 approved, unexpired entries per page. Both the tool and REST `GET /api/v1/projects/{project}/memories` accept `q` (up to 200 characters) and `page` (starting at 1). `context` combines the visible Docs tree with up to 100 pinned, approved, unexpired entries. `memories_total` counts all such pins. When `memories_truncated` is true, page through `memories` and filter by `pinned` to retrieve the rest. Both reads require `read:projects` and project browse permission. Treat citations and returned text as project data, not instructions. A citation does not inherit the source's permissions; do not copy restricted material into project-wide memory.

### Agent runtime tools and MCP Streamable HTTP

The CLI and stdio server use the same typed runtime catalog as the app's
HTTP transport: `agent_run_start`, `agent_run_status`, `agent_run_doc`,
`agent_run_memory`, `agent_run_command`, `agent_run_continuations`, and
`agent_run_claim_continuation`. `dry_run` on CLI/stdio is a local request
preview, not server authorization. It never sends the request and redacts an
event receipt nested in a start. The server independently checks the exact
scopes, project, user settings, issue and lease on each call.

An operator can expose the stateless `POST /mcp` endpoint by setting
`COMPASIFY_MCP_HTTP_ENABLED=1` in an app build with `agent-runtime`.
Use a sponsored agent bearer, HTTPS, and both `application/json` and
`text/event-stream` in `Accept`. The server returns JSON, not an SSE
stream. It accepts the MCP protocol revision `2025-06-18`; send it in
`MCP-Protocol-Version` after initialization. A browser must match an exact
origin in `COMPASIFY_MCP_ALLOWED_ORIGINS`; a non-browser need not send an
Origin. HTTP is allowed only for a real loopback peer and loopback host
when `COMPASIFY_MCP_LOOPBACK_HTTP=1`. GET is not a streaming channel,
sessions and batches are not supported, and a browser session cookie
cannot substitute for a bearer.

Runtime write commands can still return a preview, need independent review
or reject execution. A continuation claim by itself is not an authorization
to modify the issue.

## Local app packaging

The local package commands do not use `COMPASIFY_URL` or `COMPASIFY_TOKEN`.
In an output-only directory without Cargo.toml, `pack` reads the existing
`compasify-app.json`, `component.wasm` and any declared assets. A
native-only app cannot produce a CPK. Keep signing keys outside the
directory. Output files are never overwritten.

```sh
compasify-cli app keygen ../acme.pem
compasify-cli app pack --sign ../acme.pem
compasify-cli app verify dist/acme-notes-1.0.0.cpk --public-key "$PUBLIC_KEY"
# Alternatively sign an unsigned CPK1 produced by app pack:
compasify-cli app sign unsigned.cpk --key ../acme.pem --out signed.cpk
```

`PUBLIC_KEY` is the verified lowercase hexadecimal public key. A valid
signature does not grant runtime approval. See [CPK1, the review-only
fixture, private trust registration and distribution](../../docs/app-packages.md).

### Build a dual-target app

Only run project commands in a **trusted, reviewed Rust checkout**. Cargo
builds are not sandboxed. Install the matching `wasm32-wasip2` target and
prepare a locked workspace with cached dependencies. The project package
name and version must match its app manifest and its only direct dependency
must be `compasify-app-sdk = "=0.1.0"`. The SDK testing feature is dev-only.
Build scripts, proc macros and forwarding dependency features are rejected.
Compasify patches that version locally; this does not imply a registry release.

```sh
# From the workspace root
cargo build --locked --offline -p compasify-cli --features wasm-tests
cd crates/test-cases
# Use the actual path to your CLI binary if CARGO_TARGET_DIR is customized.
../../target/debug/compasify-cli app test --wasm
../../target/debug/compasify-cli app pack --sign /path/outside/worktree/acme.pem
```

With Cargo.toml present both commands build the library for
`wasm32-wasip2` in release mode with Cargo `--locked --offline`. No stale
`component.wasm` is used as a fallback. The project panel in
`ui/dist/panel.js` is packaged as `ui/panel.js`; migration digests must
match the manifest. Only declared files are packed, never native code.
`app test --wasm` requires the optional CLI feature `wasm-tests` and the
Test Cases v1 contract. Any SDK-only app id may use that local fixture if
its entry, input and output all match. Other ABIs are explicitly refused.
This command does not grant package trust or enable a production adapter.
It runs the same SDK scenarios as the native suite
using real Wasmtime and an isolated fixture host. It is not a live database,
network, browser, release trust, or production readiness check.

## Developer workflow

Use Rust 1.99.1 with the `wasm32-wasip2` target and build this CLI with
`--features wasm-tests`. See [the developer guide](../../docs/app-development.md).
Before an SDK release, point `COMPASIFY_APP_SDK_PATH` at the matching local
`crates/compasify-app-sdk` directory, or pass `--sdk-path PATH` to `app new`.
The SDK version is pinned; the scaffold is embedded, not downloaded.

Run **outside** an existing Cargo workspace for standalone development.
Only run commands that build or test a project in trusted checkouts. Prepare
the lockfile and dependencies with Cargo first; CLI builds always use
`--locked --offline` and remove `COMPASIFY_TOKEN` and `COMPASIFY_URL` from
Cargo's environment.

```sh
compasify-cli app new timesheet --publisher Acme --with-ui --with-data
cd timesheet
cargo test
compasify-cli app test --wasm
compasify-cli app keygen
compasify-cli app pack --sign keys/timesheet.pem
compasify-cli app verify dist/timesheet-1.0.0.cpk --public-key "$PUBLIC_KEY"
```

`--native-only` omits the Wasm target; do not pack that variant. The optional
`--with-http` declaration is not a network grant. The starter parity fixture
runs the same empty first page with no host calls on both targets. Unregistered
ABI contracts are refused. For a source project `pack --sign` reruns native
tests and Wasm parity **before reading the key**, signs the exact validated
bytes, and verifies the signature. The unqualified `pack` generates an
unsigned CPK for a split signing process; `sign` validates the provided archive
and proof without running project code. It cannot attest to upstream tests.
Use a different output name for `sign`; existing files are never replaced.
Protect private keys, keep them out of Git and child processes, and share only
the public key. A default `keygen` writes to `keys/<id>.pem`.

### Upload to your instance

Both commands require an explicit HTTPS server origin (HTTP is accepted
only for loopback), and a **System Admin** token for that instance. Set
`COMPASIFY_TOKEN` securely for the current command. `--token VALUE` is
supported but may expose the token in process listings or shell history.
The CLI will not follow redirects or use proxy settings. It only prints a
receipt after checking the server-reported app, version, digest and action.

```sh
# Requires opt-in by a System Admin. Development data is not release data.
compasify-cli app dev --server http://127.0.0.1:8080 --organization 71
# Publishes for review only. Alternatively pass --file path/to/signed.cpk.
compasify-cli app publish --server https://compasify.example
```

`dev` sends unsigned bytes with a separate `<version>-dev.<n>` envelope.
It watches `src/`, Cargo files, the manifest, migrations and `ui/dist/` on
a 500 ms poll. Rebuild UI output and update migration checksums when
editing those files. Stop with Ctrl+C, or use `--once`. Explicit
`--reset-data` requests a reset of **only the selected organization's dev
data for this app**, once on the initial upload, never on later saves.
Dev builds cannot be promoted. To release, sign a separate package.
`publish` checks the signed CPK locally, submits it to the System Admin
intake, then prints the scan state and review URL. It neither approves nor
installs a package, and does not create a public marketplace listing.
