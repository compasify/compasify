//! Conditional field exchange against isolated copies, never a live writer.
//! Only test deployments can open a session. There is no route, external
//! transport, native mutation or way to turn this proof into can_write=true.
use super::{CollaborationSources, Connection, State, digest};
use integration_sync::{
    Field, Key,
    conflict::{Resolution, Strategy, choose, permits},
};
use laravel::{abort_unless, db, prelude::*};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Group {
    Status,
    Labels,
    Comments,
}

/// IDs use the authority of the side they came from. Only new plain, unrestricted
/// comments after enrollment are eligible; imported history is not replayed.
#[derive(Clone, Eq, PartialEq, Serialize)]
pub enum Change<T: Ord> {
    Status(T),
    Labels(BTreeSet<T>),
    Comments(Vec<String>),
}

impl<T: Ord> Change<T> {
    fn group(&self) -> Group {
        match self {
            Self::Status(_) => Group::Status,
            Self::Labels(_) => Group::Labels,
            Self::Comments(_) => Group::Comments,
        }
    }
}

pub type Local = Change<i64>;
pub type Remote = Change<String>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Off,
    Equal,
    Pulled,
    Sent,
    Pending,
    Recovered,
    Review,
}

pub enum Fault {
    None,
    TimeoutBefore,
    TimeoutAfter,
    Concurrent(Remote),
    RevokeBeforeSend,
    DisableBeforeSend,
}

struct Intent {
    op: String,
    generation: u64,
    revision: u64,
    acl: u64,
    value: Remote,
}

struct Pair {
    base: Local,
    local: Local,
    remote: Remote,
    generation: u64,
    enabled: bool,
    revision: u64,
    pending: Option<Intent>,
    receipt: Option<String>,
    sends: usize,
}

impl Pair {
    fn new(map: &Ids, remote: Remote) -> laravel::Result<Self> {
        let base = map.receive(&remote)?;
        Ok(Self {
            local: base.clone(),
            base,
            remote,
            generation: 0,
            enabled: false,
            revision: 0,
            pending: None,
            receipt: None,
            sends: 0,
        })
    }

    fn reversible(&self, source: &Local) -> bool {
        let Local::Comments(original) = &self.base else {
            return true;
        };
        [&self.local, source].iter().all(|value| {
            let Local::Comments(next) = value else { return false };
            next.starts_with(original)
                && next.len() <= original.len() + 1
                && next.len() <= 1000
                && next
                    .last()
                    .is_none_or(|s| !s.trim().is_empty() && s.len() <= 65_536 && !s.contains('\0'))
        })
    }
}

type Dictionary = BTreeMap<String, i64>;
struct Ids {
    statuses: Dictionary,
    labels: Dictionary,
}

impl Ids {
    fn check(&self) -> laravel::Result<()> {
        for entries in [&self.statuses, &self.labels] {
            let mut unique = BTreeSet::new();
            abort_unless(
                entries
                    .iter()
                    .all(|(source, id)| !source.trim().is_empty() && *id > 0 && unique.insert(*id)),
                409,
            )?;
        }
        Ok(())
    }

    fn receive(&self, value: &Remote) -> laravel::Result<Local> {
        Ok(match value {
            Change::Status(id) => Local::Status(*self.statuses.get(id).or_abort(409)?),
            Change::Labels(ids) => Local::Labels(
                ids.iter()
                    .map(|id| self.labels.get(id).copied().or_abort(409))
                    .collect::<laravel::Result<_>>()?,
            ),
            Change::Comments(bodies) => Local::Comments(bodies.clone()),
        })
    }

    fn send(&self, value: &Local) -> laravel::Result<Remote> {
        let resolve = |entries: &Dictionary, local: &i64| {
            entries
                .iter()
                .find_map(|(source, id)| (id == local).then(|| source.clone()))
                .or_abort(409)
        };
        Ok(match value {
            Change::Status(id) => Remote::Status(resolve(&self.statuses, id)?),
            Change::Labels(ids) => Remote::Labels(
                ids.iter()
                    .map(|id| resolve(&self.labels, id))
                    .collect::<laravel::Result<_>>()?,
            ),
            Change::Comments(bodies) => Remote::Comments(bodies.clone()),
        })
    }
}

pub struct Session<'a> {
    connection: &'a Connection,
    state: State,
    key: Key,
    target_id: i64,
    map: Ids,
    fields: BTreeMap<Group, Pair>,
    audience: Option<BTreeSet<i64>>,
    acl: u64,
}

fn isolated() -> laravel::Result<()> {
    let config = laravel::config();
    let sources = config.section::<CollaborationSources>();
    abort_unless(
        sources.environment.as_deref() == Some("testing")
            && sources.rehearsal.as_deref() == Some("sync-fixture-conditional-v1"),
        403,
    )
}

/// Re-read the actual import and reverse lookup under the current authority.
/// An arbitrary fixture ID, ambiguous inverse, stale revision or later native
/// edit cannot inherit a successful enrollment.
async fn baseline(c: &Connection, key: &Key) -> laravel::Result<(State, i64, Remote, Remote)> {
    isolated()?;
    abort_unless(c.provider.supports_rehearsal(), 403)?;
    abort_unless(key.kind == "issue" && key.valid(), 422)?;
    db::transaction(async |_| {
        let catalog = c.source.open(c.actor, false).await?.or_abort(409)?;
        // All issue imports have a clock. A missing committed high water
        // mark also means the last approved reader binding no longer matches.
        abort_unless(catalog.state.high_water.is_some(), 409)?;
        let node = catalog.prior(key).await?;
        let id = catalog.state.connection;
        let org = c.actor.org;
        let source = key.source_id();
        let target = db::query!(
            "SELECT m.compasify_entity_id FROM external_entity_mappings m
             WHERE m.organization_id={org} AND m.connection_id={id} AND m.source_entity_type='issue'
              AND m.source_id={source} AND m.compasify_entity_type='issue'
              AND (SELECT COUNT(*) FROM external_entity_mappings r WHERE r.connection_id=m.connection_id
                  AND r.compasify_entity_type='issue' AND r.compasify_entity_id=m.compasify_entity_id)=1
             FOR SHARE OF m"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        let Some(Field::Text(status)) = node.fields.get("status") else {
            return Err(laravel::abort(409));
        };
        let Some(Field::Set(labels)) = node.fields.get("labels") else {
            return Err(laravel::abort(409));
        };
        let mut ids = BTreeSet::new();
        for label in labels {
            let Field::Text(value) = label else {
                return Err(laravel::abort(409));
            };
            ids.insert(value.clone());
        }
        Ok((
            catalog.state,
            target,
            Remote::Status(status.clone()),
            Remote::Labels(ids),
        ))
    })
    .await
}

impl Connection {
    pub async fn rehearse(&self, key: Key, labels: BTreeMap<String, i64>) -> laravel::Result<Session<'_>> {
        let (state, target_id, status, labels_value) = baseline(self, &key).await?;
        let map = Ids {
            statuses: self.source.mapping.statuses.clone(),
            labels,
        };
        map.check()?;
        let mut fields = BTreeMap::new();
        for value in [status, labels_value, Remote::Comments(vec![])] {
            fields.insert(value.group(), Pair::new(&map, value)?);
        }
        Ok(Session {
            connection: self,
            state,
            key,
            target_id,
            map,
            fields,
            audience: Some(self.source.mapping.readers.clone()),
            acl: 0,
        })
    }
}

impl Session<'_> {
    pub fn enable(&mut self, group: Group, enabled: bool) {
        let pair = self.fields.get_mut(&group).expect("all groups");
        if pair.enabled != enabled {
            pair.generation += 1;
            pair.enabled = enabled;
        }
    }
    pub fn access(&mut self, audience: Option<BTreeSet<i64>>) {
        self.acl += 1;
        self.audience = audience;
    }
    pub fn edit_local(&mut self, value: Local) {
        let group = value.group();
        self.fields.get_mut(&group).expect("all groups").local = value;
    }
    pub fn edit_remote(&mut self, value: Remote) {
        let row = self.fields.get_mut(&value.group()).expect("all groups");
        row.revision += 1;
        row.remote = value;
    }
    pub fn local(&self, group: Group) -> &Local {
        &self.fields[&group].local
    }
    pub fn remote(&self, group: Group) -> &Remote {
        &self.fields[&group].remote
    }
    pub fn sends(&self, group: Group) -> usize {
        self.fields[&group].sends
    }

    pub async fn cycle(&mut self, group: Group, fault: Fault) -> laravel::Result<Outcome> {
        if !self.fields[&group].enabled {
            return Ok(Outcome::Off);
        }
        let (state, target, _, _) = baseline(self.connection, &self.key).await?;
        let readers = &self.connection.source.mapping.readers;
        let audience = self.audience.as_ref().or_abort(403)?;
        abort_unless(
            state == self.state
                && target == self.target_id
                && permits(readers, Some(audience))
                && permits(audience, Some(readers)),
            403,
        )?;
        let row = self.fields.get_mut(&group).or_abort(409)?;
        let source = self.map.receive(&row.remote)?;
        if !row.reversible(&source) {
            return Ok(Outcome::Review);
        }
        if let Some(pending) = &row.pending {
            if pending.acl != self.acl
                || pending.generation != row.generation
                || pending.value != self.map.send(&row.local)?
            {
                return Ok(Outcome::Review);
            }
            if row.receipt.as_ref() == Some(&pending.op) {
                if row.revision != pending.revision + 1 || row.remote != pending.value {
                    return Ok(Outcome::Review);
                }
                row.pending = None;
                row.base = source;
                return Ok(Outcome::Recovered);
            }
            if pending.revision != row.revision {
                return Ok(Outcome::Review);
            }
        } else {
            // Two identical appends can be independent events. Only a
            // matching receipt (above) identifies an echo, never body text.
            if group == Group::Comments && source != row.base && row.local != row.base {
                return Ok(Outcome::Review);
            }
            match choose(Strategy::Queue, &row.base, &source, &row.local, None, None, false) {
                Resolution::Equal => {
                    row.base = source;
                    return Ok(Outcome::Equal);
                }
                Resolution::Source => {
                    row.base = source.clone();
                    row.local = source;
                    return Ok(Outcome::Pulled);
                }
                Resolution::Review => return Ok(Outcome::Review),
                Resolution::Compasify => {}
            }
            let value = self.map.send(&row.local)?;
            let op = digest(&(
                "catalog-return-v1",
                &self.connection.source.binding,
                state,
                &self.key,
                target,
                group,
                row.generation,
                row.revision,
                self.acl,
                &value,
            ));
            row.pending = Some(Intent {
                op,
                generation: row.generation,
                revision: row.revision,
                acl: self.acl,
                value,
            });
        }

        // The simulated provider performs one conditional mutation. No HTTP
        // transport implements this boundary for an unverified provider.
        match &fault {
            Fault::Concurrent(value) => {
                abort_unless(value.group() == group, 422)?;
                row.remote = value.clone();
                row.revision += 1;
            }
            Fault::RevokeBeforeSend => {
                self.audience = None;
                self.acl += 1;
            }
            Fault::DisableBeforeSend => {
                row.enabled = false;
                row.generation += 1;
            }
            _ => {}
        }
        let intent = row.pending.as_ref().or_abort(409)?;
        if !row.enabled
            || intent.generation != row.generation
            || intent.acl != self.acl
            || intent.revision != row.revision
        {
            return Ok(Outcome::Review);
        }
        row.sends += 1;
        if matches!(fault, Fault::TimeoutBefore) {
            return Ok(Outcome::Pending);
        }
        row.remote = intent.value.clone();
        row.revision += 1;
        row.receipt = Some(intent.op.clone());
        if matches!(fault, Fault::TimeoutAfter) {
            return Ok(Outcome::Pending);
        }
        row.pending = None;
        row.base = row.local.clone();
        Ok(Outcome::Sent)
    }
}
