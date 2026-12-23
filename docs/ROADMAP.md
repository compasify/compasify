# Compasify - Architecture & Product Roadmap (v3)

### Cập nhật trải nghiệm dự án — 13/12/2026

- Bộ lọc dùng chung trên Summary, Board, List, Backlog, Timeline và Calendar: người phụ trách, trạng thái, loại công việc, ưu tiên, nhãn và epic. Liên kết chia sẻ chỉ mang điều kiện lọc; dữ liệu vẫn theo quyền của người mở.
- Tùy chọn cá nhân theo dự án: bộ lọc mặc định, cách mở công việc, thiết lập Calendar và tỷ lệ Timeline. Cần migration `2026_12_13_000003_create_project_preferences` trước khi chạy backend mới.
- List: tạo nhanh tại dòng và thu gọn phân cấp. Backlog: chọn nhiều công việc và đổi ưu tiên. Issue preview dùng chung kiểm tra quyền theo dự án và công việc.
- List: ghim tối đa 12 danh sách đã lưu làm tab riêng cho từng người dùng, sắp xếp và gỡ ghim. Tên và quyền được kiểm tra lại khi mở dự án.
- Summary: tiến độ Epic theo bộ lọc và liên kết tới List. Timeline: tạo công việc tại dòng cho người có quyền. Calendar: kéo hai đầu thanh hoặc dùng phím mũi tên để điều chỉnh ngày.
- Hoàn thiện P0 & P1 (`plans/261213-0230-compasify-p0-p3`): đồng bộ tạo/sửa issue 3 chế độ (kèm worklogs & linked docs ở preview), bộ lọc chia sẻ nhiều người/nhóm có quyền xem/sửa + picker trên các tab dự án, chuẩn hóa `ViewSettingsPanel`, mở rộng bulk edit/multi-cell/context menu trên List, Quick Filters/JQL/Versions panel/reorder sprint trên Backlog, màu sắc & ngày nghỉ trên Timeline, điều kiện Custom Field & xuất CSV phản hồi Forms, và chỉnh sửa/lưu Release Notes kèm xuất sang Native Docs. Cần thêm 2 migration mới: `2026_12_13_000011_create_saved_filter_shares` và `2026_12_13_000012_add_release_notes_to_versions`.

> **Tôn chỉ phát triển:** Xây dựng **Compasify** trở thành nền tảng **Dual-Native (Human + Autonomous Agent) Enterprise Work OS** chạy chung một codebase cho cả **SaaS & Self-Hosted**: tốc độ phản hồi tức thì của **Rust + PostgreSQL**, trải nghiệm gọn sắc kiểu **Linear**, độ sâu quy trình ngang **Jira Software / MS Project / Pipedrive**, **chuyển đổi không đau đớn từ Redmine & các đối thủ**, kiến trúc **User-Uploadable Apps & Custom Tools** an toàn bằng sandbox, và **cơ chế nền tảng tổng quát để các AI Agent vận hành, đọc Docs, lưu Project Memory, phân rã công việc và phối hợp tự chủ bên cạnh con người**.

---

## 1. Chiến lược Khác biệt hóa — Biến Pain Points của đối thủ thành Điểm mạnh

Thay vì chạy đua nhồi nhét tính năng gây phình giao diện (*feature bloat*), mọi thiết kế và quyết định kiến trúc của Compasify tập trung giải quyết tận gốc các nỗi đau lớn nhất của người dùng trên các nền tảng hiện có:

| Đối thủ | Pain Points lớn nhất của người dùng | Điểm mạnh kiến trúc của Compasify |
| :--- | :--- | :--- |
| **Jira (Cloud & DC)** | Board lớn load chậm (3–6s), UI thay đổi đột ngột gây rối, phải nuôi "Jira Admin" full-time để cấu hình, Cloud và Data Center đứt gãy tính năng/plugin. | Lõi **Rust + PostgreSQL `<50ms`**, **Progressive Disclosure** (mặc định gọn nhẹ, chỉ bật độ sâu khi cần), **Project Blueprints & Shared Bundles**, **100% SaaS & Self-Hosted parity** từ một codebase không dùng `DEPLOY_MODE`. |
| **ClickUp & monday.com** | "Feature bloat" gây choáng cho người mới, thiếu kỷ luật chuẩn hóa giữa các phòng ban ("Wild West"), nặng/giật với nhiều công thức, AI & automation bị khóa sau add-on đắt đỏ. | **Opt-in Modules & `enabled_views`** theo từng Project, **Governance Bundles**, tính lại lịch Gantt tại trình duyệt bằng **Rust/WASM**, **BYOK / Local LLM** không ép mua gói AI add-on. |
| **Linear & Asana** | Linear quá tối giản với nhóm non-dev (thiếu Docs sâu, Gantt, PMO/CRM); Asana gò bó theo mô hình task cứng nhắc, yếu Docs/Dev/CRM và giá scale cao. | Giữ tốc độ & trải nghiệm bàn phím kiểu Linear (`Cmd+K`, shortcuts) trên một lõi dữ liệu thống nhất cho cả **Dev (Agile/GitLab/MCP)**, **Native Docs**, **Scheduling (CPM)**, **CRM** lẫn **ITSM/PMO**. |
| **Redmine** | Giao diện cũ, không có real-time collaboration, hệ plugin cộng đồng dễ gãy khi nâng cấp lõi, chuyển dữ liệu lịch sử ra hệ thống mới cực kỳ khó khăn. | Giao diện real-time hiện đại (Reverb), **Sandboxed User-Uploadable Apps (WASM/Iframe)** nâng cấp lõi không làm gãy app, và **Redmine Deep Sync & Migration Engine (M12)** hỗ trợ chạy song song trước khi cắt chuyển. |
| **Pipedrive CRM** | Đứt gãy **"Blind Handoff"** từ lúc chốt Deal Won sang triển khai dự án (phải copy tay hoặc nối Zapier dễ lỗi), giới hạn rate-limit API và phải mua nhiều add-on. | **Sales-to-Delivery liền mạch trên cùng lõi dữ liệu (M14)**: Deal Won tự khởi tạo Project từ Blueprint, chuyển tài liệu/ngữ cảnh vào Docs & Project Memory, tự thiết lập Budget & gắn ARR vào Product Discovery. |
| **Mọi công cụ PM hiện đại** | AI chỉ là nút chatbot gắn bên lề, mất ngữ cảnh giữa các phiên, không nhận việc/phối hợp được như thành viên nhóm và thiếu hàng rào kiểm soát an toàn. | **Dual-Native Human + Agent Operating Platform (M11)**: AI Agent là **First-Class Actor** có quyền hạn, nhận Issue, đọc Docs, duy trì **Project Memory**, bàn giao theo hợp đồng có cấu trúc và đi qua **Human-in-the-Loop Approval Gates**. |

---

## 2. Cấu trúc Workspace & Reference Repositories (``)

Các dự án tham khảo đã được checkout ngang cấp với `compasify` để tra cứu trực tiếp trong quá trình thiết kế và triển khai:

| Thư mục | Nguồn | Vai trò |
| :--- | :--- | :--- |
| `compasify` | **Repo chính** (`laravel-rust 0.3` + React 19 + Tailwind v4) | Ứng dụng Compasify chính (đã hoàn thành & nghiệm thu **M0–M4**). |
| `plane` | [`makeplane/plane`](https://github.com/makeplane/plane) | Tham khảo trực tiếp cho **M8 Native Docs** (`apps/api/plane/db/models/page.py`, `apps/web/components/pages/`, `packages/editor/`) và các pattern UI SaaS hiện đại. |
| `plannercraft` | [`DVP-Th30/plannercraft`](https://github.com/DVP-Th30/plannercraft) *(MIT / Apache-2.0)* | **Nền tham khảo/tích hợp chính cho M10–M11**: engine MS Project 1/10 phút xác định (`plannercraft-core`, 156/159 corpus), đọc file nhị phân `.mpp`/`.mpt` (`plannercraft-mpp`), MSPDI XSD (`plannercraft-mspdi`), import ngược lịch từ PDF (`plannercraft-pdfimport`), xuất Vector PDF (`plannercraft-pdf`), `explain_date`/`what_if` và `rmcp` MCP batch/`dry_run`. |
| `ProjectsCraft` | [`NibrasAz7/ProjectsCraft`](https://github.com/NibrasAz7/ProjectsCraft) | Tham khảo bổ sung cho **M10** (thuật toán Resource Levelling, EVM S-curve và Monte Carlo PERT). |

---

## 3. Kiến trúc tổng thể (Dual-Native Core + Extensible User Apps + Sync Engine)

Lõi `compasify` được thiết kế theo **3 nguyên tắc kiến trúc xuyên suốt**:
1. **Dual-Native Parity (Con người ↔ AI Agent):** Mọi thao tác con người làm trên UI (quản lý Issue, chuyển Workflow, viết Docs, duyệt Approval, chạy What-If, quản lý Deal) đều đi qua cùng một tầng Domain Actions, Authorization Policies và Audit Log, đồng thời phơi bày chuẩn hóa cho AI Agents qua **Event/Lease Work Queue, Project Memory, REST API, MCP và CLI**.
2. **Kiến trúc mở rộng 2 tầng (Built-in Crates + User-Uploadable Sandboxed Apps):** Các tích hợp hạ tầng cốt lõi là crate Rust biên dịch cùng server (`crates/integration-*`), còn các **App/Tool nghiệp vụ do người dùng tự viết** được đóng gói upload động (**WASM Component Sandbox + Sandboxed Iframe UI Slots + Custom MCP Tools**) mà không cần biên dịch lại Compasify và không thể làm sập lõi.
3. **Progressive Disclosure & Opt-in Modules:** Mọi tính năng nâng cao (Gantt, CRM, ITSM/SLA, Budgets, Discovery, AI) đều bật/tắt độc lập bằng System/Org/Project settings — không dùng `DEPLOY_MODE`, giữ UX gọn sạch ngay cả khi hệ thống cực mạnh.

```mermaid
flowchart TD
    subgraph HumanUI["Human Surface — Fast Linear/Jira-Grade Web Client"]
        ONB["Setup Wizard + Templates + Progressive Modules"]
        CORE_UI["Board / Backlog / Issues / JQL / Dashboards / CRM Pipeline"]
        DOCS_UI["M8 Native Docs + Project Memory Viewer + Proofing"]
        LENS_UI["M9–M10 Lenses: Dynamic Table / Interactive Gantt + compasify-wasm"]
        APP_UI["M13 Sandboxed Iframe UI Slots (User-Uploaded App Views + MCP UI)"]
        WS_C["Reverb WebSocket Client (Live Sync + Presence)"]
    end

    subgraph AgentSurface["M11 Autonomous Agent Operating Surface (General-Purpose)"]
        AGENT_ID["First-Class Agent Accounts (Roles, Scopes, Quotas, Sponsors)"]
        QUEUE["Event Bus + Agent Work Queue (Claim/Lease, Heartbeat, Loop Guard)"]
        MEM["Persistent Project & Workspace Memory (Structured + pgvector + Docs Link)"]
        HITL["Structured Handoff Contracts + Human-in-the-Loop Approval Gates"]
        MCP["crates/compasify-mcp (Streamable HTTP / stdio) + apps/compasify-cli"]
    end

    subgraph Server["compasify — Laravel for Rust Host (crate: app)"]
        AUTH["Multi-Account Auth + Local/OAuth/LDAP/OIDC/SCIM"]
        POL["Unified Permission Schemes & Issue Security (#[policy])"]
        DOMAIN["Unified Domain Actions (Issues, Workflows, Docs, CRM, ITSM, PMO)"]
        RT["Reverb Broadcasting (Private & Presence Channels)"]
        AUTO["Queues & Durable Workflows (Automation, Sync, Webhooks, Audit Replay)"]
        DB["PostgreSQL 16 (FTS, pg_trgm, pgvector, Audit Log, LexoRank)"]
    end

    subgraph ExtPlatform["2-Tier Extensibility Platform"]
        SDK["crates/integration-sdk (Core Traits, Custom CA TLS, Secrets, Registry)"]
        BUILT["Built-in Crates: LDAP (M6) / Confluence, GitLab, ChatOps, Mail (M7)"]
        SYNC["M12 Universal Sync Engine: crates/integration-sync + sync-redmine + Competitors"]
        WASM_APP["M13 User-Uploadable App Runtime (WASM Component / WIT + Remote Apps + Custom MCP Tools)"]
    end

    subgraph Engines["Pure Rust Domain Crates (crates/)"]
        JQL["crates/jql (Done: JQL -> SQL <50ms)"]
        SCHED["crates/compasify-sched + compasify-wasm (M10: CPM, Levelling, EVM, Monte Carlo)"]
        FMT["crates/compasify-format (M10: .mpp, MSPDI, P6 XER, PDF Gantt)"]
    end

    ONB --> DOMAIN
    CORE_UI <--> DOMAIN
    DOCS_UI <--> DOMAIN
    LENS_UI --> SCHED
    APP_UI <--> WASM_APP
    WS_C <--> RT

    AGENT_ID --> POL
    QUEUE <--> AUTO
    MCP --> POL
    MCP --> DOMAIN
    MCP --> MEM
    MCP --> WASM_APP
    HITL <--> DOMAIN
    MEM <--> DB

    DOMAIN --> AUTH
    DOMAIN --> POL
    DOMAIN --> DB
    DOMAIN --> RT
    DOMAIN --> AUTO
    DOMAIN --> JQL
    DOMAIN --> SCHED
    DOMAIN --> FMT
    AUTH --> BUILT
    DOMAIN --> SDK
    AUTO --> SDK
    SDK --> BUILT
    SDK --> SYNC
    SDK --> WASM_APP
```

---

## 4. PHẦN I — 100% JIRA SOFTWARE PARITY (`M0–M4`) — ✅ HOÀN THÀNH

> Đã hoàn thiện, kiểm duyệt **Gate 1 & Gate 2 PASS**, **99/99** workspace tests, JQL **21.68–35.22 ms** trên 10.001 issues, Playwright E2E dual-session 0 lỗi, `docker-compose.yml` 6 services `/up` smoke check PASS, và đã commit lên nhánh `main` (`9ff424c`, `fb44b31`, `bc4a3c7`).

- [x] **M0 — Multi-Account Identity, Organizations, Teams, Permission Schemes & App Shell:** Session/DB Auth, OAuth cấu hình được, Personal API Tokens, Multi-tenant Organizations, Invites, Groups, `@team-...`, Project Roles, 17-capability Permission Schemes (`403`/`404` isolation), Jira Cloud Shell (Dark/Light, EN/VI, `/`, Global Create, Notification Bell).
- [x] **M1 — Projects, Unified Issue Core, Rich Collaboration & Real-Time Presence:** Scrum/Kanban projects, atomic keys (`/browse/KEY-N` + move redirects), `Epic → Story/Task/Bug → Sub-task`, TipTap editor, Comments/Reactions, Watchers/Voters, Activity Stream, Attachments/Lightbox, Issue Links, Worklogs, `409 Conflict` concurrency, Reverb Presence & Notification Schemes.
- [x] **M2 — Customizable Workflows, Scrum Backlog, Active Boards, Releases & Agile Reports:** Workflow Engine (`To Do`/`In Progress`/`Done`, Conditions/Validators/Post-functions/Transition Screens), LexoRank Backlog & Sprints, real-time `@dnd-kit` Boards (WIP limits, Swimlanes, Quick Filters, `IssueSlideOver`), Releases/Components, 5 Apache ECharts Agile reports.
- [x] **M3 — `crates/jql`, Saved Filters, Custom Fields, Bulk Ops & Dashboards:** Pure Rust `crates/jql` compiler (`< 50 ms` on 10k issues), Issue Navigator (List/Split, Basic/JQL autocomplete), Saved Filters + scheduled email subscriptions + CSV/JSON export, 100-issue Bulk Ops, 13 Custom Field types + Field Screens, Issue Security Schemes (`404`), Multi-column Dashboards + 8 Gadgets.
- [x] **M4 — Automation Rules, Dev Panel, Importer, Enterprise Admin & Docker Packaging:** Durable Automation Rules + Visual Builder + Audit Log, GitHub/GitLab webhook DevPanel + Smart Transitions, Jira JSON/CSV Importer + live Reverb progress, Global Audit Log, SSRF-safe HMAC Outbound Webhooks, OpenAPI 3.1 REST API v1, `Dockerfile` + `docker-compose.yml`.

---

## 5. PHẦN II — PRODUCTION UI/UX, ENTERPRISE SELF-HOSTED PLUGINS & NATIVE DOCS (`M5–M8`)

> Trọng tâm giai đoạn tiếp theo: nâng cấp Compasify từ mức "chạy đủ tính năng" lên **chỉnh chu cấp Production ngay từ giây đầu tiên**, kết nối mượt với **hạ tầng nội bộ Self-Hosted (LDAP, Confluence, GitLab)** bằng **crate plugin rời**, và bổ sung **Native Docs** (học trực tiếp từ **Plane**).

**Kết quả nghiệm thu (2026-12-16):** Toàn bộ **M5–M8** đã hoàn tất triển khai và đóng nghiệm thu Definition of Done (cập nhật tiếp từ review 12/12/2026).

| Milestone | Trạng thái | Kết quả xác minh đóng mốc |
| :--- | :--- | :--- |
| **M5** | **Đóng** | Đã thay 2 raw `<select>` cuối cùng (`FormBuilder.tsx`, `DynamicTableLens.tsx`) bằng shadcn `<Select>` và bổ sung `aria-label` thiếu ở `Backlog.tsx` / `Profile/Settings.tsx`. Audit Chromium trên DB trống (First-Run Setup Wizard 4 bước + 12 màn hình chính × Light/Dark + EN/VI + laptop 13") đạt: `0` raw `<select>`, `0` `window.confirm`/`alert`/`prompt`, `0` control thiếu nhãn a11y, `0 px` tràn ngang, tương phản `14.1:1` (Light) / `12.64:1` (Dark), `Ctrl+K` / `?` / density / đổi EN↔VI live đều PASS. Rust M5/M5.1: `34/34` PASS. |
| **M5.1** | **Đóng** | Đã triển khai & pass hồi quy (`m5_1_*` `22/22` PASS); các mục chuyển tiếp đã hoàn tất ở M9, M10 hoặc quy hoạch backlog hoãn (`Inbox` → M15.2). |
| **M6** | **Đóng** | SDK (`42/42`), LDAP (`10/10`), `m6_integrations_and_sdk` (`7/7` sau khi cập nhật test OIDC theo chế độ `sso_button` + `/login/org/{slug}`), `challenger_m6` (`5/5`), `sso_discovery` (`3/3`), `social_login` (`7/7`) — tổng `74/74` PASS. OpenLDAP Docker (`m6_openldap_docker`, `osixia/openldap:1.5.0`) đã PASS `1/1` ở đợt nghiệm thu 12/12/2026 (skipped chạy lại hôm nay do Docker Desktop đang tắt). |
| **M7** | **Đóng** | Toàn bộ 4 plugin crates + 4 integration/challenger suites PASS (`integration-chat` `9/9`, `integration-confluence` `8` pass / `1` ignored, `integration-gitlab` `16/16`, `integration-mail-ingest` `8/8`, `m7_chatops_and_mail` `3/3`, `m7_confluence_and_importer` `1` pass / `1` ignored, `m7_gitlab_ci_alerts` `2` pass / `1` ignored, `challenger_m7` `6/6` — tổng `53` pass / `0` fail / `3` ignored probe server thật). Project Inbox/triage hoãn sang M15.2. |
| **M8** | **Đóng** | Integration tests `m8_*` (`8/8` PASS) + Chromium E2E đa tài khoản (2 `BrowserContext` độc lập): cây sub-page, TipTap v1/v2/Restore, Convert→Issue + Backlink trên `/browse/{key}`, Export MD/HTML/PDF (`19.694 B`, giữ dấu tiếng Việt), `/search/quick` chung Docs+Issues, Lock chặn tài khoản 2 (`403`), Private chặn tài khoản 2 (`404`), Archive/Restore đều PASS. |

**Xác minh tổng hợp (2026-12-16):** `npm run build` / `npm run build:with-wasm` sạch cảnh báo chunk lớn (`0` JS chunk `>500 kB`, chunk ứng dụng lớn nhất `442.56 kB` là `cytoscape.esm` lazy-load); `vp check` sạch trên các file đã sửa; toàn bộ Rust suites M5–M10.5 đạt **231 passed, 0 failed, 3 ignored** (probe server Confluence/GitLab ngoài chưa cấu hình). Kiểm tra PDF mẫu trước đó và xuất PDF trực tiếp trong E2E đều giữ dấu tiếng Việt chuẩn.

### M5 — Production UI/UX Overhaul, First-Run Onboarding & Project Template Gallery (Ưu tiên #1)
*Giữ thuật ngữ chuẩn **`Projects`**, khắc phục toàn bộ cảm giác "prototype / thô" — chỉnh chu từ màn hình khởi tạo đầu tiên, bộ chọn Template dự án phong phú như Jira, cho đến từng dialog, dropdown, loading state.*

- [x] **First-Run Setup Wizard & Guided Onboarding (Thay hẳn boilerplate `Welcome.tsx`):** Đã bỏ boilerplate, có redirect và checklist ở Your Work.
  - Thay boilerplate `resources/js/pages/Welcome.tsx` bằng **Landing / Redirect thông minh**:
    - Nếu hệ thống chưa có user nào → tự động vào **First-Run Setup Wizard** (Bước 1: Tạo tài khoản Site Admin & chọn ngôn ngữ VI/EN + Light/Dark; Bước 2: Tạo Organization/Site đầu tiên + upload logo; Bước 3: Tạo Project đầu tiên từ **Project Template Gallery** kèm tùy chọn seed dữ liệu mẫu; Bước 4: Mời đồng đội qua email/link). LDAP/SSO được cấu hình sau trong Settings.
    - Nếu đã khởi tạo → trang Login chỉnh chu mang thương hiệu Compasify (hoặc tự chuyển thẳng vào `/your-work` nếu đã đăng nhập).
  - Giữ **checklist làm quen ở Your Work**. Bỏ checklist riêng cho từng Project mới (5b); các màn hình trống hướng dẫn bước tiếp theo ngay tại chỗ.
- [x] **Declarative Project Template Gallery (Chuẩn Jira — 10–12 Template + Custom Org Templates):**
  - Thiết kế engine **Declarative `ProjectTemplateBlueprint`** (1 action `CreateProjectFromTemplate` tạo trọn bộ `Project + Workflow + Board/Columns/WIP + IssueTypes + CustomFields + Automation Presets + Sample Data` trong 1 transaction PostgreSQL — thêm template mới chỉ cần thêm blueprint, không hardcode if/else).
  - **Giao diện Template Gallery 2 cột + Preview chi tiết:** Cột danh mục bên trái, grid thẻ template có icon/minh họa đẹp, bấm xem Preview (workflow mẫu, cột board, loại issue, các view bật sẵn), chọn Access (`Open / Limited / Private`) và tick tùy chọn **"Tạo dữ liệu mẫu"**.
  - **Bộ template dựng sẵn:**
    - *Software:* **Scrum**, **Kanban**, **Bug Tracking**, **DevOps / Release Management**
    - *Work / Business:* **Project Management**, **Task Tracking**, **Process Control**
    - *Product & Design:* **Product Discovery**, **Design & UX**
    - *IT & Ops:* **IT Service Desk** (`Incident`, `Service Request`, `Change`)
    - *Marketing & HR:* **Marketing Campaign**, **Recruitment / Onboarding**
    - *Custom:* **Blank Project** + tính năng **"Lưu Project hiện tại làm Template của Organization"** cho Admin doanh nghiệp.
- [x] **Design System & Component Polish chuẩn Atlassian / Linear (Toàn bộ 45+ trang):** Đã hoàn thiện design tokens, Jira icons, toast, skeleton; thay thế dứt điểm 2 raw `<select>` cuối cùng (`FormBuilder.tsx`, `DynamicTableLens.tsx`) bằng shadcn `<Select>` (`0` `window.confirm`/`alert`/`prompt`, `0` raw `<select>` toàn frontend) và vá `aria-label` ở `Backlog.tsx` / `Profile/Settings.tsx`. Audit Chromium trên 12 màn hình chính × Light/Dark + EN/VI + laptop 13" (`1366×768`) đạt `0` control thiếu nhãn a11y, `0 px` tràn ngang và tương phản `14.1:1` (Light) / `12.64:1` (Dark).
  - **Empty States có minh họa + CTA rõ ràng** trên mọi màn hình trống (Board, Backlog, Issues, Filters, Dashboards, Docs, Admin).
  - Chuẩn hóa toàn bộ CSS Design Tokens (spacing scale, typography hierarchy, border contrast, focus ring, elevation shadows) sắc nét ở cả **Light Mode** và **Dark Mode**.
  - Thay thế **100% các thành phần thô của trình duyệt**: loại bỏ toàn bộ `window.confirm()`, `window.alert()`, raw `<select>` và thanh flash banner đơn sơ ở `AppShell.tsx` bằng **shadcn `AlertDialog`, `Select`, `Combobox` (tìm kiếm user/project/label), `Popover`, `Sheet`, và `Sonner` Toast notification stack**.
  - Bộ **SVG Iconography chuẩn Jira** cho Issue Types (`Epic`, `Story`, `Task`, `Bug`, `Sub-task`), Priorities (`Highest → Lowest`), Status badges và Project avatars.
  - **Skeleton Loaders** cho mọi bảng/board/drawer/chart khi Inertia chuyển trang hoặc tải dữ liệu bất đồng bộ; chuyển động (micro-transitions) mượt mà, không giật layout.
- [x] **Power-User Ergonomics & 100% i18n Completeness:** Đã xác minh trên Chromium thật: Global Command Palette (`Ctrl+K`), bảng phím tắt (`?`), chuyển mật độ Compact/Comfortable (`PATCH /profile/density`), tìm kiếm hợp nhất `/search/quick` (Issues + Docs), độ khớp key `en.ts`/`vi.ts` và chuyển ngôn ngữ EN ↔ VI trực tiếp trên 12 màn hình chính với `0` key i18n thô bị rò rỉ.
  - Nâng cấp `QuickSearchModal` thành **`Cmd/Ctrl + K` Global Command Palette** (tìm Issue/Doc/Project + chạy lệnh nhanh: tạo issue, chuyển dự án, đổi theme/ngôn ngữ, nhảy tới Board/Backlog/Settings).
  - Phím tắt toàn cục kiểu Jira (`C` tạo issue, `/` tìm kiếm, `G then B` Board, `G then L` Backlog, `G then I` Issues, `?` mở bảng phím tắt).
  - Chế độ mật độ hiển thị (**Compact / Comfortable**) cho Board & Issue Navigator, sticky table headers, responsive sạch sẽ trên màn hình laptop 13" / tablet / mobile.
  - **Kiểm toán 100% i18n (`en.ts` & `vi.ts`):** Loại bỏ hoàn toàn chữ tiếng Anh hardcode rải rác trong các trang Admin/M2/M3/M4 (ví dụ `"Name"`, `"Delete integration..."`), đảm bảo chuyển Anh ↔ Việt mượt 100% không sót key.
- **Definition of Done:** Mở app từ DB trắng chạy mượt qua First-Run Setup Wizard không thấy bóng dáng boilerplate; 0 `window.confirm`/raw `<select>`; 100% EN/VI đồng nhất; Playwright visual & a11y audit pass ở cả Light/Dark trên các màn hình chính.

#### M5.1 — Backlog chênh lệch Jira: Project header, Views & Board (đối chiếu 12/2026)

> Đối chiếu backlog Jira Cloud với triển khai hiện tại trong `ProjectTabs`, các trang Projects và Board; test hồi quy nằm trong `tests/m5_1_*.rs`.

- [x] **Project header:** Link contributing teams và lối tắt Add people.
- [x] **Menu `…` của dự án:** Star, Add people, Save as template, Set background, Project settings, Archive/Restore và xóa vĩnh viễn có xác nhận/phân quyền.
- [x] **Header actions:** Share người/nhóm và Copy link, Automation (Create rule / Manage rules / Audit log), Give feedback và Full screen.
- [x] **Tabs dự án:** Nút `+` quản lý view, đổi tên/ẩn/di chuyển tab; thêm Summary, Archived work items, Attachments, Development và Shortcuts.
- [x] **Board:** Basic/Advanced/JQL, nhóm theo Labels/Subtask/Team/Project, Insights Flagged và Time spent in status, Hide done, cột Fixed/Flexible, chế độ cuộn, toggle Flagged/Development và Stand-up. Complete sprint lấy số đếm toàn sprint từ server, kể cả khi Board đang lọc.
- **Chuyển tiếp:** Forms, Calendar, Goals → M9; Plan, Timeline, Capacity → M10. Inbox đã hoãn, chưa gán milestone.

---

### M6 — Jira-Grade Integration Plugin SDK, LDAP & Enterprise SSO (`crates/integration-sdk` + `crates/integration-ldap`)
*Xây nền tảng Plugin / App Ecosystem chuẩn Jira (có UI Extension Slots + Apps Hub) cho mọi tích hợp nội bộ/bên thứ 3, triển khai trước khối Identity doanh nghiệp (LDAP / AD & OIDC SSO).*

- [x] **Plugin / Integration Platform SDK (`crates/integration-sdk`):**
  - Định nghĩa bộ trait chuẩn không phụ thuộc `app`:
    - `IntegrationPlugin` (metadata: `id`, `name`, `category`, `version`, JSON config schema, `health_check()`, delivery/sync logs).
    - `DirectoryProvider` (xác thực user, đồng bộ user & group).
    - `WikiProvider` (tìm kiếm/liên kết/tạo trang wiki ngoài).
    - `ScmProvider` (đồng bộ repo/MR/pipeline/deployments, tạo branch/MR, verify & chuẩn hóa webhook).
    - `ChatProvider` (gửi thông báo, unfurl link issue, xử lý slash commands).
    - `MailIngestProvider` (biến email đến thành issue/comment).
  - **UI Extension Points & Automation Hooks (giống Jira Connect / Forge lite):** Plugin khai báo được **UI Slots** (panel trên *Issue Detail*, tab trên *Project Sidebar*, nút trong *Issue Actions menu*) và đăng ký thêm **Action mới cho Automation Rules**.
  - Lớp hạ tầng **Self-Hosted nội bộ** dùng chung: HTTP/TLS client hỗ trợ **Custom Root CA PEM / self-signed TLS**, SSRF policy có whitelist mạng LAN/private IP do Admin cấu hình, mã hóa bí mật (AES-256-GCM / `APP_KEY`), và **OAuth 2.0 Apps (3LO)** cho phép ứng dụng bên thứ 3 xin quyền truy cập API thay mặt user.
  - **Apps & Integrations Hub (`Admin → Apps & Integrations`):** Danh mục plugin/tích hợp dạng Marketplace nội bộ (lọc theo nhóm *Identity*, *Wiki*, *SCM & CI/CD*, *ChatOps*, *Email*, *Monitoring*), trạng thái bật/tắt theo Org hoặc theo Project, Health Badge và Audit Log.
- [x] **LDAP / Active Directory Plugin Crate (`crates/integration-ldap`) + Generic Enterprise OIDC SSO:** Có LDAP/LDAPS/StartTLS, JIT, sync người dùng/nhóm, break-glass và OIDC discovery/group mapping.
  - **LDAP / AD / FreeIPA:** Kết nối `ldap://`, `ldaps://`, **`StartTLS`** kèm Custom CA; cấu hình Bind DN, Base DN, User/Group Search Filter, phân trang RFC 2696, mapping linh hoạt (`uid`/`sAMAccountName`, `mail`, `displayName`, `title`, `department`, `memberOf` kể cả nested AD groups).
  - **LDAP Authentication & JIT Provisioning:** Đăng nhập bằng tài khoản LDAP (username/email), tự động tạo/cập nhật user vào Organization, luôn giữ **Break-Glass Local Super-Admin Fallback** (chống khóa hệ thống khi LDAP sập).
  - **Scheduled & On-Demand Directory Sync:** Đồng bộ định kỳ Users & LDAP Groups → **Compasify User Groups** (hưởng ngay Project Roles & Permission Schemes qua Group); tự động `suspend` user đã tắt/xóa trên LDAP; Admin UI có **Test Connection**, **Test User Auth**, **Dry-Run Sync Preview**, **Sync Now** live & Sync Audit Log.
  - **Generic Enterprise OIDC SSO:** Hỗ trợ kết nối **Keycloak, Authentik, Azure AD / Entra ID, Okta** tự host qua OIDC Discovery URL + claim mapping nhóm (Group Claims → Compasify Groups).
- **Definition of Done:** Kiểm thử tự động với **OpenLDAP container thật** (đăng nhập, JIT provisioning, đồng bộ Group → Project Role, suspend user, break-glass local admin), test OIDC discovery/login, và Apps Hub quản trị plugin theo chuẩn `integration-sdk`.

---

### M7 — Enterprise Integration Plugin Suite: Self-Hosted Confluence, Self-Hosted GitLab, ChatOps, Mail-to-Issue & CI/Alerts
*Triển khai các crate plugin độc lập cho trọn bộ hệ sinh thái tích hợp thực chiến của doanh nghiệp.*

- [x] **Self-Hosted Confluence Plugin Crate (`crates/integration-confluence`):**
  - Triển khai `WikiProvider` từ `crates/integration-sdk`, tối ưu cho **Confluence Data Center / Server (Self-Hosted)** (custom base URL nội bộ, Custom CA / TLS, **Personal Access Token (PAT)** & Basic Auth).
  - **Cấu hình & Quản trị:** Kết nối nhiều Confluence instance, **Test Connection**, ánh xạ **Confluence Spaces ↔ Compasify Projects** trong Project Settings.
  - **Tích hợp sâu vào quy trình Jira:** **Confluence Pages Panel** trên Issue Detail & Project Sidebar; tìm kiếm CQL & **Link / Unlink Page ↔ Issue** (kèm Remote Issue Link ngược trên Confluence); thẻ preview có cache Redis; **1-click Create Confluence Page** từ Issue / Sprint Retro / Release Notes; và **Confluence → Native Docs Importer** (chuyển trang/Space Confluence + ảnh sang M8 Native Docs).
- [x] **Self-Hosted GitLab Plugin Crate (`crates/integration-gitlab`) + Generic CI/CD & Monitoring Receivers:**
  - Tách & nâng cấp phần GitLab thành crate plugin độc lập triển khai `ScmProvider`, chuyên cho **Self-Hosted GitLab CE/EE** (custom domain nội bộ, Custom CA / self-signed TLS, PAT/Group/Project Token, OAuth, `X-Gitlab-Token`).
  - Duyệt GitLab Groups/Repos qua API v4, ánh xạ **Repos ↔ Projects**, **1-click tự động đăng ký/gỡ Webhook** trên GitLab.
  - **`DevPanel` nâng cấp:** **Create Branch** & **Create Merge Request** trực tiếp từ Issue Detail; hiển thị Branches, Commits, Merge Requests (Draft/Approvals/Conflicts/Merged), **CI/CD Pipelines** và **Environments / Deployments** (Staging/Production); **Smart Commits** (`ORION-42 #time 1h30m #comment ... #in-review`); tùy chọn Bi-directional GitLab Issue Sync.
  - **CI/CD & Alerting Receivers:** Đầu nhận webhook chuẩn cho **Jenkins / GitHub Actions / GitLab CI** (tab *Deployments* trên Project) và **Sentry / Prometheus Alertmanager / Grafana** (tự động tạo Bug/Incident gắn link alert + khử trùng lặp).
- [x] **ChatOps Plugin Crate (`crates/integration-chat`):**
  - Hỗ trợ **Slack, Microsoft Teams, Self-Hosted Mattermost và Discord**:
    - Gửi thông báo theo Project/Rule (issue mới, transition, `@mention`, sprint start/complete, alert).
    - **Link Unfurling** (dán link/key `ORION-42` vào chat tự bung thẻ tóm tắt có quyền xem phù hợp) và **Slash Commands** (`/jira create`, `/jira search`, `/jira mine`).
    - Nút tương tác nhanh ngay trong chat (Assign to me / Transition status / Add comment) và đăng ký action *"Send Chat Message"* vào **Automation Rules**.
- [x] **Email-to-Issue & Reply-by-Email Crate (`crates/integration-mail-ingest`):** Có IMAP polling, inbound webhook, tạo Issue/Comment kèm tệp, `Reply-To` theo cấu hình ingest đang hoạt động của dự án và Smart Link Embeds.
  - Hỗ trợ **IMAP polling** (có TLS/Custom CA cho mail server nội bộ) và **Inbound Mail Webhook**:
    - Gửi email vào địa chỉ project (ví dụ `support@company.com`, `bugs@company.com`) → tự tạo Issue kèm file đính kèm và strip chữ ký/quote.
    - Trả lời (Reply) trực tiếp vào email thông báo của Compasify → khớp `Message-ID` / `In-Reply-To` / `[ORION-42]` để tự thêm **Comment** đúng vào Issue đó!
  - **Smart Link Embeds (TipTap):** Nhận diện & hiển thị thẻ preview gọn đẹp khi dán link **Confluence, GitLab MR, GitHub PR, Figma, Grafana, Sentry** vào Description/Comment/Docs.
- **Definition of Done:** Toàn bộ 4 plugin crates (`integration-confluence`, `integration-gitlab`, `integration-chat`, `integration-mail-ingest`) biên dịch & test độc lập (`cargo test --workspace`), có mock/wiremock test đầy đủ TLS/PAT/Smart Commit/Chat slash/IMAP-to-Issue/Confluence CQL, và hoạt động thống nhất trong **Apps & Integrations Hub**.

---

### M8 — Native Docs / Wiki Module (Plane-Style Knowledge Base)
*Xây dựng hệ thống Docs ngay trong Compasify (tương tự Confluence nhưng liền mạch, tốc độ cao), tham khảo trực tiếp kiến trúc & tính năng của `plane` (`page.py`, `components/pages/`, `packages/editor/`).*

- [x] **Data Model & Phân quyền (`pages`, `project_pages`, `page_versions`, `page_logs`, `page_labels`):**
  - Hỗ trợ cả **Project Docs** (gắn vào từng dự án trên Project Sidebar) và **Global / Workspace Docs** (tri thức dùng chung toàn Organization).
  - Cây trang phân cấp không giới hạn (**Nested Sub-pages** qua `parent_id` + `sort_order` LexoRank), kéo-thả sắp xếp và di chuyển trang giữa các nhánh hoặc sang dự án khác (`moved_to_page` / `moved_to_project` kèm redirect).
  - Kiểm soát truy cập giống Plane + Jira: **`Public` (theo Project Role / Workspace) vs `Private` (chỉ chủ sở hữu & người được share)**, nút **Lock Page (`is_locked` — chống sửa nhầm)**, **Archive / Restore**, **Favorites**, **Labels**, và **Icon/Emoji (`logo_props`) + Cover Color**.
  - Lưu đồng thời **TipTap JSON (`content_json`), HTML (`content_html`) và Plain Text (`content_stripped`)** gắn **PostgreSQL `tsvector` FTS** để tìm kiếm tức thì chung với Issues trên Command Palette (`Cmd/Ctrl + K`).
- [x] **Trình soạn thảo Block Editor & Cộng tác Real-Time:**
  - Nâng cấp TipTap thành **Full Document Editor** chuẩn Plane/Notion:
    - Chế độ **Full-Width / Standard-Width**, thanh toolbar định dạng đầy đủ (headings, callouts, toggle/collapsible blocks, code blocks có highlight, bảng, checklists, nhúng ảnh/video/file đính kèm, mục lục).
    - **Real-Time Multi-Account Collaboration qua Reverb WebSocket:** Hiển thị avatar người đang cùng xem/sửa trang, trạng thái lưu (`Syncing… / Saved / Offline`), tự động đồng bộ thay đổi và hỗ trợ khóa/cảnh báo xung đột (hoặc CRDT Yjs/Loro binary state trong `content_binary`).
    - **Inline Comments & Page Discussion:** Bình luận ở cấp trang hoặc highlight đoạn văn để thảo luận kèm `@mention` đồng đội.
- [x] **Liên kết 2 chiều Docs ↔ Jira Issues (`PageLog` Knowledge Graph — điểm ăn tiền nhất!):** Có embed, Convert Selection to Issue, backlinks và cập nhật Issue Card khi issue thay đổi trong lúc Doc đang mở.
  - Gõ `/` hoặc `#KEY-12` để **nhúng Issue Card sống** ngay trong tài liệu (tự cập nhật Status badge, Priority, Assignee theo thời gian thực).
  - **Bôi đen bất kỳ đoạn text nào trong Doc → 1-click "Create Issue"** (tự tạo Issue mới trong Project, điền Summary/Description và thay bằng Issue Card liên kết ngay tại chỗ!).
  - Theo dõi **`PageLog` (Backlinks & Forward Links):** Trên trang **Issue Detail**, mục **"Linked Docs / Mentioned in Pages"** tự động liệt kê mọi tài liệu đang nhắc tới Issue đó; tương tự giữa các Page có Backlinks liên kết qua lại.
- [x] **Right Navigation Pane chuẩn Plane (4 Tabs chuyên nghiệp):**
  1. **Outline (Table of Contents):** Tự sinh mục lục theo H1/H2/H3 có scroll-spy, click nhảy thẳng tới đề mục.
  2. **Document Info:** Số từ, thời gian đọc ước tính, danh sách người đóng góp (`Contributors`), các Issue & Page liên kết (Backlinks).
  3. **Assets:** Thư viện tập trung toàn bộ ảnh/file đã tải lên trong tài liệu.
  4. **Version History (`page_versions`):** Tự động chụp snapshot theo chu kỳ & trước khi sửa lớn; xem trước bản cũ (read-only diff/preview) và **1-click Restore**.
- [x] **Templates & Export:** Có template dựng sẵn/custom và export MD/HTML/PDF. PDF dùng font nhúng hỗ trợ tiếng Việt và hiển thị ảnh PNG/JPEG/GIF/WebP thuộc tài liệu khi bật kèm tệp.
  - Bộ **Page Templates** dựng sẵn & cho phép team tự lưu template (PRD, Technical RFC, ADR, Sprint Retrospective, Release Notes, Meeting Notes, Incident Postmortem).
  - **Export Page:** Xuất sạch ra **Markdown (`.md`)**, **HTML**, và **PDF** (in ấn/chia sẻ ngoài tổ chức).
- **Definition of Done:** Toàn bộ luồng Docs (tạo cây sub-pages, Public/Private/Lock/Archive, TipTap block editor, nhúng Issue Card & Convert text → Issue, Backlinks hiện trên Issue Detail, 4-tab Right Pane với Outline + Version History Restore, Export MD/HTML/PDF, tìm kiếm chung với Issues) pass integration tests + Playwright E2E đa tài khoản.

---

### Backlog hoãn — chưa gán milestone

- [ ] **Project Tab `Inbox` (Triage Queue — chuyển từ M7, quy hoạch vào M15.2):** Thêm tab vào thanh điều hướng dự án & nút `+` thêm view (`enabled_views`) để duyệt yêu cầu từ Email-to-Issue, ChatOps và nguồn ingest ngoài trước khi đưa vào Backlog/Board. Hỗ trợ **Accept**, **Link / Merge Duplicate**, **Snooze**, **Decline** kèm lý do, lọc theo nguồn/trạng thái và phân quyền theo Project Role. *(Xem phạm vi đầy đủ cùng Customer Portal, SLA & Approvals tại **M15.2**).*

## 6. PHẦN III — MULTI-LENS, MS PROJECT ENGINE & DUAL-NATIVE HUMAN + AGENT PLATFORM (`M9–M11`)

> Triển khai sau khi Phần II (`M5–M8`) đạt chuẩn Production Enterprise hoàn chỉnh.

### M9 — Multi-Lens Workspace: monday.com, ClickUp & Asana Power-Ups

**Kết quả nghiệm thu (2026-12-16):** **M9 đã đóng hoàn chỉnh** cả 5 nhóm tính năng (Dynamic Table Lens, Calendar, My Tasks, Goals/OKRs, Forms) kèm xác minh ghi thật qua API trên Chromium và benchmark phân trang máy chủ với `10.507` issue thật trên PostgreSQL.

- [x] **Dynamic Table / Spreadsheet Lens (monday.com / ClickUp):** Bảng ảo hóa, API phân trang, chỉnh sửa trực tiếp các trường có thể ghi (bao gồm đổi loại issue cùng cấp và hai cột ước tính theo phút), **Formula Columns & Parent/Subtask Roll-up Columns**, Group-by theo các cột hiển thị và Conditional Formatting. Key, thời gian đã ghi từ worklog và giá trị tính toán chỉ đọc.
- [x] **Project Tab `Calendar` & Asana-Style Planning (chuyển tiếp từ M5.1):**
  - **Project Tab `Calendar`:** Tích hợp vào thanh tabs dự án & nút `+` thêm view (`enabled_views`); hiển thị Issues, Sprints và Releases theo lịch Tuần/Tháng, hỗ trợ kéo-thả đổi due date / start date, tạo nhanh Issue trực tiếp trên ô ngày và đồng bộ bộ lọc của dự án.
  - **My Tasks:** Trang tổng hợp công việc cá nhân xuyên dự án với nhóm theo hạn xử lý / trạng thái.
  - **Project Tab `Goals` & Goals / OKRs / Portfolios (chuyển tiếp từ M5.1):** Tích hợp tab `Goals` vào dự án (qua nút `+` thêm view); tạo mục tiêu & Key Results, liên kết trực tiếp với Project, Epic và Issue để tự động cuộn tiến độ (roll-up) lên mục tiêu quý/tổ chức.
- [x] **Project Tab `Forms` & Public Intake Forms (chuyển tiếp từ M5.1):** Tích hợp tab `Forms` vào dự án (qua nút `+` thêm view); trình dựng form (Form Builder) ánh xạ trực tiếp Issue Types, Standard Fields & Custom Fields của dự án (có trường bắt buộc, giá trị mặc định, tệp đính kèm); hỗ trợ link nội bộ hoặc link public để khách hàng/phòng ban khác gửi yêu cầu tự tạo Issue vào đúng Project & Backlog. Tích hợp Inbox sau khi hạng mục hoãn được triển khai.

**Đã sửa sau review:**
- **Goals:** Lọc liên kết Project, Epic và Issue theo quyền xem trước khi tính và trả tiến độ từng liên kết.
- **Forms:** Tạo Issue, ghi metadata tệp và submission trong cùng giao dịch; dọn tệp khi thất bại và chỉ phát sự kiện tạo Issue sau khi commit. Test ép lỗi ghi submission xác nhận không còn Issue hay tệp dư và gửi lại thành công.
- **Dynamic Table:** Khi Inertia cấp trang đầu mới, hủy lượt tải cũ và tải lại các trang tiếp theo kể cả khi số dòng không đổi.

**Xác minh sau sửa (2026-12-16):** `npm run build` / `npm run build:with-wasm` đạt `0` JS chunk `>500 kB`. Integration test M9 trên PostgreSQL đạt **28/28** (`m9_table_lens_test` `12/12`, `m9_calendar_mytasks_test` `4/4`, `m9_goals_test` `4/4`, `m9_forms_test` `8/8`), gồm phân trang hơn 10.000 issue, quyền xem Project riêng tư và rollback Forms.

**Trình duyệt local & Hiệu năng máy chủ thật (2026-12-16):** Đã xác minh trực tiếp trên Chromium + backend thật + PostgreSQL (`compasify_m5_m9_e2e`): đổi Issue Type qua shadcn `<Select>` trong `DynamicTableLens` (`Task → Story`, `PATCH 200`) và lưu `original_estimate_minutes = 95` (`PATCH 200`, hiển thị `1h 35m`) đều bền qua reload toàn trang; tạo Goal và gửi Form tạo Issue thật đều lưu thành công. Với **10.507 issue thật** trong PostgreSQL, `/projects/{id}/issues/table-data` trả đủ 500 dòng/chunk tại `offset=0/500/5000/10000` với độ trễ ổn định **`163.6–195.5 ms`** (`offset=0` cold `1.504 ms`), trong khi DOM ảo hóa chỉ render đúng **29 dòng** (`0 px` tràn ngang).

### M10 — Microsoft Project-Class Scheduling Engine & Interactive Gantt (`crates/compasify-sched` + `crates/compasify-wasm`)
*(Tận dụng/kế thừa trực tiếp các crate lõi MIT/Apache-2.0 từ `plannercraft` cho CPM 1/10 phút, `.mpp`, MSPDI XSD và PDF Gantt Import; kết hợp bổ sung Resource Levelling, EVM & Monte Carlo từ tham khảo `ProjectsCraft`)*

**Trạng thái triển khai (2026-12-15):** 5/5 nhóm checklist đã hoàn tất triển khai và xác minh theo phạm vi R2 (`R2-M10-1`, `R2-M10-2`), bao gồm cả ANSI/EIA-748 EVM S-Curve tích hợp. Dấu `[x]` xác nhận chức năng đã có trong code và đạt nghiệm thu tự động/trình duyệt trong môi trường cục bộ; các phụ thuộc dịch vụ ngoài hoặc Docker chưa bật được ghi nhận rõ là skipped.

- [x] **Pure Rust Scheduling Engine (`crates/compasify-sched` + `crates/compasify-wasm`, dựa trên `plannercraft-core`):** Số nguyên 1/10 phút (zero float drift), Calendar đa tầng (Task ∩ Resource Calendar, cuối tuần, ngày lễ & ngoại lệ lặp), lập lịch xuôi & ngược, `FS/SS/FF/SF` + Lag/Lead, 8 constraints (`ASAP..MFO`), link trên Summary Task, 11 Baselines, Split Tasks (`Stop`/`Resume`), **`explain_date`** và **`what_if`** không ghi dữ liệu; compile sang **`wasm32`** để tính lại ngay trên trình duyệt.
  - **Đã tích hợp:** PlannerCraft `1.0.0-rc.2` tại revision `fdd29bdb3ec47420786574fa3e3798fa36b5c0c1`; `npm run build:with-wasm` đóng gói engine (`0` chunk `>500 kB`) để frontend tải qua `/build/wasm/manifest.json`. Khi WASM không tải được, frontend dùng engine native trong giới hạn của endpoint preview.
  - **Benchmark WASM trên Chromium (`chromium-1254`) & Docker:** Khởi tạo WASM `init 13.0 ms`; 50 tasks `4.6 / 4.5 / 1.7 / 30.1 ms`; 250 tasks `5.0 / 9.1 / 1.8 / 51.8 ms`; 1,000 tasks `9.1 / 21.7 / 4.4 ms`; 2,000 tasks `14.7 / 37.8 / 8.0 ms` (tương ứng `schedule` / `what_if` / `explain_date` / `level_resources`). Luồng WASM smoke trong Docker image bị **skipped** do Docker daemon chưa chạy trong môi trường.
- [x] **Project Tab `Timeline` & Interactive Gantt Canvas (chuyển tiếp từ M5.1):** Tích hợp tab `Timeline` vào thanh tabs dự án & nút `+` thêm view (`enabled_views`) cho chế độ Roadmap theo Epic → Child Issues ngay trong từng Project: trục ngày dương lịch (Day/Week/Month/Quarter), kéo thanh bar đổi ngày, kéo mép đổi duration, kéo nối dependency trực tiếp, Critical Path & Multiple Baselines, tooltip giải thích ngày từ `explain_date`.
  - **Đã triển khai:** Tab theo cấu hình dự án, Gantt Epic → Child Issues, bốn mức zoom, thao tác kéo ngày và nối `blocks` (FS), tô đường găng, `explain_date`, `what_if` không ghi dữ liệu và 11 slot snapshot ngày có thể chọn để so sánh từng slot.
  - **Giới hạn & Xác nhận phạm vi (`R2-M10-1`):** Người dùng đã xác nhận giữ nguyên Timeline UI ở phạm vi `FS` (`blocks`) + snapshot ngày `{id, start, end}` cho M10 (không mở rộng schema/UI chỉnh lịch tuỳ biến, `SS/FF/SF`, lag/lead hay split task trên Issue; engine đầy đủ vẫn nằm trong `compasify-sched`/`ScheduleExchange`).
  - **Đã sửa và xác minh:** Khi chạy trực tiếp backend Windows debug từ `e9c13f3` mà không đặt `RUST_MIN_STACK`, thao tác kéo bar gửi `PATCH` làm worker Tokio tràn stack. Bản sửa dùng mức mặc định 8 MiB cho lần chạy trực tiếp, theo cấu hình Cargo hiện có. Bản build đã sửa đạt 11/11 kiểm thử Chromium khi chạy trực tiếp với `RUST_MIN_STACK` không được đặt.
- [x] **Portfolio Plans & Menu `…` → `Plan` (chuyển tiếp từ M5.1):** Xây dựng mô hình **Plan** cấp Portfolio gom nhiều Project, Team, Release và Epic vào một kế hoạch tổng thể (cross-project timeline, dependency liên dự án, scenario `what_if`, chia sẻ read-only/export); bổ sung lối vào **`Plan`** trong menu `…` của Project header để gắn dự án hiện tại vào một Plan có sẵn hoặc tạo Plan mới.
  - **Đã triển khai:** Tạo/gắn Project từ menu `Plan`, Timeline nhiều Project với dependency `blocks` giữa các Project, bộ lọc Team/Release/Epic, scenario xem trước, chia sẻ chỉ đọc cho thành viên có quyền xem mọi Project nguồn và xuất JSON. Team/Release/Epic là bộ lọc trên các Project nguồn.
  - **Xác minh bổ sung:** `Plans.tsx` đã thay `confirm()` bằng shadcn `AlertDialog` và chuẩn hóa i18n EN/VI; `capacity_portfolio` đạt 1/1.
- [x] **Project Tab `Capacity` & Resource Capacity / Levelling (chuyển tiếp từ M5.1):** Tích hợp tab `Capacity` vào thanh tabs dự án & nút `+` thêm view (`enabled_views`) hiển thị năng lực theo từng thành viên & Team (story points / giờ công theo Sprint hoặc khoảng thời gian, so sánh phân bổ vs sức chứa, cảnh báo quá tải), kết nối với effective-dated rates, Workload Heatmap và Priority-Rule Resource Levelling có preview diff & giải thích.
  - **Đã triển khai:** Năng lực theo thành viên hoặc Team, Sprint hoặc khoảng ngày, giờ/điểm, heatmap và cảnh báo; rates theo ngày hiệu lực và preview leveling theo ưu tiên có diff, nguyên nhân và quá tải chưa giải quyết. Preview lấy rate hiệu lực tại đầu kỳ và không ghi ngày Issue.
  - **Xác minh bổ sung:** Đã chuẩn hóa i18n EN/VI cho `Capacity.tsx`; kiểm thử `capacity_portfolio` (1/1) và `planning_issue_guards` (4/4) đạt.
- [x] **EVM, Monte Carlo & Enterprise Schedule Interop (`crates/compasify-format`, kế thừa `plannercraft-mpp` / `mspdi` / `pdfimport` / `pdf`):**
  - [x] Đọc trực tiếp file nhị phân **Microsoft Project `.mpp` / `.mpt` (MPP14: Project 2010–2021 & M365)** bằng pure Rust.
  - [x] Đọc/ghi **MSPDI `.xml`** với `Extras` và chế độ strict dùng XSD tin cậy qua `PLANNING_MSPDI_XSD`. Compose mặc định chưa cấp tệp XSD này.
  - [x] Đọc/ghi **Primavera P6 `.xer`** cho một Project với lịch tuần.
  - [x] **PDF Gantt Importer:** Dựng lại lịch chạy CPM từ bảng tiến độ và mũi tên dependency có thể trích xuất trong PDF. Chưa hỗ trợ OCR.
  - [x] Xuất **Vector PDF Gantt**, SVG Gantt và HTML Executive Report.
  - [x] **Monte Carlo PERT** với seed cố định, `P10/P50/P80/P90`, Histogram và Tornado.
  - [x] **ANSI/EIA-748 EVM S-Curve tích hợp:** Project EVM (`src/http/handlers/planning/evm.rs`, `exchange.rs`, `/api/v1/projects/{project}/schedule/evm`, `ScheduleExchange.tsx`) kết nối `ScheduleBaseline` / ngày Issue, ước lượng chỉ tính leaf task, `CapacityRate.hourly_cents` và `Worklog` qua `compasify_format::evm::earned_value`; bắt buộc quyền `ProjectPolicy::administer`, lọc qua `IssueSecurityService` + loại `Trash`, kèm chẩn đoán fallback khi thiếu baseline hoặc đơn giá (`unbaselined` / `unpriced`).
  - **Phạm vi import (`R2-M10-2`):** Người dùng đã xác nhận giữ `ScheduleExchange` import ở chế độ sandbox cô lập để xem trước, phân tích và xuất lại (không tự động tạo hoặc ghi đè Issue Compasify).
  - **Dịch vụ ngoài (skipped):** Kiểm chứng `.xer` trực tiếp trên Primavera P6 thật vẫn ở trạng thái **skipped** do dịch vụ ngoài chưa cấu hình trong môi trường.

**Bằng chứng nghiệm thu (2026-12-15):** UI polish hoàn tất (`Plans.tsx` dùng shadcn `AlertDialog`, `ScheduleExchange.tsx` dùng shadcn `Select`, đồng bộ khóa i18n EN/VI trên `Timeline`, `Plans`, `Capacity`, `ScheduleExchange`). Kiểm thử Rust/PostgreSQL: `schedule_exchange` `3/3`, `capacity_portfolio` `1/1`, `planning_issue_guards` `4/4`, các crate planning `37` passed (`2` ignored theo biến môi trường MPP/XSD). Frontend & WASM: `npm run build:with-wasm` (`0` chunk `>500 kB`), `203/203` frontend tests tại mốc đóng M10, benchmark WASM trên `chromium-1254` đạt; Docker WASM smoke và xác minh Primavera P6 thật bị skipped do môi trường.

**Sửa sau review:** REST kiểm tra phạm vi token trên tất cả Project nguồn của Portfolio Plan và cả hai đầu của dependency. Web Timeline, Plans, Capacity, EVM và baseline loại issue trong Trash. Trên PostgreSQL riêng, 17/17 kiểm thử HTTP trước đó cùng các test mở rộng (`m10_5_api_parity_and_safety`, `m5_1_project_header_and_views`, `planning_issue_guards` 4/4, `schedule_exchange` 3/3, `capacity_portfolio` 1/1) đều đạt.

### M10.5 — Core Hardening & Pre-M11 Readiness *(Gate bắt buộc trước khi triển khai M11)*
*Chốt chặt các lỗ hổng nền tảng của lõi (API/Domain parity, an toàn sự kiện, bảo mật xác thực, trải nghiệm PM hằng ngày và nợ nghiệm thu M5–M10) để M11 (Autonomous Agent Platform) và M12 (Sync Engine) chạy trên một lõi sạch, không trùng logic và an toàn cấp Production.*

**Kết quả triển khai & nghiệm thu hoàn tất (2026-12-16):** Đã đóng toàn bộ Gate M10.5 gồm API Parity & Safety (`m10_5_api_parity_and_safety` `23/23`), Auth/MFA/Scoped Tokens (`m10_5_auth_mfa_and_scoped_tokens` `6/6`), Daily PM Core Polish (`m10_5_daily_core_polish` `5/5`), Frontend Bundle Splitting (`0` JS chunk `>500 kB` trên `npm run build` & `npm run build:with-wasm`), và toàn bộ nợ nghiệm thu M5–M10 (`231` Rust tests PASS / `0` fail / `3` ignored live probes + Chromium E2E M5/M8/M9 PASS; `m6_openldap_docker` `1/1` đã PASS từ 12/12/2026, skipped chạy lại hôm nay do Docker Desktop tắt).

- [x] **Domain Actions & REST API v1 Parity (phủ đủ M0–M10):**
  - Tách và chuẩn hóa các **Domain Actions (`src/actions/`)** dùng chung cho cả Inertia UI, REST API v1 và MCP/Agent tương lai — tránh lặp business logic, lệch phân quyền hoặc bỏ sót Audit Log.
  - Mở rộng **REST API v1 & OpenAPI 3.1** từ phạm vi hiện tại (`M0–M4`) để bao phủ trọn bộ bề mặt cốt lõi: **M8 Native Docs** (`pages`, `versions`, `comments`, `issue_links`), **Issue Attachments / Links / Watchers / Sub-tasks / Transition metadata**, **M9 (Goals, Key Results, Forms, Calendar)** và **M10 (Plans, Baselines, Capacity, `what_if`, `explain_date`)**.
- [x] **Event Spine Safety, Idempotency & API Rate Limiting:**
  - Gắn **`actor_type`** (`human`, `agent`, `automation`, `sync`) và `correlation_id` nhất quán cho mọi Domain Event & Audit Log để **chặn vòng lặp tự kích hoạt vô hạn** giữa Automation Rules, AI Agents và Sync Engine.
  - Bổ sung middleware **`Idempotency-Key`** cho toàn bộ endpoint ghi (`POST/PATCH`) để Agent & Sync retry an toàn không tạo dữ liệu trùng.
  - Bổ sung **API Rate Limiting** cấu hình được theo Token / Actor / IP để bảo vệ hệ thống khi Agent gọi lưu lượng cao.
- [x] **Core Auth Security (2FA/MFA & Project-Scoped Tokens):**
  - Bổ sung **2FA / TOTP (MFA)** kèm mã dự phòng (recovery codes), tùy chọn bắt buộc 2FA ở cấp Organization và quản lý/thu hồi phiên đăng nhập đang hoạt động.
  - Nâng cấp `PersonalApiToken` hỗ trợ **Project-Scoped & Fine-Grained Capabilities** (giới hạn token chỉ đọc/ghi trong danh sách Project chỉ định thay vì toàn bộ tài khoản) — làm tiền đề an toàn cho Agent Token ở M11.
  - Phạm vi token trên Portfolio Plans và dependency liên Project: xem kết quả review và kiểm thử hồi quy tại M10.
- [x] **Daily PM Core Polish (cho cả Con người & AI Agent):**
  - **Issue Templates:** Mẫu cấu trúc mô tả & trường mặc định theo từng Issue Type (`Bug`, `Story`, `Task`, `RFC`...) tương tự Page Templates (M8).
  - **Lightweight Issue Checklists / DoD:** Danh sách kiểm tra gọn nhẹ ngay trong Issue (tiến độ `x/y`, kéo-thả sắp xếp, chuyển item thành Sub-task khi cần) phục vụ Acceptance Criteria của người dùng và bước kiểm duyệt của QA/Review Agent.
  - **Personal Notification Inbox & Digest Preferences:** Trang thông báo cá nhân có lọc *Unread / Mentions / Assigned to me*, *Mark all as read*, *Mute thread*, cùng tùy chọn kênh nhận (*In-app / Instant Email / Daily Digest*).
  - **Soft-Delete / Trash Recovery & Pluggable Storage:** Đảm bảo cơ chế **Trash / Khôi phục an toàn** chống mất dữ liệu do xóa nhầm (Issues, Docs, Attachments), cùng tầng lưu trữ tệp hỗ trợ **Local Disk & S3-compatible (MinIO/R2/S3)** có kiểm tra quota và MIME/magic-bytes.
- [x] **Đóng dứt điểm nợ nghiệm thu M5–M10 & Frontend Bundle Optimization:** *(Đã hoàn tất 2026-12-16: đóng toàn bộ nợ nghiệm thu M5–M10 gồm Chromium visual/a11y Light/Dark + EN/VI 36/36 màn hình + laptop 13" M5, `74/74` M6 + OpenLDAP Docker `1/1` đã PASS trước đó [skipped chạy lại do Docker Desktop đang tắt], `53` pass M7 plugin crates & integration, Chromium E2E đa tài khoản M8, ghi thật PATCH + benchmark máy chủ `10.507` issue M9, M10 theo phạm vi R2, và `0` JS chunk `>500 kB` trong `npm run build` / `npm run build:with-wasm`.)*
  - Hoàn tất các hạng mục nghiệm thu còn mở của **M5–M9** (Light/Dark + EN/VI visual/a11y audit, OpenLDAP/OIDC container test, kiểm chứng bộ plugin M7, Playwright E2E đa tài khoản M8, xác minh ghi thật & đo hiệu năng server M9) và **đóng hoàn chỉnh M10**.
  - Tách **Frontend Code-Splitting / Lazy Routes** để xử lý cảnh báo chunk vượt `500 kB` trước khi thêm giao diện của M11–M16.
- **Definition of Done:** REST API v1 phủ 100% thực thể core M0–M10 kèm integration tests; kiểm chứng `Idempotency-Key`, rate limiting, `actor_type` anti-loop, 2FA/TOTP và Project-scoped token hoạt động đúng; Issue Templates, Checklists, Notification Inbox và Trash Recovery pass feature tests; M5–M10 đạt trạng thái nghiệm thu hoàn tất và build frontend sạch cảnh báo chunk lớn.

### M11 — Dual-Native Human + Agent Operating Platform (`crates/compasify-mcp`, `apps/compasify-cli` & Core Agent Primitives) — *(Trọng tâm chiến lược)*
*Thiết kế Compasify từ lõi thành **nền tảng vận hành song hành cho cả Con người và AI Agent**. Không hardcode một kịch bản đơn lẻ (như chỉ viết code), mà xây dựng **bộ cơ chế nền tảng tổng quát** để mọi đội ngũ Agent (PM Agent, Coding Agent, QA/Testing Agent, Review Agent, DevOps/Deploy Agent, Sales/Support Agent…) có thể tự đọc tài liệu từ Docs, lưu Project Memory, nhận việc, phân rã task, bàn giao cho nhau và phối hợp có kiểm soát với con người trên chính các Workflows & Issues chuẩn của Compasify.*

> **Tiến độ (2026-12-16 — Hoàn tất toàn bộ M11 Work Protocol & Dual-Surface Parity):**
> - **R2-M11-1 (Guarded Issue Execution):** Đã bật `ISSUE_EFFECTS_ADMITTED = true` cho thực thi có kiểm soát (`Summary`, `Comment`, `Transition`) và thực thi continuation đã được phê duyệt (`claim` → `commands`) dưới lease còn hiệu lực, `review_is_current`, nguồn gốc `ActorType::Agent`, cơ chế bù trừ rollback tóm tắt và giới hạn budget/circuit breaker.
> - **R2-M11-2 (Runner Suggestion Handoff):** Đã triển khai luồng chuyển tiếp từ `agent_runner_suggestions` sang `agent_run_approvals` / hộp thư Preview (`2026_12_15_000005_link_agent_runner_suggestions.rs`, `agent_runner::finish` + `tick` nối lại continuation, thẻ gợi ý Preview + dismiss trên `AgentRuns.tsx`, đã bản địa hóa `"Stale"` / `"Copy"`).
> - **M11 Work Protocol & Parity (2026-12-16):** Đã hoàn tất 3 hạng mục còn lại của M11:
>   1. **First-Class Agent Identities:** `@mention` Agent trong Comment Issue & Comment Doc (tìm theo tên/kỹ năng, trả về `is_agent` + `skills`, ẩn agent bị thu hồi) và Auto-Assignee qua post-function `assign_to_agent` trong Workflow Engine & action `assign` (`mode: "agent"`) trong Automation Rules (tôn trọng quyền `AssignableUser`, sponsor hoạt động và công tắc runtime).
>   2. **General-Purpose Work Protocol:** Định tuyến đủ 7 loại sự kiện (`issue.assigned`, `issue.transitioned`, `comment.mentioned`, `doc.updated`, `approval.resolved`, `schedule.triggered`, hợp đồng `deal.won` sẵn sàng cho M14 CRM) vào hàng đợi hợp nhất (`agent_deliveries` + `agent_signal_deliveries`), luồng SSE có xác thực `GET /api/v1/agent-events/stream` (hỗ trợ `Last-Event-ID` & `?once=true`), Push Webhook ký HMAC-SHA256 + kiểm soát SSRF (`/api/v1/agent-events/webhook` + `/test`), và mở rộng `HandoffContract` hỗ trợ `inputs` cùng bằng chứng `pr_link` / `doc_link` (tương thích ngược v1).
>   3. **MCP, HTTP `/mcp` & CLI Parity:** Bổ sung REST API v1 (`GET /projects/{project}/workflows`, `GET /issues/{key}/dev-links`, `GET /projects/{project}/apps/tools`), mở rộng `crates/compasify-mcp` (`work_tools.rs` + `docs_tools.rs` + 7 loại sự kiện + `stream_events`), mở rộng Streamable HTTP `/mcp` (`project_workflows`, `issue_dev_links`, `project_app_tools`, `schedule_evm`, cùng nhóm `docs_*` phân quyền theo scope), và bổ sung lệnh `compasify-cli stream [--once] [--last-event-id <id>]`.
> - **Bằng chứng xác minh:** `cargo check --lib --no-default-features` PASS; `cargo check --lib` PASS; `rustfmt --edition 2024 --check` PASS trên toàn bộ 27 file M11; `compasify-agent-runtime` `7/7`; `compasify-mcp` `12/12` (mặc định) & `8/8` (`--no-default-features`); `compasify-cli` `10` passed / `1` ignored; `agent_work_protocol_and_parity` `4/4`; `agent_runs` `4/4`; `agent_approvals` `3/3`; `agent_limits` `5/5`; `project_memory_assistant` `9/9`; `m10_5_api_parity_and_safety` `23/23`; `m4_automation` `9/9`. Provider Ollama/OpenAI thật chưa cấu hình trong môi trường test (được kiểm thử bằng mock có kiểm soát).

#### Quyết định kiến trúc M11: Agent Runtime tùy chọn

- Tách logic điều phối độc lập khỏi HTTP/ORM vào crate nội bộ `crates/compasify-agent-runtime`. Runtime giữ hợp đồng lệnh, trạng thái/chính sách, chống lặp và giới hạn; các pha sau đưa logic duyệt, retry và provider vào ranh giới này. Compasify vẫn sở hữu phân quyền issue/project, khóa giao dịch, lịch sử và thao tác ghi; crate không thể tự truy cập DB hoặc lách kiểm tra quyền. `compasify-mcp` và CLI hiện hữu không đồng nghĩa với việc bật AI.
- Cài đặt Agent Runtime có ở cấp **dự án** và **người dùng**, đều **mặc định bật** để giữ tương thích. Dự án tắt là quyền phủ quyết cho cả dự án; người dùng tắt không nhận tính năng runtime cá nhân và các agent do họ bảo trợ không được tiếp tục nhận hoặc thực hiện run. Người dùng không thể ghi đè lựa chọn tắt của dự án. Không xóa database, lịch sử, hay tắt Board/Backlog/Issues và automation thông thường.
- Bản self-hosted có thể bỏ Cargo feature `agent-runtime`; gỡ feature không được bật ngầm đường khác tới M11. Mặc định bật chỉ làm tính năng khả dụng: không tự cấu hình provider, không tự gửi dữ liệu ra ngoài, và giữ các guard phân quyền/lease/duyệt trước mọi thao tác ghi Issue.
- Thực hiện tách crate và công tắc trước Phase 2; các pha 2–4 tái sử dụng cùng cổng chặn phía máy chủ trước lúc nhận việc và trước hiệu ứng. Đã kiểm tra cả hai kiểu build (có/không feature), cả hai công tắc, không hồi sinh run cũ sau khi bật lại, và giữ tương thích với thao tác người dùng.

- [x] **First-Class Agent Identities (`agent_accounts`):** *(Đã hoàn tất & xác minh `agent_work_protocol_and_parity` `4/4`, `m10_5_api_parity_and_safety` `23/23`: `agent_accounts`, nhãn `Agent`, `skills`, `sponsor_id`, thu hồi `revoked_at`, role/permission scheme, gán Issue & watcher, `@mention` Agent trong Comment Issue/Doc theo tên hoặc kỹ năng, và Auto-Assignee qua Workflow `assign_to_agent` & Automation `mode: "agent"`).*
  - Agent là một thực thể actor chính thức trong Organization/Project ngang hàng với User thật: có hồ sơ định danh, nhãn `Agent`, danh sách khả năng (**Capabilities / Skills Tags**), **Human Sponsor/Owner** chịu trách nhiệm, thuộc Team/Project Role và chịu ràng buộc 100% bởi **Jira Permission Schemes & Issue Security**.
  - Con người hoặc Agent khác có thể **Assign Issue**, **`@mention` trong Comment/Doc**, thêm làm **Watcher** hoặc cấu hình làm **Auto-Assignee** trong Workflow/Automation Rules giống hệt đồng nghiệp thật.
- [x] **General-Purpose Work Protocol (Event Bus, Claim/Lease & Structured Handoffs):** *(Đã hoàn tất & xác minh `agent_work_protocol_and_parity` `4/4`, `agent_runs` `4/4`, `agent_approvals` `3/3`, `agent_limits` `5/5`: đủ 7 loại sự kiện gồm hợp đồng `deal.won` sẵn sàng cho M14 CRM, Pull queue + Authenticated SSE `/api/v1/agent-events/stream` + Push Webhook ký HMAC-SHA256 có SSRF guard, `claim_work`/lease/heartbeat, loop guard, circuit breaker, và `HandoffContract` hỗ trợ `inputs` + `pr_link`/`doc_link`/attachments).*
  - **Agent Event Subscriptions & Work Queue:** Mọi sự kiện vận hành (`issue.assigned`, `issue.transitioned`, `comment.mentioned`, `doc.updated`, `approval.resolved`, `deal.won`, `schedule.triggered`) được định tuyến vào **Agent Work Queue** (hỗ trợ cả **Push Webhook / SSE** lẫn **Pull qua MCP / REST API**).
  - **Claim, Lease, Heartbeat & Loop Guard:** Cơ chế `claim_work(lease_ttl)` + `heartbeat` đảm bảo nhiều Agent chạy song song không dẫm chân lên cùng một Issue; hỗ trợ `idempotency_key`, tự nhả việc khi hết lease, giới hạn độ sâu chuỗi bàn giao (**`max_handoff_hops` / Loop Guard**) chống hai Agent ping-pong vô tận và **Circuit Breaker** theo hạn mức token/lỗi.
  - **Structured Handoff Contracts & Evidence Artifacts:** Thay vì gắn cứng quy trình, mỗi Workflow Transition có thể khai báo **Handoff Schema** (đầu vào cần đọc + đầu ra bắt buộc như Spec Doc, PR/MR link, Test Report, Diff summary, Checklist) để một Agent (ví dụ PM Agent) tự đọc yêu cầu → phân rã Epic/Sub-tasks → gán cho Agent thực thi (Coding) → chuyển trạng thái bàn giao tiếp cho Agent kiểm thử/review/deploy hoàn toàn theo cấu hình Workflow của từng dự án.
- [x] **Persistent Project & Workspace Memory Layer (`project_memories`):** *(Đã triển khai & xác minh `project_memory_assistant` `9/9`: 6 phân loại, độ tin cậy, TTL, pin, duyệt độc lập, lọc quyền nguồn, Context Pack & soạn nháp Ollama theo mock; tìm kiếm ngữ nghĩa `pgvector` được theo dõi tại M16).*
  - Xây dựng kho **Memory có cấu trúc & bền vững** ở 3 tầng (*Workspace / Project / Issue*), phân loại rõ (`Architecture & ADR`, `Conventions & Rules`, `Runbook`, `Domain Facts`, `Lessons Learned`, `Active Context`), có mức độ tin cậy, versioning, `source_ref` (trỏ về Issue/Doc/PR phát sinh) và chính sách tự hết hạn/lưu trữ.
  - **Liên thông chặt với M8 Native Docs:** Cung cấp API/MCP truy xuất **Context Pack** (kết hợp cây Docs liên quan + Project Memory được ghim + lịch sử Issue/Sub-tasks + tìm kiếm FTS/semantic) giúp Agent mới vào phiên không bị mất ngữ cảnh, và cho phép Agent ghi đề xuất cập nhật Memory/Docs sau khi hoàn thành việc.
  - **Minh bạch hoàn toàn cho con người:** Tab **Project Memory** trên UI cho phép thành viên xem, tìm kiếm, duyệt, ghim (`pin`), chỉnh sửa hoặc thu hồi từng mục Memory mà Agent đã lưu.
- [x] **Human-in-the-Loop (HITL) Guardrails, Approval Gates & Full Audit Replay:** *(Đã triển khai & xác minh theo `R2-M11-1` & `R2-M11-2`: `ISSUE_EFFECTS_ADMITTED = true` có kiểm soát cho `Summary`/`Comment`/`Transition`, `agent_run_approvals`, continuation resume, handoff `agent_runner_suggestions` → `agent_run_approvals` / Preview inbox, `Pause`/`Cancel`/`Rollback` tóm tắt & run ledger HMAC; `agent_runs` `4/4`, `agent_approvals` `3/3`, `agent_limits` `5/5`).*
  - **Autonomy Policy Matrix:** Cấu hình chi tiết mức tự chủ theo từng Agent, Project và loại hành động: `Auto-Execute`, `Propose / Dry-Run Only` hoặc `Require Human Approval`.
  - **Unified Approval Gates:** Khi Agent chạm bước rủi ro cao (ví dụ Deploy Production, sửa Workflow/Permission, duyệt chi ngân sách, gửi phản hồi ra khách hàng), hệ thống tự tạm dừng run, đẩy bản xem trước (diff + lý do + evidence) vào **Approval Queue** để con người 1-click *Approve / Request Changes / Reject*, rồi tự nối lại trạng thái.
  - **Agent Run Ledger & Live Control:** Theo dõi mọi phiên làm việc của Agent ngay trên Activity Stream & Agent Console (trigger, Docs/Memories đã đọc, tool calls, artifacts, thời lượng, ước tính chi phí) kèm nút **Pause / Cancel / Rollback** tức thì.
- [x] **Permission-Aware MCP Server (`crates/compasify-mcp`), CLI (`apps/compasify-cli`) & Dual-Surface Parity:** *(Đã hoàn tất & xác minh `compasify-mcp` `12/12` + `8/8` `--no-default-features`, `compasify-agent-runtime` `7/7`, `compasify-cli` `10` passed / `1` ignored, `agent_work_protocol_and_parity` `4/4`: đồng bộ đầy đủ stdio MCP, Streamable HTTP `/mcp` và `compasify-cli` gồm `stream` SSE qua Issues/Sub-tasks/Comments/Transitions, Native Docs read/write/search, Workflows & Handoff Schemas, DevPanel/Confluence/GitLab links, CPM/What-If/Explain-Date/EVM, M13 App/Tool discovery và Agent Webhook, cùng built-in `agent_runner` với Ollama/OpenAI BYOK qua mock).*
  - Giao thức **MCP (Streamable HTTP & stdio)** và **CLI** xác thực bằng Scoped API/Agent Token, hỗ trợ batch & `dry_run`, phơi bày trọn vẹn năng lực của Compasify (JQL, Issues/Sub-tasks, Workflows/Transitions, Native Docs, Project Memory, DevPanel/Confluence/GitLab, CPM/What-If/EVM, và các **User-Uploaded Tools ở M13**).
  - **Runtime-Agnostic:** Kết nối trực tiếp mọi Agent harness bên ngoài (Claude Code, Codex, Antigravity, OpenHands, LangGraph, CrewAI, n8n, custom workers nội bộ) song song với tùy chọn **Built-in Triggered Agent Runners** (BYOK Cloud LLM hoặc **Local Ollama/vLLM** cho môi trường Self-Hosted air-gapped).

---

## 7. PHẦN IV — MIGRATION TỪ ĐỐI THỦ, NỀN TẢNG USER APPS, CRM & ENTERPRISE WORK OS (`M12–M16`)

> Giai đoạn mở khóa tăng trưởng thực chiến: **kéo dữ liệu & dự án mượt từ Redmine và các đối thủ (M12)**, **cho phép người dùng tự upload App/Tool mở rộng hệ thống cho cả Người lẫn Agent (M13)**, **nối liền Sales Pipeline kiểu Pipedrive sang Delivery (M14)**, và **hoàn thiện các module Enterprise Opt-in không gây phình giao diện (M15–M16)**.

### Tổng quan lộ trình Phần IV

| Milestone | Trọng tâm chiến lược | Nguồn tham khảo & Chuẩn kỹ thuật |
| :--- | :--- | :--- |
| **M12** | **Redmine Project Sync & Universal Competitor Migration Hub** | Redmine REST API + DB Importer, Jira API, Linear, GitHub/GitLab, Trello, Asana, ClickUp, monday.com, YouTrack, OpenProject, Plane |
| **M13** | **User-Uploadable App & Custom Tool Platform** | WASM Component Model (WIT / Wasmtime), Sandboxed Iframe + CSP JSON-RPC, Jira Forge, Linear Apps, MCP Apps UI |
| **M14** | **Pipedrive-Inspired CRM & Zero-Friction Sales-to-Delivery** | Pipedrive (Visual Pipelines, Activity-Based Selling, Deal Rotting, Smart Docs) nối thẳng vào M5 Blueprints, M8 Docs & M11 Memory |
| **M15** | **Opt-in Enterprise Modules: Discovery, ITSM/SLA, Financials & PMO** | Jira Product Discovery, Linear, Plane (`DeployBoard`), Basecamp Shape Up, Jira Service Management, OpenProject, ClickUp, Asana, Wrike |
| **M16** | **Enterprise Scale Governance, SCIM 2.0, Sandboxed Guests & Semantic Fleet** | RFC 7643/7644 SCIM 2.0, `pgvector`, Multi-Agent Org Governance, Self-Hosted Local Ollama/vLLM |

---

### M12 — Redmine Project Sync & Universal Competitor Migration/Sync Hub (`crates/integration-sync` + `crates/sync-redmine` + `crates/sync-jira`)
*Giải quyết rào cản chuyển đổi lớn nhất của doanh nghiệp: đưa dự án từ **Redmine** (ưu tiên #1) và các nền tảng PM đối thủ sang Compasify an toàn, giữ trọn lịch sử, hỗ trợ chạy song song trước khi cắt chuyển hoàn toàn.*

> **Tiến độ 2026-12-16 (Hoàn tất toàn bộ M12 — Live Redmine Bi-Directional, Deep REST Extras & DB-Managed Connectors):**
> - **M12 Live Bi-Directional & Deep REST Sync:** Bổ sung transport ghi ngược REST có kiểm soát SSRF + `Gate` + khóa lạc quan `lock_version` (`sync_redmine::Client::live_issue`/`update_issue`, `wiki_pages`, `time_entries`, `staged::StagedAttachment`/`done_ratio`), động cơ đồng bộ 2 chiều thực (`crates/compasify-enterprise/src/actions/sync/exchange/live.rs`, bảng `sync_live_exchange_{configs,baselines,conflicts}` song song và không ảnh hưởng `bridge::Sandbox`), `POST /admin/sync/redmine/{id}/import/extras` đồng bộ idempotent Wiki Pages → M8 Native Docs (cây cha-con), Time Entries → Worklogs, Attachments → FileStorage, bảo toàn `delay_days` trên quan hệ `precedes` → M10 Gantt, và sửa route chuyển hướng `/legacy/redmine/{connection_id}/issues/{source_id}` hỗ trợ cả staged import lẫn graph import.
> - **M12.2 DB-Managed Profiles & Collaboration Bi-Directional:** Bổ sung bảng `sync_connector_profiles` mã hóa AES-256-GCM qua `app_secret_cipher()` cùng CRUD `/admin/sync/profiles/{provider}` (tự hợp nhất với env profiles), mở rộng projection `description`/`labels` trong `catalog/domain.rs`, và bổ sung ghi ngược trạng thái/nhãn/comment + hàng đợi xung đột cho Linear, GitHub, GitLab (`push_update` + `collaboration/live.rs` + `/admin/sync/catalog/{provider}/{alias}/bidirectional/*`).
> - **Bằng chứng xác minh:** `live_sync` `2/2` PASS (máy chủ HTTP Redmine 6.1.7 mock toàn phần: connect/approve/scan/staged import/re-apply 0 trùng/`delay_days=3`/extras Wiki+Worklog+Attachment/legacy redirect/live bi-directional push-pull-conflict-resolve + DB profiles & Linear bi-directional); `conflicts` `11/11` PASS; nền `project_sync` `89 passed, 0 failed, 2 ignored` (2 fixture snapshot PG/MySQL/USTAR ngoài env vẫn bị ignore); cập nhật `RedmineConflicts.tsx` hiển thị trạng thái Live EN/VI.
>
> *Lịch sử các pha 2026-12-13..2026-12-15:* [Pha 01](../plans/261213-1134-m12-redmine-sync-migration-hub/phase-01-start.md) đến [Pha 10](../plans/261213-1134-m12-redmine-sync-migration-hub/phase-10-connector-catalog.md) hoàn tất lõi đồ thị, mapping wizard, Redmine REST & snapshot v1 (`compasify_snapshot_v1`), `bridge::Sandbox`, Jira/Linear/GitHub/GitLab & 7 catalog connectors, cùng `Admin/Integrations.tsx` (`JiraArchiveImporter.tsx`) gating theo `sync-jira`.

- [x] **Unified Migration & Bi-Directional Sync Engine (`crates/integration-sync`):** *(Đã hoàn tất & xác minh `integration-sync` `13/13`, `conflicts` `11/11`, `live_sync` `2/2`, `project_sync` `91` passed: đủ 3 chế độ Cutover, One-Way Mirror và Live Bi-Directional với 4 chiến lược `source_wins` / `compasify_wins` / `last_write_wins` / `queue`, Mapping Wizard, Dry-Run, Checkpoint Resume và Reconciliation Report).*
  - **Canonical Sync Graph & ID Translation Ledger (`external_entity_mappings`):** Lưu ánh xạ bền vững `(connection_id, source_entity_type, source_id) ↔ compasify_entity_id` kèm `source_updated_at` và checksum nội dung để chạy **Idempotent Incremental Sync** (đồng bộ tăng trưởng định kỳ, tuyệt đối không tạo bản ghi trùng).
  - **3 Chế độ vận hành linh hoạt:**
    1. *One-Time Cutover Migration* (chuyển hẳn một lần có kiểm tra đối soát).
    2. *Continuous One-Way Mirror* (đồng bộ tăng trưởng một chiều trong giai đoạn đội ngũ chuyển giao dần).
    3. *Bi-Directional Sync* (đồng bộ 2 chiều với chiến lược xử lý xung đột cấu hình được: `Source-Wins`, `Compasify-Wins`, `Last-Write-Wins` hoặc đẩy vào **Conflict Resolution Queue**).
  - **Mapping Wizard, Dry-Run Preflight & Checkpoint Resume:** Trình hướng dẫn cấu hình ánh xạ User/Role/Status/Tracker/Priority/Custom Fields; chạy **Dry-Run Preview** thống kê trước số lượng thực thể tạo/cập nhật/cảnh báo; **Checkpoint & Rate-Limit Backoff** cho phép tiếp tục từ điểm dừng khi mạng lỗi; xuất **Reconciliation Report** đối chiếu 100% số lượng bản ghi sau khi đồng bộ.
- [x] **M12.1 — Redmine Deep Sync Connector (`crates/sync-redmine` — Ưu tiên #1):** *(Đã hoàn tất & xác minh `sync-redmine`, `live_sync` `2/2`, `conflicts` `11/11`, `staged_import` `2/2`, `redmine_acceptance` `5/5`: hỗ trợ HTTPS/Custom CA/HTTP opt-in, API Key/Basic Auth, quản trị/sửa/xóa kết nối, auto-chain scan, staged & graph import đầy đủ issues/parent-child/journals/relations+`delay_days`/attachments/time entries→worklogs/wiki→M8 Native Docs, snapshot `compasify_snapshot_v1`, `/legacy/redmine/{id}/issues/{src}`, và ghi ngược live `PUT /issues/{id}.json` có `lock_version`).*
  - Kết nối mượt **Self-Hosted Redmine** (HTTP/HTTPS + Custom CA TLS, API Key / Basic Auth), chọn đồng bộ từng Project, nhóm Project hoặc toàn bộ cây **Project + Sub-projects**.
  - Đồng bộ theo đúng đồ thị phụ thuộc của Redmine:
    1. *Metadata:* **Trackers** → Issue Types, **Issue Statuses** → Workflow Statuses, **Priorities**, **Activities/Enumerations**, **Custom Fields** (đủ kiểu dữ liệu), **Roles**.
    2. *Cấu trúc dự án:* **Projects & Sub-projects**, **Memberships** (Users/Groups → Project Roles), **Versions / Roadmaps** → Releases/Sprints, **Issue Categories** → Components.
    3. *Nội dung lõi:* **Issues** (kèm Parent-Child hierarchy, `% Done`, Start/Due Date, Estimated Hours, Watchers, Custom Field Values) và **Redmine Wiki Pages** (chuyển đổi cú pháp Textile/Markdown + cấu trúc cha-con sang **M8 Native Docs**).
    4. *Dữ liệu lịch sử & giao dịch:* **Journals / Notes** (lịch sử bình luận & thay đổi trường), **Attachments** (tải file nhị phân gắn đúng Issue/Wiki), **Time Entries** → Worklogs, **Issue Relations** (`blocks`, `precedes` kèm `delay`, `duplicates`, `relates`, `copied_to` liên thông thẳng vào M10 Gantt).
  - **Dual Ingestion Mode (Khắc phục giới hạn REST API của Redmine):**
    - *API Incremental Sync:* Dùng Redmine REST API (`updated_on` + pagination) cho đồng bộ liên tục & song song.
    - *Snapshot / Archive Importer (chuẩn `compasify_snapshot_v1` / USTAR cho Redmine `6.1.7`):* Đọc gói xuất chuẩn hóa từ PostgreSQL/MySQL + tệp đính kèm để bảo toàn tác giả gốc, timestamp lịch sử và Journals.
  - **Legacy Link Preservation:** Lưu `external_key` (`#1234`) và bảng chuyển hướng link cũ sang Issue key mới của Compasify để không gãy tham chiếu trong Git commit, tài liệu và email cũ.
- [x] **M12.2 — Multi-Competitor Import & Sync Connectors (mở rộng trên cùng `crates/integration-sync`):** *(Đã hoàn tất & xác minh `jira_live`, `collaboration_sync`, `catalog_sync`, `live_sync`: hỗ trợ cả hồ sơ env lẫn hồ sơ mã hóa DB `/admin/sync/profiles/{provider}` cho toàn bộ 11 đối thủ Jira/Linear/GitHub/GitLab/Trello/Asana/ClickUp/monday/YouTrack/OpenProject/Plane, projection `description`/`labels`, Jira Archive Importer gating theo `sync-jira`, và đồng bộ 2 chiều trạng thái/nhãn/comment có hàng đợi xung đột cho Linear/GitHub/GitLab).*
  - **Jira Cloud / Data Center / Server Live Sync:** Nâng cấp từ JSON/CSV Importer (M4) lên đồng bộ API trực tiếp (Projects, Epics, Sprints, Issues, Attachments, Comments, Worklogs, Links, Custom Fields).
  - **Linear, GitHub Issues/Projects & GitLab Issues/Epics:** Import đầy đủ kèm tùy chọn đồng bộ 2 chiều trạng thái/nhãn/comment.
  - **Trello, Asana, ClickUp, monday.com, YouTrack, OpenProject & Plane:** Các connector chuẩn hóa dùng chung Mapping Wizard, Dry-Run, Incremental Checkpoint & Reconciliation Report (ưu tiên theo nhu cầu thực tế của khách hàng).
- **Definition of Done:** Đồng bộ thành công một Redmine instance thật (chứa sub-projects, custom fields, relations có delay, attachments, time entries, journals và wiki pages) bằng cả Incremental API Sync và Cutover; chạy sync lặp lại 0 bản ghi trùng; đối soát Reconciliation Report 100% khớp và có test tự động cho `crates/integration-sync` + `crates/sync-redmine`.

---

### M13 — User-Uploadable App & Custom Tool Platform (Extensible Ecosystem)

> **M13 Complete (MVP Phases 00–09 + Post-MVP Platform Extensions) — 2026-12-16:**
> - **M13 MVP (Phases 00–09):** Đã giữ nguyên khóa an toàn MVP (`R2-M13-1` Cranelift prod lock & `R2-M13-2` `HTTP_ACCEPTED = false`) cho hồ sơ `test-cases` & `http-probe`, catalog `12` app `sync-*` mặc định tắt, Ed25519 signing & dual runtime.
> - **M13 Platform Extensions (Verified 2026-12-16):**
>   - **Extended Declarative Manifest (`crates/integration-sdk/src/app_manifest.rs`):** Mở rộng `Capability::{DocsRead, DocsWrite}`, 7 `ExtensionSlot` (`issue_detail_panel`, `project_sidebar_tab`, `issue_action_menu`, `dashboard_gadget`, `custom_field_renderer`, `global_workspace_page`, `interactive_tool_ui`), `ToolSpec` (kèm `ui://` resource URI & `approval_policy`), `events`, `AutomationActionSpec`, `CustomFieldTypeSpec` trong khi giữ nguyên tương thích byte-for-byte cho manifest v1.
>   - **General WASM Tool WIT + Namespaced KV + Remote Companion Apps:** Bổ sung `crates/app-runtime-wasm/wit/tool.wit` (`world app-tool`: `kv`, `outbound`, `context`, `tool`) + `crates/app-runtime-wasm/src/tool.rs`; Namespaced KV Store (`crates/compasify-apps/src/actions/apps/kv.rs`, cách ly `(org_id, app_id, project_id)`, giới hạn 64 KiB/giá trị & 1 MiB/app); Remote Companion Apps (`crates/compasify-apps/src/actions/apps/companions.rs`) với vòng đời `draft → pending_review → approved → disabled`, bí mật ký HMAC-SHA256 mã hóa at-rest, DNS-pinned SSRF guard và JSON-RPC `tools/call`.
>   - **Sandboxed Frontend UI Frame (`resources/js/components/integrations/SandboxedAppFrame.tsx` & `PluginUiSlotRenderer.tsx`):** Iframe `sandbox="allow-scripts allow-forms"` (`referrerPolicy="no-referrer"`, không `allow-same-origin`) hỗ trợ cả 7 UI slots & `ui://` interactive tool UI qua cầu nối JSON-RPC `postMessage` kế thừa Light/Dark theme, EN/VI locale, auto-resize và proxy gọi tool.
>   - **Unified Tool Registry + Org Policy & Observability (`crates/compasify-apps/src/actions/apps/tool_registry.rs`, `src/bridges/automation.rs`, `crates/compasify-agent-runtime/src/mcp.rs`, `src/http/handlers/mcp.rs`):** Đăng ký 1 lần — thực thi thống nhất qua UI/API (`/projects/{project}/apps/tools/invoke`, `/api/v1/projects/{project}/apps/tools/invoke`), Automation Rule (`"invoke_app_tool"` qua `AutomationHost`), và MCP (`invoke_app_tool`), kèm chặn `require_approval` cho AI Agent/MCP (trừ `dry_run`/`preview`), org capability blocklist (`/admin/managed-apps/policy`), quota theo phút/ngày (`429`) và metrics p95 latency / error rate / invocation logs (`/admin/managed-apps/observability`).
> - **Bằng chứng xác minh (2026-12-16):** `integration-sdk` `42/42`, `compasify-agent-runtime` `7/7`, `compasify-mcp` `12/12` (default) & `8/8` (`--no-default-features`), `app_platform` `35/35` (gồm 3 bài test M13 mới trong `tests/app_platform/extensions.rs` kiểm chứng manifest 7 slots, KV isolation/quota, Remote Companion lifecycle + live HMAC server + UI/Automation/MCP unified tools + capability blocklist + 429 quota + observability), `cargo check --lib --no-default-features` 0 lỗi/0 cảnh báo, `npm run types:check` + `vp check` (3 file frontend sửa) + `npm run build` đều xanh.

**Chi tiết triển khai MVP (Phases 01–09):** [Pha 01](../plans/261214-0336-m13-app-platform-and-opt-in-sync/reports/phase-01-contracts.md) (manifest/WIT v1), [Pha 02](../plans/261214-0336-m13-app-platform-and-opt-in-sync/reports/phase-02-lifecycle.md) (catalog, lifecycle, lưu trữ), [Pha 03](../plans/261214-0336-m13-app-platform-and-opt-in-sync/reports/phase-03-sync-apps.md) (12 app `sync-*` mặc định tắt), [Pha 04](../plans/261214-0336-m13-app-platform-and-opt-in-sync/reports/phase-04-package-review.md) (gói ký Ed25519 & review), [Pha 05](../plans/261214-0336-m13-app-platform-and-opt-in-sync/reports/phase-05-wasm-runtime.md) (Wasmtime + `Slot::IssueDetailPanel`), [Pha 06](../plans/261214-0336-m13-app-platform-and-opt-in-sync/reports/phase-06-wasm-http-egress.md) (`http-probe`), [Pha 07](../plans/261214-0336-m13-app-platform-and-opt-in-sync/reports/phase-07-dual-runtime-apps.md) (dual runtime `test-cases`), [Pha 08](../plans/261214-0336-m13-app-platform-and-opt-in-sync/reports/phase-08-app-developer-guide.md) ([hướng dẫn developer](app-development.md) & CLI) và [Pha 09](../plans/261214-0336-m13-app-platform-and-opt-in-sync/reports/phase-09-acceptance-rollout.md) (ma trận nghiệm thu).

*Mở rộng từ hệ plugin crate tĩnh (M6–M7) sang **nền tảng cho phép người dùng & doanh nghiệp tự viết, đóng gói và upload App / Tool của riêng họ vào Compasify** (chạy an toàn trên cả Self-Hosted lẫn SaaS) — phục vụ đồng thời giao diện con người, Automation Rules và kho Tool của AI Agents (M11).*

- [x] **Declarative App Package & Manifest (`.cpk` / `compasify-app.json`):**
  - Khai báo chuẩn hóa: `id`, `version`, `capabilities/scopes` (ví dụ `issue:read`, `docs:read`, `docs:write`, `kv:read`, `kv:write`, `http:outbound`), **7 UI Extension Slots** (`ui_slots`), **Webhook/Event Listeners** (`events`), **Automation Actions** (`automation_actions`), **Custom Field Types** (`custom_field_types`), và **Agent Tools (MCP Tool Schema)** (`tools` kèm `ui://` & `approval_policy`).
  - Kiểm tra tĩnh & quét bảo mật tự động ngay khi upload/đăng ký (kiểm chứng chữ ký/manifest, chặn khai báo quyền ngoài chính sách của Organization).
- [x] **Dual Execution Runtime an toàn (Zero-Recompile):**
  1. **In-Platform WASM Component Sandbox (`crates/app-runtime-wasm` — Wasmtime + WIT):** Mở rộng thêm `wit/tool.wit` (`world app-tool`: `kv`, `outbound`, `context`, `tool`) + `src/tool.rs` bên cạnh `test-cases` & `http-probe`, chạy trong sandbox cô lập tuyệt đối: **Capability-based Security** (mặc định không có WASI/mạng/file/env; chỉ qua host proxy whitelist và Namespaced KV Store riêng), có giới hạn **CPU fuel, memory và timeout** chống treo server.
  2. **Remote Companion Apps (OAuth 2.0 3LO + Signed Webhooks + Remote MCP):** Đăng ký App chạy trên hạ tầng riêng của doanh nghiệp (`/admin/companion-apps`) với bí mật ký HMAC-SHA256 mã hóa at-rest, DNS-pinned SSRF guard và JSON-RPC `tools/call` tích hợp liền mạch vào Unified Tool Registry.
- [x] **Sandboxed Frontend UI Extensions & Interactive MCP Apps:**
  - Tải giao diện bên thứ 3 trong **Sandboxed Iframe cô lập origin** (`SandboxedAppFrame.tsx`: `sandbox="allow-scripts allow-forms"`, `referrerPolicy="no-referrer"`, không `allow-same-origin`), giao tiếp với Compasify qua cầu nối **JSON-RPC `postMessage` SDK** (kế thừa theme Light/Dark, ngôn ngữ EN/VI, auto-resize và ngữ cảnh Project/Issue hiện tại).
  - Mở đầy đủ **7 UI Slots:** Issue Detail Panel, Project Sidebar Tab, Board/Issue Action Menu, Dashboard Gadget, Custom Field Renderer, Global Workspace App Page, và **Interactive Tool UI (`ui://` kiểu MCP Apps)** hiển thị ngay trong luồng làm việc của AI Agent.
- [x] **Unified Tool Registry (Upload 1 lần — Dùng cho cả Người, Automation & AI Agent):**
  - Mọi Tool đã duyệt tự động khả dụng ở 3 nơi: (1) Gọi trực tiếp từ UI / API (`/projects/{project}/apps/tools/invoke`, `/api/v1/projects/{project}/apps/tools/invoke`), (2) Action `"invoke_app_tool"` trong **Automation Rules** qua `AutomationHost`, và (3) Đăng ký vào **MCP Server (M11)** (`invoke_app_tool` & `project_app_tools`) để AI Agents gọi theo đúng phân quyền & Approval Policy (`require_approval` / `dry_run`) của người kích hoạt!
- [x] **Org Private App Catalog, Lifecycle & Observability:**
  - Quy trình quản trị chuẩn doanh nghiệp: *Draft → Pending Review → Admin Approve → Install per Org/Project → Scoped Config & Secrets → Version Upgrade / Instant Disable / Rollback*, kèm Org Capability Blocklist (`/admin/managed-apps/policy`), Execution Quota theo phút/ngày (`429`) và Observability Metrics (`/admin/managed-apps/observability`: tổng lượt gọi, lỗi, avg/p95 latency, recent invocation logs).
- **Definition of Done:** Developer bên ngoài có thể build 1 sample App (WASM backend + Iframe UI + 1 MCP Tool) đóng gói `.cpk`, upload trực tiếp qua UI Compasify không cần restart server; App hiện đúng trong Issue Panel, chạy được trong Automation Rule, AI Agent gọi được Tool qua MCP, và bị chặn tuyệt đối nếu thử truy cập domain hoặc dữ liệu ngoài scope đã cấp.

---

### M14 — Pipedrive-Inspired CRM & Zero-Friction Sales-to-Delivery Pipeline
*Mang trải nghiệm bán hàng trực quan, kỷ luật của **Pipedrive CRM** vào chung lõi dữ liệu Compasify — xóa bỏ hoàn toàn đứt gãy "blind handoff" giữa đội Sales và đội triển khai dự án.*

- [ ] **CRM Core Entities (Opt-in Module):**
  - Quản lý đầy đủ **Leads Inbox**, **Deals**, **Contacts (People)**, **Customer Accounts (Organizations)**, **Products / Service Catalog** và **Multi-Currency Pipelines**, dùng chung hệ thống Custom Fields, Labels, Search (`Cmd+K`), Permissions và Audit Log của lõi Compasify.
- [ ] **Visual Sales Pipeline, Activity-Based Selling & Deal Rotting (Pipedrive DNA):**
  - **Multi-Pipeline Kanban:** Bảng kéo-thả trực quan theo từng giai đoạn bán hàng (ví dụ *Lead → Qualified → Demo → Proposal → Negotiation → Won/Lost*), hiển thị tổng giá trị cột, xác suất chốt và **Weighted Revenue Forecast**.
  - **Activity-Based Selling Enforcement:** Mọi Deal đang mở đều hiển thị chỉ báo **Next Scheduled Activity** (Call, Meeting, Demo, Email, Follow-up) với màu cảnh báo ngay trên thẻ nếu bị bỏ trống hoặc quá hạn; đồng bộ hai chiều lịch hoạt động với Calendar (M9) và Email (M7).
  - **Deal Rotting:** Tự động tô cảnh báo trực quan các Deal nằm im quá ngưỡng ngày cấu hình ở từng Stage, kết hợp Automation nhắc chủ sở hữu hoặc quản lý sales.
- [ ] **Smart Docs (Proposals, Quotes & Contracts trên nền M8 Native Docs):**
  - Tạo báo giá, đề xuất giải pháp, hợp đồng từ mẫu **M8 Native Docs** tự động trộn biến động (`{{account.name}}`, `{{deal.value}}`, bảng sản phẩm/dịch vụ); hỗ trợ chia sẻ link theo dõi trạng thái xem/phê duyệt và xuất PDF chuẩn thương hiệu.
- [ ] **Zero-Friction Sales-to-Delivery Handoff (Lợi thế cốt lõi vượt Pipedrive):**
  - Khi Deal chuyển trạng thái **Won** (hoặc mốc Pre-sales cấu hình):
    - Tự động khởi tạo **Delivery Project** từ **Project Template Blueprint (M5)** phù hợp với gói sản phẩm/dịch vụ đã bán.
    - Chuyển trọn vẹn Proposal, Scope, Attachments sang **M8 Native Docs** của dự án mới và tự nạp bản tóm tắt cam kết/ràng buộc khách hàng vào **Project Memory (M11)**.
    - Tự khởi tạo **Project Budget & Rate Card (M15.3)** từ giá trị Deal, đồng thời liên kết **Customer Account & ARR** sang **Product Discovery & Customer Requests (M15.1)** để đội sản phẩm luôn biết giá trị kinh doanh phía sau từng yêu cầu!
  - **Agent-Ready CRM (kết nối M11):** Sales/Ops Agent có thể tóm tắt lịch sử chăm sóc Deal, cảnh báo Deal sắp Rotting, soạn nháp Proposal Smart Doc, và tự bàn giao hồ sơ sang PM Agent để lập kế hoạch triển khai khi chốt đơn.

---

### M15 — Opt-in Enterprise Modules: Product Discovery, ITSM/SLA, Financials & PMO Governance
*Triển khai các khối năng lực doanh nghiệp chuyên sâu theo kiến trúc **Opt-in theo từng Project/Org** (nguyên tắc Progressive Disclosure — chỉ hiển thị khi bật để tránh tuyệt đối "ClickUp bloat").*

#### M15.1 — Product Discovery, Health Pulse & Public Roadmaps *(Jira Product Discovery, Linear, Plane `DeployBoard`, Basecamp Shape Up)*
- [ ] **Idea Prioritization & Scoring Matrix:** Kho **Ideas** tách biệt với Backlog kỹ thuật, hỗ trợ chấm điểm **RICE / WSJF / ICE** hoặc công thức tùy chỉnh, chế độ xem **2×2 Impact vs. Effort Matrix** và **1-click Promote / Link Idea → Epic/Issues** tự đồng bộ tiến độ thực thi ngược về Idea.
- [ ] **Customer Requests & Insights Hub:** Gom nhiều yêu cầu khách hàng (từ Forms, Email, ChatOps, Ticket, CRM Deal) vào cùng 1 Idea/Issue để khử trùng lặp, hiển thị số lượng tài khoản & **tổng ARR liên kết từ CRM (M14)**, tự gửi thông báo **Close-the-Loop** khi Release phát hành.
- [ ] **Project Health Pulse, Hill Charts & Async Check-ins:** Báo cáo nhịp định kỳ (**On Track / At Risk / Off Track / Paused**) có lịch sử biến động Health; **Shape Up Hill Charts** (*Uphill* tháo gỡ ẩn số → *Downhill* thực thi) tùy chọn cho Epic/Scope; và **Automatic Async Check-ins** (Daily Standup / Weekly Wrap-up) qua app & ChatOps.
- [ ] **Public Roadmaps, Deploy Boards & Changelogs (tham khảo `plane/.../deploy_board.py`):** Xuất bản View, Board, Roadmap hoặc Release Changelog ra URL công khai có `anchor` bảo mật (lọc chặt trường nội bộ & Issue Security), tùy chọn bật **Public Voting, Comments, Reactions** và gắn form góp ý.

#### M15.2 — Service Management (ITSM), Intake Triage, SLAs & Approvals *(Jira Service Management, Linear Triage/Asks, YouTrack)*
- [ ] **Project Tab `Inbox` & Triage Queue (hợp nhất từ Backlog hoãn):** Gom toàn bộ yêu cầu từ Email-to-Issue, ChatOps (`Asks`), Public Forms và Customer Portal vào hàng đợi duyệt (**Accept**, **Link / Merge Duplicate**, **Snooze**, **Decline** kèm lý do) cùng **Triage Routing Rules** (có thể giao cho Triage Agent M11 hỗ trợ phân loại).
- [ ] **Branded Customer / Help Center Portal & KB Deflection:** Cổng hỗ trợ riêng tùy biến thương hiệu cho **Portal Requester** (tách biệt Agent seat), phân loại theo **Request Types** & **Service Queues**, tự động gợi ý bài viết công khai từ **M8 Native Docs** để giảm ticket trùng và tách bạch **Public Reply** vs **Internal Note**.
- [ ] **Calendar-Aware SLA Engine:** Thiết lập mục tiêu SLA (*Time to First Response*, *Time to Resolution*, *Time to Triage*) theo JQL/Priority/Request Type, tính giờ chính xác theo **Business Hours Calendar & Ngày lễ** (dùng chung M10), hỗ trợ **Start / Pause / Stop** và **Automation Escalation** khi sắp quá hạn hoặc vi phạm.
- [ ] **ITSM Links, Multi-Step Approvals & Lightweight Assets/CMDB:** Tái sử dụng **Unified Approval Gates (M11)** cho phê duyệt thay đổi/CAB/Line Manager qua Web, Portal, Email hoặc ChatOps; hỗ trợ chuỗi **Incident ↔ Problem ↔ Change Request** và danh mục **Lightweight Assets / Services (CMDB)** gắn trực tiếp vào ticket.

#### M15.3 — Financial Tracking, Timesheets, Visual Proofing & PMO Governance *(OpenProject, ClickUp, Asana, Wrike)*
- [ ] **Timesheets Hub, Live Timer & Approval Locking:** Nâng cấp Worklogs (M1) thành lưới **Timesheets tuần/tháng**, bấm giờ thực (**Live Timer**), phân loại **Billable vs. Non-billable**, quy trình **Submit → Approve/Reject** và **Lock Timesheet** theo kỳ thanh toán.
- [ ] **Project Budgets, Effective-Dated Rate Cards & Cost Controlling:** Đơn giá theo vai trò/thành viên (liên thông Capacity M10 & Deal Value M14), lập ngân sách **Planned Labor + Unit/Fixed Costs** vs **Actual Spend & Burn Rate**, cảnh báo ngưỡng `75% / 90% / 100%` và xuất **Time & Cost Report** (CSV/XLSX).
- [ ] **Visual File Proofing & Design Annotations:** Nâng cấp Attachment Lightbox thành **Proofing Workspace** cho ảnh (`PNG/JPEG/WebP/SVG`) và **PDF**: ghim comment theo tọa độ `(x, y)` hoặc số trang, so sánh **Side-by-Side Version**, chuyển annotation thành Sub-task và chốt trạng thái **Approved / Changes Requested**.
- [ ] **PMO Governance (RAID Log, Stage-Gates & Structured Meetings):** **RAID Log & Risk Register** (ma trận Probability × Impact, Mitigation Plan); **Stage-Gate Checkpoints & Formal Change Requests** gắn với mô phỏng `what_if` (M10); và **Structured Meetings** (Agenda, Minutes, Decisions → 1-click biến Action Item thành Issue có backlink).
  - [ ] **Khi làm tiếp PMO:** thử luồng phê duyệt của cổng giai đoạn trên trình duyệt trước khi bật `governance`. Danh sách việc: [Phê duyệt PMO, việc để lại](../plans/261222-1658-approval-engine/plan.md#phê-duyệt-pmo-việc-để-lại).
- [ ] **Advanced Recurring Tasks & Cross-Project Bundles:** Lịch lặp công việc linh hoạt (Daily/Weekly/Monthly/Cron hoặc tạo mới sau khi hoàn thành, reset subtasks/checklists); và **Project Bundles** đóng gói tập trung Custom Fields, Workflows, Automation Rules & Sections để đồng bộ chuẩn hóa cho nhiều dự án cùng lúc (chống "Wild West" & "Jira Admin hell").

---

### M16 — Enterprise Scale Governance, SCIM 2.0, Sandboxed Guests & Semantic Agent Fleet
*Hoàn thiện năng lực quản trị tổ chức quy mô lớn, cô lập cộng tác bên ngoài và tối ưu hóa trí tuệ ngữ nghĩa cho cả đội ngũ Con người lẫn đội quân AI Agent.*

- [ ] **SCIM 2.0 Provisioning & Enterprise Compliance:**
  - Triển khai **SCIM 2.0 Server** (RFC 7643/7644) bổ sung cho LDAP/OIDC (M6) để Okta / Microsoft Entra ID / Keycloak tự động tạo, cập nhật và **thu hồi quyền tức thì** khi nhân sự đổi phòng ban hoặc nghỉ việc.
  - Bổ sung **Data Retention & Legal Hold Policies**, xuất lịch sử thay đổi chi tiết cấp trường (**Field-Level Audit Export**), **Granular Scoped API/Agent Tokens** và **Organization Full Backup / Snapshot Restore**.
- [ ] **Sandboxed External Guests & Client Collaboration:**
  - Nhóm tài khoản **External Guest** (khách hàng, đối tác, nhà thầu) bị cô lập chặt theo Project hoặc danh sách Issue/Doc được cấp: không xem được danh bạ nội bộ toàn Organization, tự động ẩn Internal Notes/Fields nhạy cảm và hỗ trợ **Expiring Access**.
- [ ] **Semantic Workspace (`pgvector`) & Multi-Agent Fleet Governance:**
  - **Semantic Search & Cross-Entity Duplicate Detection:** Lập chỉ mục vector trên PostgreSQL (`pgvector`) xuyên suốt Issues, Native Docs, Project Memory, Deals và Triage Inbox để tìm kiếm theo ngữ nghĩa và cảnh báo trùng lặp tức thời.
  - **Org-Wide Agent Fleet Console:** Quản trị tập trung toàn bộ AI Agents trong tổ chức — Agent Directory, hạn mức chi phí/token theo Project/Org, tỷ lệ hoàn thành & tỷ lệ bị con người từ chối tại Approval Gate, đánh giá chất lượng Memory, và hỗ trợ trọn vẹn **Local OpenAI-compatible LLM (Ollama / vLLM)** cho triển khai **Self-Hosted air-gapped** không rò rỉ dữ liệu ra ngoài.
