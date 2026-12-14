//! Jira profiles are provisioned by the operator. Neither endpoint accepts an
//! arbitrary URL, credential, source graph, destination, actor or capability.
pub mod relink;

use super::{
    catalog::{Approval, Catalog, Mapping, Source, State},
    graph::digest,
    wizard::Actor,
};
use crate::config::services::JiraSources;
use crate::models::SyncPolicy;
use async_trait::async_trait;
use integration_sync::{Field, Key, Node, Page, Timestamp, Visibility};
use laravel::{abort_unless, db, prelude::*};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use sync_jira::{Client, Gate, Settings};

const KINDS: &[&str] = &[
    "project",
    "issue",
    "issue_key",
    "sprint",
    "attachment",
    "comment",
    "worklog",
    "link",
    "custom_field",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub alias: String,
    pub actor_id: i64,
    pub organization_id: i64,
    pub mapping: Mapping,
    pub settings: Settings,
}

impl Profile {
    fn source(&self, actor: Actor) -> laravel::Result<Source> {
        abort_unless(self.organization_id == actor.org && self.actor_id == actor.user, 404)?;
        abort_unless(
            (1..=48).contains(&self.alias.len())
                && self.alias.as_bytes()[0].is_ascii_lowercase()
                && self
                    .alias
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
                && self.settings.project_id > 0,
            422,
        )?;
        let site = sync_jira::normalize_site(&self.settings.base_url).map_err(|_| laravel::abort(422))?;
        let mut stable = self.mapping.clone();
        stable.readers.clear();
        let identity = digest(&(
            "jira-v1",
            actor.user,
            actor.org,
            &self.alias,
            &site,
            self.settings.variant,
            self.settings.project_id,
            &stable,
        ));
        let binding = digest(&(&identity, &self.mapping.readers));
        Ok(Source {
            identity,
            provider: "jira",
            instance: site,
            binding,
            kinds: KINDS,
            scope: format!("jira:project:{}", self.settings.project_id),
            mapping: self.mapping.clone(),
        })
    }

    pub async fn describe(&self, actor: Actor) -> laravel::Result<Value> {
        let source = self.source(actor)?;
        db::transaction(async |_| {
            let previous = source.open(actor, false).await?.and_then(|c| c.state.high_water);
            Ok(
                json!({"alias":self.alias,"variant":self.settings.variant,"project_id":self.settings.project_id,
                "target_project_id":self.mapping.project_id,"binding":source.binding,
                "incremental":previous.is_some()}),
            )
        })
        .await
    }

    /// Both preview and execution reacquire source data. Changes on either side
    /// invalidate approval; no network calls inside a projection transaction.
    pub async fn run(
        &self,
        actor: Actor,
        reader: &impl Reader,
        binding: &str,
        incremental: bool,
        approval: Option<Approval<'_>>,
    ) -> laravel::Result<Value> {
        let source = self.source(actor)?;
        abort_unless(source.binding == binding, 409)?;
        let state =
            db::transaction(async |_| Ok(source.open(actor, approval.is_none()).await?.or_abort(409)?.state)).await?;
        let since = if incremental {
            Some(state.high_water.or_abort(409)?)
        } else {
            None
        };
        let fence = Fence {
            actor,
            source: &source,
            state,
        };
        let mut page = reader.read(&fence, since).await?;
        db::transaction(async |_| {
            let mut catalog = source.open(actor, false).await?.or_abort(409)?;
            abort_unless(catalog.state == state, 409)?;
            let prior = catalog.known().await?;
            let ids = check_scope(&mut page, self.settings.project_id, &prior, incremental)?;
            Box::pin(check_history(&catalog, &mut page, &prior, incremental)).await?;
            if !ids.is_empty() {
                let relinks = relink::candidates(
                    actor,
                    state.connection,
                    &source.instance,
                    self.settings.project_id,
                    self.mapping.project_id,
                    &ids,
                )
                .await?;
                for candidate in relinks {
                    abort_unless(ids.contains(&candidate.source_id), 409)?;
                    catalog
                        .adopt(candidate.job_id, candidate.source_id, candidate.issue_id)
                        .await?;
                }
            }
            Box::pin(catalog.run(page, incremental, approval)).await
        })
        .await
    }
}

pub struct Fence<'a> {
    actor: Actor,
    source: &'a Source,
    state: State,
}

#[async_trait]
impl Gate for Fence<'_> {
    async fn allowed(&self) -> bool {
        db::transaction(async |_| {
            let now = self.source.open(self.actor, false).await?.or_abort(403)?;
            abort_unless(now.state == self.state, 409)
        })
        .await
        .is_ok()
    }
}

/// Server-side injection point for a deterministic transport, never an HTTP input.
#[async_trait]
pub trait Reader: Sync {
    async fn read(&self, gate: &Fence<'_>, since: Option<Timestamp>) -> laravel::Result<Page>;
}

#[async_trait]
impl Reader for Client {
    async fn read(&self, gate: &Fence<'_>, since: Option<Timestamp>) -> laravel::Result<Page> {
        self.scan(gate, since).await.map_err(|e| {
            laravel::abort(match e.code() {
                "permission" => 403,
                "retry_later" | "timeout" | "transport" => 503,
                "unstable_inventory" => 409,
                _ => 422,
            })
        })
    }
}

async fn profiles(actor: Actor) -> laravel::Result<Vec<Profile>> {
    db::transaction(async |_| SyncPolicy::authorize(actor.user, actor.org).await).await?;
    let config = laravel::config();
    let raw = config.section::<JiraSources>();
    let mut profiles: Vec<Profile> =
        serde_json::from_str(raw.profiles.as_deref().unwrap_or("[]")).map_err(|_| laravel::abort(503))?;
    profiles.retain(|p| p.organization_id == actor.org && p.actor_id == actor.user);
    let mut aliases = BTreeSet::new();
    let mut instances = BTreeSet::new();
    for p in &profiles {
        abort_unless(
            aliases.insert(&p.alias) && instances.insert(p.source(actor)?.instance),
            409,
        )?;
    }
    Ok(profiles)
}

pub async fn list(actor: Actor) -> laravel::Result<Value> {
    let mut sources = Vec::new();
    for p in profiles(actor).await? {
        Client::new(p.settings.clone()).map_err(|_| laravel::abort(503))?;
        sources.push(p.describe(actor).await?);
    }
    Ok(json!({"sources":sources}))
}

pub async fn execute(
    actor: Actor,
    alias: &str,
    binding: &str,
    incremental: bool,
    approval: Option<Approval<'_>>,
) -> laravel::Result<Value> {
    let profile = profiles(actor)
        .await?
        .into_iter()
        .find(|p| p.alias == alias)
        .or_abort(404)?;
    let client = Client::new(profile.settings.clone()).map_err(|_| laravel::abort(503))?;
    Box::pin(profile.run(actor, &client, binding, incremental, approval)).await
}

fn numeric(id: &str) -> bool {
    id.parse::<i64>().is_ok_and(|n| n > 0 && n.to_string() == id)
}

/// Independently scanned, thin project inventory. Even delta reads prove prior
/// issue visibility and receive key changes that did not bump issue.updated.
fn check_scope(
    page: &mut Page,
    project: i64,
    prior: &BTreeSet<(String, String)>,
    incremental: bool,
) -> laravel::Result<BTreeSet<String>> {
    abort_unless(
        page.complete && page.next_cursor.is_none() && page.unresolved.is_empty(),
        422,
    )?;
    let mut manifest = None;
    let mut detailed = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for n in &mut page.nodes {
        let id = &n.key.id;
        abort_unless(
            n.key == Key::global(&n.key.kind, id) && numeric(id) && n.visibility == Visibility::Public,
            422,
        )?;
        match n.key.kind.as_str() {
            "project" => {
                abort_unless(*id == project.to_string() && manifest.is_none(), 422)?;
                let Some(Field::Object(map)) = n.fields.remove("manifest") else {
                    return Err(laravel::abort(422));
                };
                manifest = Some(map);
            }
            "issue" => {
                abort_unless(
                    n.updated_at.is_some()
                        && n.fields.get("project") == Some(&Field::Integer(project))
                        && detailed.insert(id.clone()),
                    422,
                )?;
            }
            "issue_key" => return Err(laravel::abort(422)),
            _ => {}
        }
    }
    let manifest = manifest.or_abort(422)?;
    for (kind, id) in prior {
        if kind == "issue" {
            abort_unless(manifest.contains_key(id), 409)?;
        }
    }
    for n in &mut page.nodes {
        if n.key.kind == "issue" {
            let key = n.fields.remove("key").or_abort(422)?;
            abort_unless(manifest.get(&n.key.id) == Some(&key), 409)?;
        }
        if matches!(n.key.kind.as_str(), "attachment" | "worklog" | "comment") {
            let Some(Field::Integer(owner)) = n.fields.get("issue") else {
                return Err(laravel::abort(422));
            };
            abort_unless(detailed.contains(&owner.to_string()), 422)?;
        }
    }
    let mut seen = BTreeSet::new();
    for (id, key) in manifest {
        let Field::Text(key) = key else {
            return Err(laravel::abort(422));
        };
        abort_unless(numeric(&id) && !key.trim().is_empty() && seen.insert(key.clone()), 409)?;
        let fresh = !prior.contains(&("issue".into(), id.clone()));
        abort_unless((incremental && !fresh) || detailed.contains(&id), 409)?;
        if fresh {
            ids.insert(id.clone());
        }
        page.nodes.push(Node {
            key: Key::global("issue_key", &id),
            version: digest(&key),
            updated_at: None,
            fields: [("key".into(), Field::Text(key))].into(),
            visibility: Visibility::Public,
        });
    }
    Ok(ids)
}

/// A detail response is a complete child inventory for its own issue. Do
/// not treat a permission-filtered omission as an empty successful delta.
async fn check_history(
    catalog: &Catalog<'_>,
    page: &mut Page,
    prior: &BTreeSet<(String, String)>,
    incremental: bool,
) -> laravel::Result<()> {
    let project = page.nodes.iter_mut().find(|n| n.key.kind == "project").or_abort(422)?;
    // A different upstream reader can have a different view of old children,
    // even where Jira issue timestamps have not moved.
    let Some(Field::Text(principal)) = project.fields.get("read_principal") else {
        return Err(laravel::abort(422));
    };
    abort_unless(!principal.trim().is_empty(), 422)?;
    if incremental {
        let previous = catalog.prior(&project.key).await?;
        abort_unless(
            previous.fields.get("read_principal") == project.fields.get("read_principal"),
            409,
        )?;
    }
    let Some(Field::Object(clocks)) = project.fields.remove("clocks") else {
        return Err(laravel::abort(422));
    };
    let current = page.nodes.iter().map(|n| (&n.key, n)).collect::<BTreeMap<_, _>>();
    abort_unless(
        clocks.len() == current.keys().filter(|k| k.kind == "issue_key").count(),
        409,
    )?;
    for (id, time) in clocks {
        abort_unless(current.contains_key(&Key::global("issue_key", &id)), 409)?;
        let key = Key::global("issue", &id);
        let updated = match current.get(&key) {
            Some(n) => n.updated_at,
            None => catalog.prior(&key).await?.updated_at,
        };
        abort_unless(time == Field::Time(updated.or_abort(409)?), 409)?;
    }
    for (kind, id) in prior {
        let owners: &[&str] = match kind.as_str() {
            "comment" | "worklog" | "attachment" => &["issue"],
            "link" => &["from", "to"],
            _ => continue,
        };
        let key = Key::global(kind, id);
        let previous = catalog.prior(&key).await?;
        for &owner in owners {
            let Some(Field::Integer(parent)) = previous.fields.get(owner) else {
                return Err(laravel::abort(409));
            };
            if let Some(next) = current.get(&key) {
                abort_unless(next.fields.get(owner) == Some(&Field::Integer(*parent)), 409)?;
            } else {
                abort_unless(!current.contains_key(&Key::global("issue", parent)), 409)?;
            }
        }
    }
    Ok(())
}
