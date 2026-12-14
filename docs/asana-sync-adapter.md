# Asana API 1.0: nhiều dự án trong một workspace

Hồ sơ thử nghiệm `sync-catalog::asana` chỉ đọc. Có đường lấy dữ liệu và fixture tổng hợp; chưa kiểm thử trên sandbox Asana hay rollout. Không cấp quyền ghi ngược.

## Quyền và phạm vi

- Cấu hình phía máy chủ: `user_gid`, `workspace_gid`, `project_gids` (1–8 GID duy nhất) và `token` bí mật. Hồ sơ giới hạn GID ở chuỗi chữ số dương không có số 0 đầu, dài tối đa 32. GET tới `https://app.asana.com/api/1.0/` dùng header Bearer. Yêu cầu người vận hành cấp đúng quyền đọc [users:read](https://developers.asana.com/reference/getuser), [projects:read](https://developers.asana.com/reference/getproject) và [tasks:read](https://developers.asana.com/reference/gettasksforproject), không dùng token có quyền ghi. Tự xác minh quyền đã cấp; dữ liệu trả về không chứng nhận token tối thiểu.
- Xác minh người dùng hiện tại và workspace, sau đó từng dự án theo GID: đúng workspace, không lưu trữ, `privacy_setting=public_to_workspace`, tên người dùng không dùng làm khóa và GID người đọc phải có trong danh sách thành viên. Không chấp nhận quyền chỉ qua liên kết chia sẻ. `Public` trong graph chỉ có nghĩa trong phạm vi đã duyệt. Người vận hành phải xác nhận đối tượng đích không rộng hơn nguồn, đối chiếu cả các tác vụ và quan hệ API có thể giấu.
- Dự án thành `source_project`, task và subtask đều là `issue`, khóa bằng **GID task**. Chỉ nhận `default_task`. Tên làm tiêu đề, `completed` ánh xạ thành khóa `open` hoặc `completed`. Cạnh `project`, `inherited_project`, `parent` nằm trong catalog, không tạo thêm dự án, nhân bản task hoặc tự gán cha ở hệ thống đích. Không nhập section, trường mở rộng, nội dung, tệp hay tác giả.

## Kiểm chứng

Mỗi danh sách dự án phải khớp [num_tasks](https://developers.asana.com/reference/gettaskcountsforproject). Với từng task có con, đọc [subtasks](https://developers.asana.com/reference/getsubtasksfortask) đúng `num_subtasks`; kiểm tra hai chiều cha–con và cấm chu trình. Mọi bản sao một GID phải đồng nhất. Tập dự án liệt kê task phải đúng bằng tập trực tiếp; [effective_memberships](https://developers.asana.com/reference/tasks) phải bằng hợp trực tiếp và kế thừa từ cha, không được vượt phạm vi. Chuyển dự án có thể không tăng `modified_at`; thay đổi quan hệ cùng mốc phải để đối soát xung đột, không giả lập mốc mới.

[Phân trang](https://developers.asana.com/docs/pagination) tối đa 50 dòng, yêu cầu `next_page` kể cả khi null; chỉ dùng offset từ phản hồi, không theo URL, không tái sử dụng offset giữa hai lượt. Dừng nếu quá 10.000 node, 50.000 cạnh hoặc giới hạn tải chung. Không nhận dữ liệu từng phần, không tiến checkpoint khi lỗi. Hai lượt phải khớp; sau gián đoạn chạy lại từ đầu dựa trên lần ghi gần nhất.

[Wire](../crates/sync-catalog/tests/fixtures/asana/wire.json) và [catalog](../crates/sync-catalog/tests/fixtures/asana/catalog.json) có hai dự án, một task chung, một task riêng, một subtask kế thừa. Trước nghiệm thu cần sandbox được phép: kiểm kê độc lập, dry-run, nhập, sửa task chung, dừng giữa hai trang, khôi phục, chạy lại và kiểm tra báo cáo không thiếu, thừa hoặc trùng.
