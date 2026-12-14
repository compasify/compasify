# Trello REST 1: một bảng trong workspace

Hồ sơ thử nghiệm `sync-catalog::trello` chỉ đọc. Đã có đường lấy dữ liệu và fixture tổng hợp, chưa có kết quả sandbox Trello, chưa cắt chuyển hay rollout. Không coi việc đọc đủ một bảng là bằng chứng đã sao chép toàn bộ workspace.

## Quyền và phạm vi

- Cấu hình phía máy chủ: `member_id`, `workspace_id`, `board_id` là ID Trello đầy đủ (24 chữ số hex thường), `key` và `token` ở kho bí mật. Chỉ cấp quyền [read cho token](https://developer.atlassian.com/cloud/trello/guides/rest-api/authorization/); xác nhận riêng lúc cấp vì endpoint người dùng không xác nhận phạm vi token. Dùng header OAuth trên GET cố định tới `https://api.trello.com/1/`. Không dùng ID ngắn, URL từ nguồn, token trong URL, wizard hoặc báo cáo.
- Kiểm tra ID và cờ xác nhận của người dùng hiện tại, ID bảng, `idOrganization`, bảng mở, `prefs.permissionLevel=org` và đúng một tư cách thành viên trực tiếp, đã xác nhận, không bị vô hiệu hóa. [Board và memberships](https://developer.atlassian.com/cloud/trello/rest/api-group-boards/) phải còn đọc được. Không nhận bảng private, enterprise hoặc công khai toàn Internet. `Public` trong graph **chỉ** áp dụng trong phạm vi đã được duyệt; phải đối chiếu riêng danh sách người đọc đích, không mở rộng đối tượng.
- Container nguồn là `source_project` (bảng) và `list`. Card trở thành `issue` theo **ID card**, không theo tên, vị trí hoặc ID list. Dùng tên card làm tiêu đề, ID list làm khóa ánh xạ trạng thái, `dateLastActivity` làm mốc sửa. Cạnh card → list → bảng lưu trong bản ghi catalog, không tạo dự án hoặc cột mới. Chuyển card giữa hai list đã ánh xạ giữ nguyên danh tính; tầng nhập vẫn phải duyệt quyền chuyển trạng thái và kiểm tra phiên bản. Chuyển ra ngoài bảng không phải lệnh xóa. Không lấy nội dung, người phụ trách, nhãn, bình luận, tệp hoặc lịch sử.

## Kiểm chứng

So tập card [lồng trong mọi list](https://developer.atlassian.com/cloud/trello/guides/rest-api/nested-resources/) với tập card trực tiếp của bảng: ID, tên, bảng, list, cờ đóng, mốc sửa phải khớp. Lấy `all`, từ chối bản ghi đóng, lặp, sai bảng hoặc thiếu liên kết. Giới hạn bảo thủ: **dưới 1.000** membership, list và card mỗi loại trên bảng; không chấp nhận trang đầy. Cách [phân trang theo thời điểm tạo](https://developer.atlassian.com/cloud/trello/guides/rest-api/api-introduction/) không được dùng để suy đoán rằng không còn card cùng giây ở biên.

Hai lượt quét đầy đủ phải cho cùng graph. Khi gián đoạn, 429, mất quyền hoặc dữ liệu đổi, không nhập phần đã đọc; chạy lại từ đầu dựa trên lần ghi thành công gần nhất. [Wire](../crates/sync-catalog/tests/fixtures/trello/wire.json) và [catalog](../crates/sync-catalog/tests/fixtures/trello/catalog.json) mô tả một bảng, hai list, một card; test riêng thay list nhưng không đổi ID. Trước nghiệm thu phải kiểm kê độc lập cả đối tượng ẩn, thử dry-run, nhập, di chuyển card, gián đoạn, khôi phục, chạy lại và so báo cáo trên sandbox được phép.
