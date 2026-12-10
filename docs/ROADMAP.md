# Compasify — Architecture & Product Roadmap

> **Tôn chỉ phát triển:** Clone đầy đủ và mượt mà toàn bộ cốt lõi của **Jira Software** — đặt trọng tâm số 1 vào **làm việc nhóm nhiều tài khoản (Multi-Account Team Collaboration)** — rồi sau đó mới mở rộng thêm các lăng kính & công cụ chuyên sâu từ **monday.com, ClickUp, Asana, Microsoft Project** và **ArtCraft AI (MCP)** trên cùng một nền dữ liệu duy nhất.

---

## 1. Hiện trạng Workspace & Tech Stack (`compasify`)

Dự án đã được khởi tạo tại `compasify` trên nền **Web-only Full-Stack Rust**:

| Thành phần | Công nghệ thực tế trong repo | Vai trò |
| :--- | :--- | :--- |
| **Backend & App Host** | **Laravel for Rust (`laravel-rust 0.3`, Rust Edition 2024)** | Routing (`web.rs`, `api.rs`, `channels.rs`), Auth Session/OAuth, `#[model]`, `#[policy]`, `Valid<T>`, Queues, Durable Workflows, Mail, Storage. |
| **Database & Cache** | **PostgreSQL** (`database-postgres`) + **Redis** | Lưu trữ quan hệ chuẩn ACID, sequence key nguyên tử (`PROJ-123`), Full-Text Search (`tsvector` + `pg_trgm`), Queue/Cache/Presence. |
| **Real-Time Team Sync** | **Laravel Broadcasting (`src/routes/channels.rs` / Reverb)** | Private & Presence WebSocket channels: live board drag-drop, live issue updates, avatar người đang xem/sửa, thông báo real-time. |
| **Frontend Web SPA** | **Inertia.js v3 + React 19 + TypeScript 5.9 + Tailwind CSS v4 + Vite Plus** | Giao diện web chuẩn SaaS (DOM thật, URL deep-link `/browse/KEY-1`, gõ tiếng Việt IME chuẩn, responsive, SSR-ready). |
| **UI Component Stack** | **shadcn/ui (Radix UI)** + **TipTap** + **@dnd-kit** + **TanStack Table** + **Apache ECharts** | Thẩm mỹ sắc nét kiểu Jira Cloud / Linear, rich-text `@mention`, kéo-thả Kanban/Backlog mượt 60 FPS, biểu đồ Agile & EVM. |
| **Pure Rust Engines (mở rộng theo phase)** | `crates/jql` (M3), `crates/pm-sched` + `crates/pm-wasm` (M6), `crates/pm-format` (M6), `crates/pm-mcp` (M7) | Chỉ tách crate độc lập khi cần thuật toán thuần (JQL parser, CPM/EVM/Monte Carlo chạy được cả WASM 0 ms trên trình duyệt, MCP). |

---

## 2. Kiến trúc tổng thể (Jira-First Multi-Account Collaboration)

```mermaid
flowchart TD
    subgraph Browser["Browser Client — Multiple Teammates Online"]
        UI["React 19 + TypeScript + Tailwind v4 + shadcn/ui"]
        JIRA_UI["Board / Backlog / Issue Detail / JQL Navigator / Dashboards"]
        EXTRA_UI["Phase II Lenses: Dynamic Table / Gantt Canvas + pm-wasm"]
        WS_C["WebSocket Client (Private & Presence Channels)"]
    end

    subgraph Server["compasify — Laravel for Rust (crate: app)"]
        AUTH["Multi-Account Auth + OAuth + Org/Team Tenancy"]
        POL["Jira Permission Schemes & Issue Security (#[policy])"]
        HTTP["Resource Handlers (Inertia + REST API v1)"]
        RT["Broadcast Channels (Reverb / Redis PubSub)"]
        AUTO["Queues & Durable Workflows (Automation, Emails, Webhooks)"]
        DB["PostgreSQL (Migrations, FTS, Audit Log, LexoRank)"]
    end

    subgraph Engines["Pure Rust Domain Crates (Added Incrementally)"]
        JQL["crates/jql (M3: JQL Parser -> Parameterized SQL)"]
        SCHED["crates/pm-sched + pm-wasm (M6: Calendar CPM, Levelling, EVM, Monte Carlo)"]
        FMT["crates/pm-format (M6: quick-xml MSPDI, P6 XER, Jira JSON)"]
        MCP["crates/pm-mcp (M7: Permission-Aware AI Agent MCP)"]
    end

    UI --> JIRA_UI
    UI --> EXTRA_UI
    UI <--> HTTP
    WS_C <--> RT
    EXTRA_UI --> SCHED

    HTTP --> AUTH
    HTTP --> POL
    HTTP --> DB
    HTTP --> RT
    HTTP --> AUTO
    HTTP --> JQL
    HTTP --> SCHED
    HTTP --> FMT
    MCP --> POL
    MCP --> HTTP
```

---

## 3. PHẦN I — 100% JIRA SOFTWARE PARITY (Trọng tâm Multi-Account Collaboration)

> Toàn bộ Phần I (M0 → M4) tập trung hoàn thiện trải nghiệm **Jira Software hoàn chỉnh cho đội nhóm nhiều tài khoản**. Chưa thêm các module ngoài Jira cho đến khi Phần I chạy ổn định, đẹp và mượt.

### M0 — Multi-Account, Organizations, Teams, Roles & Permission Schemes (Tuần 1–2)
*Nền móng hợp tác nhóm kiểu Jira được xây ngay từ ngày đầu, không chắp vá về sau.*

- [ ] **Multi-Account & Identity:**
  - Đăng ký, đăng nhập (Session Auth), xác thực email, quên/đặt lại mật khẩu, quản lý phiên đăng nhập.
  - Hồ sơ cá nhân: Avatar upload, Display Name, Job Title, Department, Timezone, Locale (hỗ trợ tiếng Việt & tiếng Anh).
  - Social OAuth (Google, GitHub, Microsoft) + Personal API Tokens (phục vụ REST API, CLI và MCP sau này).
- [ ] **Multi-Tenant Organizations / Sites & People Teams:**
  - Một tài khoản có thể tham gia nhiều **Organization (Site)** và chuyển đổi nhanh trên thanh điều hướng.
  - Mời đồng đội qua **Email Invitation** (kèm role mặc định, hạn dùng, hủy lời mời) hoặc Invite Link.
  - Quản lý **User Groups** (`site-admins`, `developers`, `qa`, `pm`) và **Teams** (nhóm chức năng xuyên dự án để tag `@team-backend`, gán team vào issue/board).
- [ ] **Jira-Style Project Roles & Permission Schemes:**
  - Định nghĩa **Project Roles** (`Administrator`, `Developer`, `QA`, `Project Manager`, `Viewer`) gán cho từng User hoặc Group trong mỗi dự án.
  - Hệ thống **Permission Schemes** (tái sử dụng nhiều dự án) thực thi chặt qua `#[policy]` của Laravel Rust: `Browse Projects`, `Create Issues`, `Edit Issues`, `Transition Issues`, `Assign Issues`, `Assignable User`, `Delete Issues`, `Manage Sprints`, `Add/Edit/Delete Own or All Comments`, `Work On Issues`, `Manage Watchers`, `Link Issues`, `Administer Projects`.
- [ ] **App Shell chuẩn Jira Cloud (shadcn/ui + Tailwind v4):**
  - Top Navigation Bar: *Your Work*, *Projects*, *Filters*, *Dashboards*, *Teams*, nút **Create (+)** mở Global Create Issue Modal từ bất kỳ trang nào, Global Quick Search (`/`), Notification Bell, Account Switcher & Dark/Light Mode.
  - Collapsible Project Sidebar (Planning / Development / Operations / Project Settings).
- **Definition of Done:** Nhiều tài khoản khác nhau đăng ký, tạo Organization, mời nhau vào cùng 1 Project với các Role khác nhau; `cargo test` kiểm tra chặt mọi policy phân quyền (user không có quyền bị chặn `403`).

---

### M1 — Projects, Issue Engine, Rich Collaboration & Real-Time Presence (Tuần 3–4)
*Xương sống dữ liệu và trải nghiệm cộng tác mượt mà trên từng Issue.*

- [ ] **Project Management:**
  - Tạo Project theo template **Scrum** hoặc **Kanban**, Project Key duy nhất (`ORION`, `APP`...), Project Lead, Default Assignee, Category, Avatar, Project Settings, Archive/Restore.
  - Bộ đếm Issue Key nguyên tử theo từng Project (`ORION-1`, `ORION-2`...) có đường dẫn chuẩn `/browse/ORION-1` (hỗ trợ redirect nếu Issue bị Move sang Project khác).
- [ ] **Unified Issue Core & Hierarchy:**
  - Cấu trúc phân cấp chuẩn Jira: **Epic** → **Story / Task / Bug** → **Sub-task** (hỗ trợ thêm Custom Issue Types).
  - Đầy đủ trường chuẩn: Summary, Rich-Text Description, Priority (`Highest` → `Lowest`), Status, Resolution (`Done`, `Won't Do`, `Duplicate`, `Cannot Reproduce`), Assignee, Reporter, Story Points, Original/Remaining Estimate, Start Date, Due Date, Labels, Components, Fix Versions, Affects Versions, Parent/Epic.
  - **TipTap Rich-Text Editor:** Heading, checklist, code block có highlight, bảng, kéo-thả/paste ảnh trực tiếp, `/` slash commands, autocomplete **`@mention`** đồng đội và auto-preview **`ORION-12`** khi gõ mã issue.
- [ ] **Multi-Account Collaboration trên Issue Detail:**
  - **Comments:** Rich-text comments, `@mention`, Emoji Reactions, phân quyền sửa/xóa comment (own vs all), link trực tiếp tới từng comment.
  - **Watchers & Voters:** Auto-watch khi tạo/assign/comment/mention; thêm/xóa đồng đội khỏi danh sách Watcher; bình chọn (Vote) issue.
  - **Activity Stream (All / Comments / History / Worklog):** Ghi log chi tiết *ai thay đổi trường nào, từ giá trị cũ sang mới, lúc nào*.
  - **Attachments:** Upload nhiều file/ảnh/PDF (local/S3), lightbox preview ảnh & tải xuống theo đúng quyền dự án.
  - **Issue Links:** `blocks / is blocked by`, `clones / is cloned by`, `duplicates / is duplicated by`, `relates to`, `causes / is caused by`.
  - **Time Tracking & Worklogs:** Ghi nhật ký giờ làm (`1d 2h 30m`), tự động tính tổng Logged vs Remaining Estimate.
- [ ] **Real-Time Collaboration & Notifications (Reverb + Queues):**
  - WebSocket **Presence Channel** trên trang Issue: hiển thị avatar các đồng đội đang cùng xem/sửa issue; kiểm tra version chống ghi đè mất dữ liệu (optimistic concurrency warning khi 2 người sửa description cùng lúc).
  - Push cập nhật tức thì comment mới, đổi assignee, đổi status lên màn hình đồng đội không cần F5.
  - **Notification Center (In-app + Email Queue):** Chuông thông báo real-time + Notification Schemes cấu hình sự kiện gửi thông báo (Assigned, Mentioned, Watched Issue Updated, Comment Added).
- **Definition of Done:** 2–3 tài khoản mở cùng 1 issue trên 2 trình duyệt: thấy presence của nhau, comment `@mention` báo chuông + đẩy real-time tức thì, đổi trường ghi đầy đủ History, upload ảnh/log work mượt mà.

---

### M2 — Customizable Workflows, Scrum Backlog, Active Boards & Agile Reports (Tuần 5–7)
*Đạt trọn vẹn trải nghiệm Scrum & Kanban làm nên tên tuổi Jira Software.*

- [ ] **Customizable Workflows Engine:**
  - 3 Status Categories chuẩn màu Jira: `To Do` (xám), `In Progress` (xanh dương), `Done` (xanh lá).
  - **Workflow Scheme & Visual Editor:** Tùy chỉnh trạng thái và các đường chuyển (`Transitions`) theo từng Issue Type.
  - Hỗ trợ **Conditions** (chỉ role/assignee được phép chuyển), **Validators** (bắt buộc nhập Resolution / Comment / Assignee trước khi đóng), **Post-functions** (tự gán Resolution, tự assign, gửi event), và **Transition Screen** (popup nhập trường bắt buộc khi kéo card).
- [ ] **Scrum Backlog & Sprint Lifecycle:**
  - Màn hình **Backlog**: Epic Panel bên trái (lọc, xem thanh tiến độ Epic, kéo issue gán vào Epic) + danh sách Sprint (Active / Future) & Backlog bên phải.
  - Sắp xếp ưu tiên mượt bằng **Fractional Indexing (`LexoRank`)** — kéo thả hàng nghìn issue không cần cập nhật lại thứ tự toàn bảng.
  - Inline edit Story Points / Assignee / Priority ngay trên dòng backlog; tạo Sprint, sửa Sprint Goal & thời gian, **Start Sprint**, **Complete Sprint** (chọn đẩy issue chưa xong sang Sprint mới hoặc về Backlog).
- [ ] **Active Scrum & Kanban Boards:**
  - Kéo-thả card mượt 60 FPS (`@dnd-kit`) giữa các cột và trong cùng cột; **đồng bộ real-time qua WebSocket cho toàn bộ thành viên đang mở board**.
  - Cấu hình Board chuyên sâu: Mapping nhiều Status vào 1 Cột, **WIP Limits** (Min/Max tô cảnh báo cột), **Swimlanes** (theo Epic, Assignee, Stories, Priority hoặc Query), **Quick Filters** (*Only My Issues*, *Recently Updated*, *Blocked*, custom filters), tùy biến Card Layout (hiện key, avatar, priority, story points, labels, epic pill, due date).
  - **Slide-over Issue Detail Panel** ngay bên cạnh Board/Backlog để sửa nhanh không rời màn hình.
- [ ] **Releases (Versions) & Components:**
  - Quản lý Version (`Unreleased / Released / Archived`), progress bar theo status category, trang Release detail & auto-generated Release Notes.
  - Quản lý Components kèm Component Lead (tự động assign khi tạo issue chọn component).
- [ ] **Jira Agile Reports (Apache ECharts):**
  - **Sprint Burndown Chart** (Ideal line vs Actual remaining + ghi nhận scope creep khi thêm/bớt issue giữa sprint).
  - **Velocity Chart** (Committed vs Completed qua các Sprint).
  - **Cumulative Flow Diagram (CFD)**, **Control Chart (Cycle Time / Lead Time)**, và **Created vs Resolved Chart**.
- **Definition of Done:** Một team Scrum/Kanban nhiều người có thể chạy trọn vẹn chu kỳ Planning → Backlog → Active Board (real-time drag-drop) → Complete Sprint → xem Burndown/Velocity và phát hành Release giống hệt Jira Software.

---

### M3 — JQL Search Engine, Saved Filters, Custom Fields, Bulk Ops & Dashboards (Tuần 8–10)
*Sức mạnh tra cứu, tùy biến và báo cáo quản trị của Jira.*

- [ ] **JQL Parser & SQL Compiler (`crates/jql`):**
  - Viết parser JQL thuần Rust biên dịch sang **Parameterized PostgreSQL Queries** (chống SQL injection tuyệt đối, tận dụng index & `tsvector`/`pg_trgm`).
  - Hỗ trợ cú pháp chuẩn Jira: `=`, `!=`, `IN`, `NOT IN`, `~`, `!~`, `>`, `>=`, `<`, `<=`, `IS EMPTY`, `IS NOT EMPTY`, `AND`, `OR`, `NOT`, `ORDER BY`, hàm thời gian & ngữ cảnh (`currentUser()`, `membersOf("developers")`, `openSprints()`, `futureSprints()`, `startOfDay()`, `-7d`), và lịch sử (`WAS`, `CHANGED`).
  - Thanh tìm kiếm trên UI có **Autocomplete + Syntax Highlighting** + chuyển đổi 1-click giữa **Basic Filter Dropdowns** và **JQL Mode**.
- [ ] **Issue Navigator, Saved Filters & Bulk Operations:**
  - Màn hình **All Issues** hỗ trợ List View (chọn/sắp xếp cột hiển thị) và Split View.
  - Lưu **Saved Filters**, chia sẻ quyền xem/sửa theo Project/Group/Org, gắn Favorites, đặt lịch **Email Filter Subscription** (qua Laravel Rust Scheduler + Queue), Export CSV / JSON.
  - **Bulk Operations** (chọn nhiều issue bằng checkbox): Bulk Edit Fields, Bulk Transition, Bulk Move (sang Project khác kèm map Status), Bulk Watch/Unwatch, Bulk Delete.
- [ ] **Custom Fields, Screens & Issue Security:**
  - Hỗ trợ đầy đủ loại Custom Field: Short Text, Paragraph, Number, Date, DateTime, Single Select, Multi Select, Checkbox, Radio, User Picker (single/multi), URL, Labels — cấu hình Context theo Project & Issue Type.
  - **Field Screens:** Tùy chọn trường nào hiện ở màn hình Create / Edit / View / Transition.
  - **Issue Security Schemes:** Cho phép giới hạn chỉ một nhóm cụ thể (ví dụ `Security Team` hoặc `Managers`) mới nhìn thấy các issue nhạy cảm.
- [ ] **Dashboards & Gadgets:**
  - Tạo nhiều Dashboard (cá nhân hoặc chia sẻ cho Team/Org), kéo-thả sắp xếp layout 1–3 cột.
  - Bộ Gadgets chuẩn Jira: *Assigned to Me*, *Filter Results*, *Pie Chart*, *Two-Dimensional Filter Statistics*, *Created vs Resolved*, *Sprint Health*, *Sprint Burndown*, *Activity Stream*.
- **Definition of Done:** Viết JQL phức tạp lọc hàng chục nghìn issue dưới `50 ms`, tạo Dashboard chia sẻ cho sếp/team, bulk edit 100 issue trong 1 thao tác, và tùy biến Custom Fields theo từng dự án.

---

### M4 — Jira Automation, Dev Panel (GitHub/GitLab), Importer & Enterprise Admin (Tuần 11–13)
*Hoàn thiện 100% Jira Parity ở mức triển khai Production cho doanh nghiệp.*

- [ ] **Jira Automation Rules (Laravel Rust Queues & Durable Workflows):**
  - Trình dựng luật trực quan **When (Trigger) → If (Condition) → Branch (Related Issues) → Then (Action)**:
    - *Triggers:* Issue Created, Issue Transitioned, Field Value Changed, Comment Added, Sprint Started/Completed, Scheduled (Cron), Incoming Webhook.
    - *Conditions:* JQL Condition, User Condition, Issue Fields Condition, Related Issues Condition.
    - *Branches:* Parent, Sub-tasks, Epic Stories, Linked Issues.
    - *Actions:* Edit Issue, Transition Issue, Assign (Specific / Round-Robin / Balanced Workload), Create Sub-tasks, Add Comment, Send Email, Send Outbound HTTP/Slack/Discord Webhook.
  - **Rule Audit Log:** Xem lịch sử chạy thành công/lỗi, thời gian thực thi và retry cho từng rule.
- [ ] **Development Panel (GitHub & GitLab Integration):**
  - Kết nối GitHub App / GitLab Webhook nhận sự kiện Branch, Commit, Pull Request, CI Pipeline theo Issue Key (`ORION-42`).
  - Hiển thị **Development Panel** ngay trên Issue Detail (số branch, commits, trạng thái PR Open/Merged, CI pass/fail) + Smart Automation (tự chuyển `In Review` khi mở PR, tự chuyển `Done` khi merge).
- [ ] **Jira Migration Importer & Enterprise Admin:**
  - Công cụ **Import từ Jira Cloud / Jira Server (JSON / CSV)**: ánh xạ tự động Projects, Users, Issue Types, Statuses, Priorities, Comments, Links và Attachments.
  - **Global Audit Log** (theo dõi mọi thay đổi phân quyền, workflow, project settings), **REST API v1** kèm tài liệu OpenAPI, Webhook Manager, và bộ **Docker / `docker-compose.yml`** self-hosted 1 lệnh.
- **Definition of Done:** Đạt **Jira Software Feature Parity** cho đội ngũ 10–500+ thành viên hoạt động thực tế; có thể migrate dự án từ Jira sang và vận hành production ổn định.

---

## 4. PHẦN II — MỞ RỘNG SỨC MẠNH VƯỢT JIRA (monday.com, ClickUp, Asana, MS Project & ArtCraft AI)

> Chỉ triển khai sau khi Phần I (M0–M4) đã hoàn chỉnh. Toàn bộ tính năng Phần II dùng chung bảng `issues`, `projects`, `users`, `permissions` của Jira — chỉ là các **Lens và Engine mới chiếu lên cùng dữ liệu**.

### M5 — Multi-Lens Workspace: monday.com, ClickUp & Asana Power-Ups (Tuần 14–16)
- [ ] **Dynamic Table / Spreadsheet Lens (monday.com / ClickUp):**
  - TanStack Table + Virtualizer cho hàng chục nghìn dòng, inline editing mọi cell trực tiếp, Group-by bất kỳ trường nào, Conditional Formatting.
  - **Formula Columns & Roll-up Columns:** Tự tính công thức giữa các Custom Fields và tổng hợp (Sum/Avg/Min/Max/Progress) từ Sub-task lên Story/Epic.
- [ ] **Asana-Style Planning & Personal Productivity:**
  - **Calendar View** (tháng/tuần, kéo-thả đổi ngày hạn), **My Tasks** cá nhân gom việc xuyên mọi Project, **Goals / OKRs & Portfolios** (theo dõi tiến độ nhiều Project & Epic theo mục tiêu quý).
- [ ] **ClickUp-Style Project Docs & Public Intake Forms:**
  - **Project Wiki / Docs** liên kết 2 chiều với Issue (cùng TipTap editor + collaborative editing).
  - **Public Intake Forms:** Tạo form có URL chia sẻ ra ngoài (khách hàng / phòng ban khác gửi yêu cầu tự tạo Issue vào đúng Project & Queue).

### M6 — Microsoft Project-Class Scheduling Engine & Interactive Gantt (Tuần 17–20)
- [ ] **Pure Rust Scheduling Engine (`crates/pm-sched` + `crates/pm-wasm`):**
  - **Calendar-Aware CPM:** Forward/Backward Pass bỏ qua cuối tuần & ngày lễ (theo Project Calendar / Resource Calendar), đủ `FS/SS/FF/SF` + Lag/Lead, đủ 8 constraints (`ASAP..MFO`), phát hiện vòng lặp (`CycleDetected`), **WBS Summary Roll-up tự động**.
  - Biên dịch sang **`wasm32`** để chạy ngay trong trình duyệt với độ trễ `0 ms` khi kéo-thả!
- [ ] **Interactive Gantt Canvas (HTML5 Canvas / WebGPU + `pm-wasm`):**
  - Trục ngày dương lịch (Day/Week/Month/Quarter zoom), đường Today/Status Date, highlight **Critical Path**, **Multiple Named Baselines** (so sánh kế hoạch gốc vs thực tế).
  - Kéo thanh bar dời ngày, kéo mép đổi duration, kéo nối dependency trực tiếp trên canvas → `pm-wasm` tính lại toàn bộ lịch tức thì, thả chuột mới lưu lên server & broadcast cho cả team.
- [ ] **Resource Capacity & Levelling:**
  - Quản lý năng lực nhân sự (`max_units`, lịch nghỉ cá nhân, effective-dated cost rates), **Workload Heatmap** theo ngày/tuần, Priority-Rule Resource Levelling có preview diff & lời giải thích.
- [ ] **EVM, Monte Carlo Risk & Interop (`crates/pm-format`):**
  - ANSI/EIA-748 **Earned Value Management** (`BAC, PV, EV, AC, SV, CV, SPI, CPI, EAC, ETC, VAC, TCPI`) vẽ **S-Curve thật từ lịch sử tiến độ**.
  - **Monte Carlo PERT Simulator** (`P10/P50/P80/P90`, Histogram & Criticality Tornado Chart).
  - Import/Export **Microsoft Project MSPDI `.xml` (`quick-xml`)**, **Primavera P6 `.xer`**, xuất **SVG Gantt** và **HTML Executive Report**.

### M7 — ArtCraft-Style Agent-Native Layer: Permission-Aware MCP & CLI (Tuần 21–22)
- [ ] **MCP Server (`crates/pm-mcp`, Streamable HTTP + stdio) & `apps/pm-cli`:**
  - Xác thực bằng Personal API Token và **tôn trọng 100% Jira Permission Schemes & Issue Security** của chủ token.
  - Cho phép AI Agents (Antigravity, Claude, Codex) tìm kiếm bằng JQL, phân rã Epic thành Story/Sub-task, lập kế hoạch Sprint, chuyển trạng thái qua Workflow hợp lệ, chạy CPM/Levelling/EVM/Monte Carlo và comment `@mention` đồng đội như một thành viên trong nhóm.
