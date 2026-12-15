# Private app packages (.cpk)

The review inbox is separate from the executable catalog. For the restricted
[Phase 05 Test Cases path](#test-cases-isolated-phase-05-validation), see below.
**Phase 04 only
approves a non-runnable, empty Component review fixture.** There is no DDL,
publish, guest execution, code download, rollback or Install for that
approval. Ordinary Component builds can be packed and signed; otherwise
eligible artifacts stay pending until the versioned WIT/ABI validator and
runtime are present. A future scanner must recheck the package and obtain a
new review, never promote a fixture decision.

For a real Rust project, start with [the developer walkthrough](app-development.md)
and see [the DEV / release boundary](#developer-intake-phase-08) below.

## Produce a reproducible review fixture

Build the developer CLI with `cargo build --locked -p compasify-cli` and
place the resulting binary on PATH. In a fresh working directory:

```sh
mkdir ui
cat > compasify-app.json <<'JSON'
{
  "manifest_version": 1, "id": "acme-notes", "version": "1.0.0",
  "targets": ["wasm"], "capabilities": ["issue:read"],
  "slot": "issue_detail_panel",
  "contract": {"entry": "panel", "input": "read", "output": "notes"}
}
JSON
printf '\000asm\015\000\001\000' > component.wasm
printf 'export {};\n' > ui/panel.js
compasify-cli app keygen ../acme.pem
# Save the public hex value printed by keygen, never the PEM.
PUBLIC_KEY='<64 lowercase hex digits>'
compasify-cli app pack --sign ../acme.pem
compasify-cli app verify dist/acme-notes-1.0.0.cpk --public-key "$PUBLIC_KEY"
```

Set `PUBLIC_KEY` to the 64 lowercase hex digits printed by keygen, and
independently verify the publisher's ownership and authorization before
trusting it. Use a private directory and restrictive ACLs, never distribute
the unencrypted PKCS#8 PEM, and never put secrets inside signed inputs. The
fixed path list excludes arbitrary project files. A marker check catches
some obvious embedded credentials, **not** arbitrary secrets in compiled
code. Review content and manage secrets separately on the host.

For separate signing, in a fresh output directory, run `compasify-cli app
pack` without `--sign`, followed by
`compasify-cli app sign dist/acme-notes-1.0.0.cpk --key ../acme.pem --out signed.cpk`.
Neither command overwrites an existing output. Signature verification proves
content and key possession, not publisher trust or API compatibility.

## CPK1 wire format

Use the SDK as the reference encoder. One deterministic ZIP32, STORED
(method 0), maximum **4 MiB total and 64 files including the signature**.
Lexicographically ordered ASCII names, ordinary Unix 0644 files, version
2.0, 1980-01-01 00:00, no directory records, links, flags, extra fields,
descriptors or comments. The reader re-encodes and compares every byte
including CRCs, offsets, central directory and EOCD. No extraction or
compression is supported. Re-zipping with a desktop archive tool is not
equivalent.

- `compasify-app.json` is the typed SDK v1 manifest serialized by
  `serde_json::to_vec` in declaration order. Developer pack normalizes
  it. The ZIP/extracted signed input must already be canonical.
- `component.wasm` is mandatory. Only the exact eight-byte empty
  Component is eligible for the Phase 04 fixture decision; a header is
  not a general validation result. The Issue Detail Panel slot declares
  exactly one UTF-8 bundle, `ui/panel.js`. It is never loaded by review.
- For Database SDK v1, `migrations/N.json` is an array of declarative
  `Table` snapshots, one per version starting at 1. Its SHA-256 over the
  exact file bytes must match the manifest. Every snapshot is validated;
  the last must equal the manifest tables. No SQL. Prior approved
  migration checksums cannot be rewritten. Unknown capabilities, reserved
  identifiers, ambiguous issue relationships, or unsigned changes block
  review. This is not a retained-data or schema readiness attestation.
- `signature.json` is a detached JSON object with `public_key` and
  `signature`, in order, lowercase hex Ed25519. Sign the compact UTF-8
  serialization of `["compasify:cpk:1", public_key, typed_manifest, inventory]`;
  inventory has sorted `[path, size_bytes, sha256_lower_hex]` tuples for
  **all** files except the signature itself. The digest pinned by a
  reviewer is SHA-256 over the **complete signed archive**.

## System Admin: UI or server CLI

For both SaaS and self-hosted, only a current, unsuspended human System
Admin may import and review. An Org Admin cannot upload a package through
the old plugin or Apps Hub endpoints. Keep server shell access restricted:
`--actor` selects the active local administrator for attribution, not
interactive authentication. The database audit stores source, host, actor,
identity, digest, policy, scanner and outcome.

In **Admin → System Apps**, verify and register the publisher and its
public key, then upload the signed CPK. Compare the complete digest,
uploader, signer, permissions and schema against the prior release.
Explicitly approve the exact fixture or reject it with a short non-secret
reason. A real Component without its validator stays pending. Rescan
rechecks storage and the key; a rescan of an approval requires another
decision. A revoked key cannot be re-registered. Use a new version after
rejection; never replace an existing version. There is no public
Marketplace submission or publication in this MVP.

Equivalent server commands, after applying the normal core migrations on a
backed-up instance (first rehearse restore in an isolated database):

```sh
ACTOR=admin@example.com
compasify app:trust acme --public-key "$PUBLIC_KEY" --verified --actor "$ACTOR"
compasify app:import dist/acme-notes-1.0.0.cpk --actor "$ACTOR"
compasify app:list --actor "$ACTOR"
compasify app:show acme-notes@1.0.0 --actor "$ACTOR"
# Check permissions, signer and schema. Copy the reviewed sha256:... into PIN.
compasify app:approve acme-notes@1.0.0 --digest "$PIN" --actor "$ACTOR"
# Expected nonzero for a review-only fixture, even after approval:
compasify app:deploy acme-notes@1.0.0 --digest "$PIN" --actor "$ACTOR"
```

`app:import` also accepts a directory with exactly the original signed
files (including the canonical manifest and detached signature). No links.
The SDK rebuilds the deterministic CPK and verifies it before admission.
Instead of a direct import, copy signed files to the private inbox
`APP_PACKAGES_DIR` (default `app-packages/` beside the server's .env),
then run `compasify app:sync --actor "$ACTOR"`. Docker Compose mounts
`./app-packages:/app/app-packages:ro`. Use a clean inbox with at most
4096 entries and 256 .cpk files. Sync is non-recursive. Each import is
independent and idempotent for an unchanged eligible digest. Bad files
remain in place and cause nonzero status. There is no auto-approval.
At most 32 pending/scanned drafts can await review at once. The admin page
and `app:list` show 64 entries, with waiting items first. Look up an older
entry directly with `app:show APP@VERSION`.

Other commands all require `--actor`:

- `app:rescan APP@VERSION --digest PIN`,
  `app:reject APP@VERSION --digest PIN --reason REASON`,
  `app:revoke --public-key HEX`. Revoke invalidates pending and approved
  private decisions for that key. A valid signature alone cannot restore them.
  A required Test Cases package that loses approval leaves new organizations
  usable. Bootstrap records a `blocked` rollout and creates no binding. Review
  the replacement release and update the policy before retrying distribution.
  Only Test Cases has an executor for export, purge and schema deletion.
  Older requests for unsupported apps can still be cancelled.
- `app:rollback APP@VERSION --digest PIN` never promotes a review fixture.
  For Test Cases it verifies the target before a separate binding switch.
- `app:withdraw APP`, `app:install-system APP --mode default|required [--auto-enable]`,
  `app:uninstall-system APP --keep-installs|--uninstall-all` operate only
  through the existing catalog policy, never on a private review artifact.

## Storage and verification boundaries

Original packages are system-owned at
`app-releases/<publisher>/<app>/<version>/<sha256>.cpk` on the configured
private local or S3 disk. Never expose this prefix through public buckets,
URLs or the web root. The inbox and intermediate `app-staging/` namespace
are not serving directories. The original handoff file is kept in staging until
the database commits. Successful admin `app:sync` runs a bounded reconciliation
of up to 16 staging entries. Only stale (24h+) temporary records
from that database's UUID namespace with a verified signed payload and known
signer are eligible. An audit intent commits before removal. A failed
completion leaves the intent and can be investigated. **No final object
is deleted by reconciliation.** If a valid stale ticket points to an existing
original without matching package, release or protected retained region,
the object is kept private and reported as `unlinked_original` for operator
review. This is not an inventory scan.
Rejected records are retained for audit. If the first 16 staging entries
include malformed, too-large or otherwise unverifiable objects that block
later work, inspect the storage and reconcile them manually against the
database, approvals and backups. Never serve, overwrite or automatically
purge an unproven object. Keep the bucket/prefix private and exclusive to
the database; a clone or restore must use a different disk or bucket.
All writers share the same PostgreSQL admission lock. Stored content is bounded and rehashed on every read, not
trusted by key alone. Restrict storage writes to the service. A shared
application lock is not S3 Object Lock. Enforce backend immutability and a
private bucket policy independently. Do not replace or delete retained
versions, keys or audit records.

For multiple nodes set `APP_PACKAGE_NODES` to the number of nodes and use
the same S3 storage, or set `APP_PACKAGE_SHARED_VOLUME=true` **only**
when storage is actually shared. Inject both settings into every server
and worker process (add them explicitly to Compose's shared environment;
the default Compose file does not forward them). All nodes must see the
same disk. Boot checks read **ready package releases only**, so an
empty or review-only catalog does not prove S3 readiness. A node-local compiled
cache belongs to the runtime, not this review store. Stop intake if storage
integrity or credentials are in doubt; preserve the originals and audit.

## Test Cases: isolated Phase 05 validation

This is **not a production execution path**. The default build has no engine.
The host accepts real Components only with `--features wasm-apps`, debug
assertions, and `APP_ENV=local` or `testing`. Actual execution also requires
`COMPASIFY_WASM_ENABLED=true` in this isolated profile. Leave it false by
default. A release build or production environment stays blocked. Do not
change that gate on the basis of a passing fixture.

### Build, package and verify

Use a disposable checkout, private backing storage and a fresh PostgreSQL
test cluster. Build the normal Rust guest, not the SDK probe, from the
workspace root (Rust 1.99.1 with its matching `wasm32-wasip2` target).
In the example below `SIGNING_PEM` is an absolute, private path outside the
checkout and `PUBLIC_KEY` was verified independently. Use test keys on an
isolated instance; do not impersonate the official publisher elsewhere.

```sh
cargo build --locked --target-dir target-tests -p test-cases --target wasm32-wasip2 --release
export COMPASIFY_TEST_COMPONENT="$PWD/target-tests/wasm32-wasip2/release/test_cases.wasm"
out="$(mktemp -d)"
mkdir "$out/ui" "$out/migrations"
cp "$COMPASIFY_TEST_COMPONENT" "$out/component.wasm"
cp crates/test-cases/ui/dist/panel.js "$out/ui/"
cp crates/test-cases/migrations/1.json "$out/migrations/"
cp crates/test-cases/compasify-app.json "$out/"
(cd "$out" && compasify-cli app pack --sign "$SIGNING_PEM")
compasify-cli app verify "$out/dist/test-cases-1.0.0.cpk" --public-key "$PUBLIC_KEY"
```

For v2 repeat in another fresh directory. Use
`compasify-app-v2.json` **as** `compasify-app.json`, both numbered migration
files, and the same panel and Component. Verify `test-cases-2.0.0.cpk`.
The reviewed manifest profile is specific to `compasify/test-cases`.
For Test Cases the only accepted Component import is `compasify:app/database@1.0.0`;
the exported panel must implement `compasify:app/panel@1.0.0.run`.
The target triple does not confer WASI access. Neither the guest nor the
browser panel receives DB credentials, arbitrary SQL, or direct host I/O.

### Provisioning and lifecycle

1. Rehearse backup/restore against an isolated copy, including the catalog,
   package store, retained data and migration history. Apply core migrations.
   Use a dedicated non-superuser host login that can create schemas in
   **this** database, not roles, and has no unrelated memberships. A DBA
   runs `psql -X -v app_host=actual_host_role -f scripts/provision-test-cases.sql`
   once on this database. It creates fresh NOLOGIN owner, reader and writer
   roles bound to the database store UUID, publisher and app. Pre-existing
   names stop provisioning. Keep the login and store unique to this instance;
   never direct tests or clones at a production bucket or role set.
2. As System Admin verify the publisher first; use the earlier import,
   show, rescan and approval flow with `test-cases@1.0.0` and its precise
   signed archive digest. Old scans require rescan and a fresh decision.
   Inspect **both** the guest and the entire JS panel before approval.
   Only scanner `cpk1-component-v2` and a trusted current key qualify. An
   approval still does not distribute, install, or enable anything.
3. Before each schema change, pause writers, capture the backup, restore
   into a fresh isolated instance and compare independent canonical logical
   inventories (schema, scoped IDs, data, checksums and retained regions).
   Stop on any difference. The DBA records the full approved archive SHA-256
   and the two **measured** inventory SHA-256 values, all as lowercase hex
   without prefixes. The record expires after 30 minutes. It is operator
   evidence, not proof that the server itself performed a backup. Do not
   substitute test markers or copies of an unverified hash.

   ```sql
   INSERT INTO app_wasm_restore_checks(digest,backup_sha256,restored_sha256)
   VALUES (:'archive_hex', :'backup_inventory_hex', :'restore_inventory_hex')
   ON CONFLICT (digest) DO UPDATE SET
       checked_at=clock_timestamp(), checked_by=current_user,
       backup_sha256=EXCLUDED.backup_sha256, restored_sha256=EXCLUDED.restored_sha256;
   ```

4. Run `compasify app:deploy test-cases@1.0.0 --digest "$PIN" --actor "$ACTOR"`
   or use **Deploy**. The host rechecks identity, artifact and app locks.
   Approved host templates create v1 or add v2's nullable `environment`
   column, never execute guest DDL. It checks actual columns, scoped keys,
   indexes, roles and migration checksums; the v2 trial compares both tables
   before and after the change. Inspect the package audit on failure.
5. Distribute the ready release from System Apps. The Org Admin installs
   it disabled, approves the four issue/database grants and then enables it.
   A scope override takes priority unless an organization policy is required.
   Use System Apps to switch an individual installation to v2 or back.
   `app:rollback` only verifies an already deployed compatible release as a
   rollback target. It does **not** change every binding or downgrade DDL.
6. Uninstall retains data. Restore relinks the same region to a new disabled
   installation. The original requester must separately confirm an export
   or purge. Only an authorized Org Admin with current issue access may
   export (private JSON) or purge (requires update access too). If state
   changed, cancel the stale request and submit a new one. If an issue is
   deleted, moved or no longer verifiable, stop: restore its original scope
   and access under the approved recovery procedure, or retain the region for
   investigation. Never skip authorization to get an export or purge.
   Writes enforce a maximum of 5,000 total rows and 1,000 issues per region
   plus a 7 MiB JSON budget per table. Purge removes child rows first and
   reconciles other regions. Only after withdrawal and clearing bindings,
   data, work and outstanding requests can a System Admin request and
   separately execute a schema drop. History stays; a dropped identity
   cannot be silently reused. Do this last, in a disposable instance only.

### Panel and execution boundaries

Set `APP_URL` and `COMPASIFY_WASM_PANEL_ORIGIN` to distinct, canonical
HTTPS hosts (no trailing slash/path). Use an isolated cookie-free domain
for the panel, not a host that shares parent-domain cookies. Configure
the reverse proxy to preserve the canonical origin, expose **only**
`GET /apps/test-cases/{frame,script}/<archive-hex>` on the panel host and
never route application, static, session or redirect endpoints there.
Do not send authentication headers, set cookies, relax CSP, or override the
panel's frame-ancestors with a blanket same-origin header. The app host
serves the authenticated session and invoke routes. Keep the panel nonce
private; never log request bodies. Verify exact origin, source window,
nonce, session expiry (5 min), actor, issue, generation and digest on the
real browser paths. Recheck after refresh, navigation, disable and switch.

Wasmtime 48.0.11 accepts at most 512 KiB per Component. Limits include
one compiler, four workers, a 3 s compiler watchdog, a 2 s execution budget,
8 million fuel, 10 ms epoch ticks, one 16 MiB memory, eight instances,
four tables of up to 4,096 entries, 24 DB calls (500 ms per reply) and
20 cases/64 KiB per panel result. Every call has a new Store. Cache
`storage/app/app-cache/<component-sha256>/wasmtime-48.0.11-v1/` is private
node-local scratch: up to eight digest slots, 8 MiB per image, three hot
entries. Only the current process can authenticate its own native images.
A cold node rebuilds from original signed bytes. Never distribute cache
files with packages. A compiler overrun closes further admissions until
investigation and restart; the watchdog **cannot forcibly stop native
compilation**. Preserve original packages and DB history, keep production
execution disabled and remeasure on deployment-class hardware before any
release decision.

For the exact runtime, SDK example, PostgreSQL and browser checks see the
[Phase 05 verification record](../plans/261214-0336-m13-app-platform-and-opt-in-sync/reports/phase-05-wasm-runtime.md).

## HTTP status example (Phase 06, quarantined)

**This revision cannot send an application HTTP request.** `http:outbound`
is unsupported at approval. An isolated test key bound to the `compasify` publisher ID may sign
an `http-probe` package. That fixture can enter the private review inbox, show its destination and secret
**name**, and be rejected or rescanned. It stays `pending / http_unsupported`.
No approval, distribution, installation, secret configuration or invocation
is available for this profile. There is no environment-only override.
Existing non-network packages keep their separate admission path.

### Authoring and isolated verification

The supplied [manifest](../crates/test-cases/examples/http-probe/compasify-app.json)
requests one origin from an installation field. Declare the permission,
field and secret reference together; never put values or user tokens in a
manifest, package, command line, log or source tree. Its relevant fields are:

```json
{
  "capabilities": ["http:outbound"],
  "config": [{"key":"endpoint","kind":"https_origin","required":true}],
  "secrets": [{"key":"token","required":true}],
  "outbound": [{"destination":{"config":{"key":"endpoint"}},"secret_ref":"token"}]
}
```

The manifest format also supports a fixed
`{"https":{"host":"api.example.org","port":443}}` **instead of** the config
selector. This describes an exact host and port; it does not authorize a
different profile. Use a canonical HTTPS origin such as
`https://api.example.org` or `https://api.example.org:8443` (lowercase DNS
name, no default port, wildcard, literal IP, slash, path, query or credentials).
A secret reference belongs to one declared destination.

Build the example with the existing toolchain and matching
`wasm32-wasip2` target. In a new private staging directory put just that
manifest as `compasify-app.json` and
`target-tests/wasm32-wasip2/release/examples/http_probe.wasm` as
`component.wasm`. Follow the signing and verification steps above for
`dist/http-probe-1.0.0.cpk` with an isolated key outside the directory.
Do not trust a test publisher on a shared instance.

```sh
cargo build --locked --target-dir target-tests -p test-cases --example http_probe --features sdk-examples --target wasm32-wasip2 --release
```

The guest uses the versioned SDK interface
`compasify:app/outbound@1.0.0` from
[egress.wit](../crates/app-runtime-wasm/wit/egress.wit). Direct socket
libraries and WASI networking do not work. This is a separate Component
world from the Database SDK: there is no database handle or transaction in
this world and no outbound import on the panel. The example has a single
read-only operation, destination index 0, `GET /status`, no body. The guest
can name `token` but cannot provide headers, a raw URL or a credential.
Only the authenticated status code returns to it. This is **not** a general
Jira/Trello data connector, nor an enabled write API.

### Host contract for later, separately accepted builds

These are constraints for operators reviewing the implementation, not a
procedure for enabling this build. The Phase 05 compiler and production
gates still apply. A subsequent release must separately verify the exact
reviewed Component digest, tenant isolation, DNS, TLS and the credentialed
request path before supporting this permission.

* The host verifies the package, publisher, review scanner
  `cpk1-http-v1`, release and granted installation on the current scope.
  The Org Admin would configure the HTTPS origin in Managed Apps. New
  installations remain disabled. Changing the origin clears the previous
  credential and trust exception. Enter the integration-specific bearer in
  the write-only secret field, not the origin field. It is encrypted against
  organization, scope, app, installation, name and exact HTTPS origin.
  Omit a key to retain it at an unchanged origin; clear it explicitly to
  remove. Never supply a Compasify token.
* Private network access defaults off. Only the authenticated System Admin
  control at `POST /admin/system-apps` can set `change.action=http_policy`
  for the current product revision and an exact disabled installation and
  generation with no saved token. Its additional fields are `origin`,
  `private_ranges` (at most 32 canonical private CIDRs), and
  `custom_ca_pem` (optional certificate-only bundle, at most 64 KiB).
  This is a server control, not an extra UI button. The origin must match
  the tenant selection. Any change advances generation; the tenant then
  needs to configure its own credential. HTTPS verification is mandatory.
* The host validates all DNS answers under `SsrfPolicy`, pins one approved
  address for a single request and rechecks authorization and configuration
  before dispatch and delivery. No redirects (even to another declared
  origin), automatic retries, proxy inheritance, cookies, user headers or
  compressed responses. The sender's 1,200 ms deadline covers resolution,
  recheck and transport; the host call has a 1,500 ms outer budget and
  the guest has a 2 s execution budget. At most four calls per invocation,
  16 KiB request / 64 KiB response limits in the generic boundary; the
  example itself only permits an empty GET. The shared budget is 60 calls
  per organization and app in a rolling minute, across installations, in
  addition to the ordinary app runtime limits.
* The host stores a run ID, ordinal, destination index, origin hash,
  method, disposition, measured byte counts, status and elapsed time where
  available. No body, raw error, token, header or caller-supplied URL is
  recorded. Check `app_http_audit`: a quota refusal is `limited`, with
  zero bytes and `budgeted=false`. Do not count it as a successful send.
  A future mutating profile would require a separate review. The ledger
  reserves a non-replayable operation and records uncertainty before a
  mutating send; no in-place retry or automatic reconciliation is enabled.

See [verification and remaining manual checks](../plans/261214-0336-m13-app-platform-and-opt-in-sync/reports/phase-06-wasm-http-egress.md).

## One source, two runtimes (Phase 07)

**Isolated validation only.** Test Cases is the admitted service profile.
Neither native execution nor Wasm execution is available in a production
build. The Phase 06 HTTP gate stays closed. Building a crate is **not** an
approval. Native code runs in the server process, without a sandbox. Audit
every source, SDK, dependency, toolchain, workspace configuration and UI
bundle before building. The SDK-only dependency check is not a guarantee
against arbitrary Rust behavior. Never build tenant uploads or checkouts
from untrusted publishers. Tenants may not add native code.

### Compile and package the same folder

The [example](../crates/test-cases/) has one `src/lib.rs` and
`export_app!`: native registration or a `wasm32-wasip2` Component.
It declares `compasify-app-sdk = "=0.1.0"` (feature `testing` for dev only).
The workspace patch resolves it locally; publishing both SDKs or validating
a standalone registry installation is still a release task. Use the
workspace lockfile and Rust 1.99.1 with the matching WASI target. For a
trusted clone, run the following from the repository root with dependencies
already cached. Use the project's resource guard for each Cargo build.

```sh
node scripts/native-apps-sync.mjs --check
export CARGO_TARGET_DIR="$PWD/target-tests"
cargo build --locked --offline -p compasify-cli --features wasm-tests
cli="$CARGO_TARGET_DIR/debug/compasify-cli"
(cd crates/test-cases && "$cli" app test --wasm)
(cd crates/test-cases && "$cli" app pack --sign "$SIGNING_PEM")
"$cli" app verify crates/test-cases/dist/test-cases-1.0.0.cpk --public-key "$PUBLIC_KEY"
```

Use the disposable key precautions above. `app pack` builds only that
project's library, offline and locked. Its `ui/dist/panel.js` is the native
panel and becomes `ui/panel.js` inside CPK1. A native-only manifest cannot be
packed. The CLI parity runner selects a deterministic fixture by the
`run` / `test-cases-command-v1` / `test-cases-result-v1` ABI, not by publisher
or app ID. Unknown contracts fail rather than skipping tests. Passing this
suite confers no runtime support, ownership or release authority. Keep
`storage/app/app-cache/` out of source control and container contexts in
standalone app repositories. Native compilation caches are machine-local.

On adding or removing a trusted app, run `node scripts/native-apps-sync.mjs`
and reconcile local workspace edges with `cargo tree --offline -p native-apps`;
inspect the lockfile before the next locked build. `npm run dev:refresh`
regenerates and rebuilds before signaling the local sessions. Default
`NATIVE_APPS=all` links native-capable apps; `native-only` omits dual apps
from the binary but keeps their workspace membership for packaging. Do
not edit generated registrations. The source digest covers framed paths
and bytes of Cargo.toml, the main manifest, src, migrations and ui/dist,
not an attestation of the compiler, SDK, dependencies or binary. The
reserved Test Cases source also has reviewed pins in the generator and
host. Do not simply update pins following a mismatch.

### Approval and rollback

1. Start with the isolated database, backup, role provisioning and
   separate HTTPS panel origin described above. Apply the core migrations
   first. Use a debug build in `APP_ENV=local` or `testing` and explicitly
   set `COMPASIFY_NATIVE_ENABLED=true` only for native validation. To switch
   between adapters use `--features wasm-apps` and `COMPASIFY_WASM_ENABLED=true`
   too. Distribution, binding, grants and enablement are separate.
2. Startup records inventory only. In System Apps, check the source digest
   and permissions before approving a self-build. The Test Cases namespace
   is reserved, but a locally compiled copy is **not** a verified publisher
   build. Other native profiles can be inventoried, not activated. An
   approval creates an `approved`, not `ready`, deployment.
3. For new DDL, repeat the measured backup and independent trial restore in
   [provisioning](#provisioning-and-lifecycle), substituting
   `app_native_restore_checks` and the approved **source** digest for the
   package table and archive digest. Use fresh evidence within 30 minutes;
   never use synthetic markers. A normal successful `compasify migrate`
   on the default connection then checks the approval, admin, binary,
   NOLOGIN roles and physical schema. No guest SQL, startup DDL, alternate
   database, `migrate:fresh` or implicit installation. If this stage fails,
   core migrations may already be applied. Resolve the failure and repeat
   the normal command.
4. Distribute the ready version, install disabled and explicitly grant and
   enable. For a signed package, go through the ordinary trusted signer,
   import, scan, approval and deployment flow independently. Switch the
   installation between compatible ready releases, not by reinstalling.
   Its region and installation ID remain stable; refresh the panel because
   generation, digest and nonce change. Missing source after a rebuild
   blocks execution and new policy installations. Restore the exact
   reviewed binary or switch to a compatible approved package. Never
   delete the retained region; the authorized export flow is independent
   of having a running guest.

### Image distribution

Only a protected release job on reviewed code may use the official private
key. Select `NATIVE_APPS=native-only`; supply the BuildKit signer stage
with the PKCS#8 Ed25519 key and a separately verified lowercase hex public
pin as secrets `compasify-publisher-key` and `compasify-publisher-public`.
Use `--no-cache-filter signer` on signing runs, in particular on rotation.
The offline signer verifies each result; only bundles enter
`/app/bundled-apps/`. CI parity checks use a disposable key, **not** an
official identity. The image itself grants no trust. The host only records
valid packages whose key the operator has already verified and trusted
for `compasify`. After changing trust, restart for discovery. The inventory
is not activation: import the actual signed file, check its digest, and
complete normal review. Revoked signers do not qualify. Do not treat a
self-build or an environment variable as verified native CI provenance.

See [measured results and outstanding checks](../plans/261214-0336-m13-app-platform-and-opt-in-sync/reports/phase-07-dual-runtime-apps.md).

## Developer intake (Phase 08)

`compasify-cli app new` embeds a starter with a pinned SDK, one typed
command, optional schema and optional iframe asset. Before SDK publication
use a trusted checkout via `COMPASIFY_APP_SDK_PATH`. Build the CLI with
`--features wasm-tests` for the starter parity test and source signing.
The default output of `app pack` is **unsigned**, not a release.

- **Local DEV:** debug builds in local/testing only. A System Admin may
  opt in under System Settings (default off). For Component preview the
  host must also have `wasm-apps` and `COMPASIFY_WASM_ENABLED=true`.
  `app dev --server ORIGIN --organization ID` sends the unsigned canonical
  CPK and separate dev revision to `POST /api/v1/system/apps/dev`. Only
  the fixed starter contract and optional entries profile are supported.
  One active organization owner/admin explicitly installs for testing.
  No real issues, database callbacks, HTTP or release rights are exposed.
  A DEV preview with UI additionally requires the isolated HTTPS origin
  described above. Only in that test setup, route
  `GET /apps/development/frame/<one-time-token>` on the asset origin;
  suppress URL logs, cookies and authentication there. No production
  proxy should enable that route.
- **Data:** scratch schemas are scoped to instance, app and organization;
  linked self-build examples have a separate native scratch area prepared
  on a successful local `compasify migrate` with DEV enabled. They cannot
  replace, authorize or reset a release schema. A DEV reset affects only
  the selected unsigned example, once. Disable the switch to revoke all
  DEV installations and preview tickets. Re-enabling requires a fresh
  upload and installation. [Archive limits and explicit cleanup](app-development.md#4-xem-trước-trên-instance-thử)
  do not authorize dropping retained data.
- **Signed intake:** `app publish --server ORIGIN --file dist/signed.cpk`
  sends only a verified signed CPK to `POST /api/v1/system/apps/publish`.
  The server checks the trusted publisher, immutable version, digest and
  ordinary review policy. The CLI validates the receipt before printing
  the inbox link. This is not approval, deployment or promotion. Unknown
  execution profiles remain unavailable even with a valid signature.

Both command paths require a current System Admin's personal
token explicitly scoped to `system:apps` with no project restriction.
Use a short-lived token via `COMPASIFY_TOKEN` in a private shell; do not include it in command
history, CI output or package inputs. Never share operator tokens with
developers. The token grants intake, not a general system review API.
Use the [walkthrough](app-development.md) for native registration, tests,
signing and sharing. The earlier HTTP and production execution blocks
still apply.

## Acceptance and recovery (Phase 09)

**Development validation only.** Use the
[17 acceptance checks](../plans/261214-0336-m13-app-platform-and-opt-in-sync/reports/phase-09-acceptance-rollout.md)
and [operator checklist](../plans/261214-0336-m13-app-platform-and-opt-in-sync/reports/phase-09-handoff.md).
In particular, a signed Test Cases transition is not evidence that a live
sync connector has been converted. There is no production execution or HTTP
release approval in this procedure.

1. Before changing storage or bindings, quiesce writes and capture one
   recovery point for the database, object store and required operator-held
   encryption keys. Preserve trust/revocation records, audit, scoped IDs,
   ledger, KV and migration checksums. Rehearse on an isolated clone with
   distinct storage, no outbound delivery, disposable credentials, and an
   independently checked inventory. Never let the clone share a live bucket
   or author delivery receipts for another instance.
2. For a release incident, stop new intake and distribution. Disable affected
   scopes; withdrawal alone does not stop existing installations. Revoke
   compromised credentials and signing trust, invalidate old work and
   reconcile any in-flight request by its original receipt. Preserve unknown
   outcomes instead of replaying a write. No automatic rollback to workers
   that ignore current authorization or generation.
3. Compare the last compatible, trusted release and each binding with the
   recovery point. Verify the target with `app:rollback`, then explicitly
   switch one installation in System Apps. Check region, permissions,
   retained rows and history before and after; old frame sessions and jobs
   must be invalid. Do not downgrade DDL, replace a signed file, delete
   a schema or mark a fresh package approved to restore service. If no
   compatible approved target exists, keep execution stopped.
4. Before even a selected-tenant trial, obtain an independent decision
   on the unresolved gates and pre-agreed service thresholds. Compare
   error rate, latency percentiles, quota refusals, queue lag, missing
   receipts and restore time by release and tenant. Stop on any rights,
   duplicate-write, data-loss or recovery failure. Keep incident records
   redacted and never export private panel tokens, keys or headers.

The compact Test Cases and HTTP profile inputs are pinned by byte and
mirrored in the host, not pretty-printed. Run
`node --test scripts/app-profile-bytes.test.mjs` after checkout. A digest
mismatch requires review of both source and shipped profiles, not a blind
hash update. This integrity check cannot attest publisher identity.

## Later public distribution

A future SaaS Portal must authenticate developers and independently verify
publisher identity and delegation. Each submitted signed version requires
its own Marketplace policy, scanner, security, permissions and data-handling
review. Pin each decision to the channel and exact digest, including refusal
and revocation reasons. A new owner, key, signature or channel requires a
new trust and review decision; a private decision never authorizes a public
listing. No public submission path exists here.
