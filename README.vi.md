<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="public/brand/compasify-logo-dark.svg">
    <img src="public/brand/compasify-logo.svg" width="320" alt="Compasify">
  </picture>
</p>

<p align="center"><a href="README.md">English</a> · <strong>Tiếng Việt</strong></p>

<h3 align="center">Một cho tất cả. Dành cho những đội có cả người và AI agent.</h3>

<p align="center">Lên kế hoạch, viết, thiết kế và trò chuyện trong một không gian làm việc mã nguồn mở, trên máy chủ của bạn.</p>

<p align="center">
  <a href="LICENSE.md"><img src="https://img.shields.io/badge/license-MIT-0C66E4" alt="Giấy phép MIT"></a>
  <a href="https://github.com/compasify/compasify/actions/workflows/ci.yml"><img src="https://github.com/compasify/compasify/actions/workflows/ci.yml/badge.svg" alt="Trạng thái CI"></a>
  <img src="https://img.shields.io/badge/Rust-1.99%2B-orange?logo=rust" alt="Rust 1.99 trở lên">
  <img src="https://img.shields.io/badge/React-19-61DAFB?logo=react&logoColor=black" alt="React 19">
  <a href="CONTRIBUTING.md"><img src="https://img.shields.io/badge/PRs-welcome-2ea44f" alt="Hoan nghênh pull request"></a>
</p>

<p align="center">
  <a href="#chạy-thử-bằng-docker">Chạy thử</a> ·
  <a href="#compasify-có-gì">Tính năng</a> ·
  <a href="#dự-án-đang-ở-đâu">Hiện trạng</a> ·
  <a href="docs/ARCHITECTURE.md">Kiến trúc</a> ·
  <a href="#cùng-xây-dựng">Đóng góp</a>
</p>

<p align="center">
  <img src="docs/images/all-in-one.vi.svg" width="100%" alt="Jira, Confluence, Notion, Canva, Figma, Slack, Word, Excel và PowerPoint cùng nối về Compasify">
</p>

---

Kế hoạch nằm ở một công cụ. Tài liệu nằm ở công cụ khác. Tiến độ là một file trên máy của ai đó, còn trợ lý AI của bạn thì chẳng thấy được gì.

**Compasify đưa tất cả về cùng một nơi.** Biến một câu trong tài liệu thành công việc. Kéo công việc đó trên bảng. Xem nó trên biểu đồ Gantt. Rồi để trợ lý AI nhận việc qua MCP, bằng khóa do bạn kiểm soát.

## Vì sao nên thử

- **AI agent làm được việc thật.** Máy chủ [MCP](https://modelcontextprotocol.io) có sẵn cung cấp hơn 100 công cụ cho công việc, sprint và tài liệu. Bạn chọn công cụ cho từng khóa, và mọi lệnh đều theo đúng quyền như REST API.
- **Tài liệu và công việc gắn với nhau.** Nhúng công việc vào trang, biến đoạn chữ đang chọn thành công việc, và xem mọi trang có nhắc tới nó.
- **Tìm kiếm có ngôn ngữ riêng và chạy nhanh.** Viết câu tìm chính xác bằng CQL (Compasify Query Language). Bộ test tìm kiếm trên 10.000 công việc và báo lỗi nếu có truy vấn đo tốc độ không xong được trong 50 ms.
- **Mở được file dự án thật.** Đọc file `.mpp` của Microsoft Project và tiến độ Primavera P6, có đường găng, baseline, giá trị thu được (EVM) và dự báo Monte Carlo.
- **Là của bạn.** Mã nguồn theo giấy phép MIT, dữ liệu nằm trong PostgreSQL của bạn, và AI là tùy chọn. Dùng được OpenAI, Anthropic, Ollama, vLLM hoặc dịch vụ tương thích.

## Compasify có gì

Mười hai công cụ trong một nơi làm việc. Bấm vào ảnh để xem cỡ lớn.

<table>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/images/screenshots/board.webp"><img src="docs/images/screenshots/board.webp" width="100%" alt="Quản lý công việc trong Compasify"></a>
      <br><strong>Quản lý công việc</strong> · như Jira
      <br>Bảng Scrum và Kanban, backlog, sprint, epic và bản phát hành, với quy trình và trường của riêng bạn. Tìm mọi thứ bằng CQL.
    </td>
    <td width="50%" valign="top">
      <a href="docs/images/screenshots/timeline.webp"><img src="docs/images/screenshots/timeline.webp" width="100%" alt="Lập tiến độ trong Compasify"></a>
      <br><strong>Lập tiến độ</strong> · như Microsoft Project
      <br>Biểu đồ Gantt có phụ thuộc, đường găng và baseline. Mở được tiến độ Microsoft Project và Primavera P6.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/images/screenshots/docs.webp"><img src="docs/images/screenshots/docs.webp" width="100%" alt="Tài liệu trong Compasify"></a>
      <br><strong>Tài liệu</strong> · như Confluence và Word
      <br>Cây trang nhiều người cùng viết, có công việc hiển thị trực tiếp, bình luận, lịch sử phiên bản và phê duyệt. Nhập và xuất Word.
    </td>
    <td width="50%" valign="top">
      <a href="docs/images/screenshots/database.webp"><img src="docs/images/screenshots/database.webp" width="100%" alt="Bảng dữ liệu trong Compasify"></a>
      <br><strong>Bảng dữ liệu</strong> · như Notion
      <br>Cột có kiểu, bộ lọc, quan hệ, tổng hợp và công thức. Xem cùng dữ liệu dạng danh sách, bảng thẻ hoặc lịch.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/images/screenshots/poster.webp"><img src="docs/images/screenshots/poster.webp" width="100%" alt="Thiết kế ấn phẩm trong Compasify"></a>
      <br><strong>Thiết kế ấn phẩm</strong> · như Canva
      <br>Poster, tờ rơi, danh thiếp và ảnh mạng xã hội, với ảnh, biểu tượng, biểu đồ và bộ nhận diện của bạn.
    </td>
    <td width="50%" valign="top">
      <a href="docs/images/screenshots/interface.webp"><img src="docs/images/screenshots/interface.webp" width="100%" alt="Thiết kế giao diện trong Compasify"></a>
      <br><strong>Thiết kế giao diện</strong> · như Figma
      <br>Thiết kế màn hình web và ứng dụng ngay cạnh công việc liên quan. Mở và lưu file <code>.fig</code>.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/images/screenshots/chat.webp"><img src="docs/images/screenshots/chat.webp" width="100%" alt="Trò chuyện trong Compasify"></a>
      <br><strong>Trò chuyện</strong> · như Slack
      <br>Kênh, tin nhắn riêng, thread và tệp. Dán liên kết công việc là thấy ngay trạng thái trong tin nhắn.
    </td>
    <td width="50%" valign="top">
      <a href="docs/images/screenshots/whiteboard.webp"><img src="docs/images/screenshots/whiteboard.webp" width="100%" alt="Bảng trắng trong Compasify"></a>
      <br><strong>Bảng trắng</strong> · cho ý tưởng ban đầu
      <br>Giấy nhớ, hình khối, đường nối, vẽ tay và bỏ phiếu. Biến giấy nhớ thành công việc khi ý tưởng đã rõ.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/images/screenshots/spreadsheet.webp"><img src="docs/images/screenshots/spreadsheet.webp" width="100%" alt="Bảng tính trong Compasify"></a>
      <br><strong>Bảng tính</strong> · như Excel
      <br>Công thức, định dạng và nhiều sheet. Nhập và xuất file Excel, CSV.
    </td>
    <td width="50%" valign="top">
      <a href="docs/images/screenshots/presentation.webp"><img src="docs/images/screenshots/presentation.webp" width="100%" alt="Trình chiếu trong Compasify"></a>
      <br><strong>Trình chiếu</strong> · như PowerPoint
      <br>Slide có bố cục, biểu đồ, ghi chú và chế độ xem cho người thuyết trình. File PowerPoint nhập vào hay xuất ra đều sửa được.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/images/screenshots/dashboard.webp"><img src="docs/images/screenshots/dashboard.webp" width="100%" alt="Dashboard và báo cáo trong Compasify"></a>
      <br><strong>Dashboard và báo cáo</strong> · để thấy toàn cảnh
      <br>Ghép dashboard từ nhiều tiện ích, và theo dõi burndown, velocity, cumulative flow, control chart.
    </td>
    <td width="50%" valign="top">
      <a href="docs/images/screenshots/agent.webp"><img src="docs/images/screenshots/agent.webp" width="100%" alt="AI agent trong Compasify"></a>
      <br><strong>AI agent</strong> · như đồng đội
      <br>Cấp cho agent tài khoản riêng và giao việc. Bạn quyết định thay đổi nào của agent phải có người duyệt.
    </td>
  </tr>
</table>

Compasify đáp ứng phần dùng hằng ngày của các công cụ này, không phải mọi tính năng. Ví dụ, mỗi lúc chỉ một người sửa một bảng tính, và macro cùng biểu đồ của Excel sẽ bị bỏ qua khi nhập.

### Và còn nữa

- **Trợ lý AI:** soạn công việc, sửa hoặc dịch văn bản, biến bản ghi lời họp thành biên bản, và hỏi đáp trên tài liệu có dẫn nguồn.
- **Công cụ AI của bạn:** kết nối Claude Code, Cursor, Codex hoặc VS Code qua MCP.
- **Tự động hóa:** luật dựng bằng giao diện, chạy theo sự kiện, theo lịch hoặc từ một nút trên công việc.
- **Kế hoạch nhiều dự án:** lịch, dạng bảng có cột công thức, giá trị thu được và dự báo rủi ro.
- **Ghi giờ làm:** nhật ký công việc và bảng chấm công theo tuần.
- **Cho lập trình viên:** liên kết GitHub và GitLab kèm tự chuyển trạng thái, REST API có mô tả OpenAPI, webhook và công cụ dòng lệnh.
- **Chat và email:** tin dự án trong Slack, Microsoft Teams, Mattermost hoặc Discord; tạo công việc từ chat hoặc email.
- **Nhập và xuất:** tài liệu từ Confluence, Markdown, HTML và Word; xuất ra Word, PDF, HTML và Markdown.
- **Quản trị:** tổ chức, bộ quyền, bảo mật từng công việc, LDAP và Active Directory, OpenID Connect, đăng nhập hai lớp và nhật ký kiểm toán.

Giao diện có tiếng Anh và tiếng Việt, nền sáng và nền tối.

## Chạy thử bằng Docker

Bạn cần Docker có Compose 2.24 trở lên và OpenSSL. Chạy trên bản clone mới:

```bash
git clone https://github.com/compasify/compasify.git
cd compasify

cat > .env <<EOF
APP_KEY=base64:$(openssl rand -base64 32)
POSTGRES_PASSWORD=$(openssl rand -hex 32)
REVERB_APP_SECRET=$(openssl rand -hex 32)
APP_URL=http://localhost:8000
REVERB_PUBLIC_PORT=8080
EOF

docker compose up -d --build --wait
```

Mở <http://localhost:8000> và làm theo trang thiết lập. Người đầu tiên hoàn tất sẽ là quản trị viên.

Lần build đầu phải biên dịch toàn bộ mã Rust nên sẽ mất một lúc. Trên Windows, hãy chạy các lệnh này trong Git Bash hoặc WSL.

Bạn cài cho cả nhóm dùng? Xem [hướng dẫn tự cài đặt](docs/self-hosting.md) (tiếng Anh) về HTTPS, email, sao lưu và khôi phục.

## Dự án đang ở đâu

Compasify đang ở bản **0.1, trước lần phát hành đầu tiên**. Đã có nhiều thứ để dùng, và vẫn còn chỗ chưa mượt. Hãy thử với dữ liệu mẫu trước.

| Trạng thái | Gồm những gì |
| :--- | :--- |
| **Dùng thử được ngay** | Mọi thứ trong các bảng tính năng ở trên |
| **Thử nghiệm giới hạn** | Đồng bộ hai chiều với Redmine; nhập trực tiếp từ Jira, Linear, GitHub, GitLab, Trello, Asana, ClickUp, monday.com, YouTrack, OpenProject và Plane; ứng dụng WebAssembly tự viết, chưa chạy được trên môi trường thật |
| **Mặc định tắt** | CRM, mục tiêu, nguồn lực, tài chính, quản trị danh mục, khám phá ý tưởng, sức khỏe dự án, service desk |
| **Chưa có** | Đăng nhập bằng SAML và passkey, ứng dụng di động, chợ ứng dụng |

Giới hạn cụ thể của phần thử nghiệm có trong [danh mục kết nối](docs/connector-catalog.md) và [hướng dẫn viết ứng dụng](docs/app-development.md) (tiếng Anh).

## Bên trong

```mermaid
flowchart LR
    People["Con người<br/>React 19 + Inertia"] --> App
    Agents["AI agent<br/>MCP + CLI"] --> App
    Tools["Công cụ của bạn<br/>REST + webhook"] --> App
    App["Compasify<br/>một file chạy Rust"] --> PG[("PostgreSQL")]
    App --> Redis[("Redis")]
    App -. tùy chọn .-> AI["Nhà cung cấp AI<br/>đám mây hoặc nội bộ"]
```

Một file chạy Rust đảm nhận máy chủ web, hàng đợi, máy chủ WebSocket và bộ lập lịch. Bộ phân tích CQL, engine lập tiến độ, engine thiết kế và các tích hợp là những crate riêng, nên bạn có thể làm một phần mà không cần hiểu hết phần còn lại. Engine lập tiến độ và engine thiết kế còn được biên dịch sang WebAssembly để chạy trong trình duyệt.

Ứng dụng dùng [Laravel for Rust](https://crates.io/crates/laravel-rust), React, TypeScript, Tailwind CSS, Tiptap và Yjs. Xem bản đồ đầy đủ trong [tài liệu kiến trúc](docs/ARCHITECTURE.md) (tiếng Anh).

## Cùng xây dựng

Compasify còn trẻ, nên người đóng góp sớm vẫn có thể định hình nó. Bạn không cần biết Rust mới giúp được.

| Nếu bạn thích | Có thể bắt đầu từ |
| :--- | :--- |
| **Rust** | Đưa một [kết nối](docs/connector-catalog.md) từ thử nghiệm thành đáng tin cậy, hoặc mở rộng [CQL](crates/cql) |
| **React và TypeScript** | Cải thiện bảng công việc, trình soạn thảo hoặc thao tác bàn phím, theo [hệ thống thiết kế](DESIGN.md) |
| **AI agent** | Kết nối trợ lý của bạn, tìm việc nó chưa làm được, rồi cải thiện [máy chủ MCP](crates/compasify-mcp) |
| **Ngôn ngữ** | Thêm một bản dịch bên cạnh [tiếng Anh và tiếng Việt](resources/js/i18n) |
| **Vận hành máy chủ** | Làm theo hướng dẫn tự cài đặt và cho chúng tôi biết chỗ nào còn thiếu |
| **Dùng công cụ tốt** | Thử một giờ và [báo điều đầu tiên làm bạn khó chịu](https://github.com/compasify/compasify/issues/new/choose) |

Đọc [hướng dẫn đóng góp](CONTRIBUTING.md) (tiếng Anh), rồi chọn một [việc dễ để bắt đầu](https://github.com/compasify/compasify/issues?q=is%3Aissue%20state%3Aopen%20label%3A%22good%20first%20issue%22). Issue và pull request dùng tiếng Anh để ai cũng tham gia được.

**Chưa sẵn sàng đóng góp?** Một ngôi sao sẽ giúp nhiều người khác tìm thấy dự án.

## Bảo mật

Vui lòng báo lỗ hổng theo kênh riêng tư, như mô tả trong [chính sách bảo mật](SECURITY.md).

## Lời cảm ơn

Compasify được xây trên công sức của nhiều dự án mã nguồn mở, trong đó có [PlannerCraft](https://github.com/DVP-Th30/plannercraft) cho lập tiến độ và file dự án, [draw.io](https://github.com/jgraph/drawio) cho sơ đồ, [Univer](https://github.com/dream-num/univer) cho bảng tính, [Tiptap](https://github.com/ueberdosis/tiptap) và [Yjs](https://github.com/yjs/yjs) cho trình soạn thảo.

## Giấy phép

[MIT](LICENSE.md). Các file của bên thứ ba đi kèm giữ giấy phép riêng, đặt ngay cạnh chúng.

Tên và logo sản phẩm xuất hiện ở đây là nhãn hiệu của chủ sở hữu tương ứng và chỉ dùng để nhận diện sản phẩm. Compasify không liên kết với các hãng này và không được họ bảo trợ.
