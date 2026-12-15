//! Shared projection for bounded, read-only catalogs. Network reads are always
//! outside the transaction. No endpoint takes nodes, capabilities or ACLs.
mod domain;
mod inventory;

use super::{Request, graph::digest, wizard::Actor};
use crate::models::{Project, ProjectPolicy, SyncPolicy, User};
use hmac::{Hmac, KeyInit, Mac};
use integration_sdk::SecretCipher;
use integration_sync::{Capabilities, Decision, Key, Mode, Node, Page, Timestamp};
use laravel::{abort_unless, db, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Mapping {
    pub project_id: i64,
    pub tracker_id: i64,
    pub epic_tracker_id: i64,
    pub priority_id: i64,
    pub statuses: BTreeMap<String, i64>,
    /// Operator-reviewed users allowed to receive project-visible content.
    /// The actual organization membership is a conservative upper bound.
    pub readers: BTreeSet<i64>,
}

pub(super) struct Source {
    pub provider: &'static str,
    pub instance: String,
    pub scope: String,
    pub identity: String,
    pub binding: String,
    pub kinds: &'static [&'static str],
    pub mapping: Mapping,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) struct State {
    pub connection: i64,
    revision: i64,
    app_epoch: i64,
    pin: super::apps::Pin,
    pub relink: bool,
    pub high_water: Option<Timestamp>,
}

impl State {
    pub(super) fn committed(self) -> bool {
        !self.relink && self.revision > 0
    }
}

#[derive(Serialize, Clone)]
pub(super) struct Adoption {
    pub job_id: i64,
    pub source_id: String,
    pub issue_id: i64,
    #[serde(skip_serializing)]
    pub version: String,
}

pub(super) struct Catalog<'a> {
    pub state: State,
    source: &'a Source,
    request: Request,
    user: User,
    project: Project,
    guard: String,
    vault: SecretCipher,
    adoptions: BTreeMap<String, Adoption>,
}

async fn authorize(actor: Actor, mapping: &Mapping) -> laravel::Result<(Project, User, String)> {
    let Actor { user, org } = actor;
    SyncPolicy::authorize(user, org).await?;
    // Prevent membership phantoms between the audience check and commit.
    db::query!("SELECT id FROM organizations WHERE id={org} FOR UPDATE")
        .scalar::<i64>()
        .await?
        .or_abort(403)?;
    #[derive(db::FromRow)]
    struct Member {
        user_id: i64,
    }
    let readers: BTreeSet<_> = db::query!(
        "SELECT user_id FROM organization_members
        WHERE organization_id={org} ORDER BY id FOR SHARE"
    )
    .select_as::<Member>()
    .await?
    .into_iter()
    .map(|m| m.user_id)
    .collect();
    abort_unless(readers == mapping.readers && readers.contains(&user), 403)?;
    let pid = mapping.project_id;
    let priority = mapping.priority_id;
    let task = mapping.tracker_id;
    let epic = mapping.epic_tracker_id;
    let guard = db::query!(
        "SELECT md5((to_jsonb(p)-'issue_counter')::text||to_jsonb(t)::text||to_jsonb(e)::text||to_jsonb(q)::text)
         FROM projects p JOIN issue_types t ON t.organization_id=p.organization_id
           AND t.id={task} AND t.hierarchy_level=1 AND NOT t.is_subtask
         JOIN issue_types e ON e.organization_id=p.organization_id
           AND e.id={epic} AND e.hierarchy_level=2 AND NOT e.is_subtask
         JOIN priorities q ON q.organization_id=p.organization_id AND q.id={priority}
         WHERE p.id={pid} AND p.organization_id={org} AND p.archived_at IS NULL
         FOR UPDATE OF p FOR SHARE OF t,e,q"
    )
    .scalar::<String>()
    .await?
    .or_abort(403)?;
    let project = Project::find_or_fail(pid as u64).await?;
    let user = User::find_or_fail(user as u64).await?;
    user.authorize(ProjectPolicy::administer, &project).await?;
    user.authorize(ProjectPolicy::browse, &project).await?;
    user.authorize(ProjectPolicy::create_issues, &project).await?;
    abort_unless(
        project.allows_issue_type(task as u64) && project.allows_issue_type(epic as u64),
        422,
    )?;
    Ok((project, user, guard))
}

impl Source {
    pub(super) async fn token(&self, actor: Actor) -> laravel::Result<String> {
        let pin = super::apps::effective(actor, self.provider, self.mapping.project_id).await?;
        Ok(digest(&("profile-app-v1", &self.binding, pin)))
    }
    pub(super) async fn begin(&self, actor: Actor, token: &str, preview: bool, relink: bool) -> laravel::Result<State> {
        db::transaction(async |_| {
            abort_unless(self.token(actor).await? == token, 409)?;
            let state = self.open(actor, preview).await?.or_abort(409)?.state;
            abort_unless(state.relink == relink && (!relink || preview), 409)?;
            Ok(state)
        })
        .await
    }
    /// Call inside a transaction, including each check immediately before I/O.
    pub async fn open(&self, actor: Actor, create: bool) -> laravel::Result<Option<Catalog<'_>>> {
        let org = actor.org;
        let provider = self.provider;
        let target = self.mapping.project_id;
        // Lifecycle acquires the application lock before creating FK rows.
        // Follow the same order before locking the organization and project.
        let pin = super::apps::effective(actor, provider, target).await?;
        let (project, user, guard) = authorize(actor, &self.mapping).await?;
        let fingerprint = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(self.instance.as_bytes()));
        let row = db::query!(
            "SELECT id, organization_id, provider, instance_fingerprint, can_read, can_write
             FROM sync_connections WHERE organization_id={org}
             AND provider={provider} AND instance_fingerprint={fingerprint} FOR UPDATE"
        )
        .select_one_as::<crate::models::SyncConnection>()
        .await?;
        let mut dormant = None;
        let connection = match row {
            Some(row) => {
                abort_unless(row.can_read && !row.can_write, 403)?;
                let id = row.id;
                let owner = db::query!("SELECT created_by FROM sync_connections WHERE id={id}")
                    .scalar::<i64>()
                    .await?;
                abort_unless(owner == Some(actor.user), 403)?;
                if !super::apps::live(id).await? {
                    let scope = pin.scope;
                    // A stale link may only be *proposed* for the same destination.
                    // No link upsert or audit until a fresh full read succeeds.
                    dormant=Some(db::query!("SELECT epoch FROM sync_app_links WHERE connection_id={id} AND scope={scope}
                        AND targets - ({target}::bigint::text)=jsonb_build_object() AND jsonb_exists(targets,{target}::bigint::text) FOR SHARE")
                        .scalar::<i64>().await?.or_abort(403)?);
                }
                row.id
            }
            None if !create => return Ok(None),
            None => {
                let id = super::insert(
                    actor.user,
                    org,
                    provider,
                    &self.instance,
                    Capabilities {
                        read: true,
                        write: false,
                    },
                )
                .await?;
                super::apps::attach(actor, id, provider, pin, Some(target), false).await?;
                id
            }
        };
        let app_epoch = if let Some(epoch) = dormant {
            epoch
        } else {
            let epoch = super::apps::current(actor, connection, provider).await?;
            super::apps::check_target(connection, pin, target).await?;
            epoch
        };
        #[derive(db::FromRow)]
        struct Previous {
            id: i64,
            identity: Option<String>,
            binding: Option<String>,
            run_id: Option<i64>,
            high_water: Option<Timestamp>,
            app_epoch: Option<i64>,
        }
        let last = db::query!(
            "SELECT v.id,v.app_epoch, v.rules->>'identity' AS identity, v.rules->>'binding' AS binding, p.run_id, p.high_water
             FROM sync_mapping_revisions v LEFT JOIN sync_runs r ON r.connection_id=v.connection_id
                 AND r.revision_id=v.id AND r.state='completed'
             LEFT JOIN sync_catalog_reports p ON p.run_id=r.id
             WHERE v.connection_id={connection} ORDER BY v.id DESC LIMIT 1"
        )
        .select_one_as::<Previous>()
        .await?;
        if let Some(prior) = &last {
            abort_unless(
                prior.run_id.is_some() && prior.identity.as_ref() == Some(&self.identity),
                409,
            )?;
        }
        let state = State {
            pin,
            relink: dormant.is_some(),
            connection,
            app_epoch,
            revision: last.as_ref().map_or(0, |p| p.id),
            high_water: last
                .filter(|p| {
                    dormant.is_none() && p.app_epoch == Some(app_epoch) && p.binding.as_ref() == Some(&self.binding)
                })
                .and_then(|p| p.high_water),
        };
        let request = Request {
            actor_id: actor.user,
            organization_id: org,
            connection_id: connection,
            revision_id: state.revision,
            scope: self.scope.clone(),
            mode: Mode::Mirror,
        };
        Ok(Some(Catalog {
            state,
            source: self,
            request,
            user,
            project,
            guard,
            vault: crate::config::services::app_secret_cipher().map_err(|_| laravel::abort(503))?,
            adoptions: BTreeMap::new(),
        }))
    }
}

fn signature(manifest: &str) -> laravel::Result<Hmac<sha2::Sha256>> {
    let config = laravel::config();
    let key = config
        .app
        .key
        .as_deref()
        .filter(|k| !k.trim().is_empty())
        .or_abort(503)?;
    let mut mac = Hmac::<sha2::Sha256>::new_from_slice(key.as_bytes()).map_err(|_| laravel::abort(503))?;
    mac.update(b"sync-catalog:approval:v1:");
    mac.update(manifest.as_bytes());
    Ok(mac)
}

pub struct Approval<'a> {
    pub seal: &'a str,
    pub confirm_relinks: bool,
}

impl Catalog<'_> {
    /// Called after complete acquisition, in the same transaction as the
    /// final validation and signed preview. Any further error rolls it back.
    pub(super) async fn relink(&mut self, actor: Actor) -> laravel::Result<()> {
        if self.state.relink {
            self.state.app_epoch = super::apps::attach(
                actor,
                self.state.connection,
                self.source.provider,
                self.state.pin,
                Some(self.source.mapping.project_id),
                true,
            )
            .await?;
            self.state.relink = false;
        }
        Ok(())
    }
    pub async fn known(&self) -> laravel::Result<BTreeSet<(String, String)>> {
        let connection = self.state.connection;
        #[derive(db::FromRow)]
        struct Known {
            kind: String,
            source_id: String,
        }
        let rows = db::query!(
            "SELECT source_entity_type AS kind, source_id FROM external_entity_mappings
            WHERE connection_id={connection} FOR SHARE"
        )
        .select_as::<Known>()
        .await?;
        Ok(rows.into_iter().map(|r| (r.kind, r.source_id)).collect())
    }

    /// Bind an old native issue only after its import provenance was established.
    /// The locked row also enters the preview seal; no adopt-and-overwrite.
    pub async fn adopt(&mut self, job_id: i64, source_id: String, issue_id: i64) -> laravel::Result<()> {
        let (_, version) = self.issue(issue_id).await?;
        let item = Adoption {
            job_id,
            source_id: source_id.clone(),
            issue_id,
            version,
        };
        abort_unless(self.adoptions.insert(source_id, item).is_none(), 409)
    }

    pub async fn run(
        mut self,
        page: Page,
        incremental: bool,
        approval: Option<Approval<'_>>,
    ) -> laravel::Result<Value> {
        let prior = self.known().await?;
        let nodes = inventory::canonical(page, self.source.kinds, &prior, incremental)?;
        let mut kinds = BTreeMap::new();
        for kind in self.source.kinds {
            kinds.insert(*kind, 0usize);
        }
        for node in &nodes {
            *kinds.get_mut(node.key.kind.as_str()).or_abort(422)? += 1;
        }
        let mut versions = Vec::with_capacity(nodes.len());
        let mut decisions = Vec::with_capacity(nodes.len());
        for node in &nodes {
            self.validate(node).await?;
            let plan = super::item::plan(&self, &self.request, node).await?;
            versions.push(plan.record.map(|r| (r.target.kind, r.target.id, r.version)));
            // Generic sync can skip saving a stale, identical record. Catalog
            // reconciliation requires a receipt in this run for every node.
            // Show the conflict before approval; never regress the ledger.
            decisions.push(if plan.older && plan.decision == Decision::Unchanged {
                Decision::Conflict
            } else {
                plan.decision
            });
        }
        let relinks = self.adoptions.values().collect::<Vec<_>>();
        let targets = relinks.iter().map(|r| &r.version).collect::<Vec<_>>();
        let signed = signature(&digest(&(
            self.state,
            &self.source.binding,
            &self.guard,
            incremental,
            &nodes,
            &versions,
            &decisions,
            &relinks,
            &targets,
        )))?;
        let Some(approval) = approval else {
            let seal = hex::encode(signed.finalize().into_bytes());
            let count = |d| decisions.iter().filter(|v| **v == d).count();
            return Ok(json!({
                "seal":seal,"kinds":kinds,"provider":self.source.provider,"write":false,"full_fidelity":false,"create":count(Decision::Create),"update":count(Decision::Update),
                "unchanged":count(Decision::Unchanged),"conflict":count(Decision::Conflict),
                "error":count(Decision::Error),"total":nodes.len(),"relinks":relinks,
                "incremental":incremental,"coverage":"project_visible_metadata",
            }));
        };
        let seal = approval.seal;
        let bytes = hex::decode(seal).map_err(|_| laravel::abort(409))?;
        signed.verify_slice(&bytes).map_err(|_| laravel::abort(409))?;
        abort_unless(decisions.iter().all(|d| d.advances()), 409)?;
        abort_unless(relinks.is_empty() || approval.confirm_relinks, 403)?;
        let connection = self.state.connection;
        let rules = json!({"identity":self.source.identity,"binding":self.source.binding,"seal":seal,"incremental":incremental,
            "mapping":self.source.mapping,"relinks":relinks});
        self.request.revision_id =
            super::revise(self.request.actor_id, self.request.organization_id, connection, &rules).await?;
        let lease = super::start(&self.request).await?;
        let run_id = lease.run_id;
        let mut position = super::checkpoint(&lease).await?.position;
        // One bounded transaction: cancellation/interruption rolls back even a
        // committed-looking prefix. Only the previous complete boundary resumes.
        for (node, expected) in nodes.iter().zip(decisions) {
            position += 1;
            let cursor = format!("catalog:{run_id}:{position}");
            let step = super::Step {
                position,
                cursor: &cursor,
                node,
            };
            let actual = super::apply(&self, &lease, &step).await?;
            abort_unless(actual == expected, 409)?;
        }
        let report = self.reconcile(&nodes, run_id, incremental).await?;
        let high_water = nodes
            .iter()
            .filter(|n| n.key.kind == "issue")
            .filter_map(|n| n.updated_at)
            .chain(self.state.high_water)
            .max();
        let json = report.to_string();
        db::query!(
            "INSERT INTO sync_catalog_reports(run_id,high_water,report)
                  VALUES({run_id},{high_water},{json}::text::jsonb)"
        )
        .statement()
        .await?;
        super::stop(&lease, position, true).await?;
        Ok(report)
    }
}
