# Private app packages (.cpk)

The review inbox is separate from the executable catalog. **Phase 04 only
approves a non-runnable, empty Component review fixture.** There is no DDL,
publish, guest execution, code download, rollback or Install for that
approval. Ordinary Component builds can be packed and signed; otherwise
eligible artifacts stay pending until the versioned WIT/ABI validator and
runtime are present. A future scanner must recheck the package and obtain a
new review, never promote a fixture decision.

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
- `app:rollback APP@VERSION --digest PIN` is blocked like deploy until
  a verified executable target and retained-region compatibility exist.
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

## Later public distribution

A future SaaS Portal must authenticate developers and independently verify
publisher identity and delegation. Each submitted signed version requires
its own Marketplace policy, scanner, security, permissions and data-handling
review. Pin each decision to the channel and exact digest, including refusal
and revocation reasons. A new owner, key, signature or channel requires a
new trust and review decision; a private decision never authorizes a public
listing. No public submission path exists here.
