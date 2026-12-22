//! The built-in templates are stored in English; readers who use Vietnamese get them translated
//! when they are read, so existing rows need no migration.

use serde_json::Value;

use crate::models::PageTemplate;

const TEMPLATES: &[(&str, &str, &str)] = &[
    (
        "prd",
        "Tài liệu yêu cầu sản phẩm",
        "Bài toán, mục tiêu, user story và tiêu chí nghiệm thu.",
    ),
    (
        "technical-rfc",
        "Đề xuất kỹ thuật (RFC)",
        "Bối cảnh, kiến trúc đề xuất, phương án thay thế và kế hoạch triển khai.",
    ),
    (
        "adr",
        "Biên bản quyết định kiến trúc",
        "Trạng thái, bối cảnh, quyết định và hệ quả.",
    ),
    (
        "sprint-retrospective",
        "Nhìn lại sprint",
        "Điều làm tốt, điều cần cải thiện và việc cần làm.",
    ),
    (
        "release-notes",
        "Ghi chú phát hành",
        "Tóm tắt, tính năng mới, lỗi đã sửa và lưu ý khi nâng cấp.",
    ),
    (
        "meeting-notes",
        "Biên bản họp",
        "Người tham dự, chương trình, nội dung trao đổi và việc cần làm.",
    ),
    (
        "incident-postmortem",
        "Phân tích sau sự cố",
        "Tóm tắt sự cố, dòng thời gian, nguyên nhân gốc và khắc phục.",
    ),
];

const PHRASES: &[(&str, &str)] = &[
    (
        "Summarize the opportunity in one or two sentences.",
        "Tóm tắt cơ hội trong một hoặc hai câu.",
    ),
    ("Problem Statement", "Bài toán"),
    (
        "What problem are we solving, and for whom?",
        "Chúng ta đang giải quyết vấn đề gì, cho ai?",
    ),
    ("Goals", "Mục tiêu"),
    ("Goal 1", "Mục tiêu 1"),
    ("Goal 2", "Mục tiêu 2"),
    ("Non-Goals", "Ngoài phạm vi"),
    ("Out of scope item", "Việc không làm"),
    ("User Stories", "User story"),
    ("As a user, I want … so that …", "Là người dùng, tôi muốn … để …"),
    ("Acceptance Criteria", "Tiêu chí nghiệm thu"),
    ("Criterion 1", "Tiêu chí 1"),
    ("Criterion 2", "Tiêu chí 2"),
    ("Linked Epics & Issues", "Epic và issue liên quan"),
    ("Type # to embed a live issue card.", "Gõ # để nhúng thẻ issue."),
    ("Context", "Bối cảnh"),
    (
        "Describe the current state and why a change is needed.",
        "Mô tả hiện trạng và lý do cần thay đổi.",
    ),
    ("Proposed Architecture", "Kiến trúc đề xuất"),
    (
        "Explain the design, data flow and key components.",
        "Giải thích thiết kế, luồng dữ liệu và thành phần chính.",
    ),
    ("Alternatives Considered", "Phương án đã cân nhắc"),
    ("Alternative A", "Phương án A"),
    ("Alternative B", "Phương án B"),
    ("Security & Scaling", "Bảo mật và mở rộng"),
    (
        "Threats, permissions, performance and capacity considerations.",
        "Rủi ro, phân quyền, hiệu năng và năng lực tải.",
    ),
    ("Rollout Plan", "Kế hoạch triển khai"),
    ("Phase 1", "Đợt 1"),
    ("Phase 2", "Đợt 2"),
    ("Status", "Trạng thái"),
    ("Proposed", "Đề xuất"),
    ("What forces are at play?", "Những yếu tố nào đang tác động?"),
    ("Decision", "Quyết định"),
    ("What did we decide?", "Chúng ta đã quyết định gì?"),
    ("Consequences", "Hệ quả"),
    ("Positive consequence", "Hệ quả tích cực"),
    ("Trade-off", "Đánh đổi"),
    ("What Went Well", "Điều làm tốt"),
    ("What Needs Improvement", "Điều cần cải thiện"),
    ("Action Items", "Việc cần làm"),
    ("Action item", "Việc cần làm"),
    ("Summary", "Tóm tắt"),
    ("Highlights of this release.", "Điểm nổi bật của bản phát hành này."),
    ("New Features", "Tính năng mới"),
    ("Feature", "Tính năng"),
    ("Bug Fixes", "Lỗi đã sửa"),
    ("Fix", "Lỗi đã sửa"),
    ("Breaking Changes", "Thay đổi không tương thích"),
    (
        "List anything that requires action from users.",
        "Liệt kê những gì người dùng phải tự làm.",
    ),
    ("Upgrade Notes", "Lưu ý khi nâng cấp"),
    ("Steps required to upgrade.", "Các bước nâng cấp."),
    ("Attendees", "Người tham dự"),
    ("Type @ to mention teammates.", "Gõ @ để nhắc đồng đội."),
    ("Agenda", "Chương trình"),
    ("Topic", "Chủ đề"),
    ("Discussion Notes", "Nội dung trao đổi"),
    ("Owner – task", "Người phụ trách – việc"),
    (
        "Blameless postmortem – focus on systems, not people.",
        "Không đổ lỗi: tập trung vào hệ thống, không vào cá nhân.",
    ),
    ("Incident Summary", "Tóm tắt sự cố"),
    ("What happened?", "Chuyện gì đã xảy ra?"),
    ("Impact & Timeline", "Ảnh hưởng và dòng thời gian"),
    ("HH:MM – Detected", "HH:MM – Phát hiện"),
    ("HH:MM – Mitigated", "HH:MM – Giảm thiểu"),
    ("HH:MM – Resolved", "HH:MM – Khắc phục xong"),
    ("Root Cause (5 Whys)", "Nguyên nhân gốc (5 lần hỏi tại sao)"),
    ("Why?", "Tại sao?"),
    ("Remediation Tasks", "Việc khắc phục"),
    ("Remediation task", "Việc khắc phục"),
];

pub fn localize(mut template: PageTemplate, locale: &str) -> PageTemplate {
    if locale != "vi" || !template.is_system || template.organization_id.is_some() {
        return template;
    }
    if let Some((_, name, description)) = TEMPLATES.iter().find(|(slug, ..)| *slug == template.slug) {
        template.name = (*name).to_owned();
        template.description = Some((*description).to_owned());
        translate(&mut template.content_json);
    }
    template
}

fn translate(node: &mut Value) {
    match node {
        Value::Object(fields) => {
            if let Some(Value::String(text)) = fields.get_mut("text")
                && let Some((_, vi)) = PHRASES.iter().find(|(en, _)| en == text)
            {
                *text = (*vi).to_owned();
            }
            fields.values_mut().for_each(translate);
        }
        Value::Array(items) => items.iter_mut().for_each(translate),
        _ => {}
    }
}
