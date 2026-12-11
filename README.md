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

## Docker Development

With Docker Desktop running, start the development stack from the project root:

```bash
npm run docker:dev
```

Alternatively, run `docker compose -f docker-compose.dev.yml up --build` directly. The app is available at <http://localhost:8000>. Stop it with Ctrl+C or `npm run docker:stop`.

If a new migration is added while the stack is already running, apply it explicitly:

```bash
docker compose -f docker-compose.dev.yml exec app cargo run -- migrate --force
```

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

## License

Licensed under the [MIT license](LICENSE.md).
