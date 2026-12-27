//! One internal, approval-bound projection for staged API details and snapshots.
//! No public endpoint accepts arbitrary rows, grants access, or triggers cutover.
//! All adapters run inside one transaction. Source omissions are never deletes.
mod bindings;
pub mod content;
mod project;
mod recovery;
pub mod relations;
pub use project::read_fields;

use super::{Domain, Inspection, Record, Request, Step, Target, wizard::Actor};
use crate::models::SyncPolicy;
use async_trait::async_trait;
use integration_sync::{Decision, Field, Key, Mode, Node, Visibility};
use laravel::{abort_unless, db, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use sync_redmine::graph::Manifest;

type Ids = BTreeMap<i64, i64>;

#[derive(Default)]
pub struct Context {
    pub actor: i64,
    pub org: i64,
    pub connection: i64,
    pub projects: Ids,
    pub issues: Ids,
    pub users: Ids,
    pub authors: Ids,
    pub activities: Ids,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Placement {
    Release(i64),
    Sprint(i64),
}

/// Only approved, pre-existing role assignments and active identities can be
/// used. No grant, account creation or email matching is inferred from Redmine.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bindings {
    pub projects: Ids,
    pub users: Ids,
    pub groups: Ids,
    pub roles: Ids,
    pub trackers: Ids,
    pub priorities: Ids,
    pub statuses: Ids,
    pub categories: Ids,
    pub versions: BTreeMap<i64, Placement>,
}

#[derive(Clone)]
pub enum Input {
    /// Supplemental catalog only. Actual issue bodies come from the sealed API inventory.
    Rest(Manifest),
    /// The snapshot reader must verify its archive before constructing the manifest.
    Snapshot(Manifest),
}

#[derive(PartialEq, Eq, Debug, Serialize)]
pub struct Preview {
    /// Binds this approval to the live installation epoch while preserving the
    /// separately replayable content seal used by history reconciliation.
    pub authorization: String,
    pub seal: String,
    pub projects: usize,
    pub issues: usize,
    pub fields: usize,
    pub relations: usize,
    pub content: usize,
}

pub struct Report {
    pub run_id: i64,
    pub context: Context,
    pub unresolved_edges: i64,
    pub replay: bool,
}

pub(super) fn digest(value: &impl Serialize) -> String {
    struct Hash(Sha256);
    impl std::io::Write for Hash {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.update(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut hash = Hash(Sha256::new());
    serde_json::to_writer(&mut hash, value).expect("canonical graph");
    hex::encode(hash.0.finalize())
}

struct Prepared {
    manifest: Manifest,
    context: Context,
    bindings: Bindings,
    evidence: Vec<Evidence>,
    memberships: BTreeMap<i64, Vec<i64>>,
    preview: Preview,
}

async fn prepare(actor: Actor, connection: i64, source: Input, map: Bindings) -> laravel::Result<Prepared> {
    let Actor { user, org } = actor;
    SyncPolicy::authorize(user, org).await?;
    // The same order is used by scan workers (membership, connector, base connection).
    let rest = matches!(&source, Input::Rest(_));
    let mut manifest = match source {
        Input::Rest(m) | Input::Snapshot(m) => m,
    };
    content::budget(&manifest.content)?;
    let projects = map.projects.keys().copied().collect::<Vec<_>>();
    let targets = map.projects.values().copied().collect::<Vec<_>>();
    let grant = super::apps::redmine_targets(actor, connection, &targets, false).await?;
    let bodies = super::redmine::graph_rows(actor, connection, &manifest, &projects, rest).await?;
    db::query!(
        "SELECT id FROM sync_connections WHERE id={connection} AND organization_id={org}
              AND created_by={user} AND provider='redmine' AND can_read AND NOT can_write FOR UPDATE"
    )
    .scalar::<i64>()
    .await?
    .or_abort(404)?;
    if rest {
        manifest = manifest.with_rest(bodies).map_err(|_| laravel::abort(422))?;
    }
    manifest.validate().map_err(|_| laravel::abort(422))?;
    for row in &manifest.content {
        content::history_time(row)?;
    }
    manifest.canonicalize_objects();
    let context = Context {
        actor: user,
        org,
        connection,
        projects: map.projects.clone(),
        users: map.users.clone(),
        ..Default::default()
    };
    let (evidence, memberships) = bindings::check(&context, &manifest, &map).await?;
    let versions = evidence.iter().map(|e| &e.version).collect::<Vec<_>>();
    let seal = digest(&(org, user, connection, &manifest, &map, versions, &memberships));
    let preview = Preview {
        authorization: digest(&(&seal, grant)),
        seal,
        projects: projects.len(),
        issues: manifest.issues.len(),
        fields: manifest.definitions.len(),
        relations: manifest.relations.len(),
        content: manifest.content.len(),
    };
    Ok(Prepared {
        context,
        manifest,
        bindings: map,
        evidence,
        memberships,
        preview,
    })
}

pub async fn preview(actor: Actor, connection: i64, source: Input, map: Bindings) -> laravel::Result<Preview> {
    db::transaction(async |_| Ok(Box::pin(prepare(actor, connection, source, map)).await?.preview)).await
}

pub async fn approve(
    actor: Actor,
    connection: i64,
    source: Input,
    map: Bindings,
    expected: &Preview,
) -> laravel::Result<i64> {
    db::transaction(async |_| {
        let plan = Box::pin(prepare(actor, connection, source, map)).await?;
        abort_unless(plan.preview == *expected, 409)?;
        super::apps::redmine_targets(
            actor,
            connection,
            &plan.bindings.projects.values().copied().collect::<Vec<_>>(),
            true,
        )
        .await?;
        super::revise(
            actor.user,
            actor.org,
            connection,
            &json!({"redmine_graph":plan.preview.seal,"bindings":plan.bindings}),
        )
        .await
    })
    .await
}

/// A normal replay approval is never a grant to expand history. Pin both
/// sides of the enrichment while the connection and prior import are locked.
pub async fn approve_rest_history(
    actor: Actor,
    connection: i64,
    catalog: Manifest,
    map: Bindings,
    expected: &Preview,
) -> laravel::Result<i64> {
    db::transaction(async |_| {
        let plan = Box::pin(prepare(actor, connection, Input::Rest(catalog), map)).await?;
        abort_unless(plan.preview == *expected, 409)?;
        super::apps::redmine_targets(
            actor,
            connection,
            &plan.bindings.projects.values().copied().collect::<Vec<_>>(),
            true,
        )
        .await?;
        let old = db::query!("SELECT seal FROM sync_graph_imports WHERE connection_id={connection} FOR UPDATE")
            .scalar::<String>()
            .await?
            .or_abort(409)?;
        abort_unless(old != expected.seal, 409)?;
        super::revise(
            actor.user,
            actor.org,
            connection,
            &json!({
              "redmine_graph":plan.preview.seal,"bindings":plan.bindings,"append_to":old,
            }),
        )
        .await
    })
    .await
}

pub async fn apply(
    actor: Actor,
    connection: i64,
    revision: i64,
    source: Input,
    map: Bindings,
) -> laravel::Result<Report> {
    project_graph(actor, connection, revision, source, map, None).await
}

/// Only the scoped, approval-bound cutover worker can supply this proof.
pub(super) struct Cutover<'a> {
    pub hash: &'a str,
    pub times: &'a BTreeMap<i64, sync_redmine::snapshot::IssueTimes>,
}

pub(super) async fn snapshot_preview(
    actor: Actor,
    connection: i64,
    source: Manifest,
    map: Bindings,
) -> laravel::Result<(Manifest, Preview)> {
    let p = Box::pin(prepare(actor, connection, Input::Snapshot(source), map)).await?;
    Ok((p.manifest, p.preview))
}

pub(super) async fn project_graph(
    actor: Actor,
    connection: i64,
    revision: i64,
    source: Input,
    map: Bindings,
    cutover: Option<Cutover<'_>>,
) -> laravel::Result<Report> {
    project_checked(actor, connection, revision, source, map, cutover, false).await
}

/// Explicit, separately previewed and approved REST enrichment, not a general
/// overwrite mode. No creator, identity, field, relation, ACL or prior payload
/// can change; new public/private journals and verified companion worklogs only.
/// Normal apply() still requires the exact original manifest on replay.
pub async fn append_rest_history(
    actor: Actor,
    connection: i64,
    revision: i64,
    catalog: Manifest,
    map: Bindings,
) -> laravel::Result<Report> {
    project_checked(actor, connection, revision, Input::Rest(catalog), map, None, true).await
}

async fn project_checked(
    actor: Actor,
    connection: i64,
    revision: i64,
    source: Input,
    map: Bindings,
    cutover: Option<Cutover<'_>>,
    append: bool,
) -> laravel::Result<Report> {
    db::transaction(async |_| {
        let mut plan = Box::pin(prepare(actor, connection, source, map)).await?;
        let seal = &plan.preview.seal;
        let app_epoch = super::apps::current(actor, connection, "redmine").await?;
        let user = actor.user;
        db::query!(
            "SELECT id FROM sync_mapping_revisions WHERE id={revision} AND created_by={user}
             AND connection_id={connection} AND app_epoch={app_epoch} AND rules->>'redmine_graph'={seal}"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        let previous = db::query!("SELECT seal FROM sync_graph_imports WHERE connection_id={connection} FOR UPDATE")
            .scalar::<String>()
            .await?;
        let replay = previous.is_some();
        let mut additions = std::collections::BTreeSet::new();
        let enrichment = cutover.is_some() || append;
        if append {
            // Reject any prior outbound enrollment, even if disabled now. A
            // journal receipt and a REST ID cannot be implicitly conflated.
            abort_unless(replay && cutover.is_none(), 409)?;
            db::query!(
                "SELECT g.connection_id FROM sync_graph_imports g JOIN sync_runs r
                ON r.connection_id=g.connection_id AND r.id=g.run_id
                WHERE g.connection_id={connection} AND r.state='completed' AND r.mode='mirror'
                 AND r.revision_id<{revision}
                 AND EXISTS(SELECT FROM sync_mapping_revisions v WHERE v.connection_id=g.connection_id
                     AND v.id={revision} AND v.rules->>'append_to'=g.seal)
                 AND NOT EXISTS(SELECT FROM sync_exchange_modes WHERE connection_id={connection})
                 AND NOT EXISTS(SELECT FROM sync_relation_reports WHERE connection_id={connection})"
            )
            .scalar::<i64>()
            .await?
            .or_abort(409)?;
        }
        if let Some(old) = previous.as_deref() {
            if enrichment {
                additions = Box::pin(recovery::check_prior(&mut plan, old, append)).await?;
            } else {
                abort_unless(old == seal, 409)?;
            }
        }
        let req = Request {
            connection_id: connection,
            revision_id: revision,
            organization_id: actor.org,
            actor_id: user,
            scope: cutover
                .as_ref()
                .map_or_else(|| "redmine:graph".into(), |c| format!("redmine:snapshot:{}", c.hash)),
            mode: if cutover.is_some() { Mode::Cutover } else { Mode::Mirror },
        };
        let lease = super::start(&req).await?;
        let run = lease.run_id;
        let mut position = super::checkpoint(&lease).await?.position;
        Box::pin(project::materialize(&mut plan, replay, &additions)).await?;
        let before = if replay && enrichment {
            Box::pin(recovery::verify_baseline(&mut plan, &req, &additions)).await?
        } else {
            Default::default()
        };
        Box::pin(relations::apply(&plan.context, &plan.manifest.relations)).await?;
        if enrichment {
            Box::pin(content::apply_verified(&plan.context, &plan.manifest.content)).await?;
            if let Some(proof) = &cutover {
                Box::pin(recovery::timestamps(&plan.context, proof)).await?;
            }
        } else {
            Box::pin(content::apply(&plan.context, &plan.manifest.content)).await?;
        }
        Box::pin(project::verify_issues(&mut plan)).await?;
        if enrichment {
            Box::pin(recovery::reconcile(&mut plan, cutover.as_ref(), &before, replay)).await?;
        }
        // All native rows are now locked, including second-pass mutations. Only
        // verified final versions are eligible for a mapping and a receipt.
        for record in &plan.evidence {
            position += 1;
            let cursor = format!("graph:{run}:{position}");
            let step = Step {
                position,
                cursor: &cursor,
                node: &record.node,
            };
            let result = super::apply(record, &lease, &step).await?;
            let expected = if !replay || recovery::added_author(record, &additions) {
                Decision::Create
            } else if cutover.is_some() && record.node.key.kind == "issue" {
                Decision::Update
            } else {
                Decision::Unchanged
            };
            abort_unless(result == expected, 409)?;
        }
        let count = db::query!("SELECT count(*) FROM external_entity_mappings WHERE connection_id={connection}")
            .scalar::<i64>()
            .await?
            .or_abort(409)?;
        abort_unless(count as usize == plan.evidence.len(), 409)?;
        if !replay {
            let version = &plan.manifest.version;
            let seal = &plan.preview.seal;
            db::query!(
                "INSERT INTO sync_graph_imports(connection_id,seal,source_version,run_id)
                VALUES({connection},{seal},{version},{run})"
            )
            .statement()
            .await?;
        }
        if replay && enrichment {
            let seal = &plan.preview.seal;
            let n = db::query!(
                "UPDATE sync_graph_imports SET seal={seal},run_id={run}
                WHERE connection_id={connection}"
            )
            .update()
            .await?;
            abort_unless(n == 1, 409)?;
        }
        let unresolved_edges =
            db::query!("SELECT count(*) FROM sync_relation_reports WHERE connection_id={connection}")
                .scalar::<i64>()
                .await?
                .or_abort(409)?;
        abort_unless(!enrichment || unresolved_edges == 0, 409)?;
        super::stop(&lease, position, unresolved_edges == 0).await?;
        Ok(Report {
            run_id: run,
            context: plan.context,
            unresolved_edges,
            replay: replay && !append,
        })
    })
    .await
}

struct Evidence {
    connection: i64,
    org: i64,
    node: Node,
    target: Target,
    version: String,
}

impl Context {
    fn evidence(
        &self,
        kind: &str,
        source: i64,
        raw: &impl Serialize,
        target_kind: &str,
        target: i64,
        version: String,
    ) -> Evidence {
        Evidence {
            connection: self.connection,
            org: self.org,
            node: Node {
                key: Key::global(kind, source),
                version: "redmine:graph:v1".into(),
                updated_at: None,
                fields: [("body".into(), Field::Text(digest(raw)))].into(),
                visibility: Visibility::Public,
            },
            target: Target {
                kind: target_kind.into(),
                id: target,
            },
            version,
        }
    }
}

/// The native projection runs first in the *same* transaction. This private
/// adapter can only bind the verified, locked record; it cannot redirect a
/// previous mapping, recreate a missing target or overwrite a local edit.
#[async_trait]
impl Domain for Evidence {
    async fn inspect(&self, req: &Request, node: &Node, mapped: Option<&Target>) -> laravel::Result<Inspection> {
        abort_unless(
            self.org == req.organization_id
                && self.connection == req.connection_id
                && node == &self.node
                && mapped.is_none_or(|t| t == &self.target),
            409,
        )?;
        Ok(Inspection {
            permitted: true,
            record: mapped.map(|_| Record {
                organization_id: self.org,
                target: self.target.clone(),
                version: self.version.clone(),
            }),
        })
    }
    async fn write(&self, req: &Request, node: &Node, mapped: Option<&Target>) -> laravel::Result<Target> {
        abort_unless(
            mapped.is_none()
                || (req.mode == Mode::Cutover
                    && node.key.kind == "issue"
                    && mapped == Some(&self.target)
                    && node.updated_at.is_some()
                    && node == &self.node),
            409,
        )?;
        Ok(self.target.clone())
    }
}
