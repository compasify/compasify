# Compasify — Bộ Nhận Diện Thương Hiệu (Brand Guidelines)

**Compasify** (cách điệu từ *Company* + *-ify*) là nền tảng quản lý dự án, theo dõi công việc (issue tracking), Agile boards, tài liệu nội bộ và tự động hóa quy trình — giúp các đội ngũ trong doanh nghiệp phối hợp đồng bộ, minh bạch và triển khai hiệu quả.

---

## 1. Biểu Tượng & Logo (Logo System)

### Ý tưởng thiết kế (Layered Ribbon C)
Biểu tượng **Compasify** sử dụng hình khối tối giản, hiện đại và đọc rõ ở mọi kích thước (từ `16×16px` favicon đến `512×512px` app icon):
- **Chữ "C" gấp lớp 2 tầng (Flat-Depth Ribbon)**: Đại diện cho *Compasify / Company*, gồm hai dải băng bo góc chồng lớp tạo chiều sâu phẳng — kế thừa trực tiếp ngôn ngữ hình học sắc nét, đáng tin cậy của hệ sinh thái Jira/Atlassian.
- **Hai sắc độ tương phản (`#FFFFFF` & `#85B8FF → #D6E6FF`)**: Biểu trưng cho sự phối hợp liền mạch giữa các tầng tổ chức (*Company → Projects → Issues*) với bóng gấp nhẹ (`#0041A3`) tạo điểm nhấn tinh tế.
- **Khung vuông bo góc (`rx = 25%`)**: Cân đối khi hiển thị làm app icon, favicon, thanh điều hướng và màn hình đăng nhập.

### Bộ file tài sản (Brand Assets)

| Tài sản | Đường dẫn | Mục đích sử dụng |
|---|---|---|
| Icon Mark (Full Color) | `public/brand/compasify-mark.svg` | Biểu tượng chính, avatar ứng dụng, tài liệu |
| Icon Mark (PNG) | `public/brand/compasify-mark.png` | Đầu email (`96×96px`, hiển thị `32×32px`), vì Outlook và Gmail không hiện SVG |
| Logo Lockup (Light) | `public/brand/compasify-logo.svg` | Header, tài liệu, slide nền sáng |
| Logo Lockup (Dark) | `public/brand/compasify-logo-dark.svg` | Header, tài liệu, slide nền tối |
| Icon Mark (Monochrome) | `public/brand/compasify-mark-mono.svg` | Watermark, in ấn đơn sắc, icon `currentColor` |
| Favicon SVG | `public/favicon.svg` | Trình duyệt hiện đại (vector sắc nét) |
| Favicon ICO | `public/favicon.ico` | Đa kích thước (`16×16`, `32×32`, `48×48`) |
| Apple Touch Icon | `public/apple-touch-icon.png` | iOS / Safari homescreen (`180×180`) |
| PWA / App Icons | `public/icon-192.png`, `public/icon-512.png` | Web App Manifest (`public/site.webmanifest`) |
| React Component | `resources/js/components/icons/JiraIcons.tsx` | Component `<CompasifyLogo />` |

### Quy chuẩn sử dụng
- **Khoảng trống an toàn (Clear Space)**: Tối thiểu bằng `25%` chiều cao biểu tượng xung quanh logo.
- **Kích thước tối thiểu**:
  - Icon mark: `16×16px` (favicon), `28×28px` (TopNav).
  - Horizontal lockup: chiều rộng tối thiểu `110px`.
- **Nên làm (Do)**: Giữ đúng tỷ lệ gốc, dùng `compasify-logo.svg` trên nền sáng (`#FFFFFF` / `#F7F8F9`) và `compasify-logo-dark.svg` trên nền tối (`#1D2125` / `#22272B`).
- **Không nên làm (Don't)**: Không xoay, kéo giãn, đảo ngược hai tầng gấp của chữ C, đặt gradient lệch bảng màu, hoặc đặt chữ tối trên nền tối.

---

## 2. Hệ Thống Màu Sắc (Jira-Inspired Color Palette)

Bảng màu **Compasify** kế thừa ngôn ngữ xanh dương chuyên nghiệp, độ tương phản cao (WCAG AA+) theo tinh thần Atlassian / Jira Design System.

### Màu Thương Hiệu (Brand Blues)

| Vai trò | Tên Token | Light Mode | Dark Mode | Ứng dụng |
|---|---|---|---|---|
| Brand Bright | `--brand-400` | `#2684FF` | `#579DFF` | Điểm đầu gradient logo, highlight |
| **Brand Primary** | `--brand-500` / `--accent-primary` | **`#0C66E4`** | **`#579DFF`** | CTA chính, liên kết, active state, theme-color |
| Brand Hover | `--brand-600` / `--accent-primary-hover` | `#0055CC` | `#85B8FF` | Trạng thái hover của nút chính |
| Brand Deep | `--brand-700` | `#0052CC` | `#0052CC` | Điểm cuối gradient logo |
| Brand Subtle | `--accent-subtle` | `#E9F2FF` | `#1C2B41` | Nền active nav, badge thông tin, highlight |
| Focus Ring | `--focus-ring` | `#388BFF` | `#579DFF` | Viền focus hỗ trợ bàn phím |

- **Logo Gradient**: `linear-gradient(135deg, #2684FF 0%, #0C66E4 52%, #0052CC 100%)` (`--brand-gradient`)
- **Lower Ribbon Tint**: `#85B8FF` → `#D6E6FF` (dải dưới của chữ C tạo chiều sâu 2 tầng)

### Màu Trung Tính (Surfaces & Typography)

| Vai trò | CSS Variable | Light Mode | Dark Mode |
|---|---|---|---|
| Canvas | `--bg-canvas` | `#FFFFFF` | `#1D2125` |
| Surface | `--bg-surface` | `#F7F8F9` | `#22272B` |
| Elevated | `--bg-elevated` | `#FFFFFF` | `#282E33` |
| Subtle | `--bg-subtle` | `#F1F2F4` | `#2C333A` |
| Hover | `--bg-hover` | `#E9EBEE` | `#38414A` |
| Text Primary | `--text-primary` | `#172B4D` | `#DEE4EA` |
| Text Secondary | `--text-secondary` | `#44546F` | `#B6C2CF` |
| Text Muted | `--text-muted` | `#626F86` | `#8C9BAB` |
| Border Default | `--border-default` | `#DFE1E6` | `#38414A` |

### Màu Ngữ Nghĩa & Trạng Thái (Semantic & Workflow Status)

| Trạng thái | Light (BG / FG) | Dark (BG / FG) |
|---|---|---|
| To Do | `#DFE1E6` / `#44546F` | `#2C333A` / `#B6C2CF` |
| In Progress | `#E9F2FF` / `#0C66E4` | `#1C2B41` / `#579DFF` |
| Done / Success | `#DCFFF1` / `#1F845A` | `#1C3329` / `#4BCE97` |
| Warning | `#FFF7D6` / `#A54800` | `#332E1B` / `#F5CD47` |
| Danger / Bug | `#FFECEB` / `#AE2E24` | `#42221F` / `#F87168` |

---

## 3. Hệ Thống Kiểu Chữ (Typography)

- **Giao diện & Wordmark**: `Inter` (`400`, `500`, `600`, `700`) — Wordmark **Compasify** dùng `Inter Bold (700)`, `letter-spacing: -0.03em`.
- **Mã công việc, JQL & Code**: `JetBrains Mono` (`400`, `500`) — dùng cho issue keys (`ENG-42`), phím tắt (`⌘K`), và khối mã nguồn.

---

## 4. Tích Hợp Trong Ứng Dụng

- **HTML Head (`resources/views/app.html`)**: Đã khai báo đầy đủ `favicon.ico`, `favicon.svg`, `apple-touch-icon.png`, `site.webmanifest` và `<meta name="theme-color" content="#0C66E4">`.
- **Inertia Title (`resources/js/app.tsx`)**: Tự động định dạng tiêu đề tab trình duyệt thành `<Tiêu đề trang> — Compasify`.
- **Biến môi trường**: `APP_NAME=Compasify` trong `.env` và `.env.example`.
