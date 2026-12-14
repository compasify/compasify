//! Shared invariants for the two column-oriented projections.
use std::collections::{BTreeMap, BTreeSet};

use integration_sync::{Edge, Field, Key, Node, Page, Timestamp, Visibility};
use serde::{Deserialize, Deserializer};

use crate::{Failure, Result};

pub(crate) fn decimal(id: &str) -> bool {
    !id.starts_with('0') && id.bytes().all(|c| c.is_ascii_digit()) && id.parse::<u64>().is_ok()
}

pub(crate) fn identifier(id: &str) -> bool {
    (1..=100).contains(&id.len()) && id.bytes().all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
}

pub(crate) fn token(s: &str) -> bool {
    (16..=4096).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

pub(crate) fn text(s: &str) -> Result<Field> {
    let lower = s.to_ascii_lowercase();
    if s.len() > 4096
        || s.chars().any(char::is_control)
        || ["://", "data:", "](//", "pk_", "bearer ", "javascript:"]
            .iter()
            .any(|&p| lower.contains(p))
        || (lower.contains("eyj") && lower.matches('.').count() >= 2)
    {
        return Err(Failure::Unsupported);
    }
    Ok(Field::Text(s.to_owned()))
}

pub(crate) fn name(s: &str) -> Result<Field> {
    if s.trim().is_empty() || s.chars().count() > 255 {
        return Err(Failure::Invalid);
    }
    text(s)
}

// In a selected GraphQL field or a task parent, null is explicit. Absence isn't.
pub(crate) fn required<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<Option<T>, D::Error> {
    Option::deserialize(d)
}

#[derive(Default)]
pub(crate) struct Graph {
    nodes: BTreeMap<Key, Node>,
    edges: BTreeSet<(Key, &'static str, Key)>,
}

impl Graph {
    pub(crate) fn add<const N: usize>(
        &mut self,
        key: &Key,
        updated_at: Option<Timestamp>,
        values: [(&str, Field); N],
    ) -> Result<()> {
        if self.nodes.len() >= 10_000 {
            return Err(Failure::Limit);
        }
        let node = Node {
            key: key.clone(),
            version: updated_at.map_or_else(|| key.source_id(), |at| at.to_string()),
            updated_at,
            fields: values.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
            // The catalog separately checks the exact operator-approved target audience.
            visibility: Visibility::Public,
        };
        if !key.valid() || self.nodes.insert(key.clone(), node).is_some() {
            return Err(Failure::Inconsistent);
        }
        Ok(())
    }

    pub(crate) fn link(&mut self, from: &Key, relation: &'static str, to: &Key) -> Result<()> {
        if self.edges.len() >= 50_000 {
            return Err(Failure::Limit);
        }
        if from == to || !self.edges.insert((from.clone(), relation, to.clone())) {
            return Err(Failure::Inconsistent);
        }
        Ok(())
    }

    pub(crate) fn finish(self, secret: &str) -> Result<Page> {
        for node in self.nodes.values() {
            if serde_json::to_string(node)
                .map_err(|_| Failure::Invalid)?
                .contains(secret)
            {
                return Err(Failure::Invalid);
            }
        }
        let mut edges = Vec::with_capacity(self.edges.len());
        for (from, relation, to) in self.edges {
            if !self.nodes.contains_key(&from) || !self.nodes.contains_key(&to) {
                return Err(Failure::Inconsistent);
            }
            edges.push(Edge {
                from,
                relation: relation.into(),
                to,
                attributes: BTreeMap::new(),
            });
        }
        Ok(Page {
            nodes: self.nodes.into_values().collect(),
            edges,
            unresolved: vec![],
            next_cursor: None,
            complete: true,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{Adapter, fixture};
    use serde_json::{Value, json};

    pub(crate) async fn run(client: &dyn Adapter, wire: &[Value]) -> Result<Page> {
        fixture::scan(client, [wire, wire].concat()).await
    }

    pub(crate) async fn verify(client: &dyn Adapter, wire: &[Value], catalog: &Value, kinds: &[&str]) {
        assert!(client.capabilities().read && !client.capabilities().write);
        let expected: Page = serde_json::from_value(catalog["page"].clone()).unwrap();
        for (status, error) in [
            (403, Failure::Permission),
            (408, Failure::Timeout),
            (429, Failure::RetryLater),
        ] {
            let mut interrupted = wire.to_vec();
            interrupted.last_mut().unwrap()["status"] = json!(status);
            assert_eq!(fixture::scan(client, interrupted).await, Err(error));
        }
        // Restart the entire failed batch; never checkpoint a partial page.
        let actual = run(client, wire).await.unwrap();
        assert_eq!(actual, expected);
        assert_eq!(actual, run(client, wire).await.unwrap());
        assert_eq!(actual.nodes.len(), catalog["expected"].as_u64().unwrap() as usize);
        let observed: BTreeSet<_> = actual.nodes.iter().map(|n| n.key.kind.as_str()).collect();
        assert_eq!(observed, kinds.iter().copied().collect());
        let known = actual
            .nodes
            .iter()
            .find(|n| n.key.kind == "issue" && catalog["known_issue"] == n.key.source_id())
            .unwrap();
        assert_eq!(
            known.fields["status"],
            Field::Text(catalog["status"].as_str().unwrap().to_owned())
        );
        assert!(
            !serde_json::to_string(&actual)
                .unwrap()
                .contains(catalog["settings"]["token"].as_str().unwrap())
        );
    }

    pub(crate) async fn edit(client: &dyn Adapter, before: &[Value], after: &[Value], key: &Key) -> Page {
        let first = run(client, before).await.unwrap();
        let changed = run(client, after).await.unwrap();
        assert_eq!(first.nodes.len(), changed.nodes.len());
        let mut edits = 0;
        for (old, new) in first.nodes.iter().zip(&changed.nodes) {
            assert_eq!(old.key, new.key);
            if &new.key == key {
                assert_ne!(old.checksum(), new.checksum());
                assert!(old.updated_at < new.updated_at);
                edits += 1;
            } else {
                assert_eq!(old, new);
            }
        }
        assert_eq!(edits, 1);
        assert_eq!(
            fixture::scan(client, [before, after].concat()).await,
            Err(Failure::Inconsistent)
        );
        changed
    }
}
