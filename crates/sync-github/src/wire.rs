//! Strictly typed selections for the three static queries. Duplicate or
//! missing required fields, unknown visibility signals and null nodes fail.
use integration_sync::Timestamp;
use serde::Deserialize;

use crate::{Failure, Result};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Response<T> {
    pub data: Option<Data<T>>,
    #[serde(default)]
    pub errors: Vec<Problem>,
}

#[derive(Deserialize)]
pub struct Problem {
    #[serde(rename = "type")]
    pub kind: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Data<T> {
    pub viewer: Id,
    pub node: Option<T>,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Id {
    pub id: String,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(tag = "__typename", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum Proof {
    Repository {
        id: String,
        visibility: String,
        is_private: bool,
        is_disabled: bool,
        is_locked: bool,
        has_issues_enabled: bool,
        viewer_permission: Option<String>,
    },
    ProjectV2 {
        id: String,
        public: bool,
    },
}

impl Proof {
    pub fn validate(&self, expected: &str, repository: bool) -> Result<()> {
        match self {
            Self::Repository {
                id,
                visibility,
                is_private: false,
                is_disabled: false,
                is_locked: false,
                has_issues_enabled: true,
                viewer_permission: Some(permission),
            } if repository
                && id == expected
                && visibility == "PUBLIC"
                && matches!(permission.as_str(), "READ" | "TRIAGE" | "WRITE" | "MAINTAIN" | "ADMIN") =>
            {
                Ok(())
            }
            Self::ProjectV2 { id, public: true } if !repository && id == expected => Ok(()),
            _ => Err(Failure::Denied),
        }
    }
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PageInfo {
    pub has_next_page: bool,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub end_cursor: Option<String>,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Connection<T> {
    pub total_count: usize,
    pub page_info: PageInfo,
    pub nodes: Vec<T>,
}

impl<T> Connection<T> {
    pub fn check_cursor(&self) -> Result<()> {
        match self.page_info.end_cursor.as_deref() {
            None if self.nodes.is_empty() => Ok(()),
            Some(s)
                if !self.nodes.is_empty()
                    && (1..=1024).contains(&s.len())
                    && s.bytes().all(|b| b.is_ascii_graphic()) =>
            {
                Ok(())
            }
            _ => Err(Failure::Inconsistent),
        }
    }

    /// Nested selections deliberately have a hard cap instead of accepting
    /// GitHub's first page as a complete set of labels, fields or comments.
    pub fn embedded(&self) -> Result<&[T]> {
        self.check_cursor()?;
        if self.total_count > 100 || self.nodes.len() > 100 {
            return Err(Failure::Limit);
        }
        if self.page_info.has_next_page || self.nodes.len() != self.total_count {
            return Err(Failure::Inconsistent);
        }
        Ok(&self.nodes)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Repository {
    pub id: String,
    pub name_with_owner: String,
    pub visibility: String,
    pub is_private: bool,
    pub updated_at: Timestamp,
    pub labels: Connection<Label>,
    pub issues: Connection<Issue>,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Label {
    pub id: String,
    pub repository: Id,
    pub name: String,
    pub color: String,
    pub updated_at: Timestamp,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Issue {
    pub id: String,
    pub repository: Id,
    pub number: i32,
    pub title: String,
    pub body: String,
    pub state: String,
    pub updated_at: Timestamp,
    pub labels: Connection<Id>,
    pub comments: Connection<Comment>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Comment {
    pub id: String,
    pub issue: Id,
    pub repository: Id,
    pub is_minimized: bool,
    pub body: String,
    pub updated_at: Timestamp,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Project {
    pub id: String,
    pub public: bool,
    pub title: String,
    pub closed: bool,
    pub updated_at: Timestamp,
    pub fields: Connection<Definition>,
    pub items: Connection<Item>,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Definition {
    pub id: String,
    pub name: String,
    pub data_type: String,
    pub options: Option<Vec<Choice>>,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub id: String,
    pub name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Item {
    pub id: String,
    pub project: Id,
    #[serde(rename = "type")]
    pub kind: String,
    pub is_archived: bool,
    pub updated_at: Timestamp,
    pub content: Option<Content>,
    pub field_values: Connection<ItemValue>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Content {
    #[serde(rename = "__typename")]
    pub kind: String,
    pub id: Option<String>,
    pub repository: Option<Id>,
}

#[derive(Deserialize)]
#[serde(tag = "__typename", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ItemValue {
    #[serde(rename = "ProjectV2ItemFieldSingleSelectValue")]
    Choice { field: Id, option_id: String },
    #[serde(rename = "ProjectV2ItemFieldTextValue")]
    Text { field: Id, text: String },
    #[serde(rename = "ProjectV2ItemFieldDateValue")]
    Date { field: Id, date: String },
    #[serde(rename = "ProjectV2ItemFieldNumberValue")]
    Number { field: Id, number: serde_json::Number },
    #[serde(rename = "ProjectV2ItemFieldRepositoryValue")]
    Repository { field: Id, repository: Id },
    #[serde(rename = "ProjectV2ItemFieldLabelValue")]
    Labels { field: Id, labels: Connection<Id> },
}
