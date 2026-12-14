//! Shared graph rules for Trello, Asana and Plane. Source containers are
//! references, not local project identities. Never key an item by its location.
use std::collections::{BTreeMap, BTreeSet};

use integration_sync::{Edge, Field, Key, Node, Page, Timestamp, Visibility};
use serde::{Deserialize, Deserializer};

use crate::{Failure, Result};

// Missing data must not deserialize as a known empty relationship or last page.
pub(crate) fn required<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<T>, D::Error> {
    Option::deserialize(d)
}

pub(crate) fn credential(value: &str) -> bool {
    (16..=2048).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~+/=:".contains(&b))
}

#[derive(Default)]
pub(crate) struct Graph {
    nodes: BTreeMap<Key, Node>,
    edges: BTreeSet<(Key, String, Key)>,
    parents: BTreeMap<String, String>,
}

impl Graph {
    pub(crate) fn named(&mut self, kind: &str, id: &str, name: String, updated: Option<Timestamp>) -> Result<Key> {
        self.insert(kind, id, name, updated, None)
    }

    pub(crate) fn issue(&mut self, id: &str, summary: String, updated: Timestamp, status: &str) -> Result<Key> {
        self.insert("issue", id, summary, Some(updated), Some(status))
    }

    fn insert(
        &mut self,
        kind: &str,
        id: &str,
        title: String,
        updated: Option<Timestamp>,
        status: Option<&str>,
    ) -> Result<Key> {
        if self.nodes.len() >= 10_000 {
            return Err(Failure::Limit);
        }
        if title.trim().is_empty()
            || title.contains('\0')
            || title.len() > 4096
            || updated.is_some_and(|t| t.as_millisecond() < 0 || t.subsec_nanosecond() % 1000 != 0)
        {
            return Err(Failure::Invalid);
        }
        let fields = if let Some(status) = status {
            if title.trim().chars().count() > 255 {
                return Err(Failure::Limit);
            }
            BTreeMap::from([
                ("summary".to_owned(), Field::Text(title)),
                ("status".to_owned(), Field::Text(status.to_owned())),
                ("epic".to_owned(), Field::Bool(false)),
            ])
        } else {
            BTreeMap::from([("name".to_owned(), Field::Text(title))])
        };
        let key = Key::global(kind, id);
        let mut node = Node {
            key: key.clone(),
            fields,
            updated_at: updated,
            visibility: Visibility::Public,
            version: String::new(),
        };
        node.version = updated.map(|t| t.to_string()).unwrap_or_else(|| node.checksum());
        if self.nodes.insert(key.clone(), node).is_some() {
            return Err(Failure::Inconsistent);
        }
        Ok(key)
    }

    pub(crate) fn link(&mut self, from: &Key, relation: &str, kind: &str, id: &str) -> Result<()> {
        if self.edges.len() >= 50_000 {
            return Err(Failure::Limit);
        }
        if relation == "parent" && self.parents.insert(from.id.clone(), id.to_owned()).is_some() {
            return Err(Failure::Inconsistent);
        }
        if !self
            .edges
            .insert((from.clone(), relation.to_owned(), Key::global(kind, id)))
        {
            return Err(Failure::Inconsistent);
        }
        Ok(())
    }

    pub(crate) fn finish(self, secrets: &[&str]) -> Result<Page> {
        // Iterative walk, including disconnected components. Endpoints must
        // resolve inside this scan, not just in an older successful batch.
        let mut done = BTreeSet::<&String>::new();
        for start in self.parents.keys() {
            let mut path = BTreeSet::new();
            let mut current = start;
            while !done.contains(current)
                && let Some(parent) = self.parents.get(current)
            {
                if !path.insert(current) {
                    return Err(Failure::Inconsistent);
                }
                current = parent;
            }
            done.extend(path);
        }
        let mut edges = Vec::with_capacity(self.edges.len());
        for (from, relation, to) in self.edges {
            if !self.nodes.contains_key(&to) || !self.nodes.contains_key(&from) {
                return Err(Failure::Permission);
            }
            edges.push(Edge {
                from,
                relation,
                to,
                attributes: BTreeMap::new(),
            });
        }
        let page = Page {
            nodes: self.nodes.into_values().collect(),
            edges,
            unresolved: vec![],
            next_cursor: None,
            complete: true,
        };
        let serialized = serde_json::to_string(&page).map_err(|_| Failure::Invalid)?;
        if secrets.iter().any(|s| serialized.contains(*s)) {
            return Err(Failure::Invalid);
        }
        Ok(page)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{Adapter, Failure, fixture::scan};
    use integration_sync::Page;
    use serde_json::Value;

    pub fn twice(script: &[Value]) -> Vec<Value> {
        [script, script].concat()
    }

    // Failure at any read must discard the partial inventory; a new scan
    // starts at the first page, never at a partially processed provider cursor.
    pub async fn replay(client: &dyn Adapter, wire: &[Value], golden: Page) {
        assert!(client.capabilities().read && !client.capabilities().write);
        for (status, expected) in [
            (403, Failure::Permission),
            (429, Failure::RetryLater),
            (503, Failure::RetryLater),
        ] {
            let mut broken = wire.to_vec();
            broken.last_mut().unwrap()["status"] = status.into();
            assert_eq!(scan(client, broken).await, Err(expected));
        }
        let mut partial = twice(wire);
        partial.pop();
        assert_eq!(scan(client, partial).await, Err(Failure::Inconsistent));
        assert_eq!(scan(client, twice(wire)).await.unwrap(), golden);
    }
}
