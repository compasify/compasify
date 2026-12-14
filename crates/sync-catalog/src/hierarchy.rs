//! Shared invariants for the two project/issue graph projections.
use crate::{Failure, Result};
use integration_sync::{Edge, Field, Key, Node, Page, Timestamp, Visibility};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) type Fields = BTreeMap<String, Field>;

pub(crate) fn settings(tenant: &str, token: &str) -> Result<()> {
    if !(1..=63).contains(&tenant.len())
        || !tenant
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        || tenant.starts_with('-')
        || tenant.ends_with('-')
        || !(1..=2048).contains(&token.len())
        || !token.bytes().all(|b| b.is_ascii_graphic())
    {
        return Err(Failure::Configuration);
    }
    Ok(())
}

/// Negative evidence on any projected resource overrides an otherwise valid
/// ID. Provider modules also require their positive audience and type checks.
pub(crate) fn guard(row: &Value) -> Result<()> {
    if !row.is_object() {
        return Err(Failure::Invalid);
    }
    if [
        "_abbreviated",
        "_hint",
        "error",
        "errorIdentifier",
        "errors",
        "warning",
        "warnings",
        "partial",
        "incomplete",
        "truncated",
    ]
    .iter()
    .any(|k| row.get(*k).is_some())
    {
        return Err(Failure::Inconsistent);
    }
    if [
        "private",
        "isPrivate",
        "restricted",
        "isRestricted",
        "archived",
        "isArchived",
        "hidden",
        "deleted",
        "isDeleted",
        "confidential",
        "internal",
    ]
    .iter()
    .any(|k| row.get(*k).is_some_and(|v| v != false))
        || ["public", "visible", "isPublic"]
            .iter()
            .any(|k| row.get(*k).is_some_and(|v| v != true))
        || ["restrictions", "restriction", "security", "accessLevel"]
            .iter()
            .any(|k| row.get(*k).is_some_and(|v| !v.is_null()))
    {
        return Err(Failure::Permission);
    }
    Ok(())
}

pub(crate) fn text(v: &Value) -> Result<&str> {
    let s = v
        .as_str()
        .filter(|s| !s.trim().is_empty() && !s.contains('\0') && s.len() <= 65536)
        .ok_or(Failure::Invalid)?;
    let lower = s.to_ascii_lowercase();
    if ["://", "data:", "![](", "//", "bearer ", "apikey=", "perm:"]
        .iter()
        .any(|m| lower.contains(m))
    {
        return Err(Failure::Unsupported);
    }
    Ok(s)
}

pub(crate) fn summary(v: &Value) -> Result<Field> {
    let value = text(v)?;
    if value.trim() != value || value.chars().count() > 255 || value.chars().any(char::is_control) {
        return Err(Failure::Unsupported);
    }
    Ok(Field::Text(value.to_owned()))
}

pub(crate) fn fields<const N: usize>(data: [(&str, Field); N]) -> Fields {
    data.into_iter().map(|(name, f)| (name.to_owned(), f)).collect()
}

#[derive(Default)]
pub(crate) struct Graph {
    nodes: BTreeMap<Key, Node>,
    edges: BTreeSet<(Key, String, Key, Fields)>,
}

impl Graph {
    pub fn add(&mut self, key: Key, updated_at: Option<Timestamp>, fields: Fields) -> Result<()> {
        let mut node = Node {
            key: key.clone(),
            version: String::new(),
            updated_at,
            fields,
            visibility: Visibility::Public,
        };
        node.version = updated_at.map_or_else(|| node.checksum(), |t| t.to_string());
        if self.nodes.insert(key, node).is_some() {
            return Err(Failure::Inconsistent);
        }
        Ok(())
    }

    pub fn edge(&mut self, from: Key, relation: &str, to: Key, attributes: Fields) -> Result<()> {
        if self.edges.len() >= 50_000 {
            return Err(Failure::Limit);
        }
        if from == to || !self.edges.insert((from, relation.into(), to, attributes)) {
            return Err(Failure::Inconsistent);
        }
        Ok(())
    }

    pub fn finish(self, token: &str) -> Result<Page> {
        let page = Page {
            nodes: self.nodes.into_values().collect(),
            edges: self
                .edges
                .into_iter()
                .map(|(from, relation, to, attributes)| Edge {
                    from,
                    relation,
                    to,
                    attributes,
                })
                .collect(),
            unresolved: Vec::new(),
            next_cursor: None,
            complete: true,
        };
        // Compare the JSON-escaped credential, including punctuation, to
        // every projected record before it can reach native or encrypted data.
        let quoted = serde_json::to_string(token).map_err(|_| Failure::Invalid)?;
        let secret = &quoted[1..quoted.len() - 1];
        for raw in page
            .nodes
            .iter()
            .map(serde_json::to_string)
            .chain(page.edges.iter().map(serde_json::to_string))
        {
            if raw.map_err(|_| Failure::Invalid)?.contains(secret) {
                return Err(Failure::Invalid);
            }
        }
        Ok(page)
    }
}
