# Phase 6: conditional-write contract (sandbox v1)

**Not a production transport.** The REST client remains GET-only. Neither a version
header, an administrator account, a successful import nor an environment setting
enables a write to Redmine. The only mutation implemented here is an in-memory
transaction against an explicitly registered, synthetic destination. It issues no
HTTP request and makes no assertion about any installed Redmine version.

| Destination | Read evidence | Permitted writes |
| --- | --- | --- |
| Ordinary Redmine REST, any version | Existing inventory/graph capabilities | None |
| Unregistered, expired, inactive, nonconditional, unknown protocol or read denied | No bridge snapshot | None |
| Sandbox protocol 1: existing issue | `can_read`, identity, revision, ACL revision, exact viewers | Replace subject with `can_subject`; set mapped status with `can_status` |
| Sandbox protocol 1: journal | Same issue scope, explicit author and private flag | Append **issue-visible** note with `can_note`, never convert a private note |
| Other field, creation, deletion, note edit, unknown/empty audience | No write proof | None |

## Safety boundary

* The test harness calls `Sandbox::register` for an exact loopback port. The
  operator-approved `Client` must use `http://127.0.0.1:<port>/` with the
  synthetic API key `fixture-key`. The fixed marker
  `compasify-m12-bridge-sandbox-v1` is an explicit opt-in, **not a secret**.
  Registrations expire after 30 minutes or on drop. Enroll the random
  `instance()` and compare it on every use: restart, replacement or absence
  must block pending intents, not recreate the fixture or retry them.
* The application must enforce test environment, mode, pause/drain, scope,
  mappings, local policy, workflow and source revision on every attempt. Keep
  those checks valid through the synchronous mutation. Before calling `send`,
  prove **every** recipient in the fresh snapshot can view the original
  content. Never infer public or private-note rights from issue access. Block
  unknown, unmapped or broader audiences even for a manual decision.
* `read(issue, op)` binds evidence for 15 seconds to the registration, operation,
  issue, live fields, actor, permissions, viewers, ACL revision and row epoch.
  Empty operation IDs allow inspection only. The destination compares the
  complete evidence under the same lock as the mutation and receipt. Even an
  edit reverted without advancing the public revision invalidates an older read.
  Use the field clock, not an unrelated journal or issue update, for LWW.
* Keep a durable local intent containing the unique operation, typed SHA-256
  checksum and prior revisions. On ambiguity read that operation again. Verify
  its receipt against the intent (including issue, revision and checksum), not
  just matching text. Duplicate sends never apply. A failed read is not proof
  of absence. Only a proven no-write with unchanged fences permits a fresh,
  fully authorized attempt. Never include payloads, credentials, ACLs or
  unfiltered upstream errors in logs or conflict notices.

`cargo test -p sync-redmine --lib bridge::tests` exercises the in-process
contract, including permission races, timeouts on either side of commit,
receipt isolation, replacement and concurrent writers. A real destination
would require independently evidenced atomic authorization, conditional
mutation and durable receipts; this fixture does not establish rollout readiness.
