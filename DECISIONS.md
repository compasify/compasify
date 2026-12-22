# Project Decisions

Append-only project memory of durable product, architecture, and behavior decisions made across sessions.

## Rules

- **One line per decision** in this file. Format: `- **D-NNN** (YYYY-MM-DD) [area]: <concise decision> [(extends D-XXX | supersedes D-XXX)] [[details](decisions/D-NNN-slug.md)]`
- **Append-only**: Never delete or overwrite older entries; keep them as historical log.
- **Newest wins**: When multiple entries touch the same topic, the latest (bottom-most) entry is authoritative.
- **Details only when needed**: Create `decisions/D-NNN-slug.md` only when a decision needs multi-paragraph context, schemas, trade-offs, or examples, and link it from its one-line entry.
- **Recording policy**: Append completely new decisions or non-conflicting extensions automatically without asking the user. If a requested change conflicts with an active decision, ask the user before proceeding and record a new `(supersedes D-XXX)` entry only after confirmation.

## Log

- **D-001** (2026-12-11) [deployment]: Support SaaS and downloadable self-hosted deployments from the same codebase with shared domain logic, data models, and authorization policies; use independent system settings instead of a `DEPLOY_MODE` switch.
- **D-002** (2026-12-11) [orgs]: Keep self-service organization creation off by default; system super-admins can always create organizations and toggle self-service creation in system settings (enforced on both server and UI), while keeping first-run setup available and never auto-creating a workspace on sign-in or org join.
- **D-003** (2026-12-11) [projects]: Scope project creation to an explicit permission in the target organization, independent of the organization-creation setting; use groups and projects for teams within an org and separate orgs for independent admin/access/integration settings.
- **D-004** (2026-12-11) [deployment]: Keep SaaS-specific dependencies such as managed billing optional for self-hosted deployments.
- **D-005** (2026-12-21) [docs]: Extend `pages.content_type` in the Docs tree with `folder`, `database` (auto-linked `PageDatabase`), and `smart_link` alongside `page`/`blog_post`, render Space Home (`home_page_id`) directly in Overview, and keep Live Doc auto-save paired with an explicit `Update` split action that lets editors save snapshots with or without notifying watchers.
- **D-006** (2026-12-21) [docs]: Keep a single `page` doc type (no separate `Live Doc` type) that opens in View-first mode by default with an `Edit` CTA (`E` shortcut) and `?edit=1` instant edit toggle backed by Yjs realtime, auto-enters Edit mode on page creation, returns to View mode after `Update`, and exposes per-space `settings.default_open_mode` (`view` | `edit`). (extends D-005)
