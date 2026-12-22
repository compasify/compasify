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
- **D-007** (2026-12-22) [docs]: Treat realtime page edits as saved only after the server accepts them: keep unsent edits in memory while the tab stays open, resend them after navigation, and warn before the tab closes; Markdown source/split mode must round-trip every block and comment/suggestion anchor (JSON `<!-- block:... -->` directives where Markdown has no syntax), and `Copy as Markdown` stays free of that syntax. (extends D-006)
- **D-008** (2026-12-22) [docs]: Also keep unsent page edits on the device (browser database, per user) until the server accepts them, send them on the next visit, and clear them at logout after a confirmation; the server refuses (409 `resync_required`) realtime edits built on a page history it has replaced, and the client merges them block by block, keeping both versions on conflict; people who may only suggest can extend, trim, or withdraw their own pending suggestions but not change page text or anyone else's. (extends D-007)
- **D-009** (2026-12-22) [docs]: Favor progressive disclosure over visible features: one block catalog behind `/` and `+`, a short editor toolbar, one create button and one search box on the Docs home (CQL under "Advanced"), a Document tab in the global Create dialog, and built-in templates translated on read for Vietnamese users.
- **D-010** (2026-12-22) [docs]: The editor toolbar shows everyday formatting, list, insert and undo actions directly when there is room, rather than hiding them in menus (refines the short toolbar in D-009).
- **D-013** (2026-12-22) [docs, ai]: AI never overwrites document text directly: its edits arrive as suggestions to accept or reject, answers list only the sources they cite, pages are flagged when issues they mention are done, released or merged (drafting the update is on demand, never automatic), and unanswered searches are offered as pages to write.
- **D-014** (2026-12-22) [docs, ai]: Search and Ask AI read a page as last approved (pending suggested insertions ignored, suggested deletions still present), and editor AI refuses to run until pending suggestions are decided; agent APIs keep their own projection, which hides text suggested for deletion.
- **D-015** (2026-12-22) [docs]: Docs databases work out rollup and formula cells when read and never store them; a relation links only to a database of the same organization that its author can read, and readers without access to that database see nothing from it.
- **D-016** (2026-12-22) [docs]: A docs whiteboard is a page type whose notes live in the page properties, are saved last-write-wins without versions, and are mirrored into the page text so search and Ask AI find them.
