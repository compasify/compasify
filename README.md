<p align="center">
  <img src="public/brand/compasify-logo.svg" width="296" alt="Compasify Logo">
</p>

<p align="center">
  <strong>Compasify</strong> — Multi-tenant issue tracking, Agile boards, native documentation, and enterprise workflow automation.
</p>

---

## Overview

Compasify is a full-stack project management platform built with **Laravel for Rust**, **Inertia.js**, **React**, **TypeScript**, and **Tailwind CSS**. It supports both SaaS and self-hosted deployments from a single codebase, featuring:

- **Organizations, Projects & Permissions**: Multi-tenant workspaces, role-based permission schemes, groups, and fine-grained project access.
- **Issues, Agile Boards & Reports**: Scrum/Kanban boards, backlogs, sprints, releases, burndown/velocity/CFD/control charts, and JQL search.
- **Native Documentation**: Rich TipTap editor with issue/page embeds, inline comments, version history, and PDF/Markdown export.
- **Automation & Integrations**: Visual workflow automation builder, REST API v1 (OpenAPI), webhooks, GitLab, Confluence, LDAP/AD, OIDC SSO, ChatOps, and inbound email ingestion.

See [docs/BRAND_GUIDELINES.md](docs/BRAND_GUIDELINES.md) for the Compasify brand identity, logo system, and color palette, and [docs/ROADMAP.md](docs/ROADMAP.md) for the implementation roadmap.

## Apps and opt-in sync (M13 preview)

The twelve [sync connectors](docs/connector-catalog.md) ship without
automatic installations or grants. In **Apps & Integrations → Sync**,
install disabled, configure and verify the source and destination, then
explicitly grant and enable each connector in its intended scope. An
installation does not prove provider readiness.

For local testing see the [developer walkthrough](docs/app-development.md)
and [System Admin package guide](docs/app-packages.md). A signed file,
successful upload or review is not deployment. Unsigned DEV builds are
off by default and isolated from releases. Production execution of the
new Test Cases runtimes and outbound app HTTP remain blocked. See the
[acceptance decision](plans/261214-0336-m13-app-platform-and-opt-in-sync/reports/phase-09-acceptance-rollout.md)
and [rehearsal checklist](plans/261214-0336-m13-app-platform-and-opt-in-sync/reports/phase-09-handoff.md)
before considering any rollout. The general server instructions below
do not enable the preview.

## Running Compasify

Choose the setup that best fits your machine:

| Mode | Services in Docker | App & Vite | Best for |
| --- | --- | --- | --- |
| **1. Hybrid Dev (Recommended)** | PostgreSQL + Redis (`docker-compose.services.yml`) | Native on host (`npm run dev`) | Fastest builds/HMR and lowest WSL2/Docker RAM usage (~300–500 MB) |
| **2. Full Docker Dev** | PostgreSQL + Redis + Rust + Vite (`docker-compose.dev.yml`) | Inside Docker (`npm run docker:dev`) | Zero local Rust/Node toolchain setup |
| **3. Production / Self-Hosted** | Full release stack (`docker-compose.yml`) | Built release image | Staging, self-hosted deployments, production |

### Option 1: Hybrid Development (Docker Postgres + Redis, Local App)

Requires Rust (`rustup`, stable toolchain) and Node.js (`>= 22.18`) installed locally, plus Docker Desktop for PostgreSQL and Redis.

1. Start PostgreSQL and Redis in Docker:

```bash
npm run docker:services
```

*(Override host ports with `POSTGRES_PORT` / `REDIS_PORT` if `5432` or `6379` are already in use.)*

2. Copy `.env.example` to `.env` (if not already present) and point it at the Docker services:

```env
DATABASE_URL=postgres://compasify:compasify_secret@127.0.0.1:5432/compasify
REDIS_URL=redis://127.0.0.1:6379
CACHE_STORE=redis
SESSION_DRIVER=redis
QUEUE_CONNECTION=redis
```

*(To enable real-time WebSockets locally, also set `BROADCAST_CONNECTION=reverb`, `REVERB_APP_ID=compasify-app`, `REVERB_APP_KEY=compasify-key`, `REVERB_APP_SECRET=compasify-secret` and use `npm run dev:full` below.)*

3. Install dependencies, run database migrations, and start the dev servers:

```bash
npm install
cargo run -- migrate --force
npm run dev
```

- Use `npm run dev` for `server` + `queue` + `vite`, or `npm run dev:full` to also run `reverb` and `scheduler`.
- Both commands run the backend from a copy of the last binary in `target/debug`, building it once if missing. Open <http://localhost:8000>.
- Rust and `.env` edits do not trigger automatic restarts. To apply them, run `npm run dev:refresh` in a second terminal. It rebuilds the backend and restarts only the backend processes after a successful build. If the build fails, the previous version keeps running. Vite stays up throughout.
- When adding or updating database migrations, run `npm run dev:migrate` (pass extra flags after `--`, e.g. `npm run dev:migrate -- --seed`). It rebuilds the backend, runs `migrate` with the built binary, and notifies running local backend sessions to restart once migrations succeed.
- Stop background Docker services with `npm run docker:services:stop` (or remove containers with `npm run docker:services:down`).

### Option 2: Full Docker Development

Runs PostgreSQL, Redis, Rust (`server`, `queue`, `reverb`, `scheduler`), and Vite inside Docker with no local Rust toolchain required:

```bash
npm run docker:dev
```

Alternatively, run `docker compose -f docker-compose.dev.yml up --build` directly. The app is available at <http://localhost:8000>. Stop it with `Ctrl+C` or `npm run docker:stop`.

If a new migration is added while the stack is already running, apply it explicitly:

```bash
docker compose -f docker-compose.dev.yml exec app cargo run -- migrate --force
```

> **Windows / WSL2 RAM tip:** `docker-compose.dev.yml` uses `lld` and defaults `CARGO_BUILD_JOBS=2` + `CARGO_PROFILE_DEV_DEBUG=0` to keep `rustc` memory low. To prevent `VmmemWSL` from holding Linux page cache indefinitely, add `%USERPROFILE%\.wslconfig` with `memory=6GB` and `autoMemoryReclaim=gradual`, then run `wsl --shutdown`.

### Option 3: Production / Self-Hosted Docker

Set `APP_KEY`, `POSTGRES_PASSWORD`, `REVERB_APP_SECRET` and `APP_URL` in `.env`, then build and run the full release stack (app, worker, reverb, scheduler, PostgreSQL, Redis):

```bash
docker compose up -d --build
```

Compose refuses to start while a secret is missing, and publishes its ports on `127.0.0.1` only. See [docs/self-hosting.md](docs/self-hosting.md) for the full installation behind nginx with HTTPS, and for backup and restore. Read [docs/UPGRADE.md](docs/UPGRADE.md) before updating an existing installation.

For strict MSPDI XML validation in Project → Timeline → Schedule exchange, set `PLANNING_MSPDI_XSD` in the app process environment to the absolute path of a trusted, standalone Microsoft Project SDK XSD. In Docker, mount the schema read-only and use its path inside the container. Restart the app after changing the schema. Standard XML exchange is available without this setting.

## Local Development Commands

```bash
# Backend
cargo test
cargo clippy --all-targets
cargo fmt

# Frontend
npm run types:check
npm run check
npm run build
```

To include browser scheduling in a non-Docker build, install the `wasm32-unknown-unknown` Rust target and run `npm run build:with-wasm`. Without the WASM assets, Timeline uses the server scheduler.

## License

Licensed under the [MIT license](LICENSE.md).
