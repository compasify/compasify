# Nghiệm thu Redmine: kịch bản và đối soát độc lập

**Trạng thái: chưa nghiệm thu nguồn thật.** Bộ kiểm tra ngoại tuyến không cấp quyền kết nối, ghi, chuyển lưu lượng hoặc công bố M12.1 hoàn tất. Chạy fixture chỉ để phát hiện sai lệch trong phần mềm. Mỗi bước bên dưới cần người vận hành được ủy quyền; dừng nếu thiếu quyền, bản sao, bằng chứng hoặc khả năng thực thi an toàn.

## Điều kiện bổ sung từ M13: cài đặt và khôi phục

- Lịch trao đổi hai chiều chọn tối đa 100 kết nối đủ điều kiện mỗi lượt. Ưu tiên kết nối chưa chọn, sau đó đến lần chọn cũ nhất. Mỗi kết nối được chọn tối đa một lần trong cùng phút. Dấu thời gian `last_selected_at` chỉ ghi nhận việc chọn, kể cả khi xác thực phiên thất bại.

- Trước nâng cấp, [đếm kết nối ngoài sample](connector-catalog.md#m13-opt-in-before-using-a-connector). Nếu khác 0, giữ tắt và đối soát với Org Admin. Không nhận lại kết nối cũ bằng cách xóa ledger hoặc tạo hàng trùng.
- Org Admin vào **Apps & Integrations → Sync**, xác minh nguồn và đích, rồi bấm **Bật** ở `sync-redmine`. Nút này cài app, lưu `source_verified=true`, cấp `sync:read` và bật. Chọn đúng bản cài trước khi khám phá nguồn. ID dự án Redmine không phải ID Compasify. Bản dự án chỉ ghi vào đích đó. Nhiều đích cần cùng bản tổ chức còn hiệu lực tại **mọi** đích. Một dự án bị chặn thì dừng cả lượt.
- Tắt hoặc gỡ làm mất hiệu lực liên kết và công việc cũ. Không xóa mapping, con trỏ, dữ liệu đã nhập, nhật ký hay biên nhận. Cài lại nếu cần, cấu hình và bật tại cùng phạm vi. Người tạo còn đủ quyền nhập ID kết nối cũ, xác thực lại đúng máy chủ và chọn bản cài mới. Giữ trạng thái tạm dừng. Chủ động quét lại, đối chiếu tập dự án và kết quả mới trước khi phê duyệt lịch quét. Lịch không tự bật. Duyệt lại preview trước khi áp dụng, không dùng seal hoặc job cũ.
- Với namespace **chỉ ngoại tuyến**, dùng `redmine:snapshot-register <organization> <actor> --installation <id> --confirm` kèm `--relink <connection>` khi liên kết lại đúng fingerprint trong `REDMINE_SNAPSHOT_TRUST`. Mirror dùng chính ID đã có, không đăng ký thêm. `redmine:snapshot-stage` kiểm tra đích trước khi đọc stdin và khi ghi. Khi tắt, người có quyền vẫn xem được `redmine:snapshot-status <organization> <actor> <operation>`; chủ sở hữu đủ quyền có thể dùng `redmine:snapshot-cutover <organization> <actor> <operation> --seal <seal> --withdraw` cho lượt chưa commit và kiểm tra phục hồi. Không dùng `--confirm` khi tắt.

### Khi mất phản hồi ghi trong sandbox

1. Giữ nguyên intent `uncertain`. Không đổi mode, gửi lại hoặc coi thiếu phản hồi là chưa giao. Lúc tắt không gọi nguồn.
2. `redmine:exchange-receipt` chỉ dùng để đọc biên nhận giả lập trong **cùng tiến trình fixture còn sống với `APP_ENV=testing`**. Sau khi cấp lại quyền, vẫn phải xác thực đúng chủ thể, đích, ACL và thao tác. Biên nhận nằm trong bộ nhớ tiến trình: lệnh CLI chạy riêng không thấy dữ liệu của worker và phải từ chối. Không hỗ trợ phục hồi liên tiến trình hay trên nguồn thật. Thiếu bằng chứng thì giữ `uncertain`, không suy ra chưa giao và không gửi lại.
3. Chỉ khi có bằng chứng độc lập rằng thao tác **không được giao**, lúc liên kết vô hiệu, người tạo lưu bằng chứng bên ngoài và nộp mã băm qua `redmine:exchange-absence <organization> <actor> <connection> <operation> --evidence-sha256 <digest>`. Một owner khác còn đủ quyền kiểm tra bản gốc, dùng ID cá nhân, cùng thao tác và mã băm, thêm `--approve`. Hệ thống ghi audit, hủy intent, không tự gửi lại. Mã băm không tự chứng minh nội dung. Không đưa bí mật vào lệnh, công cụ, báo cáo hoặc log.

## Trước khi bắt đầu

1. Xác nhận văn bản về phạm vi, đợt diễn tập, người phê duyệt và thời hạn. Chọn Redmine đúng phiên bản đã kiểm chứng; hợp đồng đối soát v1 giới hạn **6.1.7**. Ghi nhận plugin, các định dạng trường, múi giờ, cách chuẩn hóa thời gian và giới hạn API. Bất kỳ kiểu, ngữ cảnh, quyền riêng tư hoặc phiên bản chưa hỗ trợ đều là điều kiện dừng.
2. Chuẩn bị một bản nguồn được phép kiểm kê chỉ đọc, **một bản sao khác được phép thử ghi**, và các đích cô lập độc lập cho A, B mới, B sau mirror và thử xung đột. Giữ biệt lập dữ liệu, khóa, hàng đợi, thông báo và không gian ID. Tắt mọi tích hợp phát sinh giao tiếp thật. Không đặt mật khẩu, token, chứng thư riêng, URL có khóa hay nội dung bản ghi vào tài liệu, log, báo cáo, dòng lệnh hay Git.
3. Chọn nguyên cây dự án đã duyệt: ít nhất hai dự án có quan hệ cha con, issue đóng, custom field đủ kiểu, quan hệ có độ trễ, wiki, attachment, worklog, journal và chi tiết sửa. Giữ một danh sách phạm vi cố định; không loại bỏ đối tượng chỉ vì API không trả về. Chuẩn bị bằng chứng thư mục và lưu trữ độc lập cho mọi tác giả, kể cả tài khoản đã xóa hoặc ẩn danh. Ghi rõ nguồn gốc từng phép ánh xạ, **không suy diễn** từ người thực hiện import.
4. Hai người hoặc hai quy trình độc lập kiểm kê nguồn và đọc lại đích. Lập manifest theo loại + ID, trạng thái truy cập, dữ liệu chuẩn hóa, parent, chiều cạnh và delay, tác giả, mốc thời gian, thứ tự journal/chi tiết, chủ sở hữu tệp, kích thước và SHA-256 của **byte thực**. Ghi cả tập trống. Dùng cùng quy tắc mã hóa và định danh mờ trong cùng đợt kiểm kê; giữ tài liệu định danh gốc trong kho bảo vệ riêng. Không dùng ledger, báo cáo nhập, danh sách đã xử lý, checksum do đích khai báo hoặc dữ liệu staging làm mẫu số.
5. Thu thập độc lập báo cáo phạm vi, thông tin phiên bản/quyền, ID run thực, mốc UTC, ID thế hệ và bằng chứng đối soát. Đối chiếu từng tham chiếu với hiện vật có nguồn gốc tin cậy; không chấp nhận chữ ký tự phát hoặc dấu kiểm kèm ngay trong dữ liệu đầu vào. Trước khi sử dụng dữ liệu thật, xác nhận quy trình lưu giữ, hủy dữ liệu và người được phép xem kết quả.

## A. Mirror và phục hồi phiên đọc

- Xem [giới hạn REST và cách duyệt phạm vi](../plans/261213-1134-m12-redmine-sync-migration-hub/phase-03-redmine-rest.md). Chụp số liệu đích trước dry-run; xác minh dry-run không tạo bản ghi miền. Duyệt mapping và dấu kiểm chính xác, nhập lần đầu, lưu dấu kiểm và watermark cho từng luồng đã hoàn tất.
- Trên dữ liệu diễn tập được phép sửa, thay đổi nguồn, thêm một journal và một time entry có định danh độc lập. Kiểm kê lại. Ngắt giữa các trang; watermark phải giữ nguyên, không được duyệt trên kiểm kê dở. Khôi phục cùng cửa sổ và phạm vi; đọc chồng, xử lý lại theo ID, không dựa riêng vào offset.
- Duyệt lại thay đổi bằng `graph::approve_rest_history` với cả dấu kiểm cũ và mới. Phê duyệt replay thường không được dùng để mở rộng lịch sử. Đường nội bộ `graph::append_rest_history` chỉ nhận **thêm** journal từ chi tiết REST đã niêm phong và time entry từ danh mục bổ sung đã được kiểm chứng. Không thay thế `graph::apply` thông thường. Yêu cầu một revision mới, khớp toàn bộ dấu kiểm cũ khi bỏ các dòng bổ sung, không có lần bật gửi hai chiều trước đó, không còn cạnh lỗi và bản ghi đích không bị sửa. Không tự động tải worklog/wiki/tệp qua API hay cập nhật thuộc tính issue tùy ý. Dừng nếu phép sửa thật vượt quá hợp đồng này; không thay bằng một lần chạy lại dữ liệu cũ.
- Replay hai lần. Mỗi lần giữ bằng chứng ID run, số tạo mới bằng 0 và đọc lại tập ID, giá trị, quan hệ, giờ công, byte tệp. Không chấp nhận hai tập khác ID dù tổng số bằng nhau. Quyền mất, thiếu bản ghi bắt buộc hoặc không xác định mẫu số đều chặn nghiệm thu.

### Bản sao ghi riêng

Chỉ thử khi có adapter thực chứng minh **ngay tại đích và trong cùng một giao dịch** quyền người gửi, phiên bản đối tượng, tập người nhận, quyền truy cập không đổi và biên nhận gắn đúng ID thao tác. [Sandbox v1](../crates/sync-redmine/BRIDGE.md) chỉ ở trong bộ nhớ; REST hiện tại chỉ GET. **Không có transport ghi thật trong phiên bản này.** Không thể mở cổng bằng API key quản trị, biến cấu hình hay duyệt thủ công.

Khi có tính năng và quyền phù hợp, trên bản sao cô lập tạo xung đột cùng trường, duyệt một phía, buộc thay đổi sau duyệt phải duyệt lại; kiểm chứng mất ACK không tạo ghi chú thứ hai. Đối soát hai chu kỳ không echo. Ghi nhận ba tình huống bị từ chối: ghi chú riêng với đích rộng hơn, người nhận không rõ, quyền thay đổi trước retry. Từng tình huống phải cho thấy **không có byte nội dung rời nguồn**. Không thu thập nội dung ghi chú vào log để làm bằng chứng.

## B. Snapshot mới và snapshot sau mirror

1. Dùng riêng một đích trống và một đích đã mirror (giữ đúng namespace và kết nối cho đích này). Chỉ dùng kết nối chưa từng bật đồng bộ hai chiều. Trở về mirror không đối soát biên nhận journal; không dùng lại kết nối của kịch bản thử ghi. Chụp DB và `files/` **cùng mốc đóng băng** với nhật ký kiểm chứng. Kiểm tra thẩm quyền và mọi tác giả trước khi nhập. [Reader v1](../crates/sync-redmine/snapshot/README.md) chỉ nhận schema xuất chuẩn hóa và USTAR có pin, không đọc thẳng schema gốc hoặc SQL dump. Thiếu bộ xuất và chứng cứ kiểm kê độc lập từ schema thực thì dừng.
2. Làm theo [quy trình snapshot](../plans/261213-1134-m12-redmine-sync-migration-hub/phase-05-snapshot-cutover.md) và [khóa ghi](REDMINE_FENCE.md). Đối chiếu dry-run, đúng seal, staging và trạng thái. Cho một phiên khác bắt đầu ghi trước yêu cầu khóa, đợi nó xác nhận rồi mới backup sau khi đã chặn mọi lượt mới. Chạy lỗi tệp trên bản sao, kiểm tra rollback giữ đủ tập thay đổi đã xác nhận, toàn bộ nội dung và các byte, không ảnh hưởng tenant khác. Chưa xác minh phục hồi thì giữ khóa, giữ nguồn cũ làm chuẩn. Không dùng kho tệp ngoài giao dịch với quy trình hiện tại.
3. Chuẩn bị đầu vào đúng, duyệt lại, chạy cutover và phát lại thao tác đúng ID. Phải chỉ có một lần áp dụng, không trùng, không bỏ mất tác giả, thứ tự, thời gian, chi tiết hay tệp. Kiểm tra [liên kết cũ](REDMINE_LEGACY_LINKS.md) với người có và không có quyền sau đổi key. Kiểm tra lịch đã tắt và việc thu hồi quyền nguồn thử với người vận hành. Không chuyển lưu lượng thật trong buổi diễn tập.
4. Ghi riêng bằng chứng chạy mới và sau mirror, gồm backup, phép kiểm chứng khôi phục, mã run, số lượng tạo mới từng lượt và hai kết quả kiểm kê. Không lấy bằng chứng của một đường thay cho đường kia.

## Kiểm tra hồ sơ ngoại tuyến

Xem [schema đầu vào](../crates/sync-redmine/ACCEPTANCE.md). Chỉ dùng hồ sơ đã loại bỏ dữ liệu nhạy cảm. Đặt `REDMINE_ACCEPTANCE_SHA256` bằng SHA-256 của đúng byte JSON từ kênh phê duyệt **độc lập**, không tính pin từ tệp chưa kiểm chứng. Tại máy kiểm tra cô lập có ứng dụng Compasify, dùng runner console của dự án:

```text
./target-tests/debug/compasify redmine:acceptance-check < dossier.json
```

Lệnh chỉ đọc stdin và pin, không sử dụng quyền nguồn hay truy vấn ledger. Vượt 16 MiB, thiếu pin, JSON sai schema hoặc thiếu bằng chứng bắt buộc phải dừng, không chia nhỏ để đạt. Khi có báo cáo, giữ phần JSON tổng hợp sau kiểm tra quyền người xem. Không công bố hồ sơ thô. Đọc riêng `mirror`, `snapshot`, `mirror_snapshot` theo loại: `matched / expected` phải bằng 100%, tập rỗng chỉ hợp lệ nếu cả hai phía đều rỗng và loại đó được phép rỗng. Không dư, thiếu, trùng, sai nội dung, lỗi, xung đột mở hay phần chưa kiểm kê. Kiểm tra đối chiếu hồ sơ và trạng thái trả về, không chỉ mã thoát.

**`matched: true` chỉ chứng minh hồ sơ nộp vào khớp về mặt cấu trúc và dấu kiểm. `release` và `live_verified` luôn là `false`.** Phải xác minh độc lập hiện vật cho RT1 (đọc lại kiểu/cấu hình/giá trị thực), RT2 (đầy đủ tác giả), RT3 (khôi phục giữa hai phiên), RT4 (không gửi sai quyền) trước khi ký nghiệm thu. Đối soát không chứng minh nguồn gốc, độ đầy đủ, khả năng CAS thực hoặc việc diễn tập đã diễn ra.

## Hồi quy dùng dữ liệu giả

Dùng PostgreSQL kiểm thử cô lập và cấu hình của bộ test. Chạy tuần tự tại thư mục có Cargo workspace; xác minh mỗi bộ lọc có chọn test.

```sh
cargo test --target-dir target-tests -p integration-sync --lib
cargo test --target-dir target-tests -p sync-redmine --lib
cargo test --target-dir target-tests --test project_sync redmine_acceptance
```

Chạy thêm `project_sync` đầy đủ cho các bài kiểm tra khóa ghi hai phiên, kiểm tra quyền khi phát lại và đọc ngược dữ liệu miền. Hai bài xuất SQL riêng của pha 05 không nằm trong lần chạy mặc định. Không nhập thông tin nguồn thật vào test.
