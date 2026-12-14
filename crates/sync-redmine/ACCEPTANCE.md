# Redmine acceptance evidence v1 (offline only)

[`acceptance::verify`](src/acceptance.rs) checks agreement between submitted observations. It **cannot** attest to their origin, completeness, actual execution, or permission to access a source. It has no network, database, path, production write, or release interface. Ordinary Redmine REST remains read-only. [The fixture](tests/support/acceptance.rs) shows the wire format; it is not an exporter or evidence of a live run.

## Trust and encoding

- An independent reviewer must obtain the authorized scope and original source inventory, verify the separate readbacks, evidence artifacts and run logs, and approve the **SHA-256 of the entire exact JSON byte stream**, including trailing whitespace, through an authenticated channel independent of that stream. Supply that pin separately. Never generate a trusted pin from the submitted bytes at verification time. A checksum is not a signature. Treat missing, stale, unverifiable or self-reported proof as **blocked**, even with equal counts.
- One UTF-8 JSON object, at most 16 MiB and 500,000 JSON values, no duplicate/unknown keys or positional objects. Every listed field is required. Lists below denote JSON arrays; numbers are nonnegative integers only. `*_us` = positive Unix microseconds, UTC, not in the future. Do not truncate a project to fit the limits.
- Unless specified otherwise, each identifier, reference, proof or digest below is a **nonzero, lowercase, 64-character SHA-256 hex string**. Hash immutable artifact bytes (not file paths). For sensitive IDs use an independently managed keyed SHA-256 pseudonym of a domain label, instance, scope and unambiguous typed source ID; never send keys or raw identifiers. Use separate domains for orgs, connections, collectors, runs, sessions and records. Keep private artifacts and the lookup table outside the dossier, under access controls. No credentials, names, URLs, SQL, notes or file paths.
- Select one public project tree with the graph coverage below. Freeze the comparison scope before starting. No ledger, destination-derived denominator, omitted inaccessible row, or guessed attribution. Preserve a separate signed record linking all artifacts, times, route, version, scope, principals, operation IDs and approvals. The verifier checks **references**, not the external bytes or signatures.

## Top-level fields

- `version: 1`, `redmine_version: "6.1.7"`, `origin: "synthetic"` (fixtures) or `"unverified"` (all other submissions). No live/approved value.
- `instance`: REST namespace fingerprint. `scope`: hash of independently approved project tree, schema, versions, mapping and selection. `permissions`: complete privilege/visibility audit. `api_limits`: field-by-field API coverage report, including inaccessible capabilities and supplemental sources. Never use it to shrink required ID sets.
- `mirror`, `snapshot`, `mirror_snapshot`: one Route each. Distinct target organizations and connections. `interrupted`, `resumed`: matching hashes of the durable mid-page REST checkpoint, with unsigned 32-bit `page_size`, `completed_rows` satisfying `0 < completed_rows < page_size`.
- `freeze: {database, files, database_us, files_us}`: distinct DB and file manifest hashes, captured at the same witnessed instant. Use the [supported frozen export](snapshot/README.md). Both snapshot source inventories must equal one another, including all digests, and correspond to this instant. The mirror watermark cannot be later. Keep all three source ID sets identical; API and snapshot representations can differ, but no missing mandatory history.
- `authority`: independent RT2 evidence. `writable_clone`: isolated clone exercise (RT4). `restore`, `mirror_restore`: distinct RT3 drills on the respective snapshot paths.

## Routes and runs

Route = `{source, target, runs, errors, open_conflicts, unchecked}`. All three counters must be zero, including unsupported required data, missing access and uncertainty. Each Observation (`source` or `target`) has **all** fields:

- `route` = the containing key, `side` = `"source"` or `"target"` as appropriate, `redmine_version`, `instance` and `scope` repeated from the top level.
- `org` and `connection` of this trial destination; `as_of_us` = comparison watermark, identical on both sides and equal to this route's inventory run time. `run` = the unique run reference for `inventory` on source, `readback` on target.
- `collector`: separate collection session. `artifact`: hash of its independently retained observation. `inventory`: see below. The target must enumerate actual stored entities **including extras**, independently map back to source identity after reading, and hash the stored bytes and canonical content, never copy source digests.

Each `runs` array contains ordered `{stage, run, proof, connection, at_us, created}` objects with the route's connection and strictly increasing timestamps. Use distinct stage-run references and immutable evidence hashes across the whole bundle, including the clone. Proof must cover actual inputs, results and counts, not a success flag. Distinct references are required for sessions, collectors, orgs, connections, artifacts and grants except explicit joins. `created` counts new records: zero for dry runs, replays and post-resolution cycles, exactly one per added journal, worklog and authorized clone note. Mandatory stage names in exact order:

| Route | Stages |
|---|---|
| mirror | dry_run, mirror, edit, journal, worklog, inventory, interrupt_page, resume, replay_1, replay_2, readback |
| snapshot | inventory, dry_run, writer_start, lock_request, writer_commit, drain, backup, file_fault, restore, verify_restore, cutover, replay, readback, legacy_link, stop_schedule, revoke_source |
| mirror_snapshot | mirror, then the complete snapshot sequence **on the same connection** |
| writable_clone | acl_check, conditional_write, atomic_receipt, conflict, resolve, cycle_1, cycle_2 |

These are evidence labels for authorized **isolated rehearsals**, not instructions to operate a live tenant. The recorded cutover follows the restoration drill; public traffic, source retirement and rollout are not authorized.

## Inventory and RT1

Inventory = `{kinds: [string, ...], records: [{kind, id, digest}, ...]}`. At most 250,000 records per inventory, subject to the tighter whole-bundle limits. Declare each kind **exactly once**, even if empty. One row per scoped identity per kind; a missing, extra, changed or duplicate row cannot match. Each side must independently apply the same pinned canonicalization rules. For general records hash the complete typed canonical evidence, including original lexical values, scope, relationships, parent, direction, delay, visibility, authors, timestamps, original ordering and old/new detail values as applicable. Sort object keys recursively, never reorder arrays; see [graph normalization](src/graph.rs). Avoid untyped text concatenation. Keep canonicalization and field-level coverage evidence with the external audit.

- Nonempty: `tracker status priority activity role custom_field custom_value project subproject user membership issue issue_clock closed_issue relation delayed_relation wiki journal journal_detail time_entry attachment file_sha256 legacy_link author.issue author.wiki author.journal author.time_entry author.attachment`. Include at least two projects and two issues. Use actual project/issue/relation IDs for their subproject/closed/nonzero-delay subsets; cover every issue with its original clock and legacy link, every attachment with SHA-256 of its actual file bytes, using the same IDs. Do not substitute file metadata for bytes.
- May be empty only on **both** sides: `group version category watcher parent private_note`.
- RT1: exactly one independently read-back proof row for each `rt1.string rt1.text rt1.link rt1.int rt1.float rt1.date rt1.list rt1.bool rt1.enumeration rt1.user rt1.version rt1.attachment rt1.progressbar multi.list multi.enumeration multi.user multi.version`. Use distinct test-case IDs and distinct digests binding type, original definition/configuration and nonempty lexical value(s), including ordered multiple values. Include these cases in addition to actual custom field and value inventories. A plugin, unknown schema or missing format requires separate qualification.

## RT2–RT4

- **RT2**: `authority: {instance, scope, as_of_us, artifact, collector, principals, links}` at the freeze instant. Separate custody, matching instance and scope. `principals`: exactly one `{user, state, authority, proof}` per inventory user ID. `active` requires `directory`; `deleted` and `anonymized` require `retained_archive`. Each principal needs a distinct evidence hash. `links`: one `{kind, id, user}` per issue, wiki, journal, time_entry and attachment. In each inventory, `author.<kind>` uses this same record ID and the original user pseudonym as its digest. No surrogate actor, missing authority or extra attribution.
- **RT3**: each drill has `{org, connection, writer, locker, other_org, writer_run, locker_run, restore_run, verify_run, confirmed, restored, backup, recovered, other_before, other_after}`. Bind org and connection to the route and run references to writer_start, lock_request, restore and verify_restore respectively. Use distinct writer/locker sessions. `confirmed` and `restored` are nonempty duplicate-free arrays of hashes of committed write identities **and contents**, identical as sets. Include the concurrent commit before drain. Backup and recovered scope hashes must match (data, files, ledger and cursor), as must before/after hashes of a separate untouched tenant.
- **RT4**: `writable_clone: {instance, org, connection, grant, runs, allowed, recipients, denied, echoes, open_conflicts, errors}`. Separate clone, destination and connection, explicit scoped grant artifact. Final counters all zero. Nonempty distinct recipient IDs must be a subset of unique permitted IDs. `denied` has three `{scenario, proof, attempts, sent, payload_bytes}` rows in order: `wider`, `unknown`, `retry_changed`. At least one attempt each, at least two on retry, strictly zero sends and payload bytes. Independently verify fresh per-attempt ACLs, atomic revision preconditions and receipts. [Sandbox capabilities](BRIDGE.md) do **not** demonstrate these on a real provider.

## Reading a result

`matched` means structural parity only. Per-route `by_kind` exposes aggregate counts, not private values. Invalid input or incomplete profiles fail closed with a static error. Even a matching unverified submission **always** has `live_verified: false` and `release: false`. The hash pin provides integrity relative to supplied bytes, not provenance. Only a separate authorized review of actual runs, independent raw evidence, access and restoration can establish live acceptance.
