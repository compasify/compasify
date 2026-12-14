use std::collections::{BTreeMap, BTreeSet};

use integration_sync::{Edge, Field, Key, Node, Page, Timestamp, Visibility};
use serde_json::Value;

use crate::wire::{clock, id, numeric, text, unrestricted};
use crate::{Failure, Result};

type Fields = BTreeMap<String, Field>;

#[derive(Eq, PartialEq)]
pub(crate) struct Project {
    pub id: i64,
    pub key: String,
    pub name: String,
    pub kind: String,
}

#[derive(Default, Eq, PartialEq)]
pub(crate) struct Index {
    pub issues: BTreeMap<i64, Issue>,
    by_key: BTreeMap<String, i64>,
}

#[derive(Eq, PartialEq)]
pub(crate) struct Issue {
    key: String,
    type_id: i64,
    type_name: String,
    epic: bool,
    pub updated: Timestamp,
}

impl Issue {
    fn read(project: &Project, issue: &Value) -> Result<Self> {
        let fields = &issue["fields"];
        unrestricted(issue)?;
        unrestricted(fields)?;
        if fields.get("security") != Some(&Value::Null) {
            return Err(Failure::Denied);
        }
        let key = text(&issue["key"])?;
        if id(&fields["project"]["id"])? != project.id
            || text(&fields["project"]["key"])? != project.key
            || key.len() > 256
            || !key
                .rsplit_once('-')
                .is_some_and(|(prefix, n)| prefix == project.key && numeric(n).is_ok())
        {
            return Err(Failure::Inconsistent);
        }
        let issue_type = &fields["issuetype"];
        let type_name = text(&issue_type["name"])?;
        let epic = match issue_type.get("hierarchyLevel") {
            Some(level) => level.as_i64().ok_or(Failure::Invalid)? == 1,
            None => type_name.eq_ignore_ascii_case("epic"),
        };
        Ok(Self {
            key: key.to_owned(),
            type_id: id(&issue_type["id"])?,
            type_name: type_name.to_owned(),
            epic,
            updated: clock(&fields["updated"])?,
        })
    }
}

impl Index {
    pub fn add(&mut self, project: &Project, row: &Value) -> Result<()> {
        let key = id(&row["id"])?;
        let issue = Issue::read(project, row)?;
        if self.by_key.insert(issue.key.clone(), key).is_some() || self.issues.insert(key, issue).is_some() {
            return Err(Failure::Inconsistent);
        }
        Ok(())
    }

    fn reference(&self, value: &Value) -> Result<i64> {
        let key = id(&value["id"])?;
        let issue = self.issues.get(&key).ok_or(Failure::Denied)?;
        if let Some(display) = value.get("key")
            && text(display)? != issue.key
        {
            return Err(Failure::Inconsistent);
        }
        Ok(key)
    }
}

#[derive(Default)]
pub(crate) struct Graph {
    nodes: BTreeMap<Key, Node>,
    edges: BTreeSet<(Key, String, Key)>,
    parents: BTreeMap<i64, i64>,
    links: BTreeMap<i64, BTreeSet<i64>>,
}

fn fields<const N: usize>(values: [(&str, Field); N]) -> Fields {
    values.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

fn label(v: &Value) -> Result<Field> {
    Ok(Field::Text(text(v)?.to_owned()))
}

impl Graph {
    pub fn new(project: &Project, index: &Index, principal: &str, version: &str) -> Result<Self> {
        let mut graph = Self::default();
        // Bind preview to the upstream reader without retaining the raw account ID.
        let reader = Node {
            key: Key::global("project", project.id),
            version: String::new(),
            updated_at: None,
            visibility: Visibility::Public,
            fields: fields([("principal", Field::Text(principal.to_owned()))]),
        }
        .checksum();
        let manifest = index
            .issues
            .iter()
            .map(|(id, issue)| (id.to_string(), Field::Text(issue.key.clone())))
            .collect();
        let clocks = index
            .issues
            .iter()
            .map(|(id, issue)| (id.to_string(), Field::Time(issue.updated)))
            .collect();
        graph.node(
            Key::global("project", project.id),
            None,
            fields([
                ("key", Field::Text(project.key.clone())),
                ("name", Field::Text(project.name.clone())),
                ("kind", Field::Text(project.kind.clone())),
                ("manifest", Field::Object(manifest)),
                ("clocks", Field::Object(clocks)),
                ("read_principal", Field::Text(reader)),
                ("source_version", Field::Text(version.to_owned())),
            ]),
        )?;
        Ok(graph)
    }

    fn node(&mut self, key: Key, updated_at: Option<Timestamp>, fields: Fields) -> Result<()> {
        let mut node = Node {
            key: key.clone(),
            updated_at,
            version: String::new(),
            fields,
            visibility: Visibility::Public,
        };
        node.version = updated_at.map(|t| t.to_string()).unwrap_or_else(|| node.checksum());
        if let Some(previous) = self.nodes.get(&key) {
            if !matches!(key.kind.as_str(), "link" | "custom_field" | "sprint") || previous != &node {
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

    fn edge(&mut self, from: &Key, relation: &str, kind: &str, id: i64) -> Result<()> {
        if self.edges.len() >= 100_000 {
            return Err(Failure::Limit);
        }
        self.edges
            .insert((from.clone(), relation.to_owned(), Key::global(kind, id)));
        Ok(())
    }

    pub fn issue(
        &mut self,
        project: &Project,
        index: &Index,
        value: &Value,
        names: &Value,
        schema: &Value,
    ) -> Result<()> {
        let issue_id = id(&value["id"])?;
        let issue = Issue::read(project, value)?;
        if index.issues.get(&issue_id) != Some(&issue) {
            return Err(Failure::Inconsistent);
        }
        let key = Key::global("issue", issue_id);
        let data = &value["fields"];
        let mut values = fields([
            ("key", Field::Text(issue.key)),
            ("summary", label(&data["summary"])?),
            ("project", Field::Integer(project.id)),
            ("type", Field::Integer(issue.type_id)),
            ("type_name", Field::Text(issue.type_name)),
            ("status", Field::Integer(id(&data["status"]["id"])?)),
            ("epic", Field::Bool(issue.epic)),
            ("description", body(data.get("description").ok_or(Failure::Invalid)?)?),
        ]);
        self.edge(&key, "project", "project", project.id)?;
        if let Some(labels) = data.get("labels") {
            let members = labels
                .as_array()
                .ok_or(Failure::Invalid)?
                .iter()
                .map(label)
                .collect::<Result<_>>()?;
            values.insert("labels".into(), Field::Set(members));
        }
        let mut parent = data
            .get("parent")
            .filter(|p| !p.is_null())
            .map(|p| index.reference(p))
            .transpose()?;
        for (name, value) in data.as_object().ok_or(Failure::Invalid)? {
            let Some(suffix) = name.strip_prefix("customfield_") else {
                continue;
            };
            let field_id = numeric(suffix)?;
            let definition = &schema[name];
            let plugin = text(&definition["custom"])?;
            if id(&definition["customId"])? != field_id {
                return Err(Failure::Inconsistent);
            }
            self.node(
                Key::global("custom_field", field_id),
                None,
                fields([
                    ("name", label(&names[name])?),
                    ("type", label(&definition["type"])?),
                    ("custom", Field::Text(plugin.to_owned())),
                ]),
            )?;
            self.edge(&key, "custom_field", "custom_field", field_id)?;
            let field = match (plugin, value) {
                (_, Value::Null) => Field::Null,
                ("com.pyxis.greenhopper.jira:gh-sprint", _) => self.sprints(&key, value)?,
                ("com.pyxis.greenhopper.jira:gh-epic-link", _) => {
                    // Resolve mutable Epic Link keys against this same scoped inventory.
                    let epic = *index.by_key.get(text(value)?).ok_or(Failure::Denied)?;
                    if !index.issues[&epic].epic || parent.is_some_and(|id| id != epic) {
                        return Err(Failure::Inconsistent);
                    }
                    parent = Some(epic);
                    Field::Integer(epic)
                }
                _ => custom(plugin, value)?,
            };
            values.insert(name.clone(), field);
        }
        if let Some(parent) = parent {
            self.parents.insert(issue_id, parent);
            self.edge(&key, "parent", "issue", parent)?;
            values.insert("parent".into(), Field::Integer(parent));
        }
        for item in data["attachment"].as_array().ok_or(Failure::Denied)? {
            unrestricted(item)?;
            if item.get("issueId").is_some_and(|v| id(v) != Ok(issue_id)) {
                return Err(Failure::Inconsistent);
            }
            let attachment = Key::global("attachment", id(&item["id"])?);
            let bytes = item["size"].as_i64().filter(|n| *n >= 0).ok_or(Failure::Invalid)?;
            self.edge(&attachment, "issue", "issue", issue_id)?;
            self.node(
                attachment,
                Some(clock(&item["created"])?),
                fields([
                    ("issue", Field::Integer(issue_id)),
                    ("filename", label(&item["filename"])?),
                    ("size", Field::Integer(bytes)),
                    ("mime_type", label(&item["mimeType"])?),
                    ("metadata_only", Field::Bool(true)),
                ]),
            )?;
        }
        for item in data["issuelinks"].as_array().ok_or(Failure::Denied)? {
            unrestricted(item)?;
            let link_id = id(&item["id"])?;
            let (from, to) = match (item.get("outwardIssue"), item.get("inwardIssue")) {
                (Some(out), None) => (issue_id, index.reference(out)?),
                (None, Some(input)) => (index.reference(input)?, issue_id),
                _ => return Err(Failure::Invalid),
            };
            if from == to || !self.links.entry(link_id).or_default().insert(issue_id) {
                return Err(Failure::Inconsistent);
            }
            let link = Key::global("link", link_id);
            self.edge(&link, "from", "issue", from)?;
            self.edge(&link, "to", "issue", to)?;
            self.node(
                link,
                None,
                fields([
                    ("from", Field::Integer(from)),
                    ("to", Field::Integer(to)),
                    ("type", Field::Integer(id(&item["type"]["id"])?)),
                    ("name", label(&item["type"]["name"])?),
                ]),
            )?;
        }
        self.node(key, Some(issue.updated), values)
    }

    fn sprints(&mut self, issue: &Key, value: &Value) -> Result<Field> {
        let mut ids = BTreeSet::new();
        for sprint in value.as_array().ok_or(Failure::Unsupported)? {
            unrestricted(sprint)?;
            let sprint_id = id(&sprint["id"])?;
            if !ids.insert(Field::Integer(sprint_id)) {
                return Err(Failure::Inconsistent);
            }
            let mut data = fields([("name", label(&sprint["name"])?), ("state", label(&sprint["state"])?)]);
            for name in ["startDate", "endDate", "completeDate"] {
                if let Some(time) = sprint.get(name).filter(|v| !v.is_null()) {
                    data.insert(name.into(), Field::Time(clock(time)?));
                }
            }
            self.node(Key::global("sprint", sprint_id), None, data)?;
            self.edge(issue, "sprint", "sprint", sprint_id)?;
        }
        Ok(Field::Set(ids))
    }

    pub fn children(&mut self, issue: i64, kind: &str, rows: &[Value]) -> Result<()> {
        for row in rows {
            unrestricted(row)?;
            if row.get("issueId").is_some_and(|v| id(v) != Ok(issue))
                || !row["parentId"].is_null()
                || !row["parent"].is_null()
                || !row["parentCommentId"].is_null()
                || !row["properties"].is_null()
            {
                return Err(Failure::Denied);
            }
            let key = Key::global(kind, id(&row["id"])?);
            let mut data = fields([
                ("issue", Field::Integer(issue)),
                ("created", Field::Time(clock(&row["created"])?)),
            ]);
            if kind == "comment" {
                if row["body"].is_null() {
                    return Err(Failure::Invalid);
                }
                data.insert("body".into(), body(&row["body"])?);
            } else {
                let seconds = row["timeSpentSeconds"]
                    .as_i64()
                    .filter(|n| *n > 0)
                    .ok_or(Failure::Invalid)?;
                data.insert("seconds".into(), Field::Integer(seconds));
                data.insert("started".into(), Field::Time(clock(&row["started"])?));
                data.insert("comment".into(), body(&row["comment"])?);
            }
            self.edge(&key, "issue", "issue", issue)?;
            self.node(key, Some(clock(&row["updated"])?), data)?;
        }
        Ok(())
    }

    pub fn finish(self) -> Result<Page> {
        let mut checked = BTreeSet::new();
        for &start in self.parents.keys() {
            let mut path = BTreeSet::new();
            let mut current = start;
            while !checked.contains(&current)
                && let Some(&parent) = self.parents.get(&current)
            {
                if !path.insert(current) {
                    return Err(Failure::Inconsistent);
                }
                current = parent;
            }
            checked.extend(path);
        }
        for (from, _, to) in &self.edges {
            if from.kind == "link"
                && self.nodes.contains_key(to)
                && !self.links[&numeric(&from.id)?].contains(&numeric(&to.id)?)
            {
                return Err(Failure::Inconsistent);
            }
        }
        Ok(Page {
            nodes: self.nodes.into_values().collect(),
            edges: self
                .edges
                .into_iter()
                .map(|(from, relation, to)| Edge {
                    from,
                    relation,
                    to,
                    attributes: Fields::new(),
                })
                .collect(),
            unresolved: Vec::new(),
            next_cursor: None,
            complete: true,
        })
    }
}

fn custom(plugin: &str, value: &Value) -> Result<Field> {
    match plugin.strip_prefix("com.atlassian.jira.plugin.system.customfieldtypes:") {
        Some("textfield" | "textarea" | "datepicker" | "datetime") => body(value),
        Some("float") => Ok(Field::Integer(value.as_i64().ok_or(Failure::Unsupported)?)),
        Some("select" | "radiobuttons") => option(value),
        Some("multiselect" | "multicheckboxes") => {
            let values = value
                .as_array()
                .ok_or(Failure::Invalid)?
                .iter()
                .map(option)
                .collect::<Result<_>>()?;
            Ok(Field::Set(values))
        }
        Some("labels") => {
            let labels = value
                .as_array()
                .ok_or(Failure::Invalid)?
                .iter()
                .map(label)
                .collect::<Result<_>>()?;
            Ok(Field::Set(labels))
        }
        _ if matches!(
            plugin,
            "com.pyxis.greenhopper.jira:gh-epic-label" | "com.pyxis.greenhopper.jira:gh-lexo-rank"
        ) =>
        {
            label(value)
        }
        _ => Err(Failure::Unsupported),
    }
}

fn option(value: &Value) -> Result<Field> {
    unrestricted(value)?;
    if !value["child"].is_null() {
        return Err(Failure::Unsupported);
    }
    Ok(Field::Object(fields([
        ("id", Field::Integer(id(&value["id"])?)),
        ("value", label(&value["value"])?),
    ])))
}

/// Plain wiki strings and the plain-text subset of Atlassian Document Format.
/// Never silently discard a mention, link, embedded media or unsupported block.
fn body(v: &Value) -> Result<Field> {
    match v {
        Value::Null => Ok(Field::Null),
        Value::String(s) if !s.contains('\0') && s.len() <= 65536 => Ok(Field::Text(s.clone())),
        Value::Object(_) if v["type"] == "doc" && v["version"] == 1 => {
            let mut out = String::new();
            for (i, paragraph) in v["content"].as_array().ok_or(Failure::Invalid)?.iter().enumerate() {
                if paragraph["type"] != "paragraph" {
                    return Err(Failure::Unsupported);
                }
                if i != 0 {
                    out.push('\n');
                }
                if let Some(content) = paragraph.get("content") {
                    for inline in content.as_array().ok_or(Failure::Invalid)? {
                        if !inline["marks"].is_null() {
                            return Err(Failure::Unsupported);
                        }
                        match inline["type"].as_str() {
                            Some("hardBreak") => out.push('\n'),
                            Some("text") => out.push_str(inline["text"].as_str().ok_or(Failure::Invalid)?),
                            _ => return Err(Failure::Unsupported),
                        }
                    }
                }
            }
            if out.contains('\0') || out.len() > 65536 {
                return Err(Failure::Limit);
            }
            Ok(Field::Text(out))
        }
        _ => Err(Failure::Unsupported),
    }
}
