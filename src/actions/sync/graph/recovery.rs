//! A snapshot can add missing historical identities and content, not replace
//! an existing approved source graph or silently adopt an edited target.
use super::*;
use laravel::time::Timestamp;
use std::collections::BTreeSet;

#[derive(db::FromRow)]
struct Existing {
    kind: String,
    source_id: i64,
    position: Option<i32>,
}

pub(super) async fn check_prior(plan: &mut Prepared, old: &str, append: bool) -> laravel::Result<BTreeSet<i64>> {
    let ctx = &plan.context;
    let connection = ctx.connection;
    let existing = db::query!(
        "SELECT kind,source_id,position FROM sync_graph_content WHERE connection_id={connection} FOR UPDATE"
    )
    .select_as::<Existing>()
    .await?
    .into_iter()
    .map(|r| ((r.kind, r.source_id), r.position))
    .collect::<BTreeMap<_, _>>();
    let authors = db::query!(
        "SELECT 'author'::text AS kind,source_id::bigint AS source_id,NULL::integer AS position
        FROM sync_historical_authors WHERE connection_id={connection} FOR UPDATE"
    )
    .select_as::<Existing>()
    .await?
    .into_iter()
    .map(|r| r.source_id)
    .collect::<BTreeSet<_>>();
    let m = &mut plan.manifest;
    let mut additions = BTreeSet::new();
    let mut extra = vec![];
    for (index, user) in std::mem::take(&mut m.users).into_iter().enumerate() {
        if authors.contains(&user.id) {
            m.users.push(user);
        } else {
            // Historical-only people receive no account, assignment or access.
            abort_unless(!append && !ctx.users.contains_key(&user.id), 409)?;
            additions.insert(user.id);
            extra.push((index, user));
        }
    }
    // Project the incoming graph back to the mirrored set. Reconstruct old
    // journal ordinals when the export contains earlier private history.
    let mut more = vec![];
    let mut positions = vec![];
    let mut prior_order = BTreeMap::new();
    for (index, mut row) in std::mem::take(&mut m.content).into_iter().enumerate() {
        let key = (
            row["kind"].as_str().or_abort(422)?.to_owned(),
            row["id"].as_i64().or_abort(422)?,
        );
        if let Some(previous) = existing.get(&key) {
            if let Some(position) = previous {
                let issue = row["issue_id"].as_i64().or_abort(422)?;
                let current = row["position"].as_i64().or_abort(422)?;
                // Only a verified cutover can reindex older journals.
                abort_unless(!append || current == i64::from(*position), 409)?;
                prior_order
                    .entry(issue)
                    .or_insert_with(Vec::new)
                    .push((*position, current));
                positions.push((index, current));
                row["position"] = json!(position);
            }
            m.content.push(row);
        } else {
            abort_unless(!append || matches!(key.0.as_str(), "journal" | "time_entry"), 409)?;
            more.push((index, row));
        }
    }
    // Drop additions and recompute the previous seal. This also binds
    // every retained payload, relationship, grant and the full issue set.
    abort_unless(!append || !more.is_empty(), 409)?;
    for order in prior_order.values_mut() {
        order.sort_unstable();
        abort_unless(order.windows(2).all(|pair| pair[0].1 < pair[1].1), 409)?;
    }
    let versions = plan.evidence.iter().map(|v| &v.version).collect::<Vec<_>>();
    abort_unless(
        m.content.len() == existing.len()
            && m.users.len() == authors.len()
            && digest(&(
                ctx.org,
                ctx.actor,
                connection,
                &*m,
                &plan.bindings,
                versions,
                &plan.memberships,
            )) == old,
        409,
    )?;
    merge(&mut m.users, extra);
    merge(&mut m.content, more);
    for (index, position) in positions {
        m.content[index]["position"] = json!(position);
    }
    Ok(additions)
}

// Merge in linear time without cloning binary payloads or losing array order.
fn merge<T>(base: &mut Vec<T>, more: Vec<(usize, T)>) {
    let mut original = std::mem::take(base).into_iter();
    for (index, value) in more {
        base.extend(original.by_ref().take(index - base.len()));
        base.push(value);
    }
    base.extend(original);
}

pub(super) fn added_author(r: &Evidence, extra: &BTreeSet<i64>) -> bool {
    r.node.key.kind == "author" && r.node.key.id.parse().is_ok_and(|id: i64| extra.contains(&id))
}

pub(super) async fn verify_baseline(
    plan: &mut Prepared,
    req: &Request,
    extra: &BTreeSet<i64>,
) -> laravel::Result<BTreeMap<i64, String>> {
    let prefix = plan.evidence.len();
    project::verify_issues(plan).await?;
    let mut before = BTreeMap::new();
    for record in &plan.evidence {
        let expected = if added_author(record, extra) {
            Decision::Create
        } else {
            Decision::Unchanged
        };
        abort_unless(super::super::preview(record, req, &record.node).await? == expected, 409)?;
        if record.node.key.kind == "issue" {
            before.insert(record.target.id, record.version.clone());
        }
    }
    plan.evidence.truncate(prefix);
    Ok(before)
}

pub(super) async fn timestamps(ctx: &Context, proof: &Cutover<'_>) -> laravel::Result<()> {
    abort_unless(ctx.issues.len() == proof.times.len(), 409)?;
    let connection = ctx.connection;
    for (source, times) in proof.times {
        let id = *ctx.issues.get(source).or_abort(409)?;
        let key = source.to_string();
        let created: Timestamp = times.created_on;
        let updated: Timestamp = times.updated_on;
        let n = db::query!(
            "UPDATE issues i SET created_at={created},updated_at={updated}
            FROM sync_issue_origins o WHERE o.issue_id=i.id AND i.id={id}
            AND o.connection_id={connection} AND o.source_id={key}"
        )
        .update()
        .await?;
        abort_unless(n == 1, 409)?;
        db::query!("SELECT id FROM issues WHERE id={id} AND created_at={created} AND updated_at={updated}")
            .scalar::<i64>()
            .await?
            .or_abort(409)?;
    }
    Ok(())
}

pub(super) async fn reconcile(
    plan: &mut Prepared,
    proof: Option<&Cutover<'_>>,
    before: &BTreeMap<i64, String>,
    replay: bool,
) -> laravel::Result<()> {
    let connection = plan.context.connection;
    let org = plan.context.org;
    for e in &mut plan.evidence {
        if e.node.key.kind != "issue" {
            continue;
        }
        let source = &e.node.key.id;
        if let Some(proof) = proof {
            let times = proof
                .times
                .get(&source.parse::<i64>().map_err(|_| laravel::abort(409))?)
                .or_abort(409)?;
            e.node.updated_at = Some(times.updated_on);
            e.node.fields.insert("created_on".into(), Field::Time(times.created_on));
            e.node.fields.insert("updated_on".into(), Field::Time(times.updated_on));
        }
        if replay {
            // The approved worklog totals or timestamps can differ from the
            // locked pre-image. CAS only that pre-image; the ledger adapter
            // binds the verified post-image; issue source fields remain
            // unchanged for a history-only REST append.
            let id = e.target.id;
            let prior = before.get(&id).or_abort(409)?;
            let next = &e.version;
            let n = db::query!(
                "UPDATE external_entity_mappings SET target_version={next}
                WHERE organization_id={org} AND connection_id={connection} AND source_entity_type='issue'
                AND source_id={source} AND compasify_entity_type='issue' AND compasify_entity_id={id}
                AND target_version={prior}"
            )
            .update()
            .await?;
            abort_unless(n == 1, 409)?;
        }
    }
    Ok(())
}
