//! Operator-defined and org-managed catalogs. Supports bounded mirror scans
//! and opt-in bi-directional sync (status/labels/comments) for Linear/GitHub/GitLab.
pub mod live;
pub mod rehearsal;

use super::{
    catalog::{Approval, Mapping, Source, State},
    graph::digest,
    wizard::Actor,
};
use crate::config::services::CollaborationSources;
use async_trait::async_trait;
use integration_sync::{Field, Page};
use laravel::{abort_unless, db, prelude::*};
use serde::Deserialize;
use serde_json::{Value, json};
use sync_catalog::{Adapter as _, asana, clickup, monday, openproject, plane, trello, youtrack};

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub alias: String,
    pub actor_id: i64,
    pub organization_id: i64,
    pub mapping: Mapping,
    pub settings: Value,
}

pub struct Fence<'a> {
    actor: Actor,
    source: &'a Source,
    state: State,
}

impl Fence<'_> {
    pub async fn current(&self) -> bool {
        db::transaction(async |_| {
            let now = self.source.open(self.actor, false).await?.or_abort(403)?;
            abort_unless(now.state == self.state, 409)
        })
        .await
        .is_ok()
    }
}

/// Internal testing uses fixture transports, never a request-provided Page.
#[async_trait]
pub trait Reader: Sync {
    async fn read(&self, gate: &Fence<'_>) -> laravel::Result<Page>;
}

// Each provider supplies its own strongly typed client, wire decoder and
// inventory. Generate dispatch only, not a universal HTTP or GraphQL proxy.
macro_rules! providers {
    ($($variant:ident => $name:ident : $adapter:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Provider { $($variant),+ }

        enum Driver { $($variant($adapter::Client)),+ }

        impl Provider {
            pub fn parse(value: &str) -> laravel::Result<Self> {
                match value {
                    $(stringify!($name) => Ok(Self::$variant),)+
                    _ => Err(laravel::abort(404)),
                }
            }

            pub fn name(self) -> &'static str {
                match self { $(Self::$variant => stringify!($name)),+ }
            }

            pub fn kinds(self) -> &'static [&'static str] {
                match self { $(Self::$variant => $adapter::KINDS),+ }
            }

            pub(super) fn profiles(self, config: &CollaborationSources) -> Option<&str> {
                match self { $(Self::$variant => config.$name.as_deref()),+ }
            }

            fn connect(self, raw: Value) -> laravel::Result<Driver> {
                match self {
                    $(Self::$variant => {
                        let settings: $adapter::Settings =
                            serde_json::from_value(raw).map_err(|_| laravel::abort(503))?;
                        let client = $adapter::Client::new(settings).map_err(|_| laravel::abort(503))?;
                        Ok(Driver::$variant(client))
                    }),+
                }
            }
        }

        impl Driver {
            fn coordinates(&self) -> (String, String) {
                match self { $(Self::$variant(client) => (client.instance(), client.scope())),+ }
            }
        }

        #[async_trait]
        impl Reader for Driver {
            async fn read(&self, gate: &Fence<'_>) -> laravel::Result<Page> {
                match self {
                    $(Self::$variant(client) => client.scan(gate).await.map_err(|e| failure(e.code()))),+
                }
            }
        }
    }
}

providers! {
    Linear => linear: sync_linear,
    GitHub => github: sync_github,
    GitLab => gitlab: sync_gitlab,
    Trello => trello: trello,
    Asana => asana: asana,
    ClickUp => clickup: clickup,
    Monday => monday: monday,
    YouTrack => youtrack: youtrack,
    OpenProject => openproject: openproject,
    Plane => plane: plane,
}

macro_rules! gates {
    ($($adapter:ident),+) => {
        $(
            #[async_trait]
            impl $adapter::Gate for Fence<'_> {
                async fn allowed(&self) -> bool {
                    self.current().await
                }
            }
        )+
    }
}
gates!(sync_linear, sync_github, sync_gitlab, sync_catalog);

impl Provider {
    pub fn supports_rehearsal(self) -> bool {
        matches!(self, Self::Linear | Self::GitHub | Self::GitLab)
    }

    pub fn validate_settings(self, raw: &Value) -> laravel::Result<()> {
        let _ = self.connect(raw.clone()).map_err(|_| laravel::abort(422))?;
        Ok(())
    }
}

fn failure(code: &str) -> laravel::Error {
    laravel::abort(match code {
        "permission" => 403,
        "retry_later" | "timeout" | "transport" => 503,
        "unstable_inventory" => 409,
        _ => 422,
    })
}

pub struct Connection {
    provider: Provider,
    actor: Actor,
    source: Source,
    alias: String,
    driver: Driver,
}

impl Profile {
    pub fn connect(self, actor: Actor, provider: Provider) -> laravel::Result<Connection> {
        abort_unless(self.actor_id == actor.user && self.organization_id == actor.org, 404)?;
        abort_unless(
            (1..=48).contains(&self.alias.len())
                && self.alias.as_bytes()[0].is_ascii_lowercase()
                && self
                    .alias
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'),
            422,
        )?;
        abort_unless(self.mapping.project_id > 0, 422)?;
        let driver = provider.connect(self.settings)?;
        let (instance, scope) = driver.coordinates();
        abort_unless(!instance.trim().is_empty() && !scope.trim().is_empty(), 422)?;
        let mut stable = self.mapping.clone();
        stable.readers.clear();
        let identity = digest(&(
            "catalog-v1",
            provider.name(),
            actor.user,
            actor.org,
            &self.alias,
            &instance,
            &scope,
            &stable,
        ));
        let binding = digest(&(&identity, &self.mapping.readers));
        let source = Source {
            provider: provider.name(),
            instance,
            scope: format!("{}:{}", provider.name(), digest(&scope)),
            identity,
            binding,
            kinds: provider.kinds(),
            mapping: self.mapping,
        };
        Ok(Connection {
            provider,
            actor,
            source,
            alias: self.alias,
            driver,
        })
    }
}

impl Connection {
    pub async fn describe(&self) -> laravel::Result<Value> {
        db::transaction(async |_| {
            let previous = self.source.open(self.actor, false).await?;
            Ok(
                json!({"alias":self.alias,"binding":self.source.token(self.actor).await?,"provider":self.provider.name(),
                "target_project_id":self.source.mapping.project_id,"kinds":self.source.kinds,
                "relink":previous.as_ref().is_some_and(|p|p.state.relink),"mirror":previous.is_some_and(|p|p.state.committed()),
                "write":false,"full_fidelity":false}),
            )
        })
        .await
    }

    /// A mirror refresh scans the same complete scope as initial import. This
    /// catches child-only changes without relying on a parent issue timestamp.
    pub async fn run(&self, reader: &impl Reader, binding: &str, seal: Option<&str>) -> laravel::Result<Value> {
        self.run_selection(reader, binding, seal, false).await
    }
    pub async fn run_selection(
        &self,
        reader: &impl Reader,
        binding: &str,
        seal: Option<&str>,
        relink: bool,
    ) -> laravel::Result<Value> {
        let actor = self.actor;
        let source = &self.source;
        let state = source.begin(actor, binding, seal.is_none(), relink).await?;
        let fence = Fence { actor, source, state };
        let page = reader.read(&fence).await?;
        validate_inventory(self.provider, &page)?;
        db::transaction(async |_| {
            let mut catalog = source.open(actor, false).await?.or_abort(409)?;
            abort_unless(catalog.state == state, 409)?;
            catalog.relink(actor).await?;
            let approval = seal.map(|seal| Approval {
                seal,
                confirm_relinks: false,
            });
            Box::pin(catalog.run(page, false, approval)).await
        })
        .await
    }
}

fn validate_inventory(provider: Provider, page: &Page) -> laravel::Result<()> {
    abort_unless(
        page.complete && page.next_cursor.is_none() && page.unresolved.is_empty(),
        422,
    )?;
    for issue in page.nodes.iter().filter(|n| n.key.kind == "issue") {
        abort_unless(
            // Creating an active local copy would undo an archive.
            (provider != Provider::Linear || matches!(issue.fields.get("archived_at"), Some(Field::Null)))
                && issue.updated_at.is_some()
                && matches!(issue.fields.get("status"),Some(Field::Text(s)) if !s.trim().is_empty())
                && (!provider.supports_rehearsal()
                    || matches!(issue.fields.get("labels"),Some(Field::Set(labels)) if labels.iter().all(|v|matches!(v,Field::Text(s) if !s.trim().is_empty())))),
            422,
        )?;
    }
    Ok(())
}

async fn connections(actor: Actor, provider: Provider, alias: Option<&str>) -> laravel::Result<Vec<Connection>> {
    let mut scoped = Vec::new();
    for (row, _) in super::apps::profiles(actor, provider.name(), alias).await? {
        let profile: Profile = serde_json::from_value(row).map_err(|_| laravel::abort(503))?;
        scoped.push(profile.connect(actor, provider)?);
    }
    Ok(scoped)
}

pub async fn list(actor: Actor, provider: Provider) -> laravel::Result<Value> {
    let mut sources = Vec::new();
    for connection in connections(actor, provider, None).await? {
        sources.push(connection.describe().await?);
    }
    Ok(json!({"sources":sources}))
}

pub async fn execute(
    actor: Actor,
    provider: Provider,
    alias: &str,
    binding: &str,
    seal: Option<&str>,
    relink: bool,
) -> laravel::Result<Value> {
    let connection = connections(actor, provider, Some(alias))
        .await?
        .into_iter()
        .find(|c| c.alias == alias)
        .or_abort(404)?;
    Box::pin(connection.run_selection(&connection.driver, binding, seal, relink)).await
}
