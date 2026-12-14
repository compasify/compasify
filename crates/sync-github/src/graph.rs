use std::collections::{BTreeMap, BTreeSet};

use integration_sync::{Edge, Field, Key, Node, Page, Timestamp, Visibility};

use crate::{Failure, Result, valid_id, wire::*};

#[derive(Default)]
pub(crate) struct Graph {
    nodes: BTreeMap<Key, Node>,
    edges: BTreeSet<(Key, &'static str, Key)>,
    ids: BTreeSet<String>,
    numbers: BTreeSet<(String, i32)>,
    memberships: BTreeSet<(String, String)>,
}

fn text(s: &str, allow_empty: bool) -> Result<Field> {
    if s.len() > 262_144 || s.contains('\0') || (!allow_empty && s.trim().is_empty()) {
        return Err(Failure::Invalid);
    }
    Ok(Field::Text(s.to_owned()))
}

fn id_set(connection: &Connection<Id>) -> Result<Field> {
    let mut ids = BTreeSet::new();
    for row in connection.embedded()? {
        if !valid_id(&row.id) || !ids.insert(Field::Text(row.id.clone())) {
            return Err(Failure::Inconsistent);
        }
    }
    Ok(Field::Set(ids))
}

impl Graph {
    fn add<const N: usize>(
        &mut self,
        kind: &str,
        id: &str,
        stamp: Timestamp,
        fields: [(&str, Field); N],
    ) -> Result<Key> {
        if self.nodes.len() >= 10_000 {
            return Err(Failure::Limit);
        }
        if !valid_id(id) || stamp.as_millisecond() < 0 || stamp.subsec_nanosecond() % 1000 != 0 {
            return Err(Failure::Invalid);
        }
        if !self.ids.insert(id.to_string()) {
            return Err(Failure::Inconsistent);
        }
        let key = Key::global(kind, id);
        self.nodes.insert(
            key.clone(),
            Node {
                key: key.clone(),
                version: stamp.to_string(),
                updated_at: Some(stamp),
                fields: fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
                visibility: Visibility::Public,
            },
        );
        Ok(key)
    }

    fn edge(&mut self, from: &Key, relation: &'static str, to: Key) -> Result<()> {
        if self.edges.len() >= 50_000 {
            return Err(Failure::Limit);
        }
        if !self.nodes.contains_key(&to) || !self.edges.insert((from.clone(), relation, to)) {
            return Err(Failure::Inconsistent);
        }
        Ok(())
    }

    pub fn repository(&mut self, repo: &Repository) -> Result<()> {
        let key = self.add(
            "repository",
            &repo.id,
            repo.updated_at,
            [("name", text(&repo.name_with_owner, false)?)],
        )?;
        for label in repo.labels.embedded()? {
            if label.repository.id != repo.id
                || label.color.len() != 6
                || !label.color.bytes().all(|c| c.is_ascii_hexdigit())
            {
                return Err(Failure::Inconsistent);
            }
            let label_key = self.add(
                "label",
                &label.id,
                label.updated_at,
                [
                    ("name", text(&label.name, false)?),
                    ("color", text(&label.color, false)?),
                    ("repository_id", Field::Text(repo.id.clone())),
                ],
            )?;
            self.edge(&label_key, "repository", key.clone())?;
        }
        Ok(())
    }

    pub fn issue(&mut self, repo: &str, issue: &Issue) -> Result<()> {
        if issue.repository.id != repo || issue.number <= 0 || !self.numbers.insert((repo.into(), issue.number)) {
            return Err(Failure::Inconsistent);
        }
        if !matches!(issue.state.as_str(), "OPEN" | "CLOSED") || issue.title.trim().chars().count() > 255 {
            return Err(Failure::Unsupported);
        }
        let key = self.add(
            "issue",
            &issue.id,
            issue.updated_at,
            [
                ("repository_id", Field::Text(repo.into())),
                ("number", Field::Integer(issue.number.into())),
                ("summary", text(&issue.title, false)?),
                ("body", text(&issue.body, true)?),
                ("status", Field::Text(issue.state.clone())),
                ("epic", Field::Bool(false)),
                ("labels", id_set(&issue.labels)?),
            ],
        )?;
        self.edge(&key, "repository", Key::global("repository", repo))?;
        for label in &issue.labels.nodes {
            let target = Key::global("label", &label.id);
            if self.nodes.get(&target).and_then(|n| n.fields.get("repository_id")) != Some(&Field::Text(repo.into())) {
                return Err(Failure::Inconsistent);
            }
            self.edge(&key, "label", target)?;
        }
        for comment in issue.comments.embedded()? {
            if comment.issue.id != issue.id || comment.repository.id != repo || comment.is_minimized {
                return Err(Failure::Denied);
            }
            let child = self.add(
                "comment",
                &comment.id,
                comment.updated_at,
                [("body", text(&comment.body, false)?)],
            )?;
            self.edge(&child, "issue", key.clone())?;
        }
        Ok(())
    }

    pub fn project(&mut self, project: &Project) -> Result<()> {
        let mut schema = BTreeMap::new();
        for field in project.fields.embedded()? {
            if !valid_id(&field.id) || schema.insert(field.id.clone(), definition(field)?).is_some() {
                return Err(Failure::Inconsistent);
            }
        }
        self.add(
            "source_project",
            &project.id,
            project.updated_at,
            [
                ("title", text(&project.title, false)?),
                ("closed", Field::Bool(project.closed)),
                ("fields", Field::Object(schema)),
            ],
        )?;
        Ok(())
    }

    pub fn item(&mut self, project: &Project, item: &Item) -> Result<()> {
        if item.project.id != project.id || item.kind == "REDACTED" {
            return Err(Failure::Denied);
        }
        let content = item.content.as_ref().ok_or(Failure::Denied)?;
        if item.kind != "ISSUE" || content.kind != "Issue" {
            return Err(Failure::Unsupported);
        }
        let id = content.id.as_ref().ok_or(Failure::Denied)?;
        let repository = content.repository.as_ref().ok_or(Failure::Denied)?;
        let issue_key = Key::global("issue", id);
        let issue = self.nodes.get(&issue_key).ok_or(Failure::Denied)?;
        if issue.fields["repository_id"] != Field::Text(repository.id.clone()) {
            return Err(Failure::Denied);
        }
        if !self.memberships.insert((project.id.clone(), id.clone())) {
            return Err(Failure::Inconsistent);
        }

        // A project's Status option belongs to this membership only. Never
        // overwrite OPEN/CLOSED or another project's option for this issue.
        let mut values = BTreeMap::new();
        for selected in item.field_values.embedded()? {
            let (field_id, value) = item_value(&project.fields.nodes, issue, selected)?;
            if values.insert(field_id, value).is_some() {
                return Err(Failure::Inconsistent);
            }
        }
        let key = self.add(
            "project_item",
            &item.id,
            item.updated_at,
            [
                ("archived", Field::Bool(item.is_archived)),
                ("values", Field::Object(values)),
            ],
        )?;
        self.edge(&key, "content", issue_key)?;
        self.edge(&key, "project", Key::global("source_project", &project.id))
    }

    pub fn finish(self) -> Page {
        Page {
            nodes: self.nodes.into_values().collect(),
            edges: self
                .edges
                .into_iter()
                .map(|(from, relation, to)| Edge {
                    from,
                    relation: relation.into(),
                    to,
                    attributes: BTreeMap::new(),
                })
                .collect(),
            next_cursor: None,
            unresolved: Vec::new(),
            complete: true,
        }
    }
}

fn definition(field: &Definition) -> Result<Field> {
    let mut info = BTreeMap::from([
        ("name".into(), text(&field.name, false)?),
        ("type".into(), text(&field.data_type, false)?),
    ]);
    match (field.data_type.as_str(), &field.options) {
        ("SINGLE_SELECT", Some(options)) if options.len() <= 100 => {
            let mut choices = BTreeMap::new();
            for option in options {
                if !valid_id(&option.id) || choices.insert(option.id.clone(), text(&option.name, false)?).is_some() {
                    return Err(Failure::Inconsistent);
                }
            }
            info.insert("options".into(), Field::Object(choices));
        }
        (
            "ASSIGNEES"
            | "CLOSED"
            | "CREATED"
            | "DATE"
            | "ISSUE_TYPE"
            | "LABELS"
            | "LINKED_PULL_REQUESTS"
            | "MILESTONE"
            | "NUMBER"
            | "PARENT_ISSUE"
            | "REPOSITORY"
            | "REVIEWERS"
            | "SUB_ISSUES_PROGRESS"
            | "TEXT"
            | "TITLE"
            | "TRACKED_BY"
            | "TRACKS"
            | "UPDATED",
            None,
        ) => (),
        _ => return Err(Failure::Unsupported),
    }
    Ok(Field::Object(info))
}

fn item_value(fields: &[Definition], issue: &Node, selected: &ItemValue) -> Result<(String, Field)> {
    use ItemValue::*;
    let id = match selected {
        Choice { field, .. }
        | Text { field, .. }
        | Date { field, .. }
        | Number { field, .. }
        | Repository { field, .. }
        | Labels { field, .. } => &field.id,
    };
    let field = fields.iter().find(|f| f.id == *id).ok_or(Failure::Inconsistent)?;
    let value = match (field.data_type.as_str(), selected) {
        ("SINGLE_SELECT", Choice { option_id, .. }) => {
            if !field
                .options
                .as_ref()
                .is_some_and(|opts| opts.iter().any(|o| o.id == *option_id))
            {
                return Err(Failure::Inconsistent);
            }
            Field::Text(option_id.clone())
        }
        ("TITLE", Text { text: title, .. }) if Field::Text(title.clone()) == issue.fields["summary"] => {
            Field::Text(title.clone())
        }
        ("TEXT", Text { text: value, .. }) => text(value, true)?,
        ("DATE", Date { date, .. }) if date.len() == 10 && format!("{date}T00:00:00Z").parse::<Timestamp>().is_ok() => {
            Field::Text(date.clone())
        }
        // Field has no float variant. Do not round fractional project values.
        ("NUMBER", Number { number, .. }) => Field::Integer(number.as_i64().ok_or(Failure::Unsupported)?),
        ("REPOSITORY", Repository { repository, .. })
            if Field::Text(repository.id.clone()) == issue.fields["repository_id"] =>
        {
            Field::Text(repository.id.clone())
        }
        ("LABELS", Labels { labels, .. }) => {
            let value = id_set(labels)?;
            if value != issue.fields["labels"] {
                return Err(Failure::Inconsistent);
            }
            value
        }
        _ => return Err(Failure::Unsupported),
    };
    Ok((id.clone(), value))
}
