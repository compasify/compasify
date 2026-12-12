# Compasify — Architecture & Product Roadmap (v2)

> **Tôn chỉ phát triển:** Hoàn thiện **Jira Software Parity** với trải nghiệm **Multi-Account Team Collaboration chuẩn Production**, nâng cấp **UI/UX chỉnh chu ngay từ bước khởi tạo đầu tiên**, tích hợp hệ sinh thái **Self-Hosted Enterprise (LDAP, Confluence, GitLab)** theo **kiến trúc plugin / crate rời**, xây dựng **Native Docs** (tham khảo **Plane**), sau đó mới mở rộng sang **monday.com / ClickUp / Asana / MS Project & Agent-Native MCP** trên cùng một lõi dữ liệu.

---

## 1. Cấu trúc Workspace & Reference Repositories (``)

Các dự án tham khảo đã được checkout ngang cấp với `compasify` để tra cứu trực tiếp trong quá trình thiết kế và triển khai:

| Thư mục | Nguồn | Vai trò |
| :--- | :--- | :--- |
| `compasify` | **Repo chính** (`laravel-rust 0.3` + React 19 + Tailwind v4) | Ứng dụng Compasify chính (đã hoàn thành & nghiệm thu **M0–M4**). |
| `plane` | [`makeplane/plane`](https://github.com/makeplane/plane) | Tham khảo trực tiếp cho **M8 Native Docs** (`apps/api/plane/db/models/page.py`, `apps/web/components/pages/`, `packages/editor/`) và các pattern UI SaaS hiện đại. |
| `plannercraft` | [`DVP-Th30/plannercraft`](https://github.com/DVP-Th30/plannercraft) *(MIT / Apache-2.0)* | **Nền tham khảo/tích hợp chính cho M10–M11**: engine MS Project 1/10 phút xác định (`plannercraft-core`, 156/159 corpus), đọc file nhị phân `.mpp`/`.mpt` (`plannercraft-mpp`), MSPDI XSD (`plannercraft-mspdi`), import ngược lịch từ PDF (`plannercraft-pdfimport`), xuất Vector PDF (`plannercraft-pdf`), `explain_date`/`what_if` và `rmcp` MCP batch/`dry_run`. |
| `ProjectsCraft` | [`NibrasAz7/ProjectsCraft`](https://github.com/NibrasAz7/ProjectsCraft) | Tham khảo bổ sung cho **M10** (thuật toán Resource Levelling, EVM S-curve và Monte Carlo PERT). |

---

## 2. Kiến trúc tổng thể (Modular Core + Integration Plugin Crates)

Để giữ lõi `compasify` gọn sạch và dễ mở rộng cho hạ tầng doanh nghiệp **self-hosted**, các tích hợp ngoài (LDAP, Self-Hosted Confluence, Self-Hosted GitLab, ...) được tách thành **các crate plugin độc lập** xoay quanh `crates/integration-sdk`:

```mermaid
flowchart TD
    subgraph Browser["Browser Client — Production JiraCloud / Linear-Grade UI"]
        ONB["First-Run Setup Wizard + Guided Onboarding"]
        JIRA_UI["Board / Backlog / Issue Detail / JQL Navigator / Dashboards"]
        DOCS_UI["M8 Native Docs (Plane-Style Page Tree + TipTap + Backlinks + Versions)"]
        EXTRA_UI["M9–M10 Lenses: Dynamic Table / Interactive Gantt Canvas + pm-wasm"]
        WS_C["Reverb WebSocket Client (Live Sync + Presence)"]
    end

    subgraph Server["compasify — Laravel for Rust Host (crate: app)"]
        AUTH["Multi-Account Auth + Local/OAuth/LDAP Bridge"]
        POL["Jira Permission Schemes & Issue Security (#[policy])"]
        HTTP["Inertia v3 Handlers + REST API v1 (OpenAPI 3.1)"]
        RT["Reverb Broadcasting (Private & Presence Channels)"]
        AUTO["Queues & Durable Workflows (Automation, Sync Jobs, Webhooks)"]
        DB["PostgreSQL 16 (Migrations, FTS, pg_trgm, Audit Log, LexoRank)"]
    end

    subgraph Plugins["Jira-Grade Integration Platform & Plugin Crates (crates/)"]
        SDK["crates/integration-sdk (Plugin Traits, UI Extension Slots, Custom CA TLS, Secrets, Registry)"]
        LDAP["crates/integration-ldap (M6: Active Directory / OpenLDAP / StartTLS + OIDC SSO)"]
        CONF["crates/integration-confluence (M7: Self-Hosted Confluence DC/Server)"]
        GLAB["crates/integration-gitlab (M7: Self-Hosted GitLab CE/EE + CI/CD)"]
        CHAT["crates/integration-chat (M7: Slack / MS Teams / Self-Hosted Mattermost / Discord)"]
        MAIL["crates/integration-mail-ingest (M7: Email-to-Issue & Reply-by-Email)"]
    end

    subgraph Engines["Pure Rust Domain Crates (crates/)"]
        JQL["crates/jql (Done: JQL Parser -> Parameterized SQL <50ms)"]
        SCHED["crates/pm-sched + pm-wasm (M10: Calendar CPM, Levelling, EVM, Monte Carlo)"]
        FMT["crates/pm-format (M10: quick-xml MSPDI, P6 XER, Jira JSON)"]
        MCP["crates/pm-mcp (M11: Permission-Aware AI Agent MCP)"]
    end

    ONB --> HTTP
    JIRA_UI <--> HTTP
    DOCS_UI <--> HTTP
    EXTRA_UI --> SCHED
    WS_C <--> RT

    HTTP --> AUTH
    HTTP --> POL
    HTTP --> DB
    HTTP --> RT
    HTTP --> AUTO
    HTTP --> JQL
    AUTH --> LDAP
    HTTP --> SDK
    AUTO --> SDK
    SDK --> LDAP
    SDK --> CONF
    SDK --> GLAB
    SDK --> CHAT
    SDK --> MAIL
    HTTP --> SCHED
    HTTP --> FMT
    MCP --> POL
    MCP --> HTTP
```

---

## 3. PHẦN I — 100% JIRA SOFTWARE PARITY (`M0–M4`) — ✅ HOÀN THÀNH

> Đã hoàn thiện, kiểm duyệt **Gate 1 & Gate 2 PASS**, **99/99** workspace tests, JQL **21.68–35.22 ms** trên 10.001 issues, Playwright E2E dual-session 0 lỗi, `docker-compose.yml` 6 services `/up` smoke check PASS, và đã commit lên nhánh `main` (`9ff424c`, `fb44b31`, `bc4a3c7`).

- [x] **M0 — Multi-Account Identity, Organizations, Teams, Permission Schemes & App Shell:** Session/DB Auth, OAuth cấu hình được, Personal API Tokens, Multi-tenant Organizations, Invites, Groups, `@team-...`, Project Roles, 17-capability Permission Schemes (`403`/`404` isolation), Jira Cloud Shell (Dark/Light, EN/VI, `/`, Global Create, Notification Bell).
- [x] **M1 — Projects, Unified Issue Core, Rich Collaboration & Real-Time Presence:** Scrum/Kanban projects, atomic keys (`/browse/KEY-N` + move redirects), `Epic → Story/Task/Bug → Sub-task`, TipTap editor, Comments/Reactions, Watchers/Voters, Activity Stream, Attachments/Lightbox, Issue Links, Worklogs, `409 Conflict` concurrency, Reverb Presence & Notification Schemes.
- [x] **M2 — Customizable Workflows, Scrum Backlog, Active Boards, Releases & Agile Reports:** Workflow Engine (`To Do`/`In Progress`/`Done`, Conditions/Validators/Post-functions/Transition Screens), LexoRank Backlog & Sprints, real-time `@dnd-kit` Boards (WIP limits, Swimlanes, Quick Filters, `IssueSlideOver`), Releases/Components, 5 Apache ECharts Agile reports.
- [x] **M3 — `crates/jql`, Saved Filters, Custom Fields, Bulk Ops & Dashboards:** Pure Rust `crates/jql` compiler (`< 50 ms` on 10k issues), Issue Navigator (List/Split, Basic/JQL autocomplete), Saved Filters + scheduled email subscriptions + CSV/JSON export, 100-issue Bulk Ops, 13 Custom Field types + Field Screens, Issue Security Schemes (`404`), Multi-column Dashboards + 8 Gadgets.
- [x] **M4 — Automation Rules, Dev Panel, Importer, Enterprise Admin & Docker Packaging:** Durable Automation Rules + Visual Builder + Audit Log, GitHub/GitLab webhook DevPanel + Smart Transitions, Jira JSON/CSV Importer + live Reverb progress, Global Audit Log, SSRF-safe HMAC Outbound Webhooks, OpenAPI 3.1 REST API v1, `Dockerfile` + `docker-compose.yml`.

---

## 4. PHẦN II — PRODUCTION UI/UX, ENTERPRISE SELF-HOSTED PLUGINS & NATIVE DOCS (`M5–M8`)

> Trọng tâm giai đoạn tiếp theo: nâng cấp Compasify từ mức "chạy đủ tính năng" lên **chỉnh chu cấp Production ngay từ giây đầu tiên**, kết nối mượt với **hạ tầng nội bộ Self-Hosted (LDAP, Confluence, GitLab)** bằng **crate plugin rời**, và bổ sung **Native Docs** (học trực tiếp từ **Plane**).

### M5 — Production UI/UX Overhaul, First-Run Onboarding & Project Template Gallery (Ưu tiên #1)
*Giữ thuật ngữ chuẩn **`Projects`**, khắc phục toàn bộ cảm giác "prototype / thô" — chỉnh chu từ màn hình khởi tạo đầu tiên, bộ chọn Template dự án phong phú như Jira, cho đến từng dialog, dropdown, loading state.*

- [ ] **First-Run Setup Wizard & Guided Onboarding (Thay hẳn boilerplate `Welcome.tsx`):**
  - Thay `resources/js/pages/Welcome.tsx` (hiện vẫn là trang mặc định Laravel Rust) bằng **Landing / Redirect thông minh**:
    - Nếu hệ thống chưa có user nào → tự động vào **First-Run Setup Wizard** (Bước 1: Tạo tài khoản Site Admin & chọn ngôn ngữ VI/EN + Light/Dark; Bước 2: Tạo Organization/Site đầu tiên + upload logo; Bước 3: Chọn cấu hình nguồn user — Local hay LDAP/SSO sau này; Bước 4: Tạo Project đầu tiên từ **Project Template Gallery** kèm tùy chọn seed dữ liệu mẫu; Bước 5: Mời đồng đội qua email/link).
    - Nếu đã khởi tạo → trang Login chỉnh chu mang thương hiệu Compasify (hoặc tự chuyển thẳng vào `/your-work` nếu đã đăng nhập).
  - **Interactive Onboarding Checklist** cho Workspace/Project mới (có thể ẩn khi xong) và **Empty States có minh họa + CTA rõ ràng** trên mọi màn hình trống (Board, Backlog, Issues, Filters, Dashboards, Docs, Admin).
- [ ] **Declarative Project Template Gallery (Chuẩn Jira — 10–12 Template + Custom Org Templates):**
  - Thiết kế engine **Declarative `ProjectTemplateBlueprint`** (1 action `CreateProjectFromTemplate` tạo trọn bộ `Project + Workflow + Board/Columns/WIP + IssueTypes + CustomFields + Automation Presets + Sample Data` trong 1 transaction PostgreSQL — thêm template mới chỉ cần thêm blueprint, không hardcode if/else).
  - **Giao diện Template Gallery 2 cột + Preview chi tiết:** Cột danh mục bên trái, grid thẻ template có icon/minh họa đẹp, bấm xem Preview (workflow mẫu, cột board, loại issue, các view bật sẵn), chọn Access (`Open / Limited / Private`) và tick tùy chọn **"Tạo dữ liệu mẫu"**.
  - **Bộ template dựng sẵn:**
    - *Software:* **Scrum**, **Kanban**, **Bug Tracking**, **DevOps / Release Management**
    - *Work / Business:* **Project Management**, **Task Tracking**, **Process Control**
    - *Product & Design:* **Product Discovery**, **Design & UX**
    - *IT & Ops:* **IT Service Desk** (`Incident`, `Service Request`, `Change`)
    - *Marketing & HR:* **Marketing Campaign**, **Recruitment / Onboarding**
    - *Custom:* **Blank Project** + tính năng **"Lưu Project hiện tại làm Template của Organization"** cho Admin doanh nghiệp.
- [ ] **Design System & Component Polish chuẩn Atlassian / Linear (Toàn bộ 45+ trang):**
  - Chuẩn hóa toàn bộ CSS Design Tokens (spacing scale, typography hierarchy, border contrast, focus ring, elevation shadows) sắc nét ở cả **Light Mode** và **Dark Mode**.
  - Thay thế **100% các thành phần thô của trình duyệt**: loại bỏ toàn bộ `window.confirm()`, `window.alert()`, raw `<select>` và thanh flash banner đơn sơ ở `AppShell.tsx` bằng **shadcn `AlertDialog`, `Select`, `Combobox` (tìm kiếm user/project/label), `Popover`, `Sheet`, và `Sonner` Toast notification stack**.
  - Bộ **SVG Iconography chuẩn Jira** cho Issue Types (`Epic`, `Story`, `Task`, `Bug`, `Sub-task`), Priorities (`Highest → Lowest`), Status badges và Project avatars.
  - **Skeleton Loaders** cho mọi bảng/board/drawer/chart khi Inertia chuyển trang hoặc tải dữ liệu bất đồng bộ; chuyển động (micro-transitions) mượt mà, không giật layout.
- [ ] **Power-User Ergonomics & 100% i18n Completeness:**
  - Nâng cấp `QuickSearchModal` thành **`Cmd/Ctrl + K` Global Command Palette** (tìm Issue/Doc/Project + chạy lệnh nhanh: tạo issue, chuyển dự án, đổi theme/ngôn ngữ, nhảy tới Board/Backlog/Settings).
  - Phím tắt toàn cục kiểu Jira (`C` tạo issue, `/` tìm kiếm, `G then B` Board, `G then L` Backlog, `G then I` Issues, `?` mở bảng phím tắt).
  - Chế độ mật độ hiển thị (**Compact / Comfortable**) cho Board & Issue Navigator, sticky table headers, responsive sạch sẽ trên màn hình laptop 13" / tablet / mobile.
  - **Kiểm toán 100% i18n (`en.ts` & `vi.ts`):** Loại bỏ hoàn toàn chữ tiếng Anh hardcode rải rác trong các trang Admin/M2/M3/M4 (ví dụ `"Name"`, `"Delete integration..."`), đảm bảo chuyển Anh ↔ Việt mượt 100% không sót key.
- **Definition of Done:** Mở app từ DB trắng chạy mượt qua First-Run Setup Wizard không thấy bóng dáng boilerplate; 0 `window.confirm`/raw `<select>`; 100% EN/VI đồng nhất; Playwright visual & a11y audit pass ở cả Light/Dark trên các màn hình chính.

#### M5.1 — Backlog chênh lệch Jira: Project header, Views & Board (đối chiếu 12/2026)

> Nguồn: đối chiếu read-only Jira Cloud thật (đã đăng nhập trên trình duyệt) + screenshots, so với source hiện tại. Ký hiệu: **[Một phần]** = đã có ở nơi khác hoặc chưa đủ hành vi Jira; **[Chưa có]** = chưa thấy trong source; **[Tạm hoãn → M7/M9/M10]** = cần mô hình dữ liệu ngoài M0–M5, đã được bổ sung yêu cầu đầy đủ tại M7, M9 và M10 tương ứng. Đã có sẵn trong Board (không tính là thiếu): ô tìm kiếm, lọc theo avatar người thực hiện (đồng bộ hai chiều với mục *Assignee* trong nút Filter, có *Unassigned*), Filter cơ bản (Assignee/Work type/Priority/Labels/Epic), quick filters, Insights panel, View settings panel, menu *More*, tạo nhanh issue ở cuối cột.

- [ ] **Project header (cạnh tên dự án):**
  - **[Chưa có] Link contributing teams** — icon cạnh tên dự án trong Jira (khác với *Add people*). Có sẵn model Teams (`/teams`) và trường Team trên issue, nhưng chưa có liên kết Team ↔ Project.
  - **[Một phần] Add people** — chưa có lối tắt ở header/menu; thêm người vào dự án hiện làm qua Project Roles trong `Projects/Settings` (`POST /projects/{id}/roles`) và lời mời ở cấp Organization.
- [ ] **Menu `…` của dự án:**
  - **[Chưa có] Star project** (favorite hiện chỉ có cho Saved Filters, Dashboards, Docs).
  - **[Một phần] Add people** — xem ở trên.
  - **[Một phần] Save as template** — đã có trong Project Settings (`POST /projects/{id}/templates`), chưa có trong menu `…`.
  - **[Tạm hoãn → M10] Plan** (thêm vào kế hoạch cấp portfolio) — đã chuyển yêu cầu đầy đủ sang **M10** (*Portfolio Plans & Menu `…` → `Plan`*).
  - **[Chưa có] Set background** cho dự án.
  - **[Một phần] Project settings** — trang Settings đã có, chưa có lối vào từ menu header.
  - **[Một phần] Archive / Delete project** — Archive/Restore đã có trong Settings (`/projects/{id}/archive`; API v1 `DELETE` cũng chỉ archive). **Xóa hẳn dự án chưa có** (cần thiết kế thùng rác/xác nhận và phân quyền).
- [ ] **Header actions (góc phải, trên tabs):**
  - **[Chưa có] Share** — chia sẻ cho người/nhóm, chọn mức access, Copy link (Docs đã có page shares riêng, chưa áp dụng cho project/board).
  - **[Một phần] Automation menu** (Create rule / Manage rules / Audit log) — các trang `/projects/{id}/automation`, builder và Audit log đã có; thiếu dropdown nhanh trên header.
  - **[Chưa có] Give feedback**.
  - **[Chưa có] Enter full screen** cho Board/View.
- [ ] **Tabs dự án & nút `+` thêm view:**
  - Đã có: **Backlog, Board, List** (`/issues`), **Releases, Components, Reports** — ẩn/hiện theo `enabled_views` của dự án; khi `enabled_views` trống thì Backlog chỉ bật mặc định cho dự án Scrum. **Docs** và **Deployments** luôn hiện (không theo `enabled_views`). **[Chưa có]** nút `+` để người dùng tự thêm/bớt view và **More actions** (đổi tên/ẩn/di chuyển) trên từng tab.
  - **[Chưa có] Summary** (trang tổng quan dự án: trạng thái, hoạt động gần đây, phân bổ công việc).
  - **[Tạm hoãn → M9] Forms** (intake form tạo issue) — đã chuyển yêu cầu đầy đủ sang **M9** (*Project Tab `Forms` & Public Intake Forms*).
  - **[Tạm hoãn → M10] Timeline** (Gantt/roadmap theo Epic; hiện chỉ có minh họa trong Template Gallery) — đã chuyển yêu cầu đầy đủ sang **M10** (*Project Tab `Timeline` & Interactive Gantt Canvas*).
  - **[Tạm hoãn → M9] Calendar** — đã chuyển yêu cầu đầy đủ sang **M9** (*Project Tab `Calendar`*).
  - **[Chưa có] Archived work items** — issue chưa có trạng thái archive (chỉ có xóa).
  - **[Một phần] Attachments** — attachment có ở từng issue, chưa có view tổng hợp theo dự án.
  - **[Tạm hoãn → M10] Capacity** (năng lực theo người/team) — đã chuyển yêu cầu đầy đủ sang **M10** (*Project Tab `Capacity` & Resource Capacity / Levelling*).
  - **[Một phần] Development** — đã có DevPanel trên issue và tab Deployments; chưa có view Development tổng hợp branch/commit/PR theo dự án.
  - **[Tạm hoãn → M9] Goals** — đã chuyển yêu cầu đầy đủ sang **M9** (*Project Tab `Goals` & Goals / OKRs / Portfolios*).
  - **[Tạm hoãn → M7] Inbox** (hộp thư công việc đến / triage queue của dự án) — đã chuyển yêu cầu đầy đủ sang **M7** (*Project Tab `Inbox` gắn với Mail-to-Issue & ChatOps*).
  - **[Một phần] Shortcuts** — đã có modal phím tắt toàn cục, chưa có view/tab Shortcuts (liên kết nhanh) của dự án.
- [ ] **Board — Filter, Group, Insights, View settings, More:**
  - **[Một phần] Filter Basic / Advanced / JQL** — có Basic (client-side). JQL có ở Issue Navigator và quick filter của board; chưa có chế độ Advanced/JQL ngay trong nút Filter của Board.
  - **[Một phần] Group by** — đã có None, Assignee, Epic, Priority, Stories, Work type; *Queries* chỉ xuất hiện khi board được cấu hình swimlane theo query. **Thiếu** Labels, Subtask, Team, Atlassian Project.
  - **[Một phần] Insights** — đã có All/Due/Stuck/Blocked và Work by column. **Thiếu** tab Flagged (dữ liệu `is_flagged` đã có trên issue của board, chỉ cần thêm bucket) và biểu đồ *Time spent in status*.
  - **[Một phần] View settings** — đã có ẩn/hiện field trên thẻ (key, epic, labels, due date, priority, story points, assignee), compact density, reset. **Thiếu** *Hide done items after N days*, chế độ cột *Fixed/Flexible*, chọn cuộn *trong cột* hay *toàn board*. **Flagged:** thẻ đã hiển thị trạng thái gắn cờ, chỉ thiếu toggle ẩn/hiện trong View settings. **Development:** board đã trả `dev_links` cho từng issue nhưng thẻ chưa render, và chưa có toggle.
  - **[Bug] Complete sprint đếm sai khi lọc trên server** — quick filter/`?q=` lọc `issues` ở server nên dialog Complete sprint chỉ đếm phần đang hiển thị. Đã giảm thiểu ở UI (ẩn số đếm và luôn cho chọn nơi chuyển việc chưa xong khi có lọc). Cần sửa triệt để: server trả số done/chưa done của toàn sprint (theo đúng logic `complete_sprint`) hoặc dialog gọi endpoint đếm riêng, kèm test.
  - **[Một phần] Menu More của board** — đã có Configure columns, Manage workflows, Manage quick filters (Jira: *Manage custom filters*). **Thiếu** *Stand-up* mode.
  - **Đã có:** tạo nhanh issue bằng `+ Create` ở cuối mỗi cột (chọn loại issue, Enter/Esc).

---

### M6 — Jira-Grade Integration Plugin SDK, LDAP & Enterprise SSO (`crates/integration-sdk` + `crates/integration-ldap`)
*Xây nền tảng Plugin / App Ecosystem chuẩn Jira (có UI Extension Slots + Apps Hub) cho mọi tích hợp nội bộ/bên thứ 3, triển khai trước khối Identity doanh nghiệp (LDAP / AD & OIDC SSO).*

- [ ] **Plugin / Integration Platform SDK (`crates/integration-sdk`):**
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
- [ ] **LDAP / Active Directory Plugin Crate (`crates/integration-ldap`) + Generic Enterprise OIDC SSO:**
  - **LDAP / AD / FreeIPA:** Kết nối `ldap://`, `ldaps://`, **`StartTLS`** kèm Custom CA; cấu hình Bind DN, Base DN, User/Group Search Filter, phân trang RFC 2696, mapping linh hoạt (`uid`/`sAMAccountName`, `mail`, `displayName`, `title`, `department`, `jpegPhoto`, `memberOf` kể cả nested AD groups).
  - **LDAP Authentication & JIT Provisioning:** Đăng nhập bằng tài khoản LDAP (username/email), tự động tạo/cập nhật user vào Organization, luôn giữ **Break-Glass Local Super-Admin Fallback** (chống khóa hệ thống khi LDAP sập).
  - **Scheduled & On-Demand Directory Sync:** Đồng bộ định kỳ Users & LDAP Groups → **Compasify User Groups** (hưởng ngay Project Roles & Permission Schemes qua Group); tự động `suspend` user đã tắt/xóa trên LDAP; Admin UI có **Test Connection**, **Test User Auth**, **Dry-Run Sync Preview**, **Sync Now** live & Sync Audit Log.
  - **Generic Enterprise OIDC SSO:** Hỗ trợ kết nối **Keycloak, Authentik, Azure AD / Entra ID, Okta** tự host qua OIDC Discovery URL + claim mapping nhóm (Group Claims → Compasify Groups).
- **Definition of Done:** Kiểm thử tự động với **OpenLDAP container thật** (đăng nhập, JIT provisioning, đồng bộ Group → Project Role, suspend user, break-glass local admin), test OIDC discovery/login, và Apps Hub quản trị plugin theo chuẩn `integration-sdk`.

---

### M7 — Enterprise Integration Plugin Suite: Self-Hosted Confluence, Self-Hosted GitLab, ChatOps, Mail-to-Issue & CI/Alerts
*Triển khai các crate plugin độc lập cho trọn bộ hệ sinh thái tích hợp thực chiến của doanh nghiệp.*

- [ ] **Self-Hosted Confluence Plugin Crate (`crates/integration-confluence`):**
  - Triển khai `WikiProvider` từ `crates/integration-sdk`, tối ưu cho **Confluence Data Center / Server (Self-Hosted)** (custom base URL nội bộ, Custom CA / TLS, **Personal Access Token (PAT)** & Basic Auth).
  - **Cấu hình & Quản trị:** Kết nối nhiều Confluence instance, **Test Connection**, ánh xạ **Confluence Spaces ↔ Compasify Projects** trong Project Settings.
  - **Tích hợp sâu vào quy trình Jira:** **Confluence Pages Panel** trên Issue Detail & Project Sidebar; tìm kiếm CQL & **Link / Unlink Page ↔ Issue** (kèm Remote Issue Link ngược trên Confluence); thẻ preview có cache Redis; **1-click Create Confluence Page** từ Issue / Sprint Retro / Release Notes; và **Confluence → Native Docs Importer** (chuyển trang/Space Confluence + ảnh sang M8 Native Docs).
- [ ] **Self-Hosted GitLab Plugin Crate (`crates/integration-gitlab`) + Generic CI/CD & Monitoring Receivers:**
  - Tách & nâng cấp phần GitLab thành crate plugin độc lập triển khai `ScmProvider`, chuyên cho **Self-Hosted GitLab CE/EE** (custom domain nội bộ, Custom CA / self-signed TLS, PAT/Group/Project Token, OAuth, `X-Gitlab-Token`).
  - Duyệt GitLab Groups/Repos qua API v4, ánh xạ **Repos ↔ Projects**, **1-click tự động đăng ký/gỡ Webhook** trên GitLab.
  - **`DevPanel` nâng cấp:** **Create Branch** & **Create Merge Request** trực tiếp từ Issue Detail; hiển thị Branches, Commits, Merge Requests (Draft/Approvals/Conflicts/Merged), **CI/CD Pipelines** và **Environments / Deployments** (Staging/Production); **Smart Commits** (`ORION-42 #time 1h30m #comment ... #in-review`); tùy chọn Bi-directional GitLab Issue Sync.
  - **CI/CD & Alerting Receivers:** Đầu nhận webhook chuẩn cho **Jenkins / GitHub Actions / GitLab CI** (tab *Deployments* trên Project) và **Sentry / Prometheus Alertmanager / Grafana** (tự động tạo Bug/Incident gắn link alert + khử trùng lặp).
- [ ] **ChatOps Plugin Crate (`crates/integration-chat`):**
  - Hỗ trợ **Slack, Microsoft Teams, Self-Hosted Mattermost và Discord**:
    - Gửi thông báo theo Project/Rule (issue mới, transition, `@mention`, sprint start/complete, alert).
    - **Link Unfurling** (dán link/key `ORION-42` vào chat tự bung thẻ tóm tắt có quyền xem phù hợp) và **Slash Commands** (`/jira create`, `/jira search`, `/jira mine`).
    - Nút tương tác nhanh ngay trong chat (Assign to me / Transition status / Add comment) và đăng ký action *"Send Chat Message"* vào **Automation Rules**.
- [ ] **Email-to-Issue & Reply-by-Email Crate (`crates/integration-mail-ingest`):**
  - Hỗ trợ **IMAP polling** (có TLS/Custom CA cho mail server nội bộ) và **Inbound Mail Webhook**:
    - Gửi email vào địa chỉ project (ví dụ `support@company.com`, `bugs@company.com`) → tự tạo Issue kèm file đính kèm và strip chữ ký/quote.
    - Trả lời (Reply) trực tiếp vào email thông báo của Compasify → khớp `Message-ID` / `In-Reply-To` / `[ORION-42]` để tự thêm **Comment** đúng vào Issue đó!
  - **Project Tab `Inbox` (Hộp thư công việc đến / Triage Queue — chuyển tiếp từ M5.1):**
    - Tích hợp vào thanh tabs dự án & nút `+` thêm view (`enabled_views`), đóng vai trò hộp thư triage tập trung cho các yêu cầu đến từ **Email-to-Issue (`integration-mail-ingest`)**, **ChatOps** và các nguồn ingest bên ngoài trước khi đưa vào Backlog/Board chính thức.
    - Hỗ trợ thao tác triage nhanh: **Accept** (chuyển thành Issue chính thức vào Backlog/Sprint/Board), **Link / Merge Duplicate** (gộp vào Issue sẵn có), **Snooze** hoặc **Decline** (kèm lý do), bộ lọc theo nguồn/trạng thái xử lý và phân quyền theo Project Role.
  - **Smart Link Embeds (TipTap):** Nhận diện & hiển thị thẻ preview gọn đẹp khi dán link **Confluence, GitLab MR, GitHub PR, Figma, Grafana, Sentry** vào Description/Comment/Docs.
- **Definition of Done:** Toàn bộ 4 plugin crates (`integration-confluence`, `integration-gitlab`, `integration-chat`, `integration-mail-ingest`) biên dịch & test độc lập (`cargo test --workspace`), có mock/wiremock test đầy đủ TLS/PAT/Smart Commit/Chat slash/IMAP-to-Issue/Confluence CQL, và hoạt động thống nhất trong **Apps & Integrations Hub**.

---

### M8 — Native Docs / Wiki Module (Plane-Style Knowledge Base)
*Xây dựng hệ thống Docs ngay trong Compasify (tương tự Confluence nhưng liền mạch, tốc độ cao), tham khảo trực tiếp kiến trúc & tính năng của `plane` (`page.py`, `components/pages/`, `packages/editor/`).*

- [ ] **Data Model & Phân quyền (`pages`, `project_pages`, `page_versions`, `page_logs`, `page_labels`):**
  - Hỗ trợ cả **Project Docs** (gắn vào từng dự án trên Project Sidebar) và **Global / Workspace Docs** (tri thức dùng chung toàn Organization).
  - Cây trang phân cấp không giới hạn (**Nested Sub-pages** qua `parent_id` + `sort_order` LexoRank), kéo-thả sắp xếp và di chuyển trang giữa các nhánh hoặc sang dự án khác (`moved_to_page` / `moved_to_project` kèm redirect).
  - Kiểm soát truy cập giống Plane + Jira: **`Public` (theo Project Role / Workspace) vs `Private` (chỉ chủ sở hữu & người được share)**, nút **Lock Page (`is_locked` — chống sửa nhầm)**, **Archive / Restore**, **Favorites**, **Labels**, và **Icon/Emoji (`logo_props`) + Cover Color**.
  - Lưu đồng thời **TipTap JSON (`content_json`), HTML (`content_html`) và Plain Text (`content_stripped`)** gắn **PostgreSQL `tsvector` FTS** để tìm kiếm tức thì chung với Issues trên Command Palette (`Cmd/Ctrl + K`).
- [ ] **Trình soạn thảo Block Editor & Cộng tác Real-Time:**
  - Nâng cấp TipTap thành **Full Document Editor** chuẩn Plane/Notion:
    - Chế độ **Full-Width / Standard-Width**, thanh toolbar định dạng đầy đủ (headings, callouts, toggle/collapsible blocks, code blocks có highlight, bảng, checklists, nhúng ảnh/video/file đính kèm, mục lục).
    - **Real-Time Multi-Account Collaboration qua Reverb WebSocket:** Hiển thị avatar người đang cùng xem/sửa trang, trạng thái lưu (`Syncing… / Saved / Offline`), tự động đồng bộ thay đổi và hỗ trợ khóa/cảnh báo xung đột (hoặc CRDT Yjs/Loro binary state trong `content_binary`).
    - **Inline Comments & Page Discussion:** Bình luận ở cấp trang hoặc highlight đoạn văn để thảo luận kèm `@mention` đồng đội.
- [ ] **Liên kết 2 chiều Docs ↔ Jira Issues (`PageLog` Knowledge Graph — điểm ăn tiền nhất!):**
  - Gõ `/` hoặc `#KEY-12` để **nhúng Issue Card sống** ngay trong tài liệu (tự cập nhật Status badge, Priority, Assignee theo thời gian thực).
  - **Bôi đen bất kỳ đoạn text nào trong Doc → 1-click "Create Issue"** (tự tạo Issue mới trong Project, điền Summary/Description và thay bằng Issue Card liên kết ngay tại chỗ!).
  - Theo dõi **`PageLog` (Backlinks & Forward Links):** Trên trang **Issue Detail**, mục **"Linked Docs / Mentioned in Pages"** tự động liệt kê mọi tài liệu đang nhắc tới Issue đó; tương tự giữa các Page có Backlinks liên kết qua lại.
- [ ] **Right Navigation Pane chuẩn Plane (4 Tabs chuyên nghiệp):**
  1. **Outline (Table of Contents):** Tự sinh mục lục theo H1/H2/H3 có scroll-spy, click nhảy thẳng tới đề mục.
  2. **Document Info:** Số từ, thời gian đọc ước tính, danh sách người đóng góp (`Contributors`), các Issue & Page liên kết (Backlinks).
  3. **Assets:** Thư viện tập trung toàn bộ ảnh/file đã tải lên trong tài liệu.
  4. **Version History (`page_versions`):** Tự động chụp snapshot theo chu kỳ & trước khi sửa lớn; xem trước bản cũ (read-only diff/preview) và **1-click Restore**.
- [ ] **Templates & Export:**
  - Bộ **Page Templates** dựng sẵn & cho phép team tự lưu template (PRD, Technical RFC, ADR, Sprint Retrospective, Release Notes, Meeting Notes, Incident Postmortem).
  - **Export Page:** Xuất sạch ra **Markdown (`.md`)**, **HTML**, và **PDF** (in ấn/chia sẻ ngoài tổ chức).
- **Definition of Done:** Toàn bộ luồng Docs (tạo cây sub-pages, Public/Private/Lock/Archive, TipTap block editor, nhúng Issue Card & Convert text → Issue, Backlinks hiện trên Issue Detail, 4-tab Right Pane với Outline + Version History Restore, Export MD/HTML/PDF, tìm kiếm chung với Issues) pass integration tests + Playwright E2E đa tài khoản.

---

## 5. PHẦN III — MỞ RỘNG NÂNG CAO VƯỢT JIRA (`M9–M11`)

> Triển khai sau khi Phần II (`M5–M8`) đạt chuẩn Production Enterprise hoàn chỉnh.

### M9 — Multi-Lens Workspace: monday.com, ClickUp & Asana Power-Ups
- [ ] **Dynamic Table / Spreadsheet Lens (monday.com / ClickUp):** TanStack Table + Virtualizer cho hàng chục nghìn dòng, inline editing mọi cell trực tiếp, **Formula Columns & Parent/Subtask Roll-up Columns**, Group-by bất kỳ trường nào, Conditional Formatting.
- [ ] **Project Tab `Calendar` & Asana-Style Planning (chuyển tiếp từ M5.1):**
  - **Project Tab `Calendar`:** Tích hợp vào thanh tabs dự án & nút `+` thêm view (`enabled_views`); hiển thị Issues, Sprints và Releases theo lịch Tuần/Tháng, hỗ trợ kéo-thả đổi due date / start date, tạo nhanh Issue trực tiếp trên ô ngày và đồng bộ bộ lọc của dự án.
  - **My Tasks:** Trang tổng hợp công việc cá nhân xuyên dự án với nhóm theo hạn xử lý / trạng thái.
  - **Project Tab `Goals` & Goals / OKRs / Portfolios (chuyển tiếp từ M5.1):** Tích hợp tab `Goals` vào dự án (qua nút `+` thêm view); tạo mục tiêu & Key Results, liên kết trực tiếp với Project, Epic và Issue để tự động cuộn tiến độ (roll-up) lên mục tiêu quý/tổ chức.
- [ ] **Project Tab `Forms` & Public Intake Forms (chuyển tiếp từ M5.1):** Tích hợp tab `Forms` vào dự án (qua nút `+` thêm view); trình dựng form (Form Builder) ánh xạ trực tiếp Issue Types, Standard Fields & Custom Fields của dự án (có trường bắt buộc, giá trị mặc định, tệp đính kèm); hỗ trợ link nội bộ hoặc link public để khách hàng/phòng ban khác gửi yêu cầu tự tạo Issue vào đúng Project & Backlog (hoặc đẩy vào `Inbox` triage của M7 nếu bật).

### M10 — Microsoft Project-Class Scheduling Engine & Interactive Gantt (`crates/pm-sched` + `crates/pm-wasm`)
*(Tận dụng/kế thừa trực tiếp các crate lõi MIT/Apache-2.0 từ `plannercraft` cho CPM 1/10 phút, `.mpp`, MSPDI XSD và PDF Gantt Import; kết hợp bổ sung Resource Levelling, EVM & Monte Carlo từ tham khảo `ProjectsCraft`)*
- [ ] **Pure Rust Scheduling Engine (`crates/pm-sched` + `crates/pm-wasm`, dựa trên `plannercraft-core`):** Số nguyên 1/10 phút (zero float drift), Calendar đa tầng (Task ∩ Resource Calendar, cuối tuần, ngày lễ & ngoại lệ lặp), lập lịch xuôi & ngược, `FS/SS/FF/SF` + Lag/Lead, 8 constraints (`ASAP..MFO`), link trên Summary Task, 11 Baselines, Split Tasks (`Stop`/`Resume`), **`explain_date`** (giải thích chuỗi nguyên nhân dời ngày), **`what_if`** (giả lập thử không làm bẩn dữ liệu), compile sang **`wasm32`** tính lại `0 ms` ngay trên trình duyệt.
- [ ] **Project Tab `Timeline` & Interactive Gantt Canvas (chuyển tiếp từ M5.1):** Tích hợp tab `Timeline` vào thanh tabs dự án & nút `+` thêm view (`enabled_views`) cho chế độ Roadmap theo Epic → Child Issues ngay trong từng Project, mở rộng mượt sang Interactive Gantt Canvas đầy đủ: trục ngày dương lịch (Day/Week/Month/Quarter), kéo thanh bar đổi ngày, kéo mép đổi duration, kéo nối dependency trực tiếp, Critical Path & Multiple Baselines, tooltip giải thích ngày từ `explain_date`.
- [ ] **Portfolio Plans & Menu `…` → `Plan` (chuyển tiếp từ M5.1):** Xây dựng mô hình **Plan** cấp Portfolio gom nhiều Project, Team, Release và Epic vào một kế hoạch tổng thể (cross-project timeline, dependency liên dự án, scenario `what_if`, chia sẻ read-only/export); bổ sung lối vào **`Plan`** trong menu `…` của Project header để gắn dự án hiện tại vào một Plan có sẵn hoặc tạo Plan mới.
- [ ] **Project Tab `Capacity` & Resource Capacity / Levelling (chuyển tiếp từ M5.1):** Tích hợp tab `Capacity` vào thanh tabs dự án & nút `+` thêm view (`enabled_views`) hiển thị năng lực theo từng thành viên & Team (story points / giờ công theo Sprint hoặc khoảng thời gian, so sánh phân bổ vs sức chứa, cảnh báo quá tải), kết nối với effective-dated rates, Workload Heatmap và Priority-Rule Resource Levelling có preview diff & giải thích.
- [ ] **EVM, Monte Carlo & Enterprise Schedule Interop (`crates/pm-format`, kế thừa `plannercraft-mpp` / `mspdi` / `pdfimport` / `pdf`):**
  - Đọc trực tiếp file nhị phân **Microsoft Project `.mpp` / `.mpt` (MPP14: Project 2010–2021 & M365)** bằng pure Rust.
  - Đọc/Ghi **MSPDI `.xml` có kiểm chứng XSD & bảo toàn `Extras`** khi round-trip, cùng **Primavera P6 `.xer`**.
  - **PDF Gantt Importer (`plannercraft-pdfimport`):** Import ngược bảng tiến độ nhận dưới dạng PDF (đọc bảng + mũi tên dependency vẽ trên hình Gantt) thành lịch trình động chạy được CPM!
  - Xuất **Vector PDF Gantt (`krilla`)**, SVG Gantt & HTML Executive Report; tích hợp ANSI/EIA-748 EVM S-Curve thật & Monte Carlo PERT (`P10/P50/P80/P90`, Histogram, Tornado).

### M11 — ArtCraft-Style Agent-Native Layer (`crates/pm-mcp` & `apps/pm-cli`)
- [ ] **Permission-Aware MCP Server (Streamable HTTP & stdio) & CLI:** Xác thực bằng Personal API Token và tôn trọng 100% **Jira Permission Schemes, Issue Security & Docs Access** của chủ token; cho phép AI Agents tìm kiếm JQL, quản lý Sprint/Issues, đọc/viết Native Docs, truy vấn Confluence/GitLab plugin, và chạy CPM/EVM/Monte Carlo.
