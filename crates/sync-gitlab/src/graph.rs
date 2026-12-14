use std::collections::{BTreeMap, BTreeSet};

use integration_sync::{Edge, Field, Key, Node, Page, Timestamp, Visibility};

use crate::transport::Reader;
use crate::wire::{Header, Item, Label, Link, Note};
use crate::{Failure, Namespace, Result};

type Fields = BTreeMap<String, Field>;

fn fields<const N: usize>(values: [(&str, Field); N]) -> Fields {
    values
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect()
}

fn number(value: &str) -> Result<u64> {
    let n = value.parse::<u64>().map_err(|_| Failure::Invalid)?;
    if n == 0 || n.to_string() != value {
        return Err(Failure::Invalid);
    }
    Ok(n)
}

fn gid(value: &str, kinds: &[&str]) -> Result<u64> {
    let (kind, id) = value
        .strip_prefix("gid://gitlab/")
        .and_then(|s| s.split_once('/'))
        .ok_or(Failure::Invalid)?;
    if !kinds.contains(&kind) {
        return Err(Failure::Unsupported);
    }
    number(id)
}

fn text(value: String) -> Result<Field> {
    if value.trim().is_empty() || value.contains('\0') {
        return Err(Failure::Invalid);
    }
    Ok(Field::Text(value))
}

struct Scoped<'a> {
    owner: &'a Namespace,
    epic: bool,
    header: Header,
}

impl Scoped<'_> {
    fn key(&self) -> Key {
        Key::global(
            if self.epic { "source_group" } else { "source_project" },
            self.owner.gid(self.epic),
        )
    }

    fn validate(&self, item: &Item) -> Result<()> {
        if item.hidden || item.confidential || !item.user_permissions.read {
            return Err(Failure::Permission);
        }
        let project_gid = (!self.epic).then(|| self.owner.gid(false));
        if item.project.as_ref().map(|p| &p.id) != project_gid.as_ref()
            || item.namespace.full_path != self.owner.full_path
        {
            return Err(Failure::Permission);
        }
        if item.id != self.header.id || item.iid != self.header.iid || item.updated_at != self.header.updated_at {
            return Err(Failure::Unstable);
        }
        if item.work_item_type.name != (if self.epic { "Epic" } else { "Issue" })
            || !matches!(item.state.as_str(), "OPEN" | "CLOSED")
            || item.title.chars().count() > 255
        {
            return Err(Failure::Unsupported);
        }
        Ok(())
    }
}

/// Hydrate only IDs explicitly listed by a permitted scope. Never follow a parent,
/// related item or child reference to read arbitrary data from another namespace.
pub(crate) async fn inventory(reader: &Reader<'_>) -> Result<Page> {
    let settings = reader.settings;
    let mut graph = Graph::default();
    let group = settings.group.gid(true);
    let group_key = Key::global("source_group", &group);
    let mut items = BTreeMap::new();
    for (epic, owner) in std::iter::once((true, &settings.group)).chain(settings.projects.iter().map(|p| (false, p))) {
        let row = reader.inventory(owner, epic).await?;
        if row.id != owner.gid(epic)
            || row.full_path != owner.full_path
            || row.visibility != "public"
            || !row.user_permissions.read
        {
            return Err(Failure::Permission);
        }
        let key = if epic {
            if row.group.is_some() || row.issues_enabled.is_some() || row.issues_access_level.is_some() {
                return Err(Failure::Invalid);
            }
            group_key.clone()
        } else {
            if row.group.as_ref().map(|g| &g.id) != Some(&group)
                || row.issues_enabled != Some(true)
                || row
                    .issues_access_level
                    .as_ref()
                    .map(|level| level.string_value.as_str())
                    != Some("ENABLED")
            {
                return Err(Failure::Permission);
            }
            let key = Key::global("source_project", &row.id);
            graph.edge(&key, "group", &group_key, Fields::new());
            key
        };
        graph.node(key, None, fields([("full_path", text(row.full_path)?)]))?;
        let headers = row.work_items.complete(20)?;
        // An inaccessible feature can look like an empty connection. The pilot requires
        // positive evidence of both the Epic and Issue profiles in each requested scope.
        if headers.is_empty() {
            return Err(Failure::Unsupported);
        }
        let mut iids = BTreeSet::new();
        for header in headers {
            gid(&header.id, &["WorkItem"])?;
            if !iids.insert(number(&header.iid)?)
                || items
                    .insert(header.id.clone(), Scoped { owner, epic, header })
                    .is_some()
            {
                return Err(Failure::Unstable);
            }
            if items.len() > 20 {
                return Err(Failure::Limit);
            }
        }
    }
    for (id, scoped) in &items {
        let item = reader.item(id).await?;
        scoped.validate(&item)?;
        graph.item(scoped, item)?;
    }
    graph.finish(&items)
}

#[derive(Default)]
struct Graph {
    nodes: BTreeMap<Key, Node>,
    edges: Vec<Edge>,
    parents: BTreeMap<String, String>,
    from_children: BTreeMap<String, String>,
    links: BTreeMap<String, Vec<(String, String, String, Timestamp)>>,
}

impl Graph {
    fn node(&mut self, key: Key, updated_at: Option<Timestamp>, fields: Fields) -> Result<()> {
        if !updated_at.is_none_or(integration_sync::exact_microseconds) {
            return Err(Failure::Invalid);
        }
        let mut node = Node {
            key: key.clone(),
            updated_at,
            version: String::new(),
            fields,
            visibility: Visibility::Public,
        };
        node.version = updated_at
            .map(|time| time.to_string())
            .unwrap_or_else(|| node.checksum());
        if let Some(previous) = self.nodes.get(&key) {
            if key.kind != "label" || previous != &node {
                return Err(Failure::Unstable);
            }
        } else {
            self.nodes.insert(key, node);
        }
        Ok(())
    }

    fn edge(&mut self, from: &Key, relation: &str, to: &Key, attributes: Fields) {
        self.edges.push(Edge {
            from: from.clone(),
            relation: relation.to_owned(),
            to: to.clone(),
            attributes,
        });
    }

    fn item(&mut self, scoped: &Scoped<'_>, item: Item) -> Result<()> {
        let key = Key::global("issue", &item.id);
        let owner = scoped.key();
        self.edge(
            &key,
            if scoped.epic { "group" } else { "project" },
            &owner,
            Fields::new(),
        );
        let features = item.features;
        let h = features.hierarchy;
        let children = h.children.complete(8)?;
        if h.has_parent != h.parent.is_some() || h.has_children == children.is_empty() {
            return Err(Failure::Permission);
        }
        for child in children {
            if self.from_children.insert(child.id, item.id.clone()).is_some() {
                return Err(Failure::Unstable);
            }
        }
        let parent = if let Some(parent) = h.parent {
            self.edge(&key, "parent", &Key::global("issue", &parent.id), Fields::new());
            self.parents.insert(item.id, parent.id.clone());
            Field::Text(parent.id)
        } else {
            Field::Null
        };

        let mut labels = BTreeSet::new();
        for label in features.labels.labels.complete(8)? {
            if !labels.insert(Field::Text(label.id.clone())) {
                return Err(Failure::Unstable);
            }
            self.label(&key, label)?;
        }
        for note in features.notes.notes.complete(6)? {
            self.note(&key, note)?;
        }
        for link in features.linked_items.linked_items.complete()? {
            self.link(&key, link)?;
        }
        let description = match features.description.description {
            Some(s) if s.contains('\0') => return Err(Failure::Invalid),
            Some(s) => Field::Text(s),
            None => Field::Null,
        };
        self.node(
            key,
            Some(item.updated_at),
            fields([
                ("summary", text(item.title)?),
                ("description", description),
                ("status", Field::Text(item.state)),
                ("epic", Field::Bool(scoped.epic)),
                ("iid", Field::Text(item.iid)),
                ("owner", Field::Text(owner.id)),
                ("labels", Field::Set(labels)),
                ("parent", parent),
            ]),
        )
    }

    fn label(&mut self, issue: &Key, label: Label) -> Result<()> {
        gid(&label.id, &["GroupLabel", "ProjectLabel", "Label"])?;
        let key = Key::global("label", label.id);
        self.edge(issue, "label", &key, Fields::new());
        self.node(key, Some(label.updated_at), fields([("name", text(label.title)?)]))
    }

    fn note(&mut self, issue: &Key, note: Note) -> Result<()> {
        if note.internal
            || note.system
            || note.noteable_id != gid(&issue.id, &["WorkItem"])?
            || !matches!(note.noteable_type.as_str(), "Issue" | "WorkItem")
        {
            return Err(Failure::Permission);
        }
        gid(&note.id, &["Note"])?;
        gid(&note.author.id, &["User"])?;
        let key = Key::global("comment", note.id);
        self.edge(&key, "issue", issue, Fields::new());
        self.node(
            key,
            Some(note.updated_at),
            fields([
                ("issue", Field::Text(issue.id.clone())),
                ("author", Field::Text(note.author.id)),
                ("body", text(note.body)?),
            ]),
        )
    }

    fn link(&mut self, issue: &Key, link: Link) -> Result<()> {
        gid(&link.link_id, &["WorkItems::RelatedWorkItemLink", "IssueLink"])?;
        let target = link.work_item.id;
        if target == issue.id {
            return Err(Failure::Invalid);
        }
        self.links.entry(link.link_id.clone()).or_default().push((
            issue.id.clone(),
            target.clone(),
            link.link_type.clone(),
            link.link_updated_at,
        ));
        self.edge(
            issue,
            "linked_item",
            &Key::global("issue", target),
            fields([
                ("link_id", Field::Text(link.link_id)),
                ("link_type", text(link.link_type)?),
                ("link_updated_at", Field::Time(link.link_updated_at)),
            ]),
        );
        Ok(())
    }

    fn finish(mut self, items: &BTreeMap<String, Scoped<'_>>) -> Result<Page> {
        if self.parents != self.from_children {
            return Err(Failure::Permission);
        }
        for start in self.parents.keys() {
            let mut seen = BTreeSet::new();
            let mut current = start;
            while let Some(parent) = self.parents.get(current) {
                if !items.get(parent).is_some_and(|item| item.epic) || !seen.insert(current) {
                    return Err(Failure::Unstable);
                }
                current = parent;
            }
        }
        for pair in self.links.values() {
            let [(a, b, role, time), (c, d, reverse, other)] = pair.as_slice() else {
                return Err(Failure::Permission);
            };
            let reciprocal = matches!(
                (role.as_str(), reverse.as_str()),
                ("relates_to", "relates_to") | ("blocks", "is_blocked_by") | ("is_blocked_by", "blocks")
            );
            if a != d || b != c || time != other || !reciprocal {
                return Err(Failure::Unstable);
            }
        }
        self.edges.sort_by(|a, b| {
            (&a.from, &a.relation, &a.to, &a.attributes).cmp(&(&b.from, &b.relation, &b.to, &b.attributes))
        });
        Ok(Page {
            nodes: self.nodes.into_values().collect(),
            edges: self.edges,
            unresolved: Vec::new(),
            next_cursor: None,
            complete: true,
        })
    }
}
