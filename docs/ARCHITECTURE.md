# Compasify Architecture Guide

> **Authoritative architecture blueprint for the entire Compasify workspace.**
> Covers the full-stack application (`compasify`), frontend (`resources/js`), 23 specialized engine/adapter crates, **11 modular Core Domain & Engine crates**, the thin Composition Root (`lib = "app"`), `laravel-rust 0.7` multi-crate discovery rules, testing/build architecture, and verified post-split benchmarks.

---

## 1. Product & Deployment Architecture

Compasify is a unified Project Management, Documentation (Wiki/Docs), Automation, Enterprise Sync, and AI-Agent workspace built with **Laravel for Rust (`laravel-rust 0.7`)**, **PostgreSQL**, **Inertia v3**, **React 19**, **TypeScript**, and **Tailwind CSS v4** (bundled via **Vite Plus**).

### Core Product Invariants
- **Single-codebase SaaS & Self-Hosted parity**: Both deployments run from the exact same codebase, domain logic, data models, and authorization policies. Never introduce a `DEPLOY_MODE` switch; operator-configurable behavior lives in independent system settings (`system_settings`).
- **Core Product vs. App Platform**:
  - Core domains (**Docs**, **Work/Issues**, **Apps Host**, **Enterprise Auth & Sync**, **Automation**, **Agents**) are compiled directly into the application as **core workspace crates** — always enabled in default/production builds and never converted into optional third-party Apps.
  - Optional third-party or modular extensions use the **App Platform** (`compasify-app-sdk`, `app-runtime-wasm`, `native-apps`).
- **Multi-tenant isolation**:
  - Hierarchy: `System` → `Organization` → `Project` (or none, "General") → `Resource` (`Issue`, `Page`, `Board`, `Sprint`, `AutomationRule`, `AgentRun`, etc.).
  - External guests (`OrgRole::Guest`) are strictly sandboxed to explicitly granted Spaces and blocked from workspace-wide routes by middleware (`compasify_docs::http::middleware::block_guest_workspace_routes`).
  - Cross-tenant lookups prefer `404` over `403` to prevent existence oracles.

---

## 2. High-Level System Topology

```mermaid
flowchart TB
    subgraph Clients["Clients & External Entrypoints"]
        Browser["Web UI (React 19 + Inertia v3 + Tailwind v4)"]
        CLI["compasify-cli (apps/compasify-cli)"]
        MCP["compasify-mcp (STDIO / HTTP MCP Server)"]
        Webhooks["External Webhooks (GitHub / GitLab / Jira / Redmine / Chat)"]
    end

    subgraph Runtime["Compasify Runtime Processes (Single Binary: compasify)"]
        HTTP["Web & REST API v1 Server (Laravel for Rust)"]
        Queue["Queue Workers (queue:work)"]
        Reverb["Reverb WebSocket Server (reverb:start)"]
        Sched["Scheduler (schedule:work)"]
    end

    subgraph Infra["Infrastructure Services"]
        PG[("PostgreSQL (SQL + FTS unaccent + optional pgvector)")]
        Redis[("Redis (Cache / Queue / Reverb PubSub)")]
        Storage[("Object Storage (Local FS / S3)")]
        AI["AI Providers (Cloud BYOK / Local Ollama / vLLM)"]
    end

    Browser -->|HTTP / Inertia / REST| HTTP
    Browser <-->|WebSocket CRDT & Realtime| Reverb
    CLI -->|REST API v1| HTTP
    MCP -->|REST API v1 / Agent Protocol| HTTP
    Webhooks -->|HMAC-Verified POST| HTTP

    HTTP --> PG
    HTTP --> Redis
    HTTP --> Storage
    HTTP --> AI
    Queue --> PG
    Queue --> Redis
    Queue --> Storage
    Queue --> AI
    Sched --> Queue
    HTTP --> Reverb
    Queue --> Reverb
```

### Runtime Processes
| Process | Dev Command | Responsibility |
|---|---|---|
| HTTP Server | `npm run dev:server` | Inertia web routes, REST API v1 (`/api/v1/*`), OAuth, Webhooks, MCP HTTP, WASM App asset isolation |
| Queue Worker | `npm run dev:queue` | Async imports (Markdown/HTML/DOCX/ZIP/Confluence), PDF/DOCX text extraction, embedding indexing, Git sync pushes, webhook/agent/sync deliveries, notifications |
| Reverb | `npm run dev:reverb` | Private & presence channels (`pages.{id}`, `doc-imports.{id}`, issues/boards realtime, Yjs/Yrs CRDT deltas) |
| Scheduler | `npm run dev:scheduler` | Periodic governance checks (verified doc expiry, trash retention, stale doc automation, directory/mail/redmine sync polling, agent delivery sweeps) |
| Vite Dev Server | `npm run dev:vite` | Frontend HMR & asset compilation (`resources/js/`) |

---

## 3. Complete Workspace Layout

### 3.1 Frontend (`resources/js/`)
- **Framework**: Inertia v3 (`@inertiajs/react`) + React 19 + TypeScript 5.9 + Tailwind CSS v4 + Radix UI primitives + `lucide-react` + `sonner`.
- **Major Directories**:
  - `resources/js/pages/` — Inertia route entry components (`Docs/`, `Projects/`, `Issues/`, `Boards/`, `Settings/`, `Admin/`, etc.).
  - `resources/js/components/` — Reusable UI primitives, shell/navigation, rich-text TipTap v3 editor + extensions, inline databases, charts, modals.
  - `resources/js/i18n/` — Bilingual English (`en.ts`) and Vietnamese (`vi.ts`) localization dictionaries.
  - `resources/js/layouts/`, `resources/js/hooks/`, `resources/js/lib/`, `resources/js/types/`.
- **Performance & Bundle Discipline**:
  - Heavy visual/editor libraries (`mermaid`, `katex`, `yjs`/`y-prosemirror`, `echarts`, `lowlight`) are dynamically imported and split via `vite.config.ts` so every JS chunk stays `<= 500 kB`.
  - The draw.io viewer and its icons are vendored static files in `public/vendor/drawio/` (see its `README.md` for the version and update steps). They are loaded only when a page shows a draw.io diagram, and run in a sandboxed frame that cannot make requests.
  - No native browser `window.alert()`, `window.confirm()`, or unstyled raw `<select>` in product UI; full Light/Dark mode parity via semantic Tailwind/CSS tokens.

### 3.2 Specialized Protocol, Engine & Runtime Crates (23 Crates + CLI)
| Category | Crates | Role |
|---|---|---|
| **Query & Scheduling Engines** | `crates/cql`, `crates/compasify-sched`, `crates/compasify-format`, `crates/compasify-wasm` | Pure CQL lexer/parser/compiler; critical-path/resource scheduling engine; MPP/MSPDI/PDF schedule import-export; browser WASM bindings for scheduling |
| **App Platform** | `crates/compasify-app-sdk`, `crates/app-runtime-wasm`, `crates/native-apps`, `crates/test-cases` | Stable ABI/SDK for extensions, Wasmtime sandboxed app runtime, native built-in app bridge, reference native app (`test-cases`) |
| **Integration SDK & Protocols** | `crates/integration-sdk`, `crates/integration-chat`, `crates/integration-confluence`, `crates/integration-gitlab`, `crates/integration-ldap`, `crates/integration-mail-ingest` | Shared SSRF-safe HTTP client (`SsrfPolicy`, DNS pinning, TLS config), crypto primitives, and stateless protocol adapters |
| **External Issue Sync** | `crates/integration-sync`, `crates/sync-catalog`, `crates/sync-github`, `crates/sync-gitlab`, `crates/sync-jira`, `crates/sync-linear`, `crates/sync-redmine` | Shared bidirectional sync state-machine primitives and per-vendor connectors |
| **Design Engine** | `crates/compasify-design`, `crates/compasify-design-wasm` | Document model, operations, text layout, drawing, checks and PNG/JPG/SVG/PDF export of Docs designs; the browser runs the same crate as WASM. Fonts are in `public/fonts/design`, icons in `public/design` |
| **AI Agents & CLI** | `crates/compasify-agent-runtime`, `crates/compasify-mcp`, `apps/compasify-cli` | Agent runtime protocol & tool definitions, MCP server (read + runtime-gated write tools), and standalone user CLI |

### 3.3 Core Application Modularization (12 Layered Domain & Engine Crates)

#### Problem Solved
Prior to modularization, root `src/` grew into a **179,409 LOC monolith across 459 `.rs` files** inside a single crate (`lib = "app"`), producing a **~1.16 GB `libapp.rlib`** and **~137 MB `.rmeta`**. Touching a single leaf HTTP handler (`welcome.rs`) took **42.3s** for `cargo check --lib` and **1m 32s** for `cargo build --bin compasify`. Heavy format/rendering libraries (`krilla`, `lopdf`, `pulldown-cmark`, `scraper`, `ego-tree`, `yrs`, `jsonwebtoken`, `quick-xml`, `cronexpr`, `sync-*`, `integration-*`, `app-runtime-wasm`, `reqwest`, `rustls`) were all linked directly into root `compasify`.

Splitting `src/` into **11 layered, parallel vertical-slice crates** reduced root `src/` by **88.0%** (to `21,461 LOC`), shrank `libapp.rlib` by **4.1x** (`280.6 MB`), shrank `libapp.rmeta` by **7.1x** (`19.3 MB`), and sped up leaf edits by **14.4x** (`cargo check --lib`: **2.94s**) and **8.3x** (`cargo build --bin`: **11.06s**).

---

## 4. Crate Dependency Graph (Verified Layered Fan-Out DAG)

```mermaid
flowchart BT
    subgraph L0["Layer 0 — Pure Zero-DB Engines (No laravel-rust, No SQL)"]
        RichText["compasify-richtext (8.7k LOC)\nTipTap AST, Markdown, HTML, Diff, MacroRenderContext"]
        DocsExport["compasify-docs-export (6.4k LOC)\nPDF krilla, DOCX quick-xml/zip, OpenAPI, PDF/DOCX text extract"]
        OpenAPI["compasify-openapi (2.1k LOC)\nOpenAPI 3.x Spec Generator"]
        Engines["cql / compasify-sched / compasify-format\nExisting pure engines"]
    end

    subgraph L1["Layer 1 — Stable Thin Kernel"]
        Core["compasify-core (3.6k LOC)\nUser, Org, Group, Team, Project, RBAC/PermissionService,\nAuditLogger, FileStorage, DevMailbox, url_safety, cron, crypto"]
    end

    subgraph L15["Layer 1.5 — Core Work Entities & Shared Engines"]
        Approvals["compasify-approvals (1.2k LOC)\nApproval requests, steps, history,\nengine, ApprovalAdapter"]
        WorkCore["compasify-work-core (10.6k LOC)\nIssue, Sprint, Board, Workflow, Metadata, CustomField, Filter,\nIssueSecurityService, WorkflowEngine, CqlExecutor, actions/issues/*,\nactions/projects/create, IssueNotificationMail, WorkHost"]
    end

    subgraph L2["Layer 2 — Parallel Core Domain Crates"]
        Docs["compasify-docs (36.8k LOC)\nSpaces, Pages, Yrs CRDT, CQL, Import,\nGit Sync, AI/RAG, Macros, Governance, DocsHost"]
        Apps["compasify-apps (7.9k LOC)\nWASM Apps Host/Installer, Plugins,\nNative Apps Registry, AppsHost"]
        Work["compasify-work (24.0k LOC)\nBoards/Sprints/Goals/Forms/Dashboards,\nBlueprints, Table Views, Filter Subscriptions"]
        Enterprise["compasify-integrations (29.7k LOC)\nLDAP, OIDC, Social, OAuth Server, Dev Webhooks,\nGitLab/Confluence/ChatOps, Sync & Importer"]
        Agents["compasify-agents (8.3k LOC)\nAgent Accounts, Runs, Deliveries, Approvals,\nWork Leases, Project Memory, AgentsHost"]
        Auto["compasify-automation (6.9k LOC)\nAutomation Rules/Runs, Workflow Executor,\nTriggers, ChatOps Listener, Stale Docs, AutomationHost"]
    end

    subgraph L3["Layer 3 — Thin Composition Root (~21.5k LOC)"]
        App["compasify (lib = app, bin = compasify)\n• src/app.rs (DomainCratesProvider + 5 Host Bridges)\n• database/migrations & database/schema\n• src/routes/* & src/http/guards.rs & middleware/*\n• Multi-domain Inertia orchestrators & MCP facade\n• Compatibility re-exports for tests & callers"]
    end

    DocsExport --> RichText
    WorkCore --> Core
    WorkCore --> RichText
    WorkCore --> Engines

    Approvals --> Core

    Docs --> Core
    Docs --> Approvals
    Docs --> RichText
    Docs --> DocsExport

    Apps --> Core

    Work --> Core
    Work --> Approvals
    Work --> RichText
    Work --> WorkCore
    Work --> Engines

    Enterprise --> Core
    Enterprise --> RichText
    Enterprise --> WorkCore
    Enterprise --> Apps
    Enterprise --> Docs

    Agents --> Core
    Agents --> RichText
    Agents --> WorkCore
    Agents --> Docs

    Auto --> Core
    Auto --> RichText
    Auto --> WorkCore
    Auto --> Docs
    Auto --> Enterprise

    App --> OpenAPI
    App --> Approvals
    App --> Docs
    App --> Apps
    App --> Work
    App --> Enterprise
    App --> Agents
    App --> Auto
```

### Complete Domain Map & Measured Footprint (`src/` Baseline = `179,409 LOC` / 459 files)

| Crate | Layer | Files | Measured LOC | Scope & Owned Responsibilities | Key External Dependencies Isolated | Status |
|---|---|---:|---:|---|---|---|
| `crates/compasify-richtext` | L0 Pure | 4 | 8,743 | TipTap JSON AST, Markdown/HTML conversion, macro render context DTOs, structural diff | `pulldown-cmark`, `scraper`, `ego-tree`, `serde_yml` | **Done & Verified** |
| `crates/compasify-docs-export` | L0 Pure | 5 | 6,390 | PDF rendering (`krilla` + NotoSans fonts), OpenXML `.docx`, OpenAPI 3.x renderer, PDF/DOCX text extraction | `krilla`, `lopdf`, `quick-xml`, `zip` | **Done & Verified** |
| `crates/compasify-openapi` | L0 Pure | 1 | 2,109 | OpenAPI 3.x specification generation (`agent-runtime` feature aware) | `serde_json` | **Done & Verified** |
| `crates/compasify-core` | L1 Kernel | 35 | 3,612 | Tenant/Identity/RBAC models (`User`, `Organization`, `Group`, `Team`, `Project`, `PermissionScheme`, `PersonalApiToken`, `Notification`, `AuditLog`, `SystemSetting`, `ProjectMemory`, `PluginInstallation`), `PermissionService`, `AuditLogger`, `FileStorage`, `DevMailbox`, `org_context`, `url_safety`, `cron`, `provenance`, `lexorank`, `app_secret_cipher` | `laravel-rust`, `integration-sdk`, `sha2`, `hmac`, `url` | **Done & Verified** |
| `crates/compasify-approvals` | L1.5 Shared | 5 | 1,151 | Approval requests for any item (`ApprovalRequest`, `ApprovalStage`, `ApprovalDecision`, `ApprovalEvent`), the engine (submit, decide, hand over, cancel, change reviewers or the due date, invalidate), hourly due reminders, approval flows per scope (`ApprovalFlow`, presets) and the resolver that finds their reviewers, the `ApprovalAdapter` port, `ApprovalRequested` / `ApprovalFinished` events; names no page, issue or project type | none beyond `compasify-core` | **Engine and Docs adapter done; Work adapter pending** |
| `crates/compasify-work-core` | L1.5 Core PM | 41 | 10,604 | Core PM models (`Issue`, `Sprint`, `Board`, `Workflow`, `Metadata`, `CustomField`, `Filter`, `Collaboration`, `IssueChecklist`, `IssueTemplate`, `Planning`, `SecurityScheme`), `IssueSecurityService`, `WorkflowEngine`, `CqlExecutor`, `AgileReports`, `BoardFilters`, `actions/issues/*`, `actions/projects/create`, `IssueNotificationMail`, `WorkHost` | `cql` | **Done & Verified** |
| `crates/compasify-docs` | L2 Domain | 71 | 36,846 | All 9 Docs models/policies (`Page*`, `PageSpace*`, `PageDatabase*`, `PageChangeRequest`, `PageGovernance`, `PageEmbedding`, `SpaceGitSync`), 19 Docs services (`yrs` CRDT, CQL, import, git-sync, AI/RAG, macros, spaces, permissions, search, analytics, notifications), 4 Docs jobs, `PageNotificationMail`, guest isolation middleware, 25 web & API v1 handlers, `DocsHost` | `yrs`, `compasify-docs-export` | **Done & Verified** |
| `crates/compasify-apps` | L2 Domain | 45 | 7,923 | App Platform actions (`actions/apps/**` + host profile assets), `managed_apps`/`system_apps`/`wasm_apps` handlers, `apply_apps`/`scan_package` jobs, `console/apps`, `native_registry()`, `AppsHost` | `app-runtime-wasm`, `compasify-app-sdk`, `native-apps` | **Done & Verified** |
| `crates/compasify-work` | L2 Domain | 98 | 23,992 | Higher-level Work models (`Dashboard`, `Goal`, `ProjectForm`, `ProjectParity`, `ProjectTemplate`, `TableView`), `project_blueprints*`, `actions/{forms,goals,sprints}`, `FilterSubscriptionMail`, `SendFilterSubscription` job, 61 web & API v1 handlers | `compasify-format`, `compasify-sched`, `csv`, `cronexpr` | **Done & Verified** |
| `crates/compasify-integrations` | L2 Domain | 101 | 29,746 | Enterprise & Sync models (`Directory`, `OAuthApp`, `SocialAuth`, `DevIntegration`, `EnterpriseIntegrations`, `Importer`, `Sync`), 6 services (`oidc`, `oauth`, `directory_auth`, `dev_webhooks`, `enterprise_integrations`, `plugin_registry`), `actions/{directory,importer,sync}/**`, 9 background jobs, 17 HTTP handlers, Redmine CLI commands, `bridges/docs_confluence` | `integration-{ldap,gitlab,chat,confluence,mail-ingest}`, `sync-{catalog,github,gitlab,jira,linear,redmine}`, `jsonwebtoken`, `quick-xml`, `compasify-sched`, `csv`, `zip` | **Done & Verified** |
| `crates/compasify-agents` | L2 Domain | 37 | 8,341 | Agent models (`AgentAccount`, `AgentApproval`, `AgentDelivery`, `AgentRun`, `WorkLease`), `project_assistant` config, 4 services (`agent_limits`, `agent_runner`, `agent_runtime_settings`, `project_memory_sources`), 5 actions (`agent_{approvals,continuations,dead_letters,runs,webhooks}`), `agent_events` listener, `VerifiedAgent` guard, 9 web & API v1 handlers, `AgentsHost` | `compasify-agent-runtime`, `reqwest`, `rustls` (gated via `agent-runtime` feature) | **Done & Verified** |
| `crates/compasify-chat` | L2 Domain | 19 | 2,000 | Conversations between people (`ChatConversation`, `ChatMember`, `ChatMessage`, `ChatAttachment`), access rules (`access.rs`), delivery, search, `/chat` routes and presence channel; issue and page cards come from the app through `ChatHost` | `compasify-core`, `compasify-richtext` | **Done & Verified** |
| `crates/compasify-automation` | L2.5 Domain | 24 | 6,940 | `AutomationRule`/`AutomationRuleRun` models & policy, `docs_automation`, `AutomationRunWorkflow`, `automation_triggers` & `chatops_notifications` listeners, `docs_stale` console runner, `automation_rules` & `automation_webhooks` handlers, `AutomationHost` | `integration-chat`, `integration-confluence`, `cql` | **Done & Verified** |
| `compasify` (Root) | L3 Shell | 102 | 21,461 | `app.rs` (`DomainCratesProvider` + 5 Host bridges), `routes/*`, `http/guards.rs`, `middleware/*`, multi-domain Inertia orchestrators (`issues`, `projects`, `boards`, `backlog`, `releases`, `sprints`, `project_views`, `trash`, `auth/*`, `mcp`, `quick_search`), `database/migrations/`, `database/schema/`, compatibility re-exports | Composes all domain crates (`-88.0%` LOC vs baseline) | **Done & Verified** |

---

## 5. Non-Negotiable Architectural Rules

Every future feature or crate addition MUST follow these 6 rules so the workspace stays fast to compile and clean to maintain:

### Rule 1 — Keep `compasify-core` Minimal and Ultra-Stable ("Thin Kernel", Never "God Models")
- **Allowed in `compasify-core`**: Only cross-cutting tenant, identity, project membership, RBAC (`PermissionService`), audit (`AuditLogger`), storage (`FileStorage`), SSRF URL validation (`url_safety`), pure cron helpers (`support::cron`), provenance (`ActorType`), ordering (`lexorank`), and app-wide crypto primitives that **3+ domains share** and **rarely change**.
- **Forbidden in `compasify-core`**: Domain-owned fast-changing models (`Page*`, `Issue*`, `Board`, `Sprint`, `AutomationRule`, `AgentAccount`, `OauthApp`, etc.).

### Rule 2 — Strict Layered Acyclic Dependencies + Fail-Closed Port Traits (`*Host`)
- Never create dependency cycles or unnecessary horizontal dependencies between Layer-2 crates (`compasify-work`, `compasify-integrations`, `compasify-agents`, `compasify-docs`, `compasify-apps`).
- When a lower-layer crate needs a cross-domain runtime call into a higher-layer or sibling domain, define a narrow, typed async **Port Trait** in `<crate>/src/host.rs` with a **fail-closed default** (`Unregistered*Host` returning `Err(...)`), implement it **once in `compasify/src/bridges/<domain>.rs`**, and register it at boot time in `src/app.rs::configure()`:
  - `DocsHost` → `src/bridges/docs.rs`
  - `AppsHost` → `src/bridges/apps.rs`
  - `WorkHost` → `src/bridges/work.rs`
  - `AutomationHost` → `src/bridges/automation.rs`
  - `AgentsHost` → `src/bridges/agents.rs`
- `compasify-approvals` uses the same shape, keyed by item type: the domain that owns an `entity_type` registers an `ApprovalAdapter` with `compasify_approvals::register`. Without one, submitting is refused (422) and stored requests of that type cannot be acted on (503). Every writer locks the item first, then the request, then its steps and decisions; `reminders::send_due` takes only the request, to claim its reminder.
- Items are sent through `compasify_approvals::resolver::submit`, never `engine::submit` directly: it adds the steps of the flow configured for the item's scope (`ApprovalAdapter::flow_scope`: a docs space or a project). Reviewers are settled when the request is sent. `ApprovalAdapter::reviewer_refusal` narrows who may review; phase gates use it to accept project administrators only, both when reviewers are picked and when they decide.

### Rule 3 — Isolate Heavy Pure Libraries in Layer-0 Crates
- Parsing, rendering, diffing, export, and query compilation (`pulldown-cmark`, `scraper`, `krilla`, `lopdf`, `quick-xml`, `cql`, `compasify-sched`) belong in zero-DB crates with zero `laravel-rust` dependency.
- Editing HTTP handlers or business services inside any domain crate **never** recompiles PDF fonts, HTML/Markdown parsers, or XML writers.

### Rule 4 — Standard Domain Crate Layout
```text
crates/compasify-<domain>/
├── Cargo.toml
└── src/
    ├── lib.rs          # Public modules + host registration export (if needed)
    ├── host.rs         # Narrow fail-closed async Port Trait (if needed)
    ├── models/         # Domain-owned #[model], #[policy], enums, factories
    ├── services/       # Domain business logic & query engines
    ├── actions/        # Transactional write actions
    ├── jobs/           # #[job] background jobs
    ├── workflows/      # #[workflow] durable workflows
    ├── events/         # #[event] domain & Reverb broadcast events
    ├── listeners/      # #[listener] event listeners
    ├── mail/           # Mailable builders
    ├── console/        # #[command] CLI commands & scheduled task helpers
    └── http/           # Resource-oriented web & API v1 handlers, guards, middleware
```

### Rule 5 — `laravel-rust 0.7` Cross-Crate Mechanics & Mandatory `DomainCratesProvider`
Verified against `laravel-rust 0.7.0` proc-macro expansions and PostgreSQL integration tests:
- **Global inventory registration (works across crates automatically)**:
  - `#[model]`, `#[policy]`, `#[job]`, `#[workflow]`, `#[event]`, `#[laravel::input]`, `#[laravel::query]`, `create!`, `update!`, `inertia::render`, `props!` expand via absolute `::laravel::...` paths and global `inventory::iter`.
  - `#[policy]` expands as an inherent `impl`, so policies live cleanly inside domain crates with zero Rust orphan-rule conflicts.
- **Crate-scoped discovery (`CARGO_CRATE_NAME` — MUST be registered in `src/app.rs`)**:
  - `#[derive(Section)]`, `#[config::section]`, `#[listener]`, `#[command]`, `#[singleton]`, `#[bind]`, `#[schedule::tasks]`, and `#[auth::page]` tag their inventory entries with `env!("CARGO_CRATE_NAME")`, and `Application::configure()` only auto-discovers `"app"` by default.
  - Therefore, **every new workspace crate using any of those macros MUST be listed in `DOMAIN_CRATES` inside `src/app.rs::DomainCratesProvider`**, which calls both `config.discover(crate_name, env)` and `app.discover(crate_name)` at boot time.
- **Centralized migrations & schema**: `database/migrations/` and `database/schema/` remain centralized in root `compasify` (`src/app.rs`) to preserve a single ordered migration timeline.
- **Root compatibility re-exports**: Root `src/{models,services,actions,jobs,mail,events,workflows,listeners,console,http/handlers}/mod.rs` re-export all domain items so callers, routes, and all 7 consolidated integration test binaries remain 100% source-compatible.
- **Naming invariant**: Production crates, files, symbols, SQL, routes, and i18n keys are named strictly by domain — never by roadmap/milestone codes (`M*`, `DR-P*`, `phase*`).

### Rule 6 — Feature Parity & Optional Runtime Gates
- All core domains are always included in default/production builds.
- Optional heavy runtimes stay cleanly propagated through Cargo features:
  - `default = ["agent-runtime"]` → `agent-runtime = ["dep:compasify-agent-runtime", "compasify-agents/agent-runtime", "compasify-openapi/agent-runtime"]`
  - `wasm-apps = ["compasify-apps/wasm-apps"]`
- Both default builds and `--no-default-features` builds MUST compile cleanly with zero warnings.

---

## 6. Cross-Cutting Technical Subsystems

### 6.1 Authorization & Security
- **RBAC**: Organization roles (`Owner`, `Admin`, `Member`, `Guest`), Project roles & permission schemes (`PermissionService` in `compasify-core`), Issue security levels (`IssueSecurityService` in `compasify-work-core`), Space-level inherited permissions (`WITH RECURSIVE` tree inheritance + `DocsPermission` in `compasify-docs`), and model-level `#[policy]` structs.
- **Input Validation**: Every write endpoint uses typed `#[laravel::input]` (`Valid<T>`) with mandatory `#[validate(anyone)]`, `#[validate(authenticated)]`, or `authorize` hooks; query parameters use `#[laravel::query]`.
- **SSRF & Outbound HTTP**: All external fetches (remote image mirroring, OpenAPI spec import, webhooks, Git sync, AI BYOK/local endpoints, external sync connectors) use `integration_sdk::SelfHostedHttpClient` (`SsrfPolicy`, DNS pinning, TLS config) and `compasify_core::services::url_safety`.
- **Secrets at Rest**: Integration tokens, AI API keys, and Git sync credentials are encrypted via `compasify_core::config::services::app_secret_cipher()` and never serialized back to clients.
- **Provenance & Audit**: Every actor action records provenance (`ActorType`: human vs. agent, correlation IDs) and writes structured entries through `AuditLogger`.

### 6.2 Search, AI & Realtime
- **Vietnamese-aware Full-Text Search**: PostgreSQL `unaccent` + custom `compasify_search` text search configuration, `pg_trgm` trigram similarity, attachment text indexing (`page_asset_search_texts`), and structured query parsers (`cql` for Issues, `docs_cql` for Docs).
- **Permission-Safe Hybrid AI / RAG**: Pre-retrieval authorization filter before vector/FTS Reciprocal Rank Fusion (RRF), portable `DOUBLE PRECISION[]` embeddings (with optional `pgvector`), supporting both Cloud BYOK and self-hosted Ollama/vLLM endpoints.
- **Realtime & Co-editing**: Laravel Reverb WebSockets + in-process Rust `yrs` CRDT synchronization on `pages.content_crdt` inside `compasify-docs` with per-delta `PagePolicy::update`, lock, archive, and change-request guards.
- **Chat**: `ChatChanged` goes to the private channel of every person who can read the conversation at that moment, sent immediately and without message text. Browsers then ask `/chat/{id}/changes?after=N`. Message numbers are handed out while the conversation row is locked, so a change can never appear behind a number a browser already has. The presence channel `chat.{id}` carries only who is there and who is typing. Access to it is checked when it is joined, so a tab that never hears about its removal can still see who is there until it reconnects.

---

## 7. Build, Verification & Testing Architecture

### 7.1 Target Directories & Concurrency Discipline
- `target/` is reserved exclusively for local dev (`npm run dev`, `npm run dev:full`, `npm run dev:refresh`).
- `target-tests/` is shared across verification runs (`cargo check --target-dir target-tests ...`, `cargo test --target-dir target-tests ...`).
- Windows builds use `lld-link.exe` and line-tables-only debug info (`[profile.dev] debug = "line-tables-only"`, `[profile.dev.package."*"] debug = false`) to keep binary sizes and link latency bounded.

### 7.2 Test Pyramid
1. **Per-crate Unit Tests (Fastest — ~0.01s–4s)**:
   - `cargo test --target-dir target-tests -p compasify-richtext`
   - `cargo test --target-dir target-tests -p compasify-docs-export`
   - `cargo test --target-dir target-tests -p compasify-docs --lib`
   - `cargo test --target-dir target-tests -p compasify-apps --lib`
   - `cargo test --target-dir target-tests -p compasify-work-core --lib`
   - `cargo test --target-dir target-tests -p compasify-work --lib`
   - `cargo test --target-dir target-tests -p compasify-integrations --lib`
   - `cargo test --target-dir target-tests -p compasify-automation --lib`
   - `cargo test --target-dir target-tests -p compasify-agents --lib`
2. **Consolidated Integration Test Binaries (7 Domain Binaries)**:
   All HTTP/DB feature tests under `tests/` are organized into 7 root test binaries (never add new top-level `tests/*.rs` files):
   - `tests/core.rs` (`tests/core/*`) — Auth, orgs, permissions, projects, issues, bulk authorization, boards, sprints, CQL, forms, goals, calendar, table views
   - `tests/docs.rs` (`tests/docs/*`) — Docs lifecycle, Markdown/import/export, macros, spaces, permissions, public links, CQL, CRDT, databases, git-sync, REST parity, MCP, AI RAG, automation & security probes
   - `tests/integrations.rs` (`tests/integrations/*`) — Automation rules/replay, webhooks, LDAP, ChatOps, GitLab, Confluence, importer
   - `tests/agents.rs` (`tests/agents/*`) — Agent accounts, runs, approvals, limits, work protocol, project memory
   - `tests/app_platform.rs` (`tests/app_platform/*`) — WASM/native app lifecycle, egress, and race conditions
   - `tests/project_sync.rs` — External connector sync workflows
   - `tests/challenger.rs` (`tests/challenger/*`) — Adversarial & regression suites
3. **Frontend Verification**: `npm run types:check`, `npm run check`, `npx vitest run`, `npm run build` (asserting 0 JS chunks > 500 kB).

---

## 8. Modularization Results & Verified Benchmarks

### Before vs. After (Measured on Windows + `target-tests` + `lld-link`)

| Metric | Before Split (Monolith) | After Split (11 New Crates + Thin Root) | Improvement |
|---|---:|---:|---:|
| Root `src/` size | `179,409 LOC` (459 files) | `21,461 LOC` (102 files) | **-88.0% LOC** |
| `libapp.rlib` size | `~1,160 MB` (1.16 GB) | `280.6 MB` | **4.1x smaller** |
| `libapp.rmeta` size | `~137 MB` | `19.3 MB` | **7.1x smaller** |
| Leaf edit (`welcome.rs`) → `cargo check --lib` | `42.3s` | `2.94s` | **14.4x faster** |
| Leaf edit (`welcome.rs`) → `cargo build --bin compasify` | `92.0s` (1m 32s) | `11.06s` | **8.3x faster** |
| Scoped Docs handler edit → `cargo check -p compasify-docs` | `42.3s` (full monolith) | `3.79s` | **11.2x faster** |
| Pure engine unit tests (`compasify-richtext`, `compasify-docs-export`) | Coupled to monolith | `0.01s` / `0.02s` | Isolated & instant |

### Verification Matrix (All Passed — 0 Errors, 0 Warnings)

| Scope | Verification Command | Result |
|---|---|---|
| Layer 0 pure crates | `cargo test --target-dir target-tests -p compasify-richtext` / `-p compasify-docs-export` / `cargo check -p compasify-openapi` | **18/18** + **11/11** passed, 0 warnings |
| Layer 1 & 1.5 | `cargo check -p compasify-core` / `cargo test -p compasify-work-core --lib` | **PASS**, 0 warnings |
| Layer 2 domain crates | `cargo test -p compasify-{docs,apps,work,enterprise,automation,agents} --lib` + `compasify-apps --features wasm-apps` + `compasify-agents --no-default-features` | **All PASS** (`docs` 18/18, `apps` 13/13, `enterprise` 2/2, `automation` 1/1, `agents` 4/4), 0 warnings |
| Root `compasify` builds | `cargo check --lib`, `cargo check --lib --no-default-features`, `cargo build --bin compasify` | **All PASS**, 0 warnings |
| Cross-crate PostgreSQL + HTTP integration tests | `tests/docs`, `tests/core`, `tests/integrations`, `tests/agents`, `tests/app_platform`, plus compile check of `tests/challenger` & `tests/project_sync` | **All PASS** (verifying `DomainCratesProvider` + all 5 Host bridges end-to-end) |
