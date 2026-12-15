//! Historical projections. API and snapshot rows share one transaction, one
//! source namespace and one set of permissions. No imported user is logged in.
mod attribution;
pub(crate) use attribution::Authors;
mod files;
mod history;
mod proof;
mod record;
mod wiki;

use laravel::{abort_unless, db, prelude::*, time::Timestamp};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

use super::Context;
use crate::models::{Issue, IssuePolicy, SyncPolicy, User};

enum Entry<'a> {
    Journal(history::Journal<'a>),
    TimeEntry(history::TimeEntry<'a>),
    Wiki(wiki::Wiki<'a>),
    Attachment(files::Attachment<'a>),
}

struct Row<'a> {
    raw: &'a Value,
    entry: Entry<'a>,
    kind: &'a str,
    id: i64,
    author: i64,
    created: Timestamp,
}

/// Validate historical clocks before signing a preview and again for direct
/// projection. A worklog has two independently persisted source times.
pub(super) fn history_time(raw: &Value) -> laravel::Result<Timestamp> {
    let clock = |field: &str| {
        raw[field]
            .as_str()
            .and_then(|s| s.parse::<Timestamp>().ok())
            .filter(|t| integration_sync::exact_microseconds(*t))
            .or_abort(422)
    };
    if raw["kind"] == "time_entry" {
        clock("started_at")?;
    }
    clock("created_on")
}

impl<'a> Row<'a> {
    fn read(raw: &'a Value) -> laravel::Result<Self> {
        let integer = |key: &str| raw[key].as_i64().filter(|id| *id > 0).or_abort(422);
        let id = integer("id")?;
        let author = integer("author_id")?;
        let kind = raw["kind"].as_str().or_abort(422)?;
        let created = history_time(raw)?;
        let fields = raw
            .as_object()
            .or_abort(422)?
            .iter()
            .filter(|(key, _)| !matches!(key.as_str(), "kind" | "id" | "author_id" | "created_on"))
            .map(|(k, v)| (k.as_str(), v));
        let data = serde::de::value::MapDeserializer::<_, serde_json::Error>::new(fields);
        let entry = match kind {
            "journal" => history::Journal::deserialize(data).map(Entry::Journal),
            "time_entry" => history::TimeEntry::deserialize(data).map(Entry::TimeEntry),
            "wiki" => wiki::Wiki::deserialize(data).map(Entry::Wiki),
            "attachment" => files::Attachment::deserialize(data).map(Entry::Attachment),
            _ => return Err(laravel::abort(422)),
        }
        .map_err(|_| laravel::abort(422))?;
        Ok(Self {
            raw,
            entry,
            kind,
            id,
            author,
            created,
        })
    }
}

/// Check limits before preview serialization or any second copy of a payload.
pub(super) fn budget(input: &[Value]) -> laravel::Result<()> {
    abort_unless(input.len() <= 100_000, 413)?;
    let mut encoded = 0usize;
    for raw in input {
        if raw["kind"] == "attachment" {
            let data = raw["data_base64"].as_str().or_abort(422)?;
            let size = raw["size"].as_u64().or_abort(422)?;
            encoded = encoded.saturating_add(data.len());
            abort_unless(
                (1..=16 * 1024 * 1024).contains(&size) && encoded <= 96 * 1024 * 1024,
                413,
            )?;
            abort_unless(data.len() == (size as usize).div_ceil(3) * 4, 422)?;
        }
    }
    Ok(())
}

pub async fn apply(ctx: &Context, input: &[Value]) -> laravel::Result<()> {
    project(ctx, input, false).await
}

pub(super) async fn apply_verified(ctx: &Context, input: &[Value]) -> laravel::Result<()> {
    project(ctx, input, true).await
}

async fn project(ctx: &Context, input: &[Value], verified: bool) -> laravel::Result<()> {
    if input.is_empty() {
        return Ok(());
    }
    budget(input)?;
    let mut rows = Vec::new();
    let mut seen = BTreeSet::new();
    let mut positions = BTreeSet::new();

    for raw in input {
        let row = Row::read(raw)?;
        abort_unless(seen.insert((row.kind, row.id)), 422)?;
        match &row.entry {
            Entry::Journal(j) => abort_unless(j.position >= 0 && positions.insert((j.issue_id, j.position)), 422)?,
            _ => {}
        }
        rows.push(row);
    }
    // Entries with equal source timestamps keep the source order, not JSON order.
    rows.sort_by_key(|r| {
        (
            r.created,
            match &r.entry {
                Entry::Journal(j) => j.position,
                _ => 0,
            },
            r.id,
        )
    });

    db::transaction(async |_| {
        let org = ctx.org;
        let connection = ctx.connection;
        let user = ctx.actor;
        SyncPolicy::authorize(ctx.actor, org).await?;
        let actor = super::super::wizard::Actor { user: ctx.actor, org };
        super::super::apps::redmine_targets(
            actor,
            connection,
            &ctx.projects.values().copied().collect::<Vec<_>>(),
            false,
        )
        .await?;
        db::query!(
            "SELECT id FROM sync_connections WHERE organization_id={org} AND id={connection}
             AND created_by={user} AND provider='redmine' AND can_read AND NOT can_write FOR UPDATE"
        )
        .scalar::<i64>()
        .await?
        .or_abort(403)?;
        let imported = db::query!("SELECT EXISTS(SELECT 1 FROM sync_graph_imports WHERE connection_id={connection})")
            .scalar::<bool>()
            .await?
            .or_abort(409)?;
        if imported {
            #[derive(db::FromRow)]
            struct Key {
                kind: String,
                source_id: i64,
            }
            let stored =
                db::query!("SELECT kind,source_id FROM sync_graph_content WHERE connection_id={connection} FOR UPDATE")
                    .select_as::<Key>()
                    .await?;
            abort_unless(
                (verified || stored.len() == rows.len())
                    && stored.iter().all(|k| seen.contains(&(k.kind.as_str(), k.source_id))),
                409,
            )?;
        }
        let actor = User::find_or_fail(ctx.actor as u64).await?;
        let mut authors = BTreeMap::new();
        for row in &rows {
            if let std::collections::btree_map::Entry::Vacant(slot) = authors.entry(row.author) {
                slot.insert(author(ctx, row.author).await?);
            }
        }
        if verified && imported {
            record::reindex(ctx, &rows, &authors).await?;
        }
        let pages = wiki::write(ctx, &actor, &rows, &authors).await?;
        let mut totals = BTreeSet::new();
        for row in &rows {
            let who = authors[&row.author];
            match &row.entry {
                Entry::Wiki(_) => {}
                Entry::Journal(j) => history::journal(ctx, &actor, row, who, j).await?,
                Entry::TimeEntry(w) => {
                    totals.insert(history::time_entry(ctx, &actor, row, who, w).await?);
                }
                Entry::Attachment(a) => files::write(ctx, &actor, row, who, a, &pages).await?,
            }
        }
        if verified {
            for row in &rows {
                Box::pin(proof::verify(ctx, row, authors[&row.author], &pages)).await?;
            }
        }
        for issue in totals {
            db::query!(
                "SELECT id FROM issues i WHERE id={issue} AND i.time_spent_minutes =
                 (SELECT COALESCE(SUM(time_spent_minutes),0) FROM worklogs WHERE issue_id=i.id)"
            )
            .scalar::<i64>()
            .await?
            .or_abort(409)?;
        }
        Ok(())
    })
    .await
}

#[derive(Clone, Copy)]
struct Author {
    historical: i64,
    // A native FK when known; technical FK fallback does not confer a login or membership.
    user: i64,
    mapped: bool,
}

async fn author(ctx: &Context, source: i64) -> laravel::Result<Author> {
    let historical = *ctx.authors.get(&source).or_abort(422)?;
    let linked = ctx.users.get(&source).copied();
    let org = ctx.org;
    let connection = ctx.connection;
    let source = source.to_string();
    db::query!(
        "SELECT a.id FROM sync_historical_authors a
        WHERE a.id={historical} AND a.connection_id={connection} AND a.organization_id={org}
          AND a.source_id={source} AND a.display_name<>'' AND a.user_id IS NOT DISTINCT FROM {linked}::bigint
          AND (a.user_id IS NULL OR EXISTS (
            SELECT 1 FROM organization_members m JOIN users u ON u.id=m.user_id
            WHERE m.organization_id={org} AND u.id=a.user_id AND u.auth_source<>'agent' AND u.suspended_at IS NULL
          )) FOR SHARE"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)?;
    Ok(Author {
        historical,
        user: linked.unwrap_or(ctx.actor),
        mapped: linked.is_some(),
    })
}

async fn issue(ctx: &Context, actor: &User, source: i64) -> laravel::Result<Issue> {
    let id = *ctx.issues.get(&source).or_abort(422)?;
    let connection = ctx.connection;
    let org = ctx.org;
    let source = source.to_string();
    let project = db::query!(
        "SELECT i.project_id FROM issues i JOIN sync_issue_origins o ON i.id=o.issue_id
         WHERE o.connection_id={connection} AND o.source_id={source} AND i.id={id}
           AND i.organization_id={org} AND i.deleted_at IS NULL FOR UPDATE OF i,o"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)?;
    abort_unless(ctx.projects.values().any(|p| *p == project), 403)?;
    let issue = Issue::find_or_fail(id as u64).await?;
    actor.authorize(IssuePolicy::view, &issue).await?;
    Ok(issue)
}
