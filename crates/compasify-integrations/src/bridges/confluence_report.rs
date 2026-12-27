use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Long lists stop growing here; the counters next to them stay exact.
const MAX_LISTED: usize = 500;

/// What to do with a Confluence page that is already in the target Docs space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateMode {
    #[default]
    Skip,
    /// Refresh pages nobody has edited here since their last import.
    Unedited,
    /// Refresh every page; local edits stay available in the version history.
    Overwrite,
}

impl UpdateMode {
    pub fn parse(raw: Option<&str>) -> Option<Self> {
        match raw.map(str::trim).unwrap_or("") {
            "" | "skip" => Some(Self::Skip),
            "unedited" => Some(Self::Unedited),
            "overwrite" => Some(Self::Overwrite),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ImportOptions {
    pub limit: Option<usize>,
    pub auto_promote: bool,
    pub update_mode: UpdateMode,
    pub target_space_id: Option<u64>,
    pub target_parent_page_id: Option<u64>,
    /// Who asked for the pages to be added to Docs, when that is not the person who imported them.
    pub promoted_by: Option<u64>,
    pub vietnamese: bool,
    /// Every page has been read, so a resumed run goes straight to adding pages to Docs.
    pub is_fetched: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileIssue {
    pub page: String,
    pub file: String,
    pub reason: String,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PageIssue {
    pub page: String,
    pub reason: String,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ImportReport {
    pub files_imported: usize,
    pub files_not_imported: usize,
    pub files: Vec<FileIssue>,
    pub unsupported_macros: BTreeMap<String, usize>,
    pub restricted_pages: usize,
    pub page_issue_count: usize,
    pub pages: Vec<PageIssue>,
    pub unmatched_people: BTreeSet<String>,
    pub comments_imported: usize,
    pub pages_created: usize,
    pub pages_updated: usize,
    pub pages_already_imported: usize,
    pub pages_kept: usize,
    pub is_limit_reached: bool,
    pub notes: BTreeSet<String>,
}

impl ImportReport {
    pub fn from_value(value: &Value) -> Self {
        serde_json::from_value(value.clone()).unwrap_or_default()
    }

    pub fn file_issue(&mut self, page: &str, file: &str, reason: &str, detail: Option<String>) {
        self.files_not_imported += 1;
        if self.files.len() < MAX_LISTED {
            self.files.push(FileIssue {
                page: page.to_owned(),
                file: file.to_owned(),
                reason: reason.to_owned(),
                detail,
            });
        }
    }

    pub fn page_issue(&mut self, page: &str, reason: &str, detail: Option<String>) {
        self.page_issue_count += 1;
        if self.pages.len() < MAX_LISTED {
            self.pages.push(PageIssue {
                page: page.to_owned(),
                reason: reason.to_owned(),
                detail,
            });
        }
    }

    pub fn unmatched_person(&mut self, name: &str) {
        if self.unmatched_people.len() < MAX_LISTED {
            self.unmatched_people.insert(name.to_owned());
        }
    }

    pub fn count_macros(&mut self, macros: &BTreeMap<String, usize>) {
        for (name, count) in macros {
            *self.unsupported_macros.entry(name.clone()).or_insert(0) += count;
        }
    }

    /// Clears the results of adding pages to Docs so another run starts counting from zero.
    pub fn reset_promotion(&mut self) {
        self.pages_created = 0;
        self.pages_updated = 0;
        self.pages_already_imported = 0;
        self.pages_kept = 0;
        self.comments_imported = 0;
    }

    /// Page titles, file names and people may come from restricted pages, so only the person who
    /// ran the import sees them. Everyone else gets the totals.
    pub fn for_viewer(&self, is_importer: bool) -> Value {
        let mut visible = self.clone();
        if !is_importer {
            visible.files.clear();
            visible.pages.clear();
            visible.unmatched_people.clear();
        }
        let mut value = serde_json::to_value(&visible).unwrap_or_else(|_| json!({}));
        value["is_complete"] = json!(is_importer);
        value["unmatched_people_count"] = json!(self.unmatched_people.len());
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_viewers_get_totals_without_names() {
        let mut report = ImportReport::default();
        report.file_issue("Salaries", "2026.xlsx", "rejected", None);
        report.page_issue("Salaries", "access_partly_matched", None);
        report.unmatched_person("Lan");

        let own = report.for_viewer(true);
        assert_eq!(own["files"][0]["file"], "2026.xlsx");
        let other = report.for_viewer(false);
        assert_eq!(other["files_not_imported"], 1);
        assert_eq!(other["unmatched_people_count"], 1);
        assert!(!other.to_string().contains("Salaries"));
        assert!(!other.to_string().contains("Lan"));
    }
}
