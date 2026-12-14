use std::collections::{BTreeMap, BTreeSet};

use integration_sync::{Edge, Field, Key, Node, Page, Timestamp, Visibility};

use crate::wire::{Id, Issue, Label, Ref, Relation, Team};
use crate::{Client, Failure, Result};

#[derive(Default)]
pub(crate) struct Inventory {
    nodes: BTreeMap<Key, Node>,
    edges: BTreeSet<(Key, &'static str, Key)>,
    projects: BTreeSet<(Id, Id)>,
    project_teams: BTreeSet<(Id, Id)>,
    parents: BTreeSet<(Id, Id)>,
    children: BTreeSet<(Id, Id)>,
    outgoing: BTreeSet<Id>,
    incoming: BTreeSet<Id>,
}

fn text(s: &str) -> Result<Field> {
    if s.len() > 64 * 1024 || s.contains('\0') {
        return Err(Failure::Invalid);
    }
    // Do not transport embeds, authenticated asset URLs or personal keys as plain text.
    let lower = s.to_ascii_lowercase();
    if ["://", "uploads.linear.app", "lin_api_", "lin_oauth_", "data:", "](//"]
        .iter()
        .any(|&pattern| lower.contains(pattern))
    {
        return Err(Failure::Unsupported);
    }
    Ok(Field::Text(s.to_owned()))
}

fn name(s: &str) -> Result<Field> {
    if s.trim().is_empty() || s.len() > 1024 {
        return Err(Failure::Invalid);
    }
    text(s)
}

fn id(value: Id) -> Field {
    Field::Text(value.to_string())
}

fn reference(value: &Option<Ref>) -> Field {
    value.as_ref().map_or(Field::Null, |r| id(r.id))
}

fn unique(ids: impl IntoIterator<Item = Id>) -> Result<BTreeSet<Id>> {
    let mut set = BTreeSet::new();
    for id in ids {
        if !set.insert(id) {
            return Err(Failure::Inconsistent);
        }
    }
    Ok(set)
}

impl Inventory {
    fn node<const N: usize>(
        &mut self,
        key: Key,
        updated: Timestamp,
        archived: Option<Timestamp>,
        values: [(&str, Field); N],
    ) -> Result<()> {
        if !integration_sync::exact_microseconds(updated) {
            return Err(Failure::Invalid);
        }
        let mut fields = BTreeMap::from(values.map(|(k, v)| (k.to_owned(), v)));
        fields.insert("archived_at".into(), archived.map_or(Field::Null, Field::Time));
        let node = Node {
            key: key.clone(),
            version: updated.to_string(),
            updated_at: Some(updated),
            fields,
            visibility: Visibility::Public,
        };
        if let Some(prior) = self.nodes.get(&key) {
            if !matches!(key.kind.as_str(), "source_project" | "label" | "user" | "link") || prior != &node {
                return Err(Failure::Inconsistent);
            }
            return Ok(());
        }
        if self.nodes.len() >= 50_000 {
            return Err(Failure::Limit);
        }
        self.nodes.insert(key, node);
        Ok(())
    }

    fn edge(&mut self, from: &Key, relation: &'static str, kind: &str, target: Id) {
        self.edges.insert((from.clone(), relation, Key::global(kind, target)));
    }

    pub fn team(&mut self, client: &Client, team: &Team, issues: &[Issue]) -> Result<()> {
        let key = Key::global("team", team.id);
        self.node(
            key.clone(),
            team.updated_at,
            team.archived_at,
            [
                ("name", name(&team.name)?),
                ("key", name(&team.key)?),
                ("workspace", id(client.workspace)),
                ("read_principal_id", id(client.viewer)),
                ("parent", reference(&team.parent)),
            ],
        )?;
        if let Some(parent) = &team.parent {
            self.edge(&key, "parent", "team", parent.id);
        }
        let members = team.members.all(100)?;
        let users = unique(members.iter().map(|u| u.id))?;
        if !members
            .iter()
            .any(|u| u.id == client.viewer && u.active && u.archived_at.is_none())
        {
            return Err(Failure::Denied);
        }
        for user in members {
            if user.organization.id != client.workspace {
                return Err(Failure::Denied);
            }
            self.node(
                Key::global("user", user.id),
                user.updated_at,
                user.archived_at,
                [("name", name(&user.name)?), ("active", Field::Bool(user.active))],
            )?;
            self.edge(&key, "member", "user", user.id);
        }
        let states = team.states.all(100)?;
        let statuses = unique(states.iter().map(|s| s.id))?;
        for state in states {
            if state.team.id != team.id {
                return Err(Failure::Denied);
            }
            let state_key = Key::global("state", state.id);
            self.edge(&state_key, "team", "team", team.id);
            self.node(
                state_key,
                state.updated_at,
                state.archived_at,
                [
                    ("name", name(&state.name)?),
                    ("category", name(&state.category)?),
                    ("team", id(team.id)),
                ],
            )?;
        }
        let labels = team.labels.all(100)?;
        let definitions = unique(labels.iter().map(|l| l.id))?;
        for label in labels {
            self.label(team.id, label)?;
        }
        for project in team.projects.all(50)? {
            let key = Key::global("source_project", project.id);
            let teams = project.teams.all(8)?;
            let ids = unique(teams.iter().map(|t| t.id))?;
            if project.trashed == Some(true)
                || !ids.contains(&team.id)
                || !ids.is_subset(&client.teams)
                || teams.iter().any(|t| t.visibility != "public")
            {
                return Err(Failure::Denied);
            }
            if !self.projects.insert((team.id, project.id)) {
                return Err(Failure::Inconsistent);
            }
            for &id in &ids {
                self.project_teams.insert((id, project.id));
                self.edge(&key, "team", "team", id);
            }
            self.node(
                key,
                project.updated_at,
                project.archived_at,
                [
                    ("name", name(&project.name)?),
                    ("teams", Field::Set(ids.into_iter().map(id).collect())),
                ],
            )?;
        }
        for issue in issues {
            if issue.team.id != team.id
                || issue.trashed == Some(true)
                || issue.shared_access.viewer_has_only_shared_access
                || !statuses.contains(&issue.state.id)
                || issue
                    .project
                    .as_ref()
                    .is_some_and(|p| !self.projects.contains(&(team.id, p.id)))
                || !users.contains(&issue.creator.id)
                || issue.assignee.as_ref().is_some_and(|u| !users.contains(&u.id))
            {
                return Err(Failure::Denied);
            }
            self.issue(issue, &definitions, &users)?;
        }
        Ok(())
    }

    fn label(&mut self, team: Id, label: &Label) -> Result<()> {
        let key = Key::global("label", label.id);
        if let Some(owner) = &label.team {
            if owner.id != team {
                return Err(Failure::Denied);
            }
            self.edge(&key, "team", "team", team);
        }
        if let Some(parent) = &label.parent {
            self.edge(&key, "parent", "label", parent.id);
        }
        self.node(
            key,
            label.updated_at,
            label.archived_at,
            [
                ("name", name(&label.name)?),
                ("team", reference(&label.team)),
                ("group", Field::Bool(label.is_group)),
                ("parent", reference(&label.parent)),
            ],
        )
    }

    fn issue(&mut self, row: &Issue, definitions: &BTreeSet<Id>, users: &BTreeSet<Id>) -> Result<()> {
        let key = Key::global("issue", row.id);
        self.edge(&key, "team", "team", row.team.id);
        self.edge(&key, "status", "state", row.state.id);
        self.edge(&key, "creator", "user", row.creator.id);
        if let Some(user) = &row.assignee {
            self.edge(&key, "assignee", "user", user.id);
        }
        if let Some(project) = &row.project {
            self.edge(&key, "project", "source_project", project.id);
        }
        if let Some(parent) = &row.parent {
            self.parents.insert((row.id, parent.id));
            self.edge(&key, "parent", "issue", parent.id);
        }
        for child in row.children.all(20)? {
            if !self.children.insert((child.id, row.id)) {
                return Err(Failure::Inconsistent);
            }
        }
        let labels = row.labels.all(20)?;
        let assigned = unique(labels.iter().map(|l| l.id))?;
        if row.label_ids.len() != labels.len() || assigned != unique(row.label_ids.iter().copied())? {
            return Err(Failure::Inconsistent);
        }
        for label in labels {
            if label.is_group || (label.team.is_some() && !definitions.contains(&label.id)) {
                return Err(Failure::Inconsistent);
            }
            self.label(row.team.id, label)?;
            self.edge(&key, "label", "label", label.id);
        }
        self.node(
            key,
            row.updated_at,
            row.archived_at,
            [
                ("key", name(&row.identifier)?),
                ("summary", name(&row.title)?),
                (
                    "description",
                    row.description.as_deref().map(text).transpose()?.unwrap_or(Field::Null),
                ),
                ("created_at", Field::Time(row.created_at)),
                ("status", id(row.state.id)),
                ("epic", Field::Bool(false)),
                ("team", id(row.team.id)),
                ("project", reference(&row.project)),
                ("parent", reference(&row.parent)),
                ("creator", id(row.creator.id)),
                ("assignee", reference(&row.assignee)),
                ("labels", Field::Set(assigned.into_iter().map(id).collect())),
            ],
        )?;
        let comments = row.comments.all(20)?;
        for comment in comments {
            if comment.issue_id != row.id || !users.contains(&comment.user.id) {
                return Err(Failure::Denied);
            }
            let key = Key::global("comment", comment.id);
            self.edge(&key, "issue", "issue", row.id);
            self.edge(&key, "author", "user", comment.user.id);
            if let Some(parent) = comment.parent_id {
                if !comments.iter().any(|c| c.id == parent && c.parent_id.is_none()) {
                    return Err(Failure::Inconsistent);
                }
                self.edge(&key, "parent", "comment", parent);
            }
            self.node(
                key,
                comment.updated_at,
                comment.archived_at,
                [
                    ("issue", id(row.id)),
                    ("author", id(comment.user.id)),
                    ("body", text(&comment.body)?),
                    ("parent", comment.parent_id.map_or(Field::Null, id)),
                    ("created_at", Field::Time(comment.created_at)),
                ],
            )?;
        }
        for item in row.attachments.all(20)? {
            if item.issue.id != row.id {
                return Err(Failure::Denied);
            }
            let key = Key::global("attachment", item.id);
            self.edge(&key, "issue", "issue", row.id);
            self.node(
                key,
                item.updated_at,
                item.archived_at,
                [
                    ("issue", id(row.id)),
                    ("title", name(&item.title)?),
                    (
                        "source_type",
                        item.source_type
                            .as_deref()
                            .map(name)
                            .transpose()?
                            .unwrap_or(Field::Null),
                    ),
                    ("metadata_only", Field::Bool(true)),
                ],
            )?;
        }
        for link in row.relations.all(20)? {
            if link.issue.id != row.id || !self.outgoing.insert(link.id) {
                return Err(Failure::Inconsistent);
            }
            self.relation(link)?;
        }
        for link in row.inverse_relations.all(20)? {
            if link.related_issue.id != row.id || !self.incoming.insert(link.id) {
                return Err(Failure::Inconsistent);
            }
            self.relation(link)?;
        }
        Ok(())
    }

    fn relation(&mut self, row: &Relation) -> Result<()> {
        if row.issue.id == row.related_issue.id || !matches!(row.category.as_str(), "blocks" | "duplicate" | "related")
        {
            return Err(Failure::Unsupported);
        }
        let key = Key::global("link", row.id);
        self.edge(&key, "from", "issue", row.issue.id);
        self.edge(&key, "to", "issue", row.related_issue.id);
        self.node(
            key,
            row.updated_at,
            row.archived_at,
            [
                ("from", id(row.issue.id)),
                ("to", id(row.related_issue.id)),
                ("type", name(&row.category)?),
            ],
        )
    }

    pub fn finish(self) -> Result<Page> {
        if self.projects != self.project_teams || self.parents != self.children || self.outgoing != self.incoming {
            return Err(Failure::Inconsistent);
        }
        if self.edges.len() > 100_000 {
            return Err(Failure::Limit);
        }
        let mut parents = BTreeMap::new();
        for (from, relation, to) in &self.edges {
            if !self.nodes.contains_key(from) || !self.nodes.contains_key(to) {
                return Err(Failure::Denied);
            }
            if *relation == "parent" {
                if from.kind == "label" {
                    let parent = &self.nodes[to].fields;
                    if parent["group"] != Field::Bool(true) || parent["team"] != self.nodes[from].fields["team"] {
                        return Err(Failure::Inconsistent);
                    }
                }
                parents.insert(from, to);
            }
        }
        // A single-parent hierarchy must be a forest. Remove each traversed
        // path exactly once to bound work even on deep valid chains.
        while let Some((&start, _)) = parents.first_key_value() {
            let mut current = start;
            let mut path = BTreeSet::new();
            while let Some(parent) = parents.remove(current) {
                path.insert(current);
                if path.contains(parent) {
                    return Err(Failure::Inconsistent);
                }
                current = parent;
            }
        }
        Ok(Page {
            nodes: self.nodes.into_values().collect(),
            edges: self
                .edges
                .into_iter()
                .map(|(from, relation, to)| Edge {
                    from,
                    relation: relation.to_owned(),
                    to,
                    attributes: BTreeMap::new(),
                })
                .collect(),
            unresolved: vec![],
            complete: true,
            next_cursor: None,
        })
    }
}
