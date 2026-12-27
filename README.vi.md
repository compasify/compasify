<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="public/brand/compasify-logo-dark.svg">
    <img src="public/brand/compasify-logo.svg" width="320" alt="Compasify">
  </picture>
</p>

<p align="center"><a href="README.md">English</a> · <strong>Tiếng Việt</strong></p>

<h3 align="center">Công việc, tài liệu và AI agent. Cùng một nơi. Trên máy chủ của bạn.</h3>

<p align="center">
  Nền tảng mã nguồn mở để cả nhóm lên kế hoạch, viết tài liệu và làm ra sản phẩm.<br>
  Viết bằng Rust, tự cài đặt được, giấy phép MIT.
</p>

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

### Những công cụ bạn đã quen, ở cùng một nơi

| Nếu bạn quen dùng | Trong Compasify bạn có |
| :--- | :--- |
| **Jira** | Bảng Scrum và Kanban, backlog, sprint, epic, việc con và bản phát hành<br>Quy trình, trường và màn hình tùy chỉnh<br>Tìm kiếm bằng CQL, bộ lọc đã lưu và dashboard<br>Burndown, velocity, cumulative flow, control chart và nhiều báo cáo khác<br>Ghi giờ làm và bảng chấm công theo tuần |
| **Confluence** | Cây trang cho từng dự án, nhiều người cùng viết theo thời gian thực<br>Bình luận, đề xuất sửa, yêu cầu thay đổi và lịch sử phiên bản<br>Phê duyệt nhiều bước, có thể bắt buộc duyệt trước khi xuất bản<br>Phân quyền từng trang, liên kết công khai và khách mời<br>Nhập từ Confluence, Markdown, HTML và Word |
| **Notion** | Bảng dữ liệu có kiểu cột, lọc và sắp xếp, xem dạng danh sách, bảng thẻ hoặc lịch<br>Quan hệ giữa các bảng, tổng hợp và công thức<br>Lệnh gạch chéo, khối đồng bộ, khung nổi bật, khối thu gọn và chia cột<br>Công việc hiển thị trực tiếp trong trang |
| **Canva** | Poster, tờ rơi, danh thiếp, chứng nhận và ảnh mạng xã hội<br>Ảnh, biểu tượng, biểu đồ, bảng, mã QR và vẽ tay<br>Bộ nhận diện gồm màu, phông chữ và logo của bạn<br>AI tạo hoặc sửa trang theo mô tả |
| **Figma** | Trình thiết kế màn hình web và ứng dụng, mở và lưu file `.fig` |
| **Slack** | Kênh, tin nhắn riêng, thread và tệp, nối với công việc, trang và dự án |
| **Word** | Trang văn bản có bảng, chú thích, công thức toán, mã và sơ đồ<br>Nhập từ `.docx`; xuất ra Word, PDF, HTML và Markdown |
| **Excel** | Bảng tính có công thức, định dạng và nhiều sheet<br>Nhập và xuất file Excel, CSV |
| **PowerPoint** | Slide có bố cục, biểu đồ, ghi chú và chế độ xem cho người thuyết trình<br>Nhập và xuất file PowerPoint vẫn chỉnh sửa được |

Compasify đáp ứng phần dùng hằng ngày của các công cụ này, không phải mọi tính năng. Ví dụ, mỗi lúc chỉ một người sửa một bảng tính, và macro cùng biểu đồ của Excel sẽ bị bỏ qua khi nhập.

### Và phần kết nối tất cả

| Mảng | Chi tiết |
| :--- | :--- |
| **Lập kế hoạch** | Timeline có phụ thuộc, đường găng và baseline; lịch; dạng bảng có cột công thức; kế hoạch nhiều dự án; tiến độ Microsoft Project, Primavera P6 và PDF; giá trị thu được và dự báo rủi ro |
| **Bảng trắng** | Giấy nhớ, hình khối, đường nối, vẽ tay, bình luận và bỏ phiếu; đặt công việc lên bảng hoặc biến giấy nhớ thành công việc |
| **Trợ lý AI** | Soạn công việc, sửa hoặc dịch văn bản, biến bản ghi lời họp thành biên bản, hỏi đáp trên tài liệu có dẫn nguồn |
| **AI agent** | Kết nối Claude Code, Cursor, Codex hoặc VS Code qua MCP, hoặc cấp cho agent tài khoản riêng và duyệt việc nó làm |
| **Tự động hóa** | Luật dựng bằng giao diện, chạy theo sự kiện, theo lịch hoặc từ một nút trên công việc |
| **Cho lập trình viên** | Liên kết GitHub và GitLab kèm tự chuyển trạng thái, REST API có mô tả OpenAPI, webhook và công cụ dòng lệnh |
| **Chat và email** | Gửi tin dự án tới Slack, Microsoft Teams, Mattermost hoặc Discord; tạo công việc từ chat hoặc email |
| **Quản trị** | Tổ chức, bộ quyền, bảo mật từng công việc, LDAP và Active Directory, OpenID Connect, đăng nhập hai lớp và nhật ký kiểm toán |

Giao diện có tiếng Việt và tiếng Anh, chế độ sáng và tối.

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
