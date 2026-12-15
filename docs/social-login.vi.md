# Hướng dẫn cấu hình Đăng nhập Google, Microsoft (Cá nhân & Tổ chức Entra ID) và GitHub

> Bản tiếng Anh: [social-login.md](social-login.md)

Compasify hỗ trợ đăng nhập đồng thời bằng **Google**, **Microsoft** (bao gồm cả tài khoản Microsoft cá nhân lẫn tài khoản tổ chức/doanh nghiệp Microsoft Entra ID / Microsoft 365) và **GitHub** (bao gồm cả GitHub Enterprise Server).

Một người dùng có thể liên kết và đăng nhập luân phiên bằng cả 3 nhà cung cấp trên cùng một tài khoản Compasify, đồng thời tự quản lý liên kết tại **Cài đặt hồ sơ (`/profile`)**.

---

## 1. Hiểu rõ cách hoạt động trước khi cấu hình

### Phân biệt Cấu hình Toàn hệ thống vs. OIDC SSO theo từng Tổ chức

| Chế độ | Nơi cấu hình | Ai có quyền chỉnh sửa | Phạm vi áp dụng | Khi nào nên dùng |
| --- | --- | --- | --- | --- |
| **Đăng nhập mạng xã hội (Toàn hệ thống)** | **Quản trị → Cài đặt hệ thống** (`/admin/system-settings`) hoặc `.env` | **Super-Admin** | Toàn bộ hệ thống Compasify (mọi tổ chức & người dùng) | Bật đồng thời nút **Google**, **Microsoft (cá nhân + tổ chức)**, **GitHub** trên màn `/login` và `/register`. Lưu xong có hiệu lực ngay, **không cần khởi động lại server**. |
| **OIDC SSO theo từng Tổ chức** | **Quản trị → Tích hợp → OIDC SSO** (`/admin/integrations`) | **Admin tổ chức** | Chỉ một tổ chức cụ thể | Khi doanh nghiệp muốn nút đăng nhập Microsoft Entra ID / Keycloak / Okta riêng cho tổ chức mình, có tự động thêm thành viên và ánh xạ nhóm (`group_mapping`). |

### Thứ tự ưu tiên cấu hình & Hiển thị nút đăng nhập

Mỗi nhà cung cấp (`google`, `microsoft`, `github`) được xét trạng thái độc lập:

1. **Cài đặt trong `/admin/system-settings`** (lưu trong PostgreSQL, `Client Secret` được mã hóa AES-256-GCM bằng `APP_KEY`) — **ưu tiên cao nhất**, có hiệu lực ngay lập tức.
2. **Biến môi trường `.env`** — tự động dùng làm dự phòng nếu bạn để trống Client ID / Client Secret trong giao diện Admin.
3. **Nhà cung cấp chưa cấu hình hoặc bị tắt** — nếu không có đủ Client ID + Client Secret ở cả Admin lẫn `.env` (hoặc bị tắt công tắc trong Admin), nhà cung cấp đó tự động chuyển sang `Disabled`, ẩn hoàn toàn khỏi màn `/login` và `/register`, và đường dẫn `/auth/{provider}/redirect` trả về `404`.

### Chuẩn bị trước khi làm

1. Đảm bảo đã chạy migration mới nhất để tạo bảng `social_auth_providers` và `user_social_accounts`:
   ```bash
   laravel migrate
   ```
   *(Hoặc `cargo run -- migrate` nếu chưa cài lệnh `laravel`.)*
2. Kiểm tra biến `APP_URL` trong `.env` trùng đúng địa chỉ bạn truy cập trên trình duyệt (ví dụ `http://localhost:8000` khi chạy local, hoặc `https://compasify.congty.com` khi triển khai thật — không có dấu `/` ở cuối).
3. Đăng nhập bằng tài khoản **Super-Admin** để vào `/admin/system-settings`.

### Bảng Callback URL cần khai báo (Copy chính xác)

| Nhà cung cấp | Môi trường Local (`http://localhost:8000`) | Môi trường Production (`https://compasify.com`) |
| --- | --- | --- |
| **Google** | `http://localhost:8000/auth/google/callback` | `https://compasify.com/auth/google/callback` |
| **Microsoft** | `http://localhost:8000/auth/microsoft/callback` | `https://compasify.com/auth/microsoft/callback` |
| **GitHub** | `http://localhost:8000/auth/github/callback` | `https://compasify.com/auth/github/callback` |
| **OIDC SSO riêng của tổ chức** *(tùy chọn)* | `http://localhost:8000/auth/oidc/<slug>/callback` | `https://compasify.com/auth/oidc/<slug>/callback` |

> Mẹo: Trong màn `/admin/system-settings`, mỗi nhà cung cấp đều có sẵn nút **Sao chép (Copy)** ngay cạnh `Callback URL` để bạn dán thẳng vào Google / Microsoft / GitHub mà không sợ gõ nhầm.

---

## 2. Hướng dẫn cấu hình Google (Gmail cá nhân & Google Workspace)

### Bước 1: Tạo hoặc chọn Project trên Google Cloud

1. Truy cập [Google Cloud Console](https://console.cloud.google.com/).
2. Bấm vào danh sách Project ở thanh trên cùng → chọn project có sẵn hoặc bấm **New Project** (ví dụ đặt tên `Compasify Auth`).

### Bước 2: Thiết lập màn hình đồng ý OAuth (OAuth Consent Screen)

1. Ở menu trái, vào **APIs & Services → OAuth consent screen** (giao diện mới là **Google Auth Platform → Overview → Get started**).
2. Điền **App Information**:
   - **App name**: `Compasify`
   - **User support email**: email quản trị của bạn
3. Chọn **Audience / User Type**:
   - **External**: cho phép cả tài khoản `@gmail.com` cá nhân và mọi tài khoản doanh nghiệp Google Workspace.
   - **Internal** *(chỉ có khi bạn dùng Google Workspace)*: chỉ cho phép nhân sự trong nội bộ Google Workspace của công ty.
4. Nhập **Developer contact email** và bấm lưu.
5. Ở mục **Data Access / Scopes**, đảm bảo có 3 quyền cơ bản (Google cấp sẵn):
   - `openid`
   - `.../auth/userinfo.email`
   - `.../auth/userinfo.profile`
6. *(Nếu chọn External)* Vào mục **Audience / Publishing status**:
   - Khi ứng dụng đang ở trạng thái **Testing**, chỉ các email được thêm vào mục **Test users** mới đăng nhập được.
   - Khi muốn mở cho mọi người dùng, bấm **Publish App** (3 quyền cơ bản `openid`, `email`, `profile` không yêu cầu Google duyệt phức tạp).

### Bước 3: Tạo OAuth Client ID (Web application)

1. Vào **APIs & Services → Credentials → + Create Credentials → OAuth client ID** (hoặc **Google Auth Platform → Clients → Create client**).
2. Chọn **Application type**: `Web application`.
3. Đặt **Name**: `Compasify Web`.
4. Ở mục **Authorized JavaScript origins** *(tùy chọn)*, thêm:
   - `http://localhost:8000` (local)
   - `https://compasify.com` (production)
5. Ở mục **Authorized redirect URIs**, bấm **+ Add URI** và thêm chính xác:
   - `http://localhost:8000/auth/google/callback`
   - `https://compasify.com/auth/google/callback`
6. Bấm **Create**.
7. Lưu lại ngay 2 giá trị hiển thị:
   - **Client ID** (có đuôi `.apps.googleusercontent.com`)
   - **Client secret** (bắt đầu bằng `GOCSPX-...`)

### Bước 4: Nhập vào Compasify

**Cách A — Qua giao diện Admin (Khuyến nghị, có hiệu lực ngay):**
1. Vào **Quản trị → Cài đặt hệ thống** (`/admin/system-settings`).
2. Kéo xuống mục **Đăng nhập mạng xã hội (Toàn hệ thống)** → thẻ **Google**.
3. Bật công tắc **Đã bật (Enabled)**.
4. Dán **Client ID** và **Client Secret**.
5. *(Tùy chọn)* Nếu chỉ muốn cho phép email thuộc công ty dùng Google Workspace, nhập tên miền vào ô **Tên miền Google Workspace được phép** (ví dụ `congty.com`, mỗi tên miền một dòng). Để trống nếu cho phép tất cả tài khoản Google.
6. Bấm **Lưu**. Trạng thái sẽ chuyển ngay sang **`OAuth thật (Live)`** (`Nguồn: Cài đặt hệ thống`).

**Cách B — Cấu hình bằng `.env`:**
```ini
OAUTH_MODE=auto
GOOGLE_CLIENT_ID=your-id.apps.googleusercontent.com
GOOGLE_CLIENT_SECRET=GOCSPX-your-secret
GOOGLE_REDIRECT_URI=
GOOGLE_ALLOWED_DOMAINS=
```

### Lỗi Google thường gặp & Cách xử lý

| Lỗi | Nguyên nhân | Cách sửa |
| --- | --- | --- |
| `Error 400: redirect_uri_mismatch` | Callback URL khai báo trên Google Console lệch `http`/`https`, port, hoặc dấu `/`. | Copy đúng **Callback URL** từ `/admin/system-settings` dán vào **Authorized redirect URIs** và đợi 1–2 phút. |
| `Error 403: access_denied` | Ứng dụng vẫn ở chế độ **Testing** và email chưa có trong **Test users**. | Thêm email vào **Test users** hoặc bấm **Publish App**. |
| `Your Google Workspace domain is not permitted` | Bạn đã giới hạn **Tên miền Google Workspace được phép**, nhưng đang đăng nhập bằng Gmail cá nhân hoặc tên miền khác. | Xóa trống ô tên miền hoặc thêm tên miền Workspace hợp lệ. |

---

## 3. Hướng dẫn cấu hình Microsoft (Tài khoản Cá nhân & Tài khoản Tổ chức Entra ID / Microsoft 365)

Microsoft trong Compasify hỗ trợ đồng thời cả **tài khoản Microsoft cá nhân** (`@outlook.com`, `@hotmail.com`, `@live.com`) và **tài khoản công việc/trường học của tổ chức** (Microsoft Entra ID / Azure AD / Microsoft 365).

### Bước 1: Chọn loại tài khoản được phép đăng nhập

Hãy quyết định trước đối tượng đăng nhập, vì cấu hình trên Microsoft Entra **bắt buộc phải khớp** với mục **Loại tài khoản Microsoft được hỗ trợ** trong Compasify:

| Đối tượng được phép đăng nhập | Mục **Supported account types** trên Microsoft Entra | Mục **Loại tài khoản Microsoft được hỗ trợ** trong Compasify (`MICROSOFT_TENANT`) |
| --- | --- | --- |
| **Cả tài khoản cá nhân và mọi tổ chức Microsoft** *(Khuyến nghị nếu muốn dùng đồng thời cả 2)* | Accounts in any organizational directory (Any Microsoft Entra ID tenant - Multitenant) and personal Microsoft accounts | `Tài khoản cá nhân + tổ chức (common)` (`common`) |
| **Chỉ tài khoản tổ chức / trường học (bất kỳ công ty nào dùng Microsoft 365)** | Accounts in any organizational directory (Any Microsoft Entra ID tenant - Multitenant) | `Chỉ tài khoản công việc & trường học (organizations)` (`organizations`) |
| **Chỉ riêng tổ chức Entra ID của công ty bạn** | Accounts in this organizational directory only (Single tenant) | `Chỉ một Entra ID tenant cụ thể` → nhập **Directory (tenant) ID** của công ty |
| **Chỉ tài khoản Microsoft cá nhân** | Personal Microsoft accounts only | `Chỉ tài khoản Microsoft cá nhân (consumers)` (`consumers`) |

### Bước 2: Tạo App Registration trên Microsoft Entra ID

1. Truy cập [Microsoft Entra admin center](https://entra.microsoft.com/) (hoặc [Azure Portal](https://portal.azure.com/) → tìm **Microsoft Entra ID**).
2. Vào **Identity → Applications → App registrations → + New registration**.
3. Điền thông tin:
   - **Name**: `Compasify`
   - **Supported account types**: chọn đúng theo bảng ở Bước 1 (để đăng nhập được cả tài khoản cá nhân lẫn tổ chức, chọn **Accounts in any organizational directory ... and personal Microsoft accounts**).
   - **Redirect URI**:
     - Chọn nền tảng (Platform): **Web**
     - Nhập URL: `http://localhost:8000/auth/microsoft/callback`
4. Bấm **Register**.
5. Tại màn hình **Overview**, lưu lại 2 mã:
   - **Application (client) ID** (dạng UUID)
   - **Directory (tenant) ID** (dạng UUID — dùng nếu bạn chạy chế độ Single-tenant hoặc muốn đưa tổ chức vào danh sách tin cậy)
6. *(Nếu có thêm tên miền Production)* Vào **Manage → Authentication → Web → Add URI** → thêm `https://compasify.com/auth/microsoft/callback` → bấm **Save**.

### Bước 3: Tạo Client Secret

1. Vào **Manage → Certificates & secrets → Client secrets → + New client secret**.
2. Nhập mô tả (ví dụ `Compasify`) và chọn thời hạn hết hạn (ví dụ `12 months` hoặc `24 months`).
3. Bấm **Add**.
4. **RẤT QUAN TRỌNG**: Copy ngay giá trị ở cột **Value** (**KHÔNG** copy cột **Secret ID**!). Giá trị này sẽ bị ẩn ngay sau khi bạn rời khỏi trang.

### Bước 4: Bật Optional Claim `xms_edov` (BẮT BUỘC lưu ý cho tài khoản tổ chức)

Mặc định, ID Token của Microsoft Entra ID **không** trả về trường `email_verified` chuẩn OIDC. Để tránh lỗ hổng giả mạo email giữa các tenant khác nhau, Microsoft cung cấp claim tùy chọn **`xms_edov`** (*Email Domain Owner Verified* — xác nhận tên miền email thực sự thuộc sở hữu của tổ chức đó).

1. Trong App Registration, vào **Manage → Token configuration**.
2. Bấm **+ Add optional claim**.
3. Chọn loại token: **ID**.
4. Tích chọn **`xms_edov`** (và tích thêm **`email`**, **`upn`** nếu có trong danh sách).
5. Bấm **Add**. Nếu hiện hộp thoại hỏi bật quyền Microsoft Graph `email`, hãy tích chọn và bấm **Add**.
6. Vào **Manage → API permissions**, kiểm tra đã có các quyền **Microsoft Graph (Delegated)**:
   - `openid`
   - `email`
   - `profile`
   - *(Nếu chính sách công ty bạn chặn nhân viên tự cấp quyền ứng dụng, Admin Entra ID cần bấm **Grant admin consent for \<Tên tổ chức\>**.)*

#### Cơ chế xác minh email tổ chức Microsoft trong Compasify

Compasify công nhận email Microsoft là đã xác minh khi thỏa **ít nhất một** trong 4 điều kiện sau:
1. Là **tài khoản Microsoft cá nhân** (consumer tenant `9188040d-6c67-4c5b-b112-36a304b66dad`).
2. ID Token có **`xms_edov`** bằng `true`, `1` hoặc `"1"`.
3. Compasify đang cấu hình chế độ **Single Entra ID tenant** trùng khớp với `tid` của người dùng.
4. `tid` của tổ chức nằm trong ô **Danh sách Entra ID Tenant ID tin cậy** (`MICROSOFT_TRUSTED_TENANTS`).

> **Lưu ý về tài khoản tổ chức không có hộp thư Exchange:** Nhiều tài khoản Entra ID không trả về claim `email` mà chỉ trả về `preferred_username` hoặc `upn`. Compasify đã tự động lấy fallback từ `preferred_username`/`upn` (và tự động bỏ qua UPN khách dạng `#EXT#`).

### Bước 5: Nhập cấu hình Microsoft vào Compasify

**Cách A — Qua giao diện Admin (Khuyến nghị, có hiệu lực ngay):**
1. Vào **Quản trị → Cài đặt hệ thống** (`/admin/system-settings`).
2. Tìm thẻ **Microsoft (Personal & Entra ID)**.
3. Bật công tắc **Đã bật (Enabled)**.
4. Dán **Application (client) ID** vào ô **Client ID** và dán cột **Value** của secret vào ô **Client Secret**.
5. Chọn **Loại tài khoản Microsoft được hỗ trợ** khớp với Bước 1:
   - `common`: cá nhân + mọi tổ chức
   - `organizations`: chỉ tài khoản tổ chức/trường học
   - `consumers`: chỉ tài khoản cá nhân
   - `Chỉ một Entra ID tenant cụ thể`: nhập **Directory (tenant) ID**
6. *(Tùy chọn)* **Danh sách Entra ID Tenant ID được phép**: nếu muốn giới hạn chỉ cho phép một vài công ty/tenant cụ thể đăng nhập, điền các Tenant GUID (mỗi dòng một mã).
7. *(Tùy chọn)* **Danh sách Entra ID Tenant ID tin cậy**: điền Tenant GUID của các tổ chức bạn tin cậy để vẫn xác minh được email ngay cả khi admin tổ chức chưa bật `xms_edov`.
8. Bấm **Lưu**.

**Cách B — Cấu hình bằng `.env`:**
```ini
OAUTH_MODE=auto
MICROSOFT_CLIENT_ID=your-application-client-id
MICROSOFT_CLIENT_SECRET=your-secret-value
MICROSOFT_TENANT=common
MICROSOFT_REDIRECT_URI=
MICROSOFT_ALLOWED_TENANTS=
MICROSOFT_TRUSTED_TENANTS=
```

### Tùy chọn nâng cao: Microsoft Entra ID OIDC SSO riêng cho từng Tổ chức (có đồng bộ nhóm)

Nếu một tổ chức cụ thể trong Compasify muốn cấu hình nút Entra ID SSO riêng kèm ánh xạ nhóm Entra ID sang nhóm trong Compasify:

1. Vào **Quản trị → Tích hợp → OIDC SSO** (`/admin/integrations`) trong tổ chức đó.
2. Bấm **Thêm nhà cung cấp OIDC**, chọn mẫu **Microsoft Entra ID**.
3. Điền các trường:
   - **Tên hiển thị**: ví dụ `Contoso Entra ID`
   - **Định danh URL (slug)**: ví dụ `contoso-entra`
   - **Issuer URL**:
     - Một tenant duy nhất: `https://login.microsoftonline.com/<tenant-id>/v2.0`
     - Đa tenant tổ chức: `https://login.microsoftonline.com/organizations/v2.0`
   - **Discovery URL**:
     - Một tenant duy nhất: `https://login.microsoftonline.com/<tenant-id>/v2.0/.well-known/openid-configuration`
     - Đa tenant tổ chức: `https://login.microsoftonline.com/organizations/v2.0/.well-known/openid-configuration`
   - **Client ID** và **Client Secret** từ Entra App Registration.
4. Trên Entra ID → **Authentication → Web → Redirect URIs**, thêm Callback URL của OIDC:
   - `https://compasify.com/auth/oidc/contoso-entra/callback`
5. *(Tùy chọn đồng bộ nhóm)* Trên Entra ID → **Token configuration → + Add groups claim** (chọn Security groups cho ID token), sau đó khai báo JSON ánh xạ tại **Ánh xạ nhóm**:
   ```json
   {
     "00000000-1111-2222-3333-444444444444": "engineering"
   }
   ```
6. Bấm **Lưu**, sau đó bấm **Kiểm tra Discovery** để xác nhận kết nối Discovery & JWKS thành công.

### Lỗi Microsoft thường gặp & Cách xử lý

| Lỗi | Nguyên nhân | Cách sửa |
| --- | --- | --- |
| `AADSTS50011: The redirect URI specified in the request does not match` | Callback URL chưa được thêm hoặc bị lệch trong Entra ID → **Authentication → Web**. | Copy đúng **Callback URL** từ `/admin/system-settings` dán vào Entra ID. |
| `AADSTS50194: Application is not configured as a multi-tenant application` | App trên Entra ID là **Single tenant**, nhưng Compasify đang để `common` hoặc `organizations`. | Chuyển Compasify sang **Chỉ một Entra ID tenant cụ thể** (điền Tenant ID), hoặc đổi **Supported account types** trên Entra ID. |
| `AADSTS7000215: Invalid client secret provided` | Bạn copy nhầm cột **Secret ID** thay vì cột **Value**. | Tạo Client Secret mới trên Entra ID và copy cột **Value**. |
| `AADSTS65001` / "Need admin approval" | Tổ chức chặn nhân viên tự cấp quyền đăng nhập app bên thứ ba. | Nhờ Admin Entra ID bấm **Grant admin consent**. |
| `Your Microsoft organization account email could not be verified` | Đăng nhập đa tenant tổ chức nhưng token thiếu `xms_edov` và tenant chưa nằm trong danh sách tin cậy. | Bật optional claim `xms_edov` (Bước 4), hoặc thêm Tenant ID vào **Danh sách Entra ID Tenant ID tin cậy**, hoặc dùng chế độ Single-tenant. |

---

## 4. Hướng dẫn cấu hình GitHub (GitHub.com & GitHub Enterprise Server)

> **Lưu ý quan trọng về GitHub:** Mỗi GitHub OAuth App chỉ cho phép khai báo **duy nhất 1** Authorization callback URL. Vì vậy, bạn hãy tạo **2 OAuth App riêng**: một cho Local (`http://localhost:8000/auth/github/callback`) và một cho Production (`https://compasify.com/auth/github/callback`).

### Bước 1: Tạo GitHub OAuth App

1. Đăng nhập GitHub, vào **Settings → Developer settings → OAuth Apps** (`https://github.com/settings/developers`).
   - *(Khuyến nghị cho doanh nghiệp)* Có thể tạo trong **Organization Settings → Developer settings → OAuth Apps** để app thuộc về tổ chức.
2. Bấm **New OAuth App**.
3. Điền thông tin:
   - **Application name**: `Compasify` (hoặc `Compasify Local`)
   - **Homepage URL**: `http://localhost:8000` (hoặc `https://compasify.com`)
   - **Authorization callback URL**: `http://localhost:8000/auth/github/callback` (hoặc `https://compasify.com/auth/github/callback`)
4. Bấm **Register application**.
5. Tại trang chi tiết ứng dụng:
   - Copy **Client ID**.
   - Bấm **Generate a new client secret**, xác thực lại tài khoản GitHub và copy ngay **Client Secret**.

### Bước 2: Nhập vào Compasify

**Cách A — Qua giao diện Admin (Khuyến nghị, có hiệu lực ngay):**
1. Vào **Quản trị → Cài đặt hệ thống** (`/admin/system-settings`).
2. Tìm thẻ **GitHub** và bật công tắc **Đã bật (Enabled)**.
3. Dán **Client ID** và **Client Secret**.
4. Giữ nguyên **URL GitHub** là `https://github.com` (nếu công ty dùng **GitHub Enterprise Server** tự host thì nhập ví dụ `https://github.congty.com`, Compasify sẽ tự gọi `/api/v3`).
5. Bấm **Lưu**.

**Cách B — Cấu hình bằng `.env`:**
```ini
OAUTH_MODE=auto
GITHUB_CLIENT_ID=your-github-client-id
GITHUB_CLIENT_SECRET=your-github-client-secret
GITHUB_REDIRECT_URI=
GITHUB_URL=https://github.com
```

### Lỗi GitHub thường gặp & Cách xử lý

| Lỗi | Nguyên nhân | Cách sửa |
| --- | --- | --- |
| `The redirect_uri MUST match the registered callback URL` | Callback URL trên GitHub OAuth App khác với domain/port hiện tại. | Sửa lại **Authorization callback URL** trên GitHub (dùng 2 app riêng cho Local và Production). |
| `We couldn't confirm your email address or account` | Email chính trên tài khoản GitHub chưa được xác minh. | Vào GitHub **Settings → Emails** xác minh email chính. (Email để chế độ riêng tư vẫn đăng nhập bình thường vì Compasify xin quyền `user:email`.) |

---

## 5. Đăng nhập đồng thời, Liên kết nhiều tài khoản & Bảo mật

### Tự động liên kết (khi cùng email đã xác minh)
- Nếu người dùng đăng nhập lần đầu bằng **Google** (`an@congty.com`), sau đó đăng nhập bằng **Microsoft** hoặc **GitHub** có cùng email đã xác minh (`an@congty.com`), Compasify tự động liên kết cả 3 vào **cùng một tài khoản** trong bảng `user_social_accounts`.
- **Bảo vệ Super-Admin cục bộ (break-glass):** Tài khoản Super-Admin tạo bằng mật khẩu (`auth_source = 'local'`) sẽ **không** tự động liên kết theo email từ màn hình đăng nhập để tránh rủi ro bảo mật. Để dùng thêm Google/Microsoft/GitHub cho tài khoản Super-Admin, hãy đăng nhập bằng mật khẩu trước rồi bấm **Liên kết** trong trang Hồ sơ.

### Liên kết / Hủy liên kết thủ công (kể cả khi khác email)
1. Vào **Cài đặt hồ sơ (`/profile`)** → mục **Nhà cung cấp đăng nhập đã liên kết**.
2. Bấm **Liên kết (Connect)** ở Google, Microsoft hoặc GitHub — hỗ trợ liên kết cả khi email khác nhau (ví dụ liên kết GitHub cá nhân vào tài khoản công việc).
3. Bấm **Hủy liên kết (Disconnect)** để gỡ. Để tránh tự khóa tài khoản, Compasify yêu cầu bạn phải có mật khẩu hoặc còn ít nhất 1 nhà cung cấp khác trước khi gỡ phương thức đăng nhập cuối cùng.

### Xác thực 2 lớp (2FA) & Phiên đăng nhập
- Nếu tài khoản đã bật **2FA (TOTP)**, đăng nhập qua Google / Microsoft / GitHub vẫn yêu cầu nhập mã xác thực tại `/two-factor-challenge`.
- Mọi phiên đăng nhập mạng xã hội đều được ghi nhận trong **Cài đặt hồ sơ → Phiên đang hoạt động**.
- Tạo tài khoản mới qua Google / Microsoft / GitHub **không** tự tạo tổ chức mới trừ khi Super-Admin bật tùy chọn tự tạo tổ chức trong Cài đặt hệ thống.

---

## 6. Danh sách kiểm tra sau khi cấu hình xong

1. Mở **Quản trị → Cài đặt hệ thống** (`/admin/system-settings`), kiểm tra cả 3 thẻ Google, Microsoft, GitHub đều hiện nhãn **`OAuth thật (Live)`**.
2. Mở `/login` bằng cửa sổ ẩn danh (Incognito):
   - Kiểm tra chỉ các nhà cung cấp đã cấu hình & đang bật mới hiển thị trên `/login`.
   - Bấm **Tiếp tục với Google** → trình duyệt chuyển sang `accounts.google.com`.
   - Bấm **Tiếp tục với Microsoft** → trình duyệt chuyển sang `login.microsoftonline.com/<tenant>/oauth2/v2.0/authorize` (thử đăng nhập cả tài khoản cá nhân lẫn tài khoản công ty nếu chọn `common`).
   - Bấm **Tiếp tục với GitHub** → trình duyệt chuyển sang `github.com/login/oauth/authorize`.
3. Sau khi đăng nhập thành công, vào **Cài đặt hồ sơ (`/profile`)** để kiểm tra nhà cung cấp đã hiển thị trong mục **Nhà cung cấp đăng nhập đã liên kết** (với Microsoft sẽ hiện thêm nhãn `Tài khoản tổ chức (Entra ID)` hoặc `Tài khoản cá nhân`).

---

## 7. Bảng tham chiếu đầy đủ biến `.env`

```ini
# auto (mặc định): Live khi có credentials; Disabled (ẩn) khi chưa cấu hình
# live:            Chỉ chạy Live (provider chưa cấu hình trả về 404)
# disabled:        Tắt toàn bộ đăng nhập mạng xã hội
OAUTH_MODE=auto

# Google
GOOGLE_CLIENT_ID=
GOOGLE_CLIENT_SECRET=
GOOGLE_REDIRECT_URI=
GOOGLE_ALLOWED_DOMAINS=

# Microsoft (Cá nhân + Tổ chức Entra ID)
MICROSOFT_CLIENT_ID=
MICROSOFT_CLIENT_SECRET=
MICROSOFT_TENANT=common
MICROSOFT_REDIRECT_URI=
MICROSOFT_ALLOWED_TENANTS=
MICROSOFT_TRUSTED_TENANTS=

# GitHub (và GitHub Enterprise Server)
GITHUB_CLIENT_ID=
GITHUB_CLIENT_SECRET=
GITHUB_REDIRECT_URI=
GITHUB_URL=https://github.com
```
