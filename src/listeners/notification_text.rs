/// One notification in every language the app speaks; each recipient gets the one for their locale.
#[derive(Clone, Debug)]
pub struct NotificationText {
    en: (String, String),
    vi: (String, String),
}

impl NotificationText {
    pub fn in_locale(&self, locale: &str) -> (&str, &str) {
        let (title, body) = if locale.starts_with("vi") { &self.vi } else { &self.en };
        (title, body)
    }

    /// Text people wrote themselves, which is never translated.
    pub fn verbatim(title: String, body: String) -> Self {
        Self {
            en: (title.clone(), body.clone()),
            vi: (title, body),
        }
    }

    fn with_body(en_title: String, vi_title: String, body: &str) -> Self {
        Self {
            en: (en_title, body.to_owned()),
            vi: (vi_title, body.to_owned()),
        }
    }

    pub fn created(key: &str, summary: &str) -> Self {
        Self::with_body(format!("{key} created"), format!("{key} vừa được tạo"), summary)
    }

    pub fn commented(key: &str, excerpt: &str) -> Self {
        Self::with_body(
            format!("New comment on {key}"),
            format!("Bình luận mới ở {key}"),
            excerpt,
        )
    }

    pub fn mentioned(key: &str, summary: &str) -> Self {
        Self::with_body(
            format!("Mentioned in {key}"),
            format!("Bạn được nhắc đến ở {key}"),
            summary,
        )
    }

    pub fn mentioned_in_comment(key: &str, excerpt: &str) -> Self {
        Self::with_body(
            format!("Mentioned in {key} comment"),
            format!("Bạn được nhắc đến trong bình luận ở {key}"),
            excerpt,
        )
    }

    pub fn mentioned_in_edit(key: &str, is_comment: bool) -> Self {
        if is_comment {
            Self {
                en: (
                    format!("Mentioned in {key} comment"),
                    format!("You were mentioned in a comment on {key}."),
                ),
                vi: (
                    format!("Bạn được nhắc đến trong bình luận ở {key}"),
                    format!("Có người nhắc đến bạn trong một bình luận ở {key}."),
                ),
            }
        } else {
            Self {
                en: (
                    format!("Mentioned in {key}"),
                    format!("You were mentioned in {key} description."),
                ),
                vi: (
                    format!("Bạn được nhắc đến ở {key}"),
                    format!("Có người nhắc đến bạn trong mô tả của {key}."),
                ),
            }
        }
    }

    pub fn moved(key: &str) -> Self {
        Self {
            en: (format!("{key} moved"), format!("Issue {key} was moved.")),
            vi: (
                format!("{key} đã được chuyển"),
                format!("Công việc {key} đã được chuyển sang nơi khác."),
            ),
        }
    }

    pub fn work_logged(key: &str) -> Self {
        Self {
            en: (format!("Work logged on {key}"), format!("Work was logged on {key}.")),
            vi: (
                format!("Đã ghi giờ công ở {key}"),
                format!("Có giờ công mới được ghi ở {key}."),
            ),
        }
    }

    pub fn updated(key: &str, fields: &[String]) -> Self {
        let (en, vi) = field_names(fields);
        Self {
            en: (format!("{key} updated ({en})"), format!("Updated {en} on {key}.")),
            vi: (
                format!("{key} đã cập nhật ({vi})"),
                format!("Đã cập nhật {vi} ở {key}."),
            ),
        }
    }
}

/// Names changed fields the way the screens do. Fields without a name of their own are "other details".
fn field_names(fields: &[String]) -> (String, String) {
    let mut names: Vec<(&str, &str)> = Vec::new();
    let mut has_other = false;
    for field in fields {
        let name = match field.trim_end_matches("_id") {
            "title" | "summary" => ("summary", "tiêu đề"),
            "description" => ("description", "mô tả"),
            "status" => ("status", "trạng thái"),
            "resolution" => ("resolution", "kết quả xử lý"),
            "assignee" => ("assignee", "người thực hiện"),
            "team" => ("team", "nhóm"),
            "priority" => ("priority", "độ ưu tiên"),
            "issue_type" | "task_type" => ("type", "loại công việc"),
            "sprint" => ("sprint", "sprint"),
            "labels" => ("labels", "nhãn"),
            "story_points" => ("story points", "điểm story"),
            "start_date" => ("start date", "ngày bắt đầu"),
            "due_date" => ("due date", "hạn hoàn thành"),
            "original_estimate_minutes" | "remaining_estimate_minutes" => ("estimate", "ước lượng"),
            "time_spent_minutes" => ("time spent", "giờ công"),
            "manual_percent_complete" => ("progress", "tiến độ"),
            "is_on_hold" | "on_hold_reason" => ("on hold", "tạm dừng"),
            "security_level" => ("security level", "mức bảo mật"),
            "hierarchy" | "parent" | "epic" => ("parent", "công việc cha"),
            "links" => ("links", "liên kết"),
            "attachments" => ("attachments", "tệp đính kèm"),
            "comment" => ("comment", "bình luận"),
            "comment_reaction" => ("comment reaction", "cảm xúc bình luận"),
            "dev_links" => ("development links", "nhánh và merge request"),
            _ => {
                has_other = true;
                continue;
            }
        };
        if !names.contains(&name) {
            names.push(name);
        }
    }
    if has_other || names.is_empty() {
        names.push(("other details", "thông tin khác"));
    }
    let (en, vi): (Vec<&str>, Vec<&str>) = names.into_iter().unzip();
    (en.join(", "), vi.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(names: &[&str]) -> Vec<String> {
        names.iter().map(|&n| n.to_owned()).collect()
    }

    #[test]
    fn each_locale_reads_field_names_instead_of_column_names() {
        let text = NotificationText::updated("KAN-1", &fields(&["status_id", "resolution_id"]));
        assert_eq!(text.in_locale("en").0, "KAN-1 updated (status, resolution)");
        assert_eq!(text.in_locale("vi").0, "KAN-1 đã cập nhật (trạng thái, kết quả xử lý)");
    }

    #[test]
    fn unknown_and_repeated_fields_are_named_once() {
        let names = field_names(&fields(&[
            "title",
            "summary",
            "leveling_delay_minutes",
            "scheduling_mode",
        ]));
        assert_eq!(names.0, "summary, other details");
        assert_eq!(field_names(&[]).0, "other details");
    }
}
