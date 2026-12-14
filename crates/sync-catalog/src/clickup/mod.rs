//! One public Space and one home List, under one authorized Workspace.
mod fields;
mod wire;

use std::collections::{BTreeMap, BTreeSet};

use integration_sync::{Field, Key, Page, Timestamp};
use serde::Deserialize;

use crate::columns::{Graph, decimal, identifier, name, token};
use crate::{Adapter, Failure, Reader, Result, Site};
use fields::{Definitions, Fields};
use wire::{Folders, List, Lists, Member, Spaces, Task, Tasks, Teams, get};

pub const KINDS: &[&str] = &["workspace", "source_project", "folder", "list", "custom_field", "issue"];

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub workspace_id: String,
    pub viewer_id: String,
    pub space_id: String,
    pub list_id: String,
    pub token: String,
}

pub struct Client(Settings);
impl Client {
    pub fn new(settings: Settings) -> Result<Self> {
        if !decimal(&settings.workspace_id)
            || !decimal(&settings.viewer_id)
            || !decimal(&settings.space_id)
            || !decimal(&settings.list_id)
            || !settings.token.starts_with("pk_")
            || !token(&settings.token)
        {
            return Err(Failure::Configuration);
        }
        Ok(Self(settings))
    }
    pub fn instance(&self) -> String {
        format!("clickup:{}", self.0.workspace_id)
    }
    pub fn scope(&self) -> String {
        let s = &self.0;
        format!("viewer={};space={};list={};home;v2", s.viewer_id, s.space_id, s.list_id)
    }

    async fn hierarchy(&self, reader: &mut Reader<'_>, graph: &mut Graph) -> Result<List> {
        let s = &self.0;
        let viewer: Member = get(reader, "/api/v2/user", &[]).await?;
        if viewer.user.id.to_string() != s.viewer_id {
            return Err(Failure::Permission);
        }
        let authorized: Teams = get(reader, "/api/v2/team", &[]).await?;
        let mut teams = authorized.teams.into_iter().filter(|team| team.id == s.workspace_id);
        let team = teams.next().ok_or(Failure::Permission)?;
        if teams.next().is_some() || team.members.iter().filter(|m| m.user.id == viewer.user.id).count() != 1 {
            return Err(Failure::Permission);
        }
        let workspace = Key::global("workspace", &team.id);
        graph.add(
            &workspace,
            None,
            [
                ("name", name(&team.name)?),
                ("read_principal_id", Field::Text(s.viewer_id.clone())),
            ],
        )?;

        let available: Spaces = get(
            reader,
            &format!("/api/v2/team/{}/space", team.id),
            &[("archived", "false")],
        )
        .await?;
        let mut selected = available.spaces.into_iter().filter(|sp| sp.id == s.space_id);
        let space = selected.next().ok_or(Failure::Permission)?;
        if selected.next().is_some() || space.archived || space.private {
            return Err(Failure::Permission);
        }
        let project = Key::global("source_project", &space.id);
        graph.add(&project, None, [("name", name(&space.name)?)])?;
        graph.link(&project, "workspace", &workspace)?;

        let list: List = get(reader, &format!("/api/v2/list/{}", s.list_id), &[]).await?;
        if list.id != s.list_id
            || list.private
            || list.archived
            || !readable(&list.permission_level)
            || !list.space.access
            || list.space.id != space.id
            || !list.folder.access
            || !decimal(&list.folder.id)
        {
            return Err(Failure::Permission);
        }
        if list.task_count > 9_900 {
            return Err(Failure::Limit);
        }
        let parent = if list.folder.hidden {
            // Folderless lists still have a synthetic folder ID on task records.
            let lists: Lists = get(
                reader,
                &format!("/api/v2/space/{}/list", space.id),
                &[("archived", "false")],
            )
            .await?;
            if lists.lists.iter().filter(|l| l.id == list.id).count() != 1 {
                return Err(Failure::Permission);
            }
            project
        } else {
            let response: Folders = get(
                reader,
                &format!("/api/v2/space/{}/folder", space.id),
                &[("archived", "false")],
            )
            .await?;
            let mut folders = BTreeMap::new();
            for folder in response.folders {
                if folders.insert(folder.id.clone(), folder).is_some() {
                    return Err(Failure::Inconsistent);
                }
            }
            let mut id = list.folder.id.clone();
            let mut depth = 0;
            loop {
                depth += 1;
                if depth > 16 {
                    return Err(Failure::Limit);
                }
                let folder = folders.remove(&id).ok_or(Failure::Inconsistent)?;
                if !decimal(&folder.id)
                    || folder.private
                    || folder.archived
                    || folder.hidden
                    || !folder.space.access
                    || folder.space.id != space.id
                {
                    return Err(Failure::Permission);
                }
                let key = Key::global("folder", &id);
                let ancestor = folder
                    .parent_folder
                    .as_ref()
                    .map_or_else(|| project.clone(), |p| Key::global("folder", p));
                graph.add(
                    &key,
                    None,
                    [
                        ("name", name(&folder.name)?),
                        ("parent", Field::Text(ancestor.id.clone())),
                    ],
                )?;
                graph.link(&key, "parent", &ancestor)?;
                match folder.parent_folder {
                    Some(parent) => id = parent,
                    None => break,
                }
            }
            Key::global("folder", &list.folder.id)
        };
        let key = Key::global("list", &list.id);
        graph.add(
            &key,
            None,
            [
                ("name", name(&list.name)?),
                ("parent", Field::Text(parent.id.clone())),
                ("folderless", Field::Bool(list.folder.hidden)),
            ],
        )?;
        graph.link(&key, "parent", &parent)?;
        Ok(list)
    }
}

fn readable(level: &str) -> bool {
    matches!(level, "read" | "comment" | "edit" | "create" | "full")
}

fn validate_parents(parents: &BTreeMap<String, Option<String>>) -> Result<()> {
    // Resolve references only after every page; children may precede parents.
    let mut resolved: BTreeSet<&String> = BTreeSet::new();
    for key in parents.keys() {
        let mut id = Some(key);
        let mut path = BTreeSet::new();
        while let Some(current) = id {
            if resolved.contains(current) {
                break;
            }
            if !path.insert(current) {
                return Err(Failure::Inconsistent);
            }
            id = parents.get(current).ok_or(Failure::Inconsistent)?.as_ref();
        }
        resolved.extend(path);
    }
    Ok(())
}

impl Task {
    fn import(&self, s: &Settings, list: &List, definitions: &Definitions, graph: &mut Graph) -> Result<()> {
        if self.team_id != s.workspace_id
            || self.space.id != s.space_id
            || self.list.id != s.list_id
            || !self.list.access
            || self.folder.id != list.folder.id
            || !self.folder.access
            || self.folder.hidden != list.folder.hidden
            || self.private
            || self.archived
            || !readable(&self.permission_level)
        {
            return Err(Failure::Permission);
        }
        if !identifier(&self.id)
            || !identifier(&self.status.id)
            || self.custom_item_id != 0
            || !self.locations.is_empty()
        {
            return Err(Failure::Unsupported);
        }
        let ms = self.date_updated.parse::<i64>().map_err(|_| Failure::Invalid)?;
        if ms <= 0 || ms.to_string() != self.date_updated {
            return Err(Failure::Invalid);
        }
        let at = Timestamp::from_millisecond(ms).map_err(|_| Failure::Invalid)?;
        let key = Key::global("issue", &self.id);
        let custom = definitions.values(graph, &key, &self.custom_fields)?;
        let parent = match &self.parent {
            Some(id) => {
                if !identifier(id) {
                    return Err(Failure::Invalid);
                }
                graph.link(&key, "parent", &Key::global("issue", id))?;
                Field::Text(id.clone())
            }
            None => Field::Null,
        };
        graph.add(
            &key,
            Some(at),
            [
                ("summary", name(&self.name)?),
                ("epic", Field::Bool(false)),
                ("status", Field::Text(self.status.id.clone())),
                ("status_name", name(&self.status.status)?),
                ("list", Field::Text(self.list.id.clone())),
                ("parent", parent),
                ("custom_fields", custom),
            ],
        )?;
        graph.link(&key, "list", &Key::global("list", &self.list.id))
    }
}

#[async_trait::async_trait]
impl Adapter for Client {
    fn site(&self) -> Result<Site> {
        Site::new("https://api.clickup.com")?.header("authorization", &self.0.token)
    }

    async fn acquire(&self, reader: &mut Reader<'_>) -> Result<Page> {
        let mut graph = Graph::default();
        let list = self.hierarchy(reader, &mut graph).await?;
        let fields: Fields = get(reader, &format!("/api/v2/list/{}/field", list.id), &[]).await?;
        let definitions = fields.register(&mut graph, &Key::global("list", &list.id))?;
        let path = format!("/api/v2/list/{}/task", list.id);
        let mut parents = BTreeMap::new();
        let mut statuses = BTreeMap::new();
        for page in 0..250 {
            let index = page.to_string();
            let batch: Tasks = get(
                reader,
                &path,
                &[
                    ("archived", "false"),
                    ("page", &index),
                    ("order_by", "id"),
                    ("include_closed", "true"),
                    ("subtasks", "true"),
                    ("include_timl", "false"),
                ],
            )
            .await?;
            if batch.tasks.len() > 100 || (batch.tasks.is_empty() && (page != 0 || !batch.last_page)) {
                return Err(Failure::Inconsistent);
            }
            for task in batch.tasks {
                if parents.insert(task.id.clone(), task.parent.clone()).is_some()
                    || statuses
                        .insert(task.status.id.clone(), task.status.status.clone())
                        .is_some_and(|old| old != task.status.status)
                {
                    return Err(Failure::Inconsistent);
                }
                task.import(&self.0, &list, &definitions, &mut graph)?;
            }
            if batch.last_page {
                if parents.len() != list.task_count {
                    return Err(Failure::Inconsistent);
                }
                validate_parents(&parents)?;
                return graph.finish(&self.0.token);
            }
            if parents.len() >= list.task_count {
                return Err(Failure::Inconsistent);
            }
        }
        Err(Failure::Limit)
    }
}

#[cfg(test)]
mod tests;
