# Laravel for Rust Application

This is a full-stack Laravel for Rust application with an Inertia + React + TypeScript + Tailwind frontend.

## Project Decisions (`DECISIONS.md`)

`DECISIONS.md` is the append-only project memory of durable product, architecture, and behavior decisions (including SaaS/self-hosted, organization, and project rules).

- **Read before changing existing behavior**: Check `DECISIONS.md` whenever a task modifies existing behavior, architecture, permissions, contracts, or product direction. Open linked files under `decisions/` only when relevant.
- **Precedence and immutability**: The newest (bottom-most) entry on a topic is authoritative. Older entries remain as historical log—never delete or rewrite them.
- **Conflict check**: If a planned change conflicts with an active decision, stop and ask the user (citing the conflicting `D-NNN` entry and trade-off) before modifying code. After user approval, append a new entry noting `(supersedes D-NNN)`.
- **Auto-record new or extending decisions**: When a chat/coding change introduces a durable new decision not yet in `DECISIONS.md`, or extends an existing decision in the same direction without conflict, append a one-line entry automatically without asking the user. Skip trivial edits, formatting, or routine refactors that establish no durable rule.
- **Format**: Keep every entry in `DECISIONS.md` to a single line. Create `decisions/D-NNN-slug.md` and link it from that line only when deeper rationale, specs, or examples are needed.

## Project Memory (Compasify MCP)

Project memory holds this project's basic principles in short form. It supplements this file, `DESIGN.md`, `DECISIONS.md` and the docs, and never replaces them.

- **Read both**: When the `compasify` MCP server is connected, call `memories` for the project that tracks this repository (find its ID with `projects`) before substantial work, and still read the files above.
- **Repository files win**: If an entry disagrees with them, follow the files and tell the user which entry is out of date.
- **Keep it short**: Propose an entry only for a basic principle that people or agents need outside the repository. Details stay in the files.

## UI Design System (`DESIGN.md`)

`DESIGN.md` is the living reference for Compasify's design tokens, layouts, UI primitives, and generalized UI refinements.

- **Read before UI changes**: Check `DESIGN.md` before building new screens or modifying UI styles, layouts, or components. Reuse existing CSS variables (`resources/css/app.css`), layouts (`resources/js/layouts/`), and primitives (`resources/js/components/ui/`) instead of introducing one-off styles or hardcoded colors.
- **Promote reusable UI refinements**: Whenever a UI change or visual fix yields a generalizable rule (spacing, overflow, modal behavior, component polish, dark-mode contrast, i18n layout safety, etc.), update `DESIGN.md` automatically so future work stays consistent. If a requested UI change contradicts an established standard in `DESIGN.md`, check with the user before changing the global rule.
- **Keep brand assets separate**: Static logo files and brand identity rules live in `docs/BRAND_GUIDELINES.md`.

## Project Layout

- `src/app.rs` — Application configuration (`Application::configure()`), migrations, auth, routing, and middleware.
- `src/routes/` — Middleware groups, plus routes whose handler lives in the root crate. Routes whose handler lives in a domain crate go in that crate: `src/http/routes.rs` (web and webhooks), `src/http/api_routes.rs` (API v1) and `src/http/channels.rs` (broadcast channels). `src/routes/` mounts them inside the right middleware group. Registering a handler compiles it, so routes kept in the root crate slow down its final, serial build.
- `src/http/handlers/` — Request handlers organized by resource.
- `src/http/middleware/` — Application middleware (including `HandleInertiaRequests`).
- `src/models/` — Database models and factories.
- `src/config/` — Application configuration structs.
- `src/console/` — Console commands.
- `src/events/` & `src/listeners/` — Application events and listeners.
- `database/migrations/` — SQL migrations.
- `resources/js/pages/` — Inertia React page components.
- `DECISIONS.md` & `decisions/` — Append-only project decision log and optional detailed decision notes.
- `DESIGN.md` — Living UI design system, tokens, component conventions, and generalized UI refinements.
- `tests/` — Integration tests consolidated into 7 domain binaries (`core`, `docs`, `integrations`, `challenger`, `agents`, `app_platform`, `project_sync`) with test modules under `tests/<domain>/`.

## Commands

### Cargo preflight for concurrent agents

Reserve `target/` for local dev. `npm run dev` (server + queue + Vite) and `npm run dev:full` (also Reverb + scheduler) run a snapshot of the last debug executable, building only if missing. Rust saves do not restart the backend. Only on user request run `npm run dev:refresh` to build once and restart the backend after success. Never restart the user's dev session for verification. A refresh reuses the `target-tests/` cache when no session is compiling there and falls back to `target/` otherwise, so it never waits for tests.

Skip Cargo entirely for frontend-only, docs-only and JS tooling changes. Batch Rust edits before verification. Choose one focused check OR the relevant test; do not routinely chain check, build, clippy and test. Broaden only when required by affected targets or explicit request. These rules apply to skill examples too.

1. Before each invocation, inspect active Cargo commands. On Windows: `Get-CimInstance Win32_Process -Filter "Name='cargo.exe'" | Select-Object ProcessId,CommandLine | Format-List`. Check `--target-dir` arguments; the mere presence of `.cargo-lock` does not mean it is held.
2. Share **one** `target-tests/` cache across all agents. Never create per-agent, per-session or per-crate targets. Run from the workspace root; use `-p <package>` for a workspace member. If busy, continue independent work and recheck once before finishing. Report any deferred checks explicitly.
3. Run sequentially: `cargo check --target-dir target-tests --lib` (or `--bin compasify` for the entry point) or `cargo test --target-dir target-tests --test <domain> <module>::[filter]`. Select the test binary explicitly: a bare name filter can still link every integration binary. Put `--target-dir` before any `--` separator. Tests run on 2 threads by default (`RUST_TEST_THREADS` in `.cargo/config.toml`): do not pass `--test-threads=1`, which is slower, unless you are isolating a failure, and do not raise the count: right after a compile every thread rebuilds its database copy at once, and 4 threads exhausted the lock table of the dev PostgreSQL server (`out of shared memory`).
4. If two agents race and Cargo reports `Blocking waiting for file lock on build directory`, cancel only your own waiting command and follow step 2. Never stop the dev server, delete lock files, or run `cargo clean` to resolve contention.

### Command reference

- Check compilation/warnings: `cargo check --target-dir target-tests --lib` (or `--tests` when checking test compilation; do NOT run `cargo build --all-targets` just to check for errors/warnings — linking all integration test binaries at once is slow and memory-heavy on Windows)
- Run tests: `cargo test --target-dir target-tests --test <domain> <module>::[filter]` (e.g. `cargo test --target-dir target-tests --test docs spaces_and_permissions::`) or `cargo test --target-dir target-tests --lib [filter]` (while working, run only the modules the change affects; run a full binary or the full suite once, before a push or when explicitly requested, never after every edit)
- Run app commands: `laravel <command>` (e.g. `laravel route:list`, `laravel list`, `laravel migrate`), or `cargo run --target-dir target-tests -- <command>` if the `laravel` CLI is not installed
- Lint Rust: `cargo clippy --target-dir target-tests --lib`
- Format Rust: `cargo fmt --check`
- Typecheck frontend: `npm run types:check`
- Lint/format frontend: `npm run check` / `npm run check:fix`
- Build frontend assets: `npm run build` (or `npm run build:ssr` for SSR)

## Conventions

- Check the installed framework docs first. Never guess Laravel for Rust APIs from Laravel PHP or other Rust frameworks—use the `writing-laravel-rust-apps` skill to locate and read the exact Markdown docs for the installed `laravel-rust` version.
- Check sibling files before adding new code and match the application's existing patterns. Be disciplined about creating new folders—organize cleanly by domain, keep a model's factory and policy in the same file as the model, and group small sets of events or listeners together rather than splitting every type into its own file.
- Keep handlers lean and resource-oriented, using standard CRUD actions (`index`, `show`, `create`, `store`, `edit`, `update`, `destroy`). When an operation doesn't fit those verbs, create a focused sub-resource handler module rather than adding custom verb functions to an existing resource.
- Write expressive, direct, idiomatic Rust. Favor clear domain names, short cohesive functions, and shallow structure over layers of indirection (no speculative repositories or abstract wrappers). Use comments sparingly—only for a non-obvious *why*, never to narrate what the code does.
- Never use roadmap milestone tags (e.g., `M0`, `M1`, `M2`, ..., `M9`, `m5_1`) in production code file names, directory names, module names, variable/function/type identifiers, or i18n keys. Roadmap milestones are for project planning only; name code after its domain so developers can understand it without consulting the roadmap. Test file names and test names may reference milestones when helpful.
- Keep tests straightforward and focused on app behavior. Write HTTP feature tests (`app.get`, `app.post`, etc.) with subsystem fakes (`queue::fake`, `mail::fake`, etc.), and test jobs, listeners, and scheduled logic directly in their own test modules. Verify changes with real tests rather than throwaway scripts, and do not test framework behavior itself.
- Never add new top-level `tests/*.rs` integration test binaries (this overrides the generic `tests/<resource>.rs` examples in `testing-laravel-rust-apps`). Add new test files inside the matching domain folder (`tests/core/`, `tests/docs/`, `tests/integrations/`, `tests/challenger/`, `tests/agents/`, `tests/app_platform/`, or `tests/project_sync/`) and declare `#[path = "<domain>/<file>.rs"] mod <file>;` in `tests/<domain>.rs`. Keep crate-level attributes (`#![...]`) only in `tests/<domain>.rs`, and serialize any `std::env::set_var` mutations via the binary's shared env lock (such as `crate::MCP_ENV_LOCK` or `crate::EnvRestore`).

## Skills

Load the relevant skill under `.agents/skills/` when working on these areas:

- `writing-laravel-rust-apps` — Locating version-matched framework docs, application structure, resource handlers, action functions, and Rust style.
- `database-and-models` — Models, typed queries, relationships, forward-only migrations, schema builder, and factories.
- `validation-and-input` — Typed request bodies (`Valid<T>`), query structs (`Query<T>`), authorization hooks, and custom rules.
- `auth-and-authorization` — Session/request authentication, two-factor authentication, personal access tokens, password confirmation, auth pages, `#[policy]` structs, and permission checks.
- `queues-and-workflows` — Queued jobs, durable workflows, events, listeners, and scheduled tasks.
- `testing-laravel-rust-apps` — Writing feature tests, database/factory/seeder setup, faking subsystems, and testing jobs and scheduled code directly.
- `inertia-frontend` — Building Inertia v3 + React + TypeScript pages, forms, shared props, and Vite Plus assets.
- `ai-sdk` — AI agents, tools, structured output, streaming chat, conversations, embeddings, media generation, classification, and AI fakes.
- `upgrading-laravel-rust` — Upgrading `laravel-rust` to the latest release and applying applicable changes from the bundled `docs/upgrade.md`.

<!-- ak-managed-codex-pointer-engineer-start -->
## AgentKit engineer kit rules for Codex

If you are Codex (the OpenAI Codex CLI or IDE agent), and `.codex/AGENTS.md` exists in your checkout, read it before you start any task in this repository and follow the rules in it. AgentKit installed them for Codex, which does not load that file on its own. Other agents can ignore this section.
<!-- ak-managed-codex-pointer-engineer-end -->
