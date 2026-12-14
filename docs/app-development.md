# Viết app đầu tiên cho Compasify

Mục tiêu: tạo `bang-cham-cong`, chạy một lệnh trên cả Rust native và Wasmtime,
mở bản thử **DEV** rồi tạo một tệp `.cpk` có chữ ký để gửi duyệt. Đây là
mẫu học cách tích hợp, **không phải** ứng dụng chấm công hoàn chỉnh. Bạn
không cần token, server hay khóa ký để làm các bước 1–3.

**Giới hạn hiện tại:** host chỉ xem trước mẫu đã định nghĩa, với đầu vào
giả và không có callback dữ liệu hay mạng. Gói ký được gửi vào hộp duyệt,
không tự chạy trên SaaS hoặc self-hosted. Không bật thực thi production,
HTTP hay quyền cài đặt bằng các bước dưới đây.

## 1. Chuẩn bị CLI và SDK

Dùng một checkout Compasify đã kiểm tra, Rustup, công cụ build native của
hệ điều hành và Node 24 cho bước native. Ví dụ dùng Bash. Chạy ở gốc repo:

```sh
repo="$PWD"
rustup toolchain install 1.99.1 --profile minimal
rustup target add --toolchain 1.99.1 wasm32-wasip2
export RUSTUP_TOOLCHAIN=1.99.1
export CARGO_TARGET_DIR="$repo/target-tests"
export COMPASIFY_APP_SDK_PATH="$repo/crates/compasify-app-sdk"
host="$(rustc -vV | sed -n 's/^host: //p')"
cargo fetch --locked --target "$host" --target wasm32-wasip2
cargo build --locked -p compasify-cli --features wasm-tests
cli="$CARGO_TARGET_DIR/debug/compasify-cli"
```

Template đã nhúng trong CLI, nên `app new` không tải mã. Việc cài toolchain
và nạp dependency lần đầu **cần mạng** nếu chưa có cache. SDK
`compasify-app-sdk = "=0.1.0"` chưa phát hành độc lập. Dùng biến trên hoặc
`--sdk-path` chỉ vào thư mục SDK trong checkout đáng tin cậy còn đủ
`integration-sdk`. CLI tạo bản vá Cargo cục bộ trong `.cargo/config.toml`;
không commit đường dẫn máy bạn, không sửa dependency thành `path`.
Chỉ build mã đã kiểm tra: Cargo trên máy phát triển không phải sandbox.

## 2. Tạo và đọc mẫu

Chọn một thư mục trống **ngoài mọi Cargo workspace**, chẳng hạn:

```sh
mkdir -p "$HOME/compasify-samples"
cd "$HOME/compasify-samples"
"$cli" app new "Bảng Chấm Công" --publisher Sample --with-ui --with-data
cd bang-cham-cong
sample="$PWD"
```

CLI hiển thị `App id: bang-cham-cong` trước khi tạo. Tên có dấu và khoảng
trắng được chuẩn hóa. ID dành riêng như `test-cases` và đường dẫn đã tồn
tại đều bị từ chối, không ghi đè. Muốn trả lời từng câu hỏi, chạy
`"$cli" app new timesheet` trong terminal, không thêm cờ. Dùng
`--native-only` khi chỉ muốn tạo crate native; biến thể này không chạy
`app test --wasm`, đóng gói hay upload.

| Tệp | Việc cần làm |
|---|---|
| `Cargo.toml`, `compasify-app.json` | Giữ cùng ID, version, target. Tên hiển thị và publisher ở Cargo chỉ là nhãn. Manifest khai báo contract, quyền, slot và schema chứ không cấp quyền. |
| `src/lib.rs`, `tests/contract.rs` | Sửa mã và test cùng lúc. `export_app!` nối một `App::run` vào hai adapter. Mẫu nhận `List { cursor: None }`, trả trang rỗng, từ chối lệnh khác. |
| `migrations/1.json` | Với `--with-data`: ảnh chụp bảng, không phải SQL. `entries` có khóa `id`, tham chiếu issue `issue_id`, tiêu đề `title` và chỉ mục `(issue_id,id)`. |
| `ui/dist/panel.js` | Với `--with-ui`: JavaScript chạy trong iframe riêng tại slot `issue_detail_panel`. Sửa văn bản mẫu ở đây để quan sát lần nạp lại. |
| `README.md`, `.github/workflows/app.yml`, `.gitignore` | Commit lockfile của app. Trước khi SDK phát hành, CI của app cần checkout đáng tin cậy của Compasify tại `vendor/compasify`; không đưa khóa/token vào workflow. |

**Quyền và dữ liệu.** Chỉ giữ quyền cần dùng: mẫu khai báo `issue:read`,
thêm `database:read` và `database:write` khi chọn dữ liệu. Với profile được
host hỗ trợ, dùng [Database SDK](../crates/compasify-app-sdk/src/lib.rs)
qua `Ctx`: `query` theo trang, `mutate` hoặc `bulk` cho ghi; dùng `begin`
với khóa thao tác, sau đó `commit` hoặc `rollback`. Không truyền DSN, SQL,
tenant ID hay tên schema. Việc có bảng DEV không cấp callback cho starter.
Xem [Test Cases](../crates/test-cases/src/lib.rs) cho profile có host riêng.

**HTTP.** `--with-http` thêm `http:outbound` và mẫu đích
`https://api.example.com:443` không chứa bí mật. Đây là ví dụ khai báo,
không phải lệnh gọi. API `Http::status` nhận chỉ số đích do host quản lý,
không nhận URL tùy ý. Profile này không được phép xem trước trên DEV hay
phát hành có HTTP. Xem [ranh giới Pha 06](app-packages.md#http-status-example-phase-06-quarantined).

## 3. Kiểm tra cùng hành vi trên hai target

```sh
cargo test --offline
"$cli" app test --wasm
```

Lệnh đầu tạo `Cargo.lock` độc lập. Nếu cache còn thiếu, dùng `cargo test`
với nguồn phụ thuộc đã kiểm tra, rồi thử lại offline. Các lệnh build của
CLI dùng `--locked --offline`. Kiểm tra cả hai kết quả cho cùng trang List
đầu tiên; Wasmtime chạy Component thật trên dữ liệu mẫu, không tự động
chạy mọi Rust test của bạn. Thêm test và adapter tương ứng khi mở rộng
contract. Một ABI lạ không được coi là đã test.

## 4. Xem trước trên instance thử

Dùng instance biệt lập, dữ liệu giả và bản build debug có
`--features wasm-apps`, `APP_ENV=local` hoặc `testing`,
`COMPASIFY_WASM_ENABLED=true` và các migration máy chủ mới nhất.
Chỉ **System Admin** được bật **Cho phép gói phát triển chưa ký** trong
System Settings (mặc định tắt). Bản build release không nhận DEV.

1. Với mẫu UI, cấu hình hai origin HTTPS chuẩn khác hostname:
   `APP_URL` cho web và `COMPASIFY_WASM_PANEL_ORIGIN` cho tài sản cô lập.
   Không có đường dẫn hay dấu `/` cuối, không chuyển cookie, Authorization
   hoặc log URL chứa mã xem trước sang máy chủ panel. Nếu chưa có HTTPS
   tách biệt, tạo mẫu khác không có `--with-ui` để thử kết quả dạng chữ.
2. Ở hồ sơ **System Admin của đúng instance**, tạo personal API token thời
   hạn ngắn, chọn riêng `system:apps`, không chọn dự án. Token Org Admin,
   agent, OAuth hoặc chỉ có `*`/`write` không thay thế scope rõ ràng này.
   Nạp `COMPASIFY_TOKEN` trong shell riêng từ kho bí mật chỉ cho lệnh cần
   thiết. Không chuyển tiếp token đến tiến trình build riêng. `--token` cũng được hỗ trợ nhưng có thể lộ qua history/process list.
3. Thay `71` bằng ID tổ chức thử được chọn. Dùng HTTPS, chỉ chấp nhận HTTP
   trên loopback. Không nhập đường dẫn, query hay thông tin đăng nhập vào URL.

```sh
"$cli" app dev --server http://127.0.0.1:8080 --organization 71
```

CLI gửi gói chưa ký với nhãn riêng `1.0.0-dev.<n>`, không sửa phiên bản
manifest hay tạo release. Host kiểm tra lại quyền, cấu trúc, schema và
Component. Trong **Apps Hub → Private apps → Organization**, owner/admin
của tổ chức đang chọn kiểm tra nhãn DEV và digest, bấm **Install for
testing** rồi **Preview**. Mong đợi `DEV · List: 0`. Panel dùng mã một lần
trong 60 giây và iframe `sandbox="allow-scripts"`, không giao cookie hoặc
quyền đọc dữ liệu thật.

CLI theo dõi `src/`, Cargo, manifest, migration và `ui/dist/` mỗi 500 ms.
Khi lưu, kiểm tra bản mới ở tab đang hiển thị trong lần thăm dò kế tiếp
(khoảng 10 giây sau khi upload xong). Nếu có bundler, build lại đầu ra UI.
Chọn `--once` để gửi một lần hoặc Ctrl+C để dừng theo dõi. Đổi người gửi,
đổi trạng thái có panel hoặc reset thì phải cài thử lại. Tắt cài đặt hệ
thống để thu hồi bản cài và vé xem trước; bật lại **không** khôi phục bản cũ.
Không có nút duyệt, phân phối hay nâng DEV thành release.

**Đổi migration chưa phát hành.** Trong mẫu, chỉ thêm được `note` dạng
text nullable sau `title`. Đồng bộ `database.tables` và tập tin JSON
compact đúng thứ tự trường của SDK, cập nhật digest SHA-256 dạng hex của
đúng byte trong `database.migrations`. Dừng watcher trước khi đổi. Nếu
đồng ý mất dữ liệu thử của **đúng app và tổ chức**, gửi lại một lần với
`--reset-data --once`; không dùng để sửa schema release. Host chỉ đặt lại
schema DEV đã ghi nhận. Lệnh không tự reset ở các lần lưu tiếp theo.

Toàn instance giữ tối đa 32 cặp app/tổ chức DEV. Sau khi gỡ cài thử, System
Admin có thể giải phóng riêng một gói không còn cài bằng
`POST /api/v1/system/apps/dev/forget` với cùng PAT và JSON
`{"organization_id":71,"app":"bang-cham-cong","digest":"sha256:<64-hex>"}`
dùng digest vừa đối chiếu. Không xóa schema hay lịch sử. Thu hồi token
và bỏ `COMPASIFY_TOKEN` khỏi shell sau khi dùng.

## 5. Thử cùng mã trong crates/

Chỉ làm trên nhánh phát triển riêng sau khi review nguồn. Dừng watcher,
bỏ thông tin xác thực. Từ checkout Compasify đã chuẩn bị ở bước 1:

```sh
cd "$repo"
dest=crates/bang-cham-cong
mkdir "$dest" || exit 1
for item in Cargo.toml compasify-app.json src ui migrations tests; do
  if [ -e "$sample/$item" ]; then cp -R "$sample/$item" "$dest/"; fi
done
node scripts/native-apps-sync.mjs
node scripts/native-apps-sync.mjs --check
cargo check --offline -p native-apps
cargo test --offline -p bang-cham-cong
cargo check --locked -p compasify --bin compasify
```

Không chép khóa, `.cargo`, lockfile độc lập hay kết quả build. Kiểm tra diff
registry và lockfile của workspace, không sửa registry sinh tự động. Giữ
`NATIVE_APPS=all` để liên kết app hai target. Sau khi cài các dependency
frontend theo README repo, dùng `npm run dev` và `npm run dev:refresh` khi
thêm/gỡ crate. Kiểm tra kiểu không thay cho build và chạy máy chủ.

Với công tắc DEV bật trên máy thử, chạy `compasify migrate` bằng **binary
mới build** trên database thử đã sao lưu. Sau migration lõi, host chuẩn
bị vùng dữ liệu thử riêng cho bản `self_build` của mẫu có bảng hoặc Test
Cases đúng profile, không cần duyệt release. Vùng native này tách khỏi
DEV từng tổ chức và release. Không tự cấp quyền chạy, không đổi nguồn gốc
thành bản chính thức. Đừng dùng `migrate:fresh` thay thế.

## 6. Đóng gói, ký và giữ khóa

Quay về app độc lập. Dùng thư mục riêng có ACL chặt và khóa thử dùng một
lần. Giữ private key PKCS#8 Ed25519 ngoài Git, log, image và gói phát hành.
Chọn **một** trong hai cách vì CLI không ghi đè tệp đã tồn tại.

```bash
cd "$sample"
"$cli" app keygen
# Dán đúng 64 ký tự hex công khai do keygen in ra, không dán nội dung PEM.
read -r -p 'Public key (hex): ' PUBLIC_KEY
"$cli" app pack --sign keys/bang-cham-cong.pem
"$cli" app verify dist/bang-cham-cong-1.0.0.cpk --public-key "$PUBLIC_KEY"
```

Với project mã nguồn, `pack --sign` chạy lại native và kiểm tra Component sẽ
ký, sau đó đọc khóa, ký và xác minh chữ ký. Với quy trình ký tách riêng,
chạy bước 3 trên đúng nguồn, tạo khóa như trên **nếu chưa có**, rồi dùng:

```sh
"$cli" app pack
"$cli" app sign dist/bang-cham-cong-1.0.0.cpk --key keys/bang-cham-cong.pem --out dist/signed.cpk
"$cli" app verify dist/signed.cpk --public-key "$PUBLIC_KEY"
```

`app pack` không cờ tạo bản chưa ký. `app sign` không chạy mã của project,
không chứng minh test đã đạt. Đối chiếu độc lập digest của bản đã test
trước khi ký, rồi pin digest của bản đã ký khi gửi duyệt.

## 7. Nộp cho SaaS, self-hosted hoặc chia sẻ bằng tệp

Nếu đã chạy bước 5, hãy dùng **instance thử khác** được cấp phép và chưa
đăng ký crate mẫu khi thử nộp tệp. Registry native có thể đã giữ ID cho
`local-native`; publisher khác sẽ bị từ chối. Không đổi chủ sở hữu để ép
nhập gói. Nhãn `Sample` trong Cargo không chứng minh danh tính hay quyền.

System Admin phía nhận phải xác minh publisher và khóa công khai qua kênh
độc lập, sau đó [đăng ký khóa tin cậy](app-packages.md#system-admin-ui-or-server-cli).
Không gửi private key. Trên SaaS, gửi gói và public key cho bên vận hành
đã xác thực; không xin token quản trị của họ. Trên self-hosted, quản trị
viên có thể dùng UI, `compasify app:import`, hoặc đưa đúng tệp vào
`app-packages/` và chạy `compasify app:sync`.

Nếu chính bạn là System Admin được phép của đích, cấp PAT riêng như bước
4, kiểm tra origin, rồi chạy với tệp đã ký của cách thứ nhất (hoặc đổi
`--file` thành `dist/signed.cpk` nếu dùng cách thứ hai):

```sh
"$cli" app publish --server https://compasify.example --file dist/bang-cham-cong-1.0.0.cpk
```

CLI đối chiếu app, version, digest và trạng thái trước khi in URL
`/admin/system-apps`. `pending` là đang chờ, không phải đã duyệt; quét,
duyệt theo digest, deploy, phân phối, cài và bật là các bước riêng.
Starter không có profile thực thi production, dù chữ ký hợp lệ. Không
gửi DEV tới endpoint publish. Không có Marketplace hay Developer Portal.

## 8. Nâng phiên bản và chuyển từ native

- Tăng cùng version ở Cargo và manifest, tạo migration tiếp theo theo
  hướng chỉ thêm. Giữ nguyên snapshot và digest đã phát hành; sao lưu,
  thử khôi phục và kiểm tra tương thích trước deploy.
- Giữ ID, publisher đã xác minh, ABI, schema, vùng dữ liệu và quyền. Build,
  test, ký và duyệt riêng bản Wasm. Chỉ chuyển giữa hai release tương
  thích đã sẵn sàng, không gỡ cài đặt để đổi nguồn. Xem [quy trình Pha
  07](app-packages.md#approval-and-rollback); hiện chỉ có profile thử Test
  Cases. Không tự đổi pin để ép chạy mẫu mới.

### Trước khi nộp

- [ ] Dùng đúng quyền tối thiểu, đích HTTPS cụ thể và được hỗ trợ; không
      gửi mẫu HTTP khi chưa có quyền thực thi tương ứng.
- [ ] Migration chỉ thêm, đủ digest, backup và kiểm tra khôi phục.
- [ ] Không có bí mật trong mã, UI, Component, log hay archive; xác minh
      public key và SHA-256 của tệp ký qua kênh khác.
- [ ] Native và Wasm cùng hành vi trên đúng phiên bản; nghiệm thu giao
      diện, quyền, instance đích và rollback riêng.

### Khi gặp lỗi

| Dấu hiệu | Cách xử lý |
|---|---|
| Sai workspace, không thấy SDK hoặc offline build lỗi | Tạo project ngoài checkout, kiểm tra patch, toolchain, target, cache và lockfile. |
| CLI từ chối ghi tệp | Dùng đường dẫn mới hoặc lưu trữ bản cũ có chủ ý. Không xóa khóa để thử lại. |
| 403 / không thấy DEV | Kiểm tra đúng origin, build debug, biến Wasm, công tắc, scope PAT, vai trò và tổ chức đang chọn. |
| 409 | Tải lại revision, kiểm tra đồng hồ/người gửi, digest và migration. Không tự reset dữ liệu. |
| 422 / chưa có profile | Kiểm tra contract, slot, schema và chữ ký. Không hạ yêu cầu xác minh. |
| 429 / 503 | Kiểm tra hạn mức, kho DEV và cấu hình hai origin HTTPS. Không gộp iframe vào trang chính. |
