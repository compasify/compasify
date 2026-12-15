//! An interrupted upload may leave authenticated scratch rows, never a
//! partially approved operation. Resume the same hash, table and stable key;
//! the ordinal is only for replaying ordered input, not an identity.
use super::*;
use crate::config::services::app_secret_cipher;
use sync_redmine::snapshot::Verified;

const TABLES: [&str; 13] = [
    "definitions",
    "projects",
    "users",
    "groups",
    "roles",
    "memberships",
    "trackers",
    "statuses",
    "priorities",
    "activities",
    "versions",
    "categories",
    "issues",
];
const MAX_CIPHER: i64 = 256 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct Header {
    graph: Manifest,
    bindings: Bindings,
    authors: String,
    inventory: [usize; 3],
}

struct Fragment {
    table: String,
    key: i64,
    value: Value,
}

impl Fragment {
    fn new(table: &str, key: i64, value: Value) -> Self {
        Self {
            table: table.to_owned(),
            key,
            value,
        }
    }
}

fn split(mut header: Header, times: BTreeMap<i64, IssueTimes>) -> laravel::Result<Vec<Fragment>> {
    let contents = std::mem::take(&mut header.graph.content);
    let mut body = serde_json::to_value(&header.graph).map_err(|_| laravel::abort(422))?;
    let mut rows = Vec::new();
    for table in TABLES.into_iter().chain(["relations"]) {
        for value in std::mem::take(body[table].as_array_mut().or_abort(422)?) {
            let (name, key) = if table == "relations" && value.get("id").is_none() {
                abort_unless(value["relation_type"] == "parent", 422)?;
                ("parent", &value["issue_id"])
            } else {
                (table, &value["id"])
            };
            rows.push(Fragment::new(name, key.as_i64().or_abort(422)?, value));
        }
    }
    for value in contents {
        let table = value["kind"].as_str().or_abort(422)?.to_owned();
        rows.push(Fragment::new(&table, value["id"].as_i64().or_abort(422)?, value));
    }
    for (id, time) in times {
        rows.push(Fragment::new("issue_times", id, json!(time)));
    }
    header.graph = serde_json::from_value(body).map_err(|_| laravel::abort(422))?;
    rows.insert(0, Fragment::new("header", 1, json!(header)));
    abort_unless(rows.len() <= 250_000 && rows.iter().all(|r| r.key > 0), 413)?;
    Ok(rows)
}

fn aad(op: &Operation, ordinal: i64, table: &str, key: i64) -> String {
    format!(
        "snapshot:v1:{}:{}:{}:{}:{}:{}:{table}:{key}:{ordinal}",
        op.organization_id, op.connection_id, op.actor_id, op.id, op.snapshot_hash, op.seal
    )
}

#[derive(db::FromRow)]
struct Stored {
    source_table: String,
    source_key: i64,
    ordinal: i64,
    payload_cipher: String,
}

pub(super) async fn load(op: &Operation) -> laravel::Result<Bundle> {
    let operation = op.id;
    let hash = &op.snapshot_hash;
    let expected = op.expected_rows;
    db::query!(
        "SELECT count(*) FROM sync_snapshot_rows WHERE operation_id={operation} AND snapshot_hash={hash}
        HAVING count(*)={expected} AND sum(octet_length(payload_cipher))<={MAX_CIPHER}"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)?;
    let cipher = app_secret_cipher().map_err(|_| laravel::abort(503))?;
    let mut ordinal = 0i64;
    let mut times = BTreeMap::new();
    let mut header = None;
    let mut body = Value::Null;
    let mut content = Vec::new();
    while ordinal < op.expected_rows {
        let rows = db::query!(
            "SELECT source_table,source_key,ordinal,payload_cipher FROM sync_snapshot_rows
            WHERE operation_id={operation} AND snapshot_hash={hash} AND ordinal>={ordinal}
            ORDER BY ordinal LIMIT 16 FOR SHARE"
        )
        .select_as::<Stored>()
        .await?;
        abort_unless(!rows.is_empty(), 409)?;
        for row in rows {
            let table = row.source_table.as_str();
            let key = row.source_key;
            abort_unless(row.ordinal == ordinal, 409)?;
            let value: Value = cipher
                .decrypt_json(&row.payload_cipher, aad(op, ordinal, table, key).as_bytes())
                .map_err(|_| laravel::abort(409))?;
            if ordinal == 0 {
                abort_unless(table == "header" && key == 1, 409)?;
                let h: Header = serde_json::from_value(value).map_err(|_| laravel::abort(409))?;
                body = json!(h.graph);
                header = Some(h);
            } else {
                match table {
                    "issue_times" => {
                        times.insert(key, serde_json::from_value(value).map_err(|_| laravel::abort(409))?);
                    }
                    "attachment" | "journal" | "time_entry" | "wiki" => content.push(value),
                    "parent" | "relations" => body["relations"].as_array_mut().or_abort(409)?.push(value),
                    name if TABLES.contains(&name) => body[name].as_array_mut().or_abort(409)?.push(value),
                    _ => return Err(laravel::abort(409)),
                }
            }
            ordinal += 1;
        }
    }
    let Header {
        bindings,
        authors,
        inventory,
        ..
    } = header.or_abort(409)?;
    let mut graph: Manifest = serde_json::from_value(body).map_err(|_| laravel::abort(409))?;
    graph.content = content;
    let bundle = Bundle {
        graph,
        bindings,
        times,
        authors,
        inventory,
    };
    abort_unless(bundle.seal(op) == op.seal, 409)?;
    Ok(bundle)
}

#[derive(Serialize)]
pub struct Preview {
    pub operation_id: i64,
    pub ready: bool,
    pub seal: String,
    pub rows: i64,
    pub staged: i64,
    pub active: usize,
    pub deleted: usize,
    pub anonymized: usize,
}

/// Pin before reading stdin and compare inside the staging transaction. The
/// request may have spanned a disable/re-enable or a complete reinstall.
pub async fn preflight(actor: Actor, connection: i64, bindings: &Bindings) -> laravel::Result<String> {
    db::transaction(async |_| {
        let local = bindings.projects.values().copied().collect::<Vec<_>>();
        let pin = super::super::apps::redmine_targets(actor, connection, &local, false).await?;
        Ok(graph::digest(&(actor.org, actor.user, connection, pin, bindings)))
    })
    .await
}
pub async fn stage(
    actor: Actor,
    connection: i64,
    verified: Verified,
    bindings: Bindings,
    limit: usize,
) -> laravel::Result<Preview> {
    let ticket = preflight(actor, connection, &bindings).await?;
    Box::pin(stage_pinned(actor, connection, verified, bindings, limit, &ticket)).await
}
pub async fn stage_pinned(
    actor: Actor,
    connection: i64,
    verified: Verified,
    bindings: Bindings,
    limit: usize,
    ticket: &str,
) -> laravel::Result<Preview> {
    let parts = verified.into_parts();
    abort_unless(
        parts.inactive_users.iter().all(|id| !bindings.users.contains_key(id)),
        403,
    )?;
    let hash = parts.hash;
    let fingerprint = parts.instance_fingerprint;
    let frozen = parts.frozen_at;
    let counts = [
        parts.inventory.active,
        parts.inventory.deleted,
        parts.inventory.anonymized,
    ];
    let org = actor.org;
    let user = actor.user;
    abort_unless(limit > 0, 422)?;
    let (op, rows) = db::transaction(async |_| {
        abort_unless(preflight(actor,connection,&bindings).await?==ticket,409)?;
        let (graph, preview) = Box::pin(graph::snapshot_preview(
            actor,
            connection,
            parts.graph,
            bindings.clone(),
        ))
        .await?;
        let local=bindings.projects.values().copied().collect::<Vec<_>>();
        let (epoch,_)=super::super::apps::redmine_targets(actor,connection,&local,true).await?;
        let bundle = Bundle {
            graph,
            bindings,
            times: parts.issue_times,
            authors: parts.authors_sha256,
            inventory: counts,
        };
        let mut op = Operation {
            app_epoch:Some(epoch),
            id: 0,
            organization_id: org,
            connection_id: connection,
            actor_id: user,
            snapshot_hash: hash.clone(),
            instance_fingerprint: fingerprint.clone(),
            frozen_at: frozen,
            seal: String::new(),
            graph_seal: preview.seal,
            state: "staging".to_string(),
            expected_rows: 0,
        };
        op.seal = bundle.seal(&op);
        verify_origin(&op, &bundle).await?;
        available(connection).await?;
        let rows = split(
            Header {
                graph: bundle.graph,
                bindings: bundle.bindings,
                authors: bundle.authors,
                inventory: counts,
            },
            bundle.times,
        )?;
        let total = rows.len() as i64;
        let graph_seal = &op.graph_seal;
        let seal = &op.seal;
        // Preview already holds the connection lock. Never wait for an
        // existing operation here: chunks, approval and execution lock the
        // operation first. Its approval fields are immutable (migration 26).
        let existing = db::query!(
            "SELECT id,organization_id,connection_id,actor_id,snapshot_hash,instance_fingerprint,
             frozen_at,seal,graph_seal,expected_rows,state,app_epoch FROM sync_snapshot_runs
             WHERE connection_id={connection} AND snapshot_hash={hash} AND seal={seal}"
        )
        .select_one_as::<Operation>()
        .await?;
        if let Some(saved) = existing {
            abort_unless(
                matches!(saved.state.as_str(), "staging" | "ready")
                    && saved.organization_id == org
                    && saved.actor_id == user
                    && saved.instance_fingerprint == fingerprint
                    && saved.frozen_at == frozen
                    && saved.graph_seal == op.graph_seal
                    && saved.expected_rows == total,
                409,
            )?;
            return Ok((saved, rows));
        }
        op.id = db::query!(
            "INSERT INTO sync_snapshot_runs(organization_id,connection_id,actor_id,snapshot_hash,instance_fingerprint,
                frozen_at,seal,graph_seal,expected_rows,state,app_epoch)
            VALUES({org},{connection},{user},{hash},{fingerprint},{frozen},{seal},{graph_seal},{total},'staging',{epoch})
            ON CONFLICT (connection_id,snapshot_hash,seal) DO NOTHING RETURNING id"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        op.expected_rows = total;
        Ok((op, rows))
    })
    .await?;
    let id = op.id;
    let cipher = app_secret_cipher().map_err(|_| laravel::abort(503))?;
    let mut staged = db::query!("SELECT count(*) FROM sync_snapshot_rows WHERE operation_id={id}")
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
    let start = staged as usize;
    let end = rows.len().min(start.saturating_add(limit));
    abort_unless(start <= end, 409)?;
    for batch in rows[start..end].chunks(32) {
        let initial = staged;
        db::transaction(async |_|{
            let current=lock(id).await?;
            abort_unless(current.state=="staging",409)?;
            drain(&current).await?;
            available(connection).await?;
            for (index,row) in batch.iter().enumerate(){
                let ordinal=initial+index as i64;
                let table=&row.table;
                let key=row.key;
                let payload=cipher.encrypt_json(&row.value,aad(&op,ordinal,table,key).as_bytes())
                    .map_err(|_|laravel::abort(503))?;
                db::query!("INSERT INTO sync_snapshot_rows(operation_id,snapshot_hash,source_table,source_key,ordinal,payload_cipher)
                    VALUES({id},{hash},{table},{key},{ordinal},{payload}) ON CONFLICT DO NOTHING").statement().await?;
            }
            Ok(())
        }).await?;
        staged += batch.len() as i64;
    }
    drop(rows);
    let (staged, ready) = db::transaction(async |_| {
        let current = lock(id).await?;
        super::check_app(&current).await?;
        SyncPolicy::authorize(user, org).await?;
        abort_unless(matches!(current.state.as_str(), "staging" | "ready"), 409)?;
        // Another resume can have committed more chunks since our initial
        // count. Report only the durable prefix under the operation lock.
        let count = db::query!("SELECT count(*) FROM sync_snapshot_rows WHERE operation_id={id}")
            .scalar::<i64>()
            .await?
            .or_abort(409)?;
        abort_unless(staged <= count && count <= current.expected_rows, 409)?;
        if count < current.expected_rows {
            abort_unless(current.state == "staging", 409)?;
            drain(&current).await?;
            available(connection).await?;
            return Ok((count, false));
        }
        let bundle = load(&current).await?;
        verify_origin(&current, &bundle).await?;
        available(connection).await?;
        db::query!("UPDATE sync_snapshot_runs SET state='ready' WHERE id={id}")
            .update()
            .await?;
        Ok((count, true))
    })
    .await?;
    Ok(Preview {
        operation_id: id,
        seal: op.seal,
        ready,
        staged,
        rows: op.expected_rows,
        active: counts[0],
        deleted: counts[1],
        anonymized: counts[2],
    })
}
