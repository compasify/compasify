import type { Locale } from '@/types/auth';

/** Short confirmations the server writes in English; `{}` stands for a name or number it fills in. */
const VI: Record<string, string> = {
    'Join this conversation to write in it.': 'Hãy tham gia cuộc trò chuyện này để viết.',
    'Only a channel owner can do this.': 'Chỉ chủ kênh mới làm được việc này.',
    'Give the channel a name.': 'Hãy đặt tên cho kênh.',
    'A public channel already has this name.': 'Đã có kênh công khai mang tên này.',
    'A direct conversation has at most 9 people. Make a private channel instead.':
        'Cuộc trò chuyện riêng có tối đa 9 người. Hãy tạo kênh riêng tư.',
    'Choose people who are in this organization.': 'Hãy chọn người trong tổ chức này.',
    'This channel is archived.': 'Kênh này đã lưu trữ.',
    'People cannot be added to a direct conversation. Start a new one with them.':
        'Không thể thêm người vào cuộc trò chuyện riêng. Hãy bắt đầu cuộc mới.',
    'Some of these people cannot open this channel.': 'Một số người trong danh sách không mở được kênh này.',
    'A direct conversation cannot be left.': 'Không thể rời cuộc trò chuyện riêng.',
    'Write a message first.': 'Hãy viết tin nhắn trước.',
    'This message is too long. Send it in parts or as a file.':
        'Tin nhắn quá dài. Hãy chia nhỏ hoặc gửi dưới dạng tệp.',
    'The message you are replying to is gone.': 'Tin nhắn bạn trả lời không còn nữa.',
    'One of the files is no longer available. Add it again.': 'Một tệp không còn nữa. Hãy thêm lại.',
    'A message can have at most 10 files.': 'Mỗi tin nhắn có tối đa 10 tệp.',
    'Only its author can edit a message.': 'Chỉ người viết mới sửa được tin nhắn.',
    'Only its author or a channel owner can delete a message.': 'Chỉ người viết hoặc chủ kênh mới xóa được tin nhắn.',
    'Choose an emoji.': 'Hãy chọn một biểu tượng cảm xúc.',
    'Write a comment first.': 'Hãy viết bình luận trước.',
    'This comment no longer exists.': 'Bình luận này không còn nữa.',
    'A vote is already running on this whiteboard.': 'Bảng trắng này đang có một cuộc bỏ phiếu.',
    'This vote has ended.': 'Cuộc bỏ phiếu này đã kết thúc.',
    'This page is not a spreadsheet.': 'Trang này không phải bảng tính.',
    'This item is no longer on the whiteboard.': 'Mục này không còn trên bảng trắng.',
    'You have no votes left.': 'Bạn đã dùng hết phiếu.',
    'End private mode before restoring a version.': 'Hãy tắt chế độ riêng tư trước khi khôi phục phiên bản.',
    'End private mode before turning this note into an issue.':
        'Hãy tắt chế độ riêng tư trước khi chuyển ghi chú này thành công việc.',
    'This note already has an issue.': 'Ghi chú này đã có công việc.',
    'Paste the address of a merge request, commit or branch in a GitLab repository connected to this project.':
        'Hãy dán địa chỉ merge request, commit hoặc nhánh trong một kho GitLab đã kết nối với dự án này.',
    'Welcome to {}!': 'Chào mừng bạn đến với {}!',
    'Workspace setup complete!': 'Đã thiết lập xong không gian làm việc!',
    'Issue {} created.': 'Đã tạo {}.',
    'Issue {} moved to trash.': 'Đã chuyển {} vào thùng rác.',
    'Item restored from trash.': 'Đã khôi phục từ thùng rác.',
    'Item permanently deleted.': 'Đã xóa vĩnh viễn.',
    "Form '{}' created.": 'Đã tạo biểu mẫu {}.',
    "Form '{}' updated.": 'Đã cập nhật biểu mẫu {}.',
    'Form deleted.': 'Đã xóa biểu mẫu.',
    'Project {} created.': 'Đã tạo dự án {}.',
    'Project {} deleted.': 'Đã xóa dự án {}.',
    'Project settings saved.': 'Đã lưu cài đặt dự án.',
    'Project icon updated.': 'Đã cập nhật biểu tượng dự án.',
    'Project background updated.': 'Đã cập nhật ảnh nền dự án.',
    'Members added to the project.': 'Đã thêm thành viên vào dự án.',
    'Choose at least one person or group.': 'Hãy chọn ít nhất một người hoặc nhóm.',
    'Add at most 1000 people and groups at a time.': 'Mỗi lần thêm tối đa 1000 người và nhóm.',
    'User must be a member of this organization.': 'Người được chọn phải thuộc tổ chức này.',
    'Group must belong to this organization.': 'Nhóm được chọn phải thuộc tổ chức này.',
    'Invalid project role for this organization.': 'Vai trò này không thuộc tổ chức.',
    'Project role created.': 'Đã tạo vai trò dự án.',
    'Project role deleted.': 'Đã xóa vai trò dự án.',
    'Project creation permissions updated.': 'Đã cập nhật quyền tạo dự án.',
    "Version '{}' created.": 'Đã tạo phiên bản {}.',
    'Version updated.': 'Đã cập nhật phiên bản.',
    'Version deleted.': 'Đã xóa phiên bản.',
    "Sprint '{}' created.": 'Đã tạo sprint {}.',
    'Sprint updated.': 'Đã cập nhật sprint.',
    'Sprint deleted.': 'Đã xóa sprint.',
    "Saved template '{}'.": 'Đã lưu mẫu {}.',
    "Template '{}' deleted.": 'Đã xóa mẫu {}.',
    "Published Confluence release notes '{}'.": 'Đã đăng ghi chú phát hành {} lên Confluence.',
    "Created Confluence retro page '{}'.": 'Đã tạo trang tổng kết {} trên Confluence.',
    'Team created.': 'Đã tạo nhóm.',
    'Team updated.': 'Đã cập nhật nhóm.',
    'Team deleted.': 'Đã xóa nhóm.',
    'Team member updated.': 'Đã cập nhật thành viên nhóm.',
    'Member removed from team.': 'Đã đưa thành viên ra khỏi nhóm.',
    'Group created.': 'Đã tạo nhóm người dùng.',
    'Group updated.': 'Đã cập nhật nhóm người dùng.',
    'Group deleted.': 'Đã xóa nhóm người dùng.',
    'Member added to group.': 'Đã thêm thành viên vào nhóm người dùng.',
    'Member removed from group.': 'Đã đưa thành viên ra khỏi nhóm người dùng.',
    'Member permissions updated.': 'Đã cập nhật quyền của thành viên.',
    "Suspended '{}'.": 'Đã tạm khóa {}.',
    "Reactivated '{}'.": 'Đã mở lại tài khoản {}.',
    'Switched to {}.': 'Đã chuyển sang {}.',
    'Organization created.': 'Đã tạo tổ chức.',
    '{} is disabled.': 'Đã vô hiệu hóa {}.',
    '{} is available again.': 'Đã mở lại {}.',
    '{} will be deleted.': 'Đã lên lịch xóa {}.',
    'The name does not match this organization.': 'Tên không khớp với tổ chức này.',
    'An installed app still holds data for this organization. Remove the app and its data first.':
        'Một ứng dụng đã cài vẫn còn giữ dữ liệu của tổ chức này. Hãy gỡ ứng dụng và dữ liệu của nó trước.',
    'This organization is not available right now.': 'Tổ chức này hiện không khả dụng.',
    'Organization settings updated.': 'Đã cập nhật cài đặt tổ chức.',
    'Organization logo updated.': 'Đã cập nhật logo tổ chức.',
    'Permission scheme created.': 'Đã tạo sơ đồ phân quyền.',
    'Permission scheme updated.': 'Đã cập nhật sơ đồ phân quyền.',
    'Permission scheme deleted.': 'Đã xóa sơ đồ phân quyền.',
    'Sent {} invitation(s).': 'Đã gửi {} lời mời.',
    'No invitations specified.': 'Chưa nhập người cần mời.',
    'Invitation created.': 'Đã tạo lời mời.',
    'Invitation revoked.': 'Đã thu hồi lời mời.',
    'Shareable invite link generated.': 'Đã tạo liên kết mời.',
    'System settings updated.': 'Đã cập nhật cài đặt hệ thống.',
    'Social login provider settings updated.': 'Đã cập nhật cài đặt đăng nhập bằng tài khoản ngoài.',
    'Branding asset updated.': 'Đã cập nhật hình ảnh thương hiệu.',
    'Branding asset reset to default.': 'Đã khôi phục hình ảnh thương hiệu mặc định.',
    'Test email sent to {}.': 'Đã gửi email thử tới {}.',
    'Test email not sent: {} is not in MAIL_ALLOWED_RECIPIENTS.':
        'Chưa gửi email thử: {} không có trong MAIL_ALLOWED_RECIPIENTS.',
    'Test email failed: {}': 'Không gửi được email thử: {}',
    'Profile updated.': 'Đã cập nhật hồ sơ.',
    'Avatar updated.': 'Đã cập nhật ảnh đại diện.',
    'Availability settings updated.': 'Đã cập nhật lịch vắng mặt.',
    'Password updated.': 'Đã đổi mật khẩu.',
    'Two-factor authentication enabled.': 'Đã bật xác thực hai yếu tố.',
    'Two-factor authentication disabled.': 'Đã tắt xác thực hai yếu tố.',
    'Recovery codes regenerated.': 'Đã tạo lại mã khôi phục.',
    'API token created.': 'Đã tạo mã API.',
    'API token revoked.': 'Đã thu hồi mã API.',
    'Connected {} account.': 'Đã liên kết tài khoản {}.',
    'Disconnected {} account.': 'Đã hủy liên kết tài khoản {}.',
    'That social account is not connected.': 'Tài khoản này chưa được liên kết.',
    'Set a password or connect another login provider before disconnecting your only sign-in method.':
        'Hãy đặt mật khẩu hoặc liên kết tài khoản khác trước khi hủy cách đăng nhập duy nhất.',
    'Session revoked.': 'Đã đăng xuất phiên đó.',
    'All other sessions revoked.': 'Đã đăng xuất mọi phiên khác.',
    'Logged out of other devices.': 'Đã đăng xuất khỏi các thiết bị khác.',
    'Your session was revoked. Please sign in again.': 'Phiên của bạn đã bị thu hồi. Hãy đăng nhập lại.',
    'This is not a PowerPoint file.': 'Đây không phải file PowerPoint.',
    'This is not a PowerPoint file, or it is damaged or protected by a password.':
        'Đây không phải file PowerPoint, hoặc file bị hỏng hay có mật khẩu.',
    'This file has no slides.': 'File này không có slide nào.',
    'PowerPoint slides are 96 to 5376 pixels wide and high. Change the size first.':
        'Slide PowerPoint phải rộng và cao từ 96 đến 5376 pixel. Hãy đổi kích thước trước.',
    'This presentation has no slides.': 'Bài trình chiếu này không có slide nào.',
    'This page is not a design.': 'Trang này không phải bản thiết kế.',
    'AI is not set up for this workspace.': 'Không gian làm việc này chưa thiết lập AI.',
    'Say what the photo should show.': 'Hãy cho biết ảnh cần có gì.',
    'This account has been suspended.': 'Tài khoản này đã bị tạm khóa.',
    'Your verification challenge expired. Please sign in again.': 'Mã xác minh đã hết hạn. Hãy đăng nhập lại.',
    'Your password has been reset.': 'Đã đặt lại mật khẩu.',
    'Your email has been verified.': 'Đã xác minh email.',
    'Verification link sent.': 'Đã gửi liên kết xác minh.',
    "If that email has an account, we've sent it a reset link.":
        'Nếu email này có tài khoản, chúng tôi đã gửi liên kết đặt lại mật khẩu.',
    "We couldn't confirm your email address or account.": 'Không xác nhận được email hoặc tài khoản của bạn.',
    'Your account is not provisioned for this organization.': 'Tài khoản của bạn chưa được cấp quyền vào tổ chức này.',
};

const PATTERNS = Object.entries(VI)
    .filter(([source]) => source.includes('{}'))
    .map(([source, target]) => {
        const [before, after] = source.split('{}');
        return { before, after, target };
    });

/** Text written by the server, in the reader's language when we have it and unchanged otherwise. */
export function serverMessage(message: string, locale: Locale): string {
    if (locale !== 'vi') return message;
    if (VI[message]) return VI[message];
    for (const { before, after, target } of PATTERNS) {
        if (message.length > before.length + after.length && message.startsWith(before) && message.endsWith(after)) {
            const value = message.slice(before.length, message.length - after.length);
            return target.replace('{}', () => value);
        }
    }
    return message;
}
