//! ClickUp v2 may also return profile data, sharing URLs, attachments and
//! task descriptions. Only the following fields are retained.
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;

use super::fields::Custom;
use crate::columns::required;
use crate::{Failure, Reader, Result};

pub(super) async fn get<T: DeserializeOwned>(reader: &mut Reader<'_>, path: &str, query: &[(&str, &str)]) -> Result<T> {
    let data: Value = reader.get(path, query).await?;
    if [
        "err",
        "ECODE",
        "error",
        "errors",
        "warning",
        "warnings",
        "partial",
        "incomplete",
        "next_page",
        "cursor",
        "has_more",
    ]
    .iter()
    .any(|k| data.get(*k).is_some())
    {
        return Err(Failure::Invalid);
    }
    serde_json::from_value(data).map_err(|_| Failure::Invalid)
}

#[derive(Deserialize)]
pub(super) struct User {
    pub id: u64,
}
#[derive(Deserialize)]
pub(super) struct Member {
    pub user: User,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Teams {
    pub teams: Vec<Team>,
}
#[derive(Deserialize)]
pub(super) struct Team {
    pub id: String,
    pub name: String,
    pub members: Vec<Member>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Spaces {
    pub spaces: Vec<Space>,
}
#[derive(Deserialize)]
pub(super) struct Space {
    pub id: String,
    pub name: String,
    pub archived: bool,
    pub private: bool,
}

#[derive(Deserialize)]
pub(super) struct Id {
    pub id: String,
}

#[derive(Deserialize)]
pub(super) struct Location {
    pub id: String,
    pub access: bool,
}

#[derive(Deserialize)]
pub(super) struct ContainingFolder {
    pub id: String,
    pub hidden: bool,
    pub access: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Folders {
    pub folders: Vec<Folder>,
}
#[derive(Deserialize)]
pub(super) struct Folder {
    #[serde(default, alias = "is_private")]
    pub private: bool,
    pub id: String,
    pub name: String,
    pub space: Location,
    pub hidden: bool,
    #[serde(default)]
    pub archived: bool,
    pub parent_folder: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Lists {
    pub lists: Vec<Id>,
}
#[derive(Deserialize)]
pub(super) struct List {
    #[serde(default, alias = "is_private")]
    pub private: bool,
    pub id: String,
    pub name: String,
    pub archived: bool,
    pub space: Location,
    pub folder: ContainingFolder,
    pub task_count: usize,
    pub permission_level: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Tasks {
    pub tasks: Vec<Task>,
    pub last_page: bool,
}

#[derive(Deserialize)]
pub(super) struct Task {
    #[serde(default, alias = "is_private")]
    pub private: bool,
    pub id: String,
    pub name: String,
    pub date_updated: String,
    pub custom_item_id: u64,
    pub status: Status,
    pub team_id: String,
    pub space: Id,
    pub folder: ContainingFolder,
    pub list: Location,
    pub permission_level: String,
    pub archived: bool,
    #[serde(deserialize_with = "required")]
    pub parent: Option<String>,
    pub custom_fields: Vec<Custom>,
    pub locations: Vec<Value>,
}
#[derive(Deserialize)]
pub(super) struct Status {
    pub id: String,
    pub status: String,
}
