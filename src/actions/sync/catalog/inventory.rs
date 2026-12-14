use super::{BTreeMap, BTreeSet, Catalog, Decision, Key, Node, Page};
use integration_sync::{
    Field, Visibility,
    acceptance::{self, Inventory, Record},
};
use laravel::{abort_unless, db, prelude::*};
use serde_json::{Value, json};

/// Include typed, directed edges in source checksums. A delta may refer back
/// to an already-mapped endpoint, but never to an unseen source identity.
pub(super) fn canonical(
    page: Page,
    kinds: &[&str],
    prior: &BTreeSet<(String, String)>,
    incremental: bool,
) -> laravel::Result<Vec<Node>> {
    abort_unless(
        page.complete
            && page.next_cursor.is_none()
            && page.unresolved.is_empty()
            && (1..=10_000).contains(&page.nodes.len())
            && page.edges.len() <= 50_000,
        422,
    )?;
    let mut graph = BTreeMap::new();
    for node in page.nodes {
        abort_unless(
            node.key.valid()
                && node.visibility == Visibility::Public
                && node.updated_at.is_none_or(integration_sync::exact_microseconds)
                && !node.version.trim().is_empty()
                && !node.version.contains('\0')
                && !node.fields.contains_key("__edges")
                && kinds.contains(&node.key.kind.as_str()),
            422,
        )?;
        abort_unless(graph.insert(node.key.clone(), node).is_none(), 409)?;
    }
    let mut edges = BTreeMap::<Key, BTreeSet<Field>>::new();
    for edge in page.edges {
        abort_unless(
            graph.contains_key(&edge.from)
                && !edge.relation.trim().is_empty()
                && (graph.contains_key(&edge.to)
                    || (incremental && prior.contains(&(edge.to.kind.clone(), edge.to.source_id())))),
            422,
        )?;
        let encoded = serde_json::to_string(&edge).map_err(|_| laravel::abort(422))?;
        abort_unless(edges.entry(edge.from).or_default().insert(Field::Text(encoded)), 409)?;
    }
    for (key, references) in edges {
        graph
            .get_mut(&key)
            .or_abort(422)?
            .fields
            .insert("__edges".into(), Field::Set(references));
    }
    if !incremental {
        let current: BTreeSet<_> = graph.keys().map(|k| (k.kind.clone(), k.source_id())).collect();
        abort_unless(prior.is_subset(&current), 409)?;
    }
    Ok(graph.into_values().collect())
}

fn record(n: &Node) -> Record {
    Record {
        kind: n.key.kind.clone(),
        id: n.key.source_id(),
        digest: n.checksum(),
    }
}

impl Catalog<'_> {
    /// Compare the independently acquired canonical source against decrypted
    /// target records and re-read the native projection, not just the ledger.
    pub(super) async fn reconcile(&self, nodes: &[Node], run: i64, incremental: bool) -> laravel::Result<Value> {
        let connection = self.state.connection;
        let count = db::query!(
            "SELECT count(*) FROM external_entity_mappings
            WHERE connection_id={connection} AND last_run_id={run}"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        abort_unless(count as usize == nodes.len(), 409)?;
        if !incremental {
            let saved = db::query!(
                "SELECT count(*) FROM sync_catalog_entries
                WHERE connection_id={connection}"
            )
            .scalar::<i64>()
            .await?
            .or_abort(409)?;
            abort_unless(saved == count, 409)?;
        }
        let kinds = self
            .source
            .kinds
            .iter()
            .map(|kind| (*kind).to_string())
            .collect::<Vec<_>>();
        let source = Inventory {
            kinds: kinds.clone(),
            records: nodes.iter().map(record).collect(),
        };
        let mut actual = Inventory {
            kinds,
            records: Vec::with_capacity(nodes.len()),
        };
        let mut targets = BTreeSet::new();
        for node in nodes {
            let plan = super::super::item::plan(self, &self.request, node).await?;
            let mapped = plan.mapped.or_abort(409)?;
            abort_unless(
                plan.decision == Decision::Unchanged && targets.insert((mapped.kind, mapped.id)),
                409,
            )?;
            actual.records.push(record(&self.verify(node).await?));
        }
        let comparison = acceptance::compare(self.source.kinds, &source, &actual).map_err(|_| laravel::abort(409))?;
        abort_unless(comparison.matched, 409)?;
        let mut totals = acceptance::Counts::default();
        for row in comparison.by_kind.values() {
            totals.expected += row.expected;
            totals.matched += row.matched;
            totals.missing += row.missing;
            totals.extra += row.extra;
            totals.duplicate_actual += row.duplicate_actual;
        }
        Ok(json!({"run_id":run,"expected":totals.expected,"matched":totals.matched,
            "missing":totals.missing,"extra":totals.extra,"duplicates":totals.duplicate_actual,
            "incremental":incremental,"by_kind":comparison.by_kind,
            "coverage":"project_visible_metadata","write":false,"full_fidelity":false,
            "provider":self.source.provider,"manifest":super::digest(&source)}))
    }
}
