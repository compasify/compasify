# Self-Hosting with Docker Compose

One server on your network running the Compose stack, with nginx on the same machine providing HTTPS.

You need Docker with Compose 2.24 or newer, nginx, a DNS name such as `compasify.example.lan`, and a certificate for it from your internal CA.

## Install

1. Create a file named `.env` in the repository directory, readable only by you, with these four lines. Do not start from `.env.example`, which is for development.

   ```ini
   APP_KEY=base64:<output of: openssl rand -base64 32>
   POSTGRES_PASSWORD=<output of: openssl rand -hex 32>
   REVERB_APP_SECRET=<output of: openssl rand -hex 32>
   APP_URL=https://compasify.example.lan
   ```

   Save `APP_KEY` in your password manager now. `APP_URL` must be the address people type: requests for unrelated hosts are refused.

2. Build and start:

   ```bash
   docker compose up -d --build --wait
   ```

3. Copy [`deploy/nginx.conf.example`](../deploy/nginx.conf.example) to `/etc/nginx/conf.d/compasify.conf`, set the host name and certificate paths, then run `nginx -t` and reload nginx.

4. Open the site at once and complete the setup page. The first person to reach it becomes the system administrator.

5. In **System Settings**, open the mail section, enter your SMTP server and send a test email. Paste your CA certificate if the server uses an internal one. Signing in to SMTP requires STARTTLS or TLS.

6. Connect LDAP or OIDC under **Admin → Integrations**. Accounts are created at first sign-in when automatic provisioning is on.

Public registration is off. An invitation does not create an account: someone without LDAP or OIDC needs registration opened in **System Settings → Registration & Maintenance**, where you can limit it to your email domain.

## Settings

Any variable in `.env` reaches the app containers, except the database, Redis and Reverb addresses, which Compose sets. Run `docker compose up -d` after a change. Put a value containing `$` in single quotes.

| Variable | Default | Use |
| --- | --- | --- |
| `BIND_ADDRESS` | `127.0.0.1` | Address that ports 8000 and 8080 are published on. Change it only when the proxy runs on another machine, and firewall the ports. |
| `APP_PORT`, `REVERB_EXTERNAL_PORT` | `8000`, `8080` | Published ports. |
| `TRUSTED_PROXIES` | The Compose network gateway | Addresses or networks allowed to report the client address, separated by commas. Set it to the address of a proxy on another machine. Never list your users' network. |
| `MAIL_MAILER` | `log` | Used while the mail section of System Settings is left on the environment default: `log`, `resend` or `smtp`. `smtp` reads `MAIL_HOST`, `MAIL_PORT`, `MAIL_ENCRYPTION` (`starttls`, `tls` or `none`), `MAIL_USERNAME` and `MAIL_PASSWORD`. |
| `MAIL_ALLOWED_RECIPIENTS` | Empty | The only addresses that receive real email, separated by commas; mail to anyone else is written to the log. Leave it empty in production to email everyone. With `APP_ENV=local`, empty means nobody. |
| `OPTIONAL_MODULES` | Empty | Modules beyond issues, documents and timesheets, separated by commas: `crm`, `discovery`, `financials`, `goals`, `governance`, `health`, `resources`, `service-desk`. Modules not listed are hidden and their pages answer "not found"; their data is kept. |
| `COMPASIFY_MCP_HTTP_ENABLED` | `true` | Lets people connect their AI assistant at `/mcp` with a personal key from their profile. It answers only over HTTPS. Set it to `false` to close it. |
| `DOCKER_SUBNET`, `DOCKER_GATEWAY` | `172.30.250.0/24`, `172.30.250.1` | Change both if the range is in use on your network. |
| `REVERB_PUBLIC_HOST`, `REVERB_PUBLIC_PORT`, `REVERB_PUBLIC_SCHEME` | The address of the page | Set before building if browsers reach Reverb elsewhere, for example `REVERB_PUBLIC_PORT=8080` to try the stack without nginx. |
| `REVERB_APP_KEY` | `compasify-key` | Public identifier, not a secret. Rebuild the image after changing it. |

## Running more than one web server

The web and worker processes can run on several machines, for example in Kubernetes, when they share everything that must outlive a process:

- **Files:** choose S3 in **System Settings**, or set `FILESYSTEM_DISK=s3` with the `AWS_*` variables. A choice saved in System Settings wins over the environment, and fields left empty there use it. Files saved before the change are not moved: keep `/app/storage` mounted on every web and worker process until none are left there. Without S3, that directory has to be a volume all of them can write to.
- **Sessions, cache and queue:** set `SESSION_DRIVER`, `CACHE_STORE` and `QUEUE_CONNECTION` to `redis`, as Compose does. The scheduler's locks use the cache. If `CACHE_STORE` is not set, they stay in one process and tasks can run twice.
- **App packages:** set `APP_PACKAGE_NODES` to the number of processes. With a shared volume instead of S3, also set `APP_PACKAGE_SHARED_VOLUME=true`.
- **Migrations:** run `compasify migrate --force` once for each release, before the new version starts. It takes no lock, so do not run it from every web process.
- **Reverb:** run exactly one. It keeps its connections in memory; browsers reconnect after it restarts.

## Backup and restore

```bash
sh deploy/backup.sh /srv/backups/compasify
sh deploy/restore.sh /srv/backups/compasify/compasify-20261224-020000 --yes
```

Each backup holds the database, its roles, uploaded files and checksums. Run it nightly from cron, copy the result to another machine, and delete old ones yourself. If uploads go to S3, back up the bucket separately.

The backup does not contain `.env`. Without the original `APP_KEY`, saved SMTP, LDAP, OIDC and integration credentials cannot be read.

Restoring replaces all current data and signs everyone out. Use the version of the app that made the backup, or a newer one. Practise it on a spare machine before you depend on it.

## Update

Take a backup, read [UPGRADE.md](UPGRADE.md), then:

```bash
git pull
docker compose up -d --build --wait
```

Migrations run when the app starts.
