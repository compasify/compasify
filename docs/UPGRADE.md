# Upgrade: Self-hosted Docker Compose

Take a backup first; see [self-hosting.md](self-hosting.md#backup-and-restore).

1. **Secrets are required.** Compose no longer supplies `APP_KEY`, `POSTGRES_PASSWORD` or `REVERB_APP_SECRET`, and outside `local` and `testing` the app refuses to start with the `APP_KEY` and Reverb secret that used to be the defaults. PostgreSQL keeps its password in the data volume, so set `POSTGRES_PASSWORD` to the current one, or change it with `ALTER ROLE` first. If you ran on the default `APP_KEY`, everyone is signed out after the change, and saved SMTP, LDAP, OIDC and integration credentials have to be entered again.
2. **Containers no longer run as root.** Give the existing storage volume to the new user once, after building the image:

   ```bash
   docker compose build app
   docker compose run --rm --no-deps --user root app chown -R compasify:compasify /app/storage
   ```

3. **Ports are published on `127.0.0.1` only.** Put nginx in front, or set `BIND_ADDRESS` if a proxy on another machine connects to them.
4. **Browsers reach Reverb at the address of the page.** Compose ignores `VITE_REVERB_HOST`, `VITE_REVERB_PORT` and `VITE_REVERB_SCHEME`. Forward `/app/` to Reverb as in [the nginx sample](../deploy/nginx.conf.example), or set `REVERB_PUBLIC_HOST`, `REVERB_PUBLIC_PORT` and `REVERB_PUBLIC_SCHEME` before building.
5. **`APP_ENV` is always `production`** in `docker-compose.yml`, and the app containers now receive every variable in `.env`.
6. **SMTP sign-in needs STARTTLS or TLS.** Sending fails if a username is saved with encryption set to None.
7. Public registration keeps its current setting. Only new installations start with it closed.

8. **Two-factor authentication is turned off for everyone once.** Migration `2026_12_27_003000` changes how it is stored and removes the old secrets and recovery codes. Until people set it up again under Profile → Security, their password alone signs them in. Members of organizations that require it are sent there after signing in.

# Upgrade: Development and Deployments

Apply migration `2026_12_13_000013_create_dev_commit_associations` before running the new backend.

1. Stop all writers running the old version, including web replicas that accept SCM/CI webhooks and any workers that ingest or replay them. Pause webhook delivery if possible. Keep the old writers stopped throughout migration and deployment; do not run old and new writers concurrently.
2. Run migrations with the new release. The migration quarantines **every historical SHA** present in stored commit links, CI Run links, pipelines, or deployments. It also quarantines historical CI Run identities and pipeline/deployment rows without a recoverable SHA. Older writers could overwrite issue associations, so a single surviving link does not establish ownership.
3. Start only the new writers, then resume webhook delivery. Quarantined history stays hidden and is **not automatically restored**, including on replay. If evidence is missing, the association remains unavailable. Only new events meeting the current verification rules can appear. A new pending pipeline/deployment can be verified on redelivery with the same repository and SHA once an unambiguous commit link exists.

Do not clear quarantine or backfill associations from the surviving issue key alone. A historical SHA that no longer appears in any stored source cannot be reconstructed by the migration.

SCM CI Runs require an issue key, repository and SHA that match an unambiguous commit association. A new run with repository and SHA but no issue key stays hidden until a delivery supplies matching evidence. Missing or conflicting run identity and contradictory issue evidence can quarantine a run permanently. Previously quarantined rows stay quarantined.

A pipeline or deployment delivery that lacks issue evidence can advance the displayed status only for the same authenticated source, repository, SHA and identifiable attempt (a numbered Jenkins build or a GitHub workflow run with `run_attempt`). Delivery order and timestamps do not establish progress. A status-only update does not replace verified metadata.

GitHub workflow reruns keep the same public run ID. A higher `run_attempt` starts a new lifecycle and remains hidden if it lacks link evidence. Older attempts cannot overwrite its result. Conflicting terminal results for one attempt display as `conflicting` until a new verified attempt; they do not override issue-access rules or clear quarantine.

## Automation: incoming webhook tokens

1. After upgrade, legacy incoming webhook tokens are invalid; requests to their URLs return `404`. Keep old web replicas and workers stopped during cutover so they cannot receive legacy requests or execute legacy jobs.
2. Have the rule's configured actor open the rule and save its trigger configuration or rule tree while keeping the **Incoming webhook** trigger. This issues a current token for the rule. Saving only the name or description does not issue one. The actor must still be active and authorized to manage the rule.
3. Copy the new `/api/v1/automation/webhooks/{token}` URL from the rule builder. Replace the old URL in each sending integration and verify a test delivery returns `202 Accepted`. Treat the entire URL as a secret. Continue sending a JSON object; optional `issue_key` or `issue_id` identifies the target subject to the actor's access. In consumers of the stored trigger payload, read custom fields from the `webhook_data` object. Send those fields at the root of the request body; the server adds the `webhook_data` wrapper.
4. Queued runs from the legacy incoming-webhook trigger fail authorization under the new workers. They are not converted or automatically replayed when the token changes. Review the run audit before resending a still-needed event through the new URL to avoid repeating actions already performed before the upgrade.

### Historical Automation integration logs

Historical Automation deliveries in `integration_delivery_logs` may contain secrets. Review and carefully scrub **`target_url`**, **`payload_excerpt`**, and **`error_message`** together: a credential can appear in a URL path or query, a nested payload field, or text echoed in an error. Scope changes to the affected Automation rows, preserve non-secret audit fields and retention requirements, and restrict access to any backups or exports that still contain the original values. Avoid dumping the raw fields into tickets, notes, or shell logs while reviewing them.

Review and rotate affected credentials at their issuer, revoke exposed values, and update the configured rules and sending integrations. Include older cloned rules: review their saved webhook URLs, headers, and action payloads for copied credentials, even if the original rule has already been updated. Scrubbing a log does not revoke the credential.

## Approvals: one shared record for pages and project items

Migrations `2026_12_22_000003` to `2026_12_22_000005` move page approvals into the shared approval tables. Stop the app, queue and scheduler, take a backup of the database, then start the new release. A count mismatch aborts the migration and leaves the database as it was.

After the upgrade:

- An open page request whose text changed since it was sent asks its reviewers again. A page that was only **renamed** after it was sent cannot be told apart, because renaming did not count as a new version: the answers already given are kept. Ask authors to send such pages again if the new title matters.
- Open requests on whiteboard, database and Smart Link pages have no saved copy of what was sent; any later change marks them as edited.
- Phase gate requests sent before the upgrade do not change their gate when answered. Send the gate for approval again if the answer should open or close it.
- Pages that claimed to be in review without any request return to draft, and their last-updated time is the time of the upgrade.

### Going back to the previous release

Starting the previous image alone is not enough: it cannot read page versions saved for approval, and its project approval list would show page requests. Use one of these two routes, with the app, queue and scheduler stopped:

- Restore the backup taken before the upgrade. Everything written since is lost.
- Back up again, then run the rollback script once: `psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -f scripts/rollback-shared-approvals.sql`. It keeps pages, versions and the old approval records. Page approval requests and answers recorded by the new release are removed, so requests answered or withdrawn there are open again, and pages first sent there return to draft. The next upgrade copies the old records again.
