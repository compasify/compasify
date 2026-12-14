//! Fixed, read-only monday.com projection: classic main board and one native status column.
use integration_sync::{Field, Key, Page, Timestamp};
use serde::Deserialize;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

use crate::columns::{Graph, decimal, identifier, name, required, text, token};
use crate::{Adapter, Failure, Reader, Result, Site};

pub const KINDS: &[&str] = &["source_project", "group", "status_column", "issue"];
const VERSION: &str = "2026-10";
const BOARD: &str = include_str!("board.graphql");

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub account_id: String,
    pub viewer_id: String,
    pub board_id: String,
    pub status_column_id: String,
    pub token: String,
}

pub struct Client(Settings);
impl Client {
    pub fn new(settings: Settings) -> Result<Self> {
        if !decimal(&settings.account_id)
            || !decimal(&settings.viewer_id)
            || !decimal(&settings.board_id)
            || !identifier(&settings.status_column_id)
            || !token(&settings.token)
        {
            return Err(Failure::Configuration);
        }
        Ok(Self(settings))
    }

    pub fn instance(&self) -> String {
        format!("monday:{}", self.0.account_id)
    }
    pub fn scope(&self) -> String {
        let s = &self.0;
        format!(
            "viewer={};board={};column={};classic;active;{VERSION}",
            s.viewer_id, s.board_id, s.status_column_id
        )
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Data {
    version: Version,
    me: Viewer,
    boards: Vec<Board>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Version {
    value: String,
}
#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
struct Id {
    id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Viewer {
    id: String,
    enabled: bool,
    is_guest: bool,
    account: Id,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
struct Board {
    id: String,
    name: String,
    board_kind: String,
    state: String,
    hierarchy_type: String,
    access_level: String,
    items_count: usize,
    subscribers: Vec<Id>,
    groups: Vec<Group>,
    columns: Vec<Column>,
    #[serde(deserialize_with = "required")]
    items_page: Option<Items>,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
struct Group {
    id: String,
    title: String,
    archived: bool,
    deleted: bool,
}
#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
struct Column {
    id: String,
    title: String,
    r#type: String,
    archived: bool,
    settings: Definition,
}

// 'settings' is JSON and may include cosmetic options outside our projection.
#[derive(Deserialize, Eq, PartialEq)]
struct Definition {
    r#type: String,
    labels: Vec<Label>,
}
#[derive(Deserialize, Eq, PartialEq)]
struct Label {
    id: u32,
    label: String,
    index: u32,
    #[serde(default)]
    is_done: bool,
    #[serde(default)]
    is_deactivated: bool,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
struct Items {
    #[serde(deserialize_with = "required")]
    cursor: Option<String>,
    items: Vec<Item>,
}
#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
struct Item {
    id: String,
    name: String,
    updated_at: Timestamp,
    state: String,
    board: Id,
    group: Id,
    column_values: Vec<Status>,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
struct Status {
    #[serde(rename = "__typename")]
    kind: String,
    id: String,
    index: u32,
    label: String,
    is_done: bool,
}

impl Board {
    fn validate(&self, s: &Settings) -> Result<&Column> {
        if self.id != s.board_id
            || self.state != "active"
            || !matches!(self.access_level.as_str(), "view" | "edit")
            || self.board_kind != "public"
            || self.subscribers.iter().filter(|u| u.id == s.viewer_id).count() != 1
        {
            return Err(Failure::Permission);
        }
        let [column] = self.columns.as_slice() else {
            return Err(Failure::Inconsistent);
        };
        if self.hierarchy_type != "classic"
            || column.id != s.status_column_id
            || column.archived
            || column.r#type != "status"
            || column.settings.r#type != "status"
        {
            return Err(Failure::Unsupported);
        }
        if self.items_count > 9_998 || column.settings.labels.len() > 100 || self.groups.len() > 1000 {
            return Err(Failure::Limit);
        }
        Ok(column)
    }

    fn metadata(&self, s: &Settings, column: &Column, graph: &mut Graph) -> Result<()> {
        let board = Key::global("source_project", &self.id);
        graph.add(
            &board,
            None,
            [
                ("name", name(&self.name)?),
                ("account", Field::Text(s.account_id.clone())),
                ("read_principal_id", Field::Text(s.viewer_id.clone())),
                ("status_column", Field::Text(column.id.clone())),
            ],
        )?;
        for group in &self.groups {
            if group.archived || group.deleted || !identifier(&group.id) {
                return Err(Failure::Invalid);
            }
            let key = board.child("group", &group.id);
            graph.add(&key, None, [("name", name(&group.title)?)])?;
            graph.link(&key, "board", &board)?;
        }

        let mut labels = BTreeMap::new();
        let mut positions = BTreeSet::new();
        for label in &column.settings.labels {
            let fields = BTreeMap::from([
                ("label".to_owned(), text(&label.label)?),
                ("done".to_owned(), Field::Bool(label.is_done)),
                ("deactivated".to_owned(), Field::Bool(label.is_deactivated)),
            ]);
            if !positions.insert(label.index) || labels.insert(label.id.to_string(), Field::Object(fields)).is_some() {
                return Err(Failure::Inconsistent);
            }
        }
        if labels.is_empty() {
            return Err(Failure::Invalid);
        }
        let key = board.child("status_column", &column.id);
        graph.add(
            &key,
            None,
            [("name", name(&column.title)?), ("labels", Field::Object(labels))],
        )?;
        graph.link(&key, "board", &board)
    }

    fn item(&self, item: Item, column: &Column, graph: &mut Graph) -> Result<()> {
        if item.state != "active" || item.board.id != self.id || !decimal(&item.id) || !identifier(&item.group.id) {
            return Err(Failure::Permission);
        }
        let [status] = item.column_values.as_slice() else {
            return Err(Failure::Inconsistent);
        };
        // StatusValue.index is a label ID, not the reorderable Label.index.
        let label = column
            .settings
            .labels
            .iter()
            .find(|v| v.id == status.index)
            .ok_or(Failure::Inconsistent)?;
        if status.id != column.id
            || status.kind != "StatusValue"
            || label.is_deactivated
            || status.label.trim().is_empty()
            || status.label != label.label
            || status.is_done != label.is_done
        {
            return Err(Failure::Inconsistent);
        }
        let key = Key::global("issue", &item.id);
        let board = Key::global("source_project", &self.id);
        graph.add(
            &key,
            Some(item.updated_at),
            [
                ("summary", name(&item.name)?),
                ("epic", Field::Bool(false)),
                ("status", Field::Text(format!("{}:{}:{}", self.id, column.id, label.id))),
                ("group", Field::Text(item.group.id.clone())),
            ],
        )?;
        graph.link(&key, "group", &board.child("group", &item.group.id))?;
        graph.link(&key, "status_column", &board.child("status_column", &column.id))
    }
}

#[async_trait::async_trait]
impl Adapter for Client {
    fn site(&self) -> Result<Site> {
        Site::new("https://api.monday.com")?
            .header("authorization", &self.0.token)?
            .header("api-version", VERSION)
    }

    async fn acquire(&self, reader: &mut Reader<'_>) -> Result<Page> {
        let s = &self.0;
        let mut graph = Graph::default();
        let mut baseline = None;
        let mut cursors = BTreeSet::new();
        let mut cursor: Option<String> = None;
        let mut seen = 0;
        loop {
            let page: Data = reader
                .graphql(
                    "/v2",
                    BOARD,
                    json!({"board":s.board_id,"column":s.status_column_id,"cursor":cursor}),
                )
                .await?;
            if page.version.value != VERSION {
                return Err(Failure::Unsupported);
            }
            if page.me.id != s.viewer_id
                || page.me.account.id != s.account_id
                || !page.me.enabled
                || page.me.is_guest
                || page.boards.len() != 1
            {
                return Err(Failure::Permission);
            }
            let mut board = page.boards.into_iter().next().ok_or(Failure::Permission)?;
            let batch = board.items_page.take().ok_or(Failure::Invalid)?;
            let column = board.validate(s)?;
            if let Some(previous) = &baseline {
                if previous != &board {
                    return Err(Failure::Inconsistent);
                }
            } else {
                board.metadata(s, column, &mut graph)?;
            }
            seen += batch.items.len();
            if batch.items.len() > 100
                || seen > board.items_count
                || (batch.items.is_empty() && (cursor.is_some() || batch.cursor.is_some()))
            {
                return Err(Failure::Inconsistent);
            }
            for item in batch.items {
                board.item(item, column, &mut graph)?;
            }
            let Some(next) = batch.cursor else {
                if seen != board.items_count {
                    return Err(Failure::Inconsistent);
                }
                return graph.finish(&s.token);
            };
            if seen >= board.items_count
                || !(1..=4096).contains(&next.len())
                || !next.bytes().all(|b| b.is_ascii_graphic())
                || !cursors.insert(next.clone())
            {
                return Err(Failure::Inconsistent);
            }
            cursor = Some(next);
            baseline = Some(board);
        }
    }
}

#[cfg(test)]
mod tests;
