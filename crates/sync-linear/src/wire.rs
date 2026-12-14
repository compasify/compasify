//! Only the selection set in inventory.graphql. Nullable fields must be
//! present, even when null: missing members are not evidence of absence.
use integration_sync::Timestamp;
use serde::{Deserialize, Deserializer};
use uuid::Uuid;

use crate::{Failure, Result};

#[derive(Clone, Copy, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(try_from = "String")]
pub(crate) struct Id(Uuid);

impl TryFrom<String> for Id {
    type Error = &'static str;

    fn try_from(value: String) -> std::result::Result<Self, Self::Error> {
        let id = Uuid::parse_str(&value).map_err(|_| "invalid id")?;
        if id.is_nil() || id.to_string() != value {
            return Err("non-canonical id");
        }
        Ok(Self(id))
    }
}

impl std::fmt::Display for Id {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}

fn required<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> std::result::Result<Option<T>, D::Error> {
    Option::deserialize(d)
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Ref {
    pub id: Id,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Connection<T> {
    pub nodes: Vec<T>,
    page_info: PageInfo,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct PageInfo {
    has_next_page: bool,
    #[serde(deserialize_with = "required")]
    end_cursor: Option<String>,
}

impl<T> Connection<T> {
    pub fn take(&mut self) -> Self {
        std::mem::replace(
            self,
            Self {
                nodes: vec![],
                page_info: PageInfo {
                    has_next_page: false,
                    end_cursor: None,
                },
            },
        )
    }

    pub fn cursor(&self, limit: usize) -> Result<Option<&str>> {
        if self.nodes.len() > limit {
            return Err(Failure::Limit);
        }
        match self.page_info.end_cursor.as_deref() {
            None if self.nodes.is_empty() && !self.page_info.has_next_page => Ok(None),
            Some(cursor)
                if !self.nodes.is_empty()
                    && (1..=1024).contains(&cursor.len())
                    && cursor.bytes().all(|b| b.is_ascii_graphic()) =>
            {
                Ok(Some(cursor))
            }
            _ => Err(Failure::Inconsistent),
        }
    }

    pub fn more(&self) -> bool {
        self.page_info.has_next_page
    }

    /// The small pilot bounds nested connections; it never consumes a prefix.
    pub fn all(&self, limit: usize) -> Result<&[T]> {
        self.cursor(limit)?;
        if self.more() {
            return Err(Failure::Limit);
        }
        Ok(&self.nodes)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Data {
    pub viewer: Viewer,
    pub team: Team,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Viewer {
    pub id: Id,
    pub active: bool,
    pub guest: bool,
    pub organization: Ref,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Team {
    pub id: Id,
    pub key: String,
    pub name: String,
    pub updated_at: Timestamp,
    #[serde(deserialize_with = "required")]
    pub archived_at: Option<Timestamp>,
    #[serde(deserialize_with = "required")]
    pub retired_at: Option<Timestamp>,
    pub visibility: String,
    pub organization: Ref,
    #[serde(deserialize_with = "required")]
    pub parent: Option<Ref>,
    pub viewer_membership: Membership,
    pub issue_count: usize,
    pub members: Connection<Member>,
    pub states: Connection<State>,
    pub labels: Connection<Label>,
    pub projects: Connection<Project>,
    pub issues: Connection<Issue>,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Membership {
    pub user: Ref,
    #[serde(deserialize_with = "required")]
    pub archived_at: Option<Timestamp>,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Member {
    pub id: Id,
    pub name: String,
    pub active: bool,
    pub updated_at: Timestamp,
    #[serde(deserialize_with = "required")]
    pub archived_at: Option<Timestamp>,
    pub organization: Ref,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct State {
    pub id: Id,
    pub name: String,
    pub category: String,
    pub updated_at: Timestamp,
    #[serde(deserialize_with = "required")]
    pub archived_at: Option<Timestamp>,
    pub team: Ref,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Label {
    pub id: Id,
    pub name: String,
    pub updated_at: Timestamp,
    #[serde(deserialize_with = "required")]
    pub archived_at: Option<Timestamp>,
    #[serde(deserialize_with = "required")]
    pub team: Option<Ref>,
    #[serde(deserialize_with = "required")]
    pub parent: Option<Ref>,
    pub is_group: bool,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Project {
    pub id: Id,
    pub name: String,
    pub updated_at: Timestamp,
    #[serde(deserialize_with = "required")]
    pub archived_at: Option<Timestamp>,
    #[serde(deserialize_with = "required")]
    pub trashed: Option<bool>,
    pub teams: Connection<ProjectTeam>,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ProjectTeam {
    pub id: Id,
    pub visibility: String,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Issue {
    pub id: Id,
    pub identifier: String,
    pub title: String,
    #[serde(deserialize_with = "required")]
    pub description: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    #[serde(deserialize_with = "required")]
    pub archived_at: Option<Timestamp>,
    #[serde(deserialize_with = "required")]
    pub trashed: Option<bool>,
    pub team: Ref,
    pub state: Ref,
    #[serde(deserialize_with = "required")]
    pub project: Option<Ref>,
    #[serde(deserialize_with = "required")]
    pub parent: Option<Ref>,
    pub shared_access: SharedAccess,
    pub creator: Ref,
    #[serde(deserialize_with = "required")]
    pub assignee: Option<Ref>,
    pub children: Connection<Ref>,
    pub label_ids: Vec<Id>,
    pub labels: Connection<Label>,
    pub comments: Connection<Comment>,
    pub attachments: Connection<Attachment>,
    pub relations: Connection<Relation>,
    pub inverse_relations: Connection<Relation>,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SharedAccess {
    pub viewer_has_only_shared_access: bool,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Comment {
    pub id: Id,
    pub body: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    #[serde(deserialize_with = "required")]
    pub archived_at: Option<Timestamp>,
    pub issue_id: Id,
    #[serde(deserialize_with = "required")]
    pub parent_id: Option<Id>,
    pub user: Ref,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Attachment {
    pub id: Id,
    pub title: String,
    #[serde(deserialize_with = "required")]
    pub source_type: Option<String>,
    pub updated_at: Timestamp,
    #[serde(deserialize_with = "required")]
    pub archived_at: Option<Timestamp>,
    pub issue: Ref,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Relation {
    pub id: Id,
    pub category: String,
    pub updated_at: Timestamp,
    #[serde(deserialize_with = "required")]
    pub archived_at: Option<Timestamp>,
    pub issue: Ref,
    pub related_issue: Ref,
}
