//! Second pass over canonical source IDs. This is not the fuzzy CSV/Jira link
//! parser: unknown relation names or unsupported delays fail the import.
use std::collections::BTreeMap;

use laravel::{abort_unless, db, prelude::*};
use serde::Deserialize;
use serde_json::Value;

use super::Context;
use crate::actions::issues::dependencies::closes_cycle;
use crate::models::{Issue, IssuePolicy, SyncPolicy, User};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEdge {
    id: Option<i64>,
    issue_id: i64,
    issue_to_id: i64,
    relation_type: String,
    delay: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Edge {
    from: i64,
    to: i64,
    kind: &'static str,
    days: i32,
    id: Option<i64>,
}

impl Edge {
    fn parse(record: &Value) -> laravel::Result<Self> {
        let raw: RawEdge = serde_json::from_value(record.clone()).map_err(|_| laravel::abort(422))?;
        abort_unless(
            raw.issue_id > 0 && raw.issue_to_id > 0 && raw.id.is_none_or(|id| id > 0),
            422,
        )?;
        let (kind, reverse) = match raw.relation_type.as_str() {
            "parent" => ("parent", false), // child -> parent
            "blocks" => ("blocks", false),
            "blocked" | "blocked_by" => ("blocks", true),
            "precedes" => ("precedes", false),
            "follows" => ("precedes", true),
            "duplicates" => ("duplicates", false),
            "duplicated" | "duplicated_by" => ("duplicates", true),
            "relates" => ("relates_to", false),
            "copied_to" => ("copied_to", false),
            "copied_from" => ("copied_to", true),
            _ => return Err(laravel::abort(422)),
        };
        let days = raw.delay.unwrap_or_default();
        abort_unless(
            days == 0 || (kind == "precedes" && compasify_sched::working_day_lag(days).is_ok()),
            422,
        )?;
        let (mut from, mut to) = (raw.issue_id, raw.issue_to_id);
        if reverse {
            std::mem::swap(&mut from, &mut to);
        }
        Ok(Self {
            from,
            to,
            kind,
            days,
            id: raw.id,
        })
    }

    async fn report(self, connection: i64, reason: &str) -> laravel::Result<()> {
        let Self {
            from, to, kind, days, ..
        } = self;
        db::query!(
            "INSERT INTO sync_relation_reports (connection_id, issue_id, issue_to_id, relation_type, delay_days, reason)
             VALUES ({connection}, {from}, {to}, {kind}, {days}, {reason})
             ON CONFLICT (connection_id, issue_id, issue_to_id, relation_type)
             DO UPDATE SET delay_days = EXCLUDED.delay_days, reason = EXCLUDED.reason"
        )
        .statement()
        .await?;
        Ok(())
    }

    async fn apply(self, ctx: &Context, actor: &User) -> laravel::Result<()> {
        let Self {
            from,
            to,
            kind,
            days,
            id,
        } = self;
        let connection = ctx.connection;
        let (Some(&source_id), Some(&target_id)) = (ctx.issues.get(&from), ctx.issues.get(&to)) else {
            return self.report(connection, "out_of_scope").await;
        };
        let source = Issue::find_or_fail(source_id as u64).await?;
        let target = Issue::find_or_fail(target_id as u64).await?;
        actor.authorize(IssuePolicy::view, &source).await?;
        actor.authorize(IssuePolicy::view, &target).await?;
        let parent = kind == "parent";
        if parent {
            actor.authorize(IssuePolicy::update, &source).await?;
        } else {
            actor.authorize(IssuePolicy::link, &source).await?;
        }
        if source_id == target_id {
            return self.report(connection, "cycle").await;
        }

        #[derive(db::FromRow)]
        struct Effect {
            target_id: i64,
            delay_days: i32,
            relation_id: Option<i64>,
        }
        let previous = db::query!(
            "SELECT target_id, delay_days, relation_id FROM sync_relation_effects WHERE connection_id={connection}
             AND issue_id={from} AND issue_to_id={to} AND relation_type={kind} FOR UPDATE"
        )
        .select_one_as::<Effect>()
        .await?;
        let existing = if parent {
            source.parent_id.map(|id| (id as i64, 0))
        } else {
            #[derive(db::FromRow)]
            struct Link {
                id: i64,
                delay_days: i32,
            }
            db::query!(
                "SELECT id, delay_days FROM issue_links WHERE source_issue_id={source_id}
                 AND target_issue_id={target_id} AND link_type={kind} FOR UPDATE"
            )
            .select_one_as::<Link>()
            .await?
            .map(|row| (row.id, row.delay_days))
        };
        if let Some(saved) = previous {
            // Don't resurrect a locally deleted link, overwrite a changed lag or
            // treat a changed source identity as a successful replay.
            return abort_unless(
                saved.relation_id == id
                    && saved.delay_days == days
                    && existing == Some((saved.target_id, days))
                    && (!parent || saved.target_id == target_id),
                409,
            );
        }
        if let Some(source_relation) = id {
            let reused = db::query!(
                "SELECT target_id FROM sync_relation_effects WHERE connection_id={connection}
                 AND relation_id={source_relation}"
            )
            .scalar::<i64>()
            .await?;
            abort_unless(reused.is_none(), 409)?;
        }
        let native_id = if let Some((native, current_delay)) = existing {
            if parent && native != target_id {
                return self.report(connection, "parent_conflict").await;
            }
            if current_delay != days {
                return self.report(connection, "relation_conflict").await;
            }
            native
        } else {
            if parent && source.epic_id.is_some_and(|epic| epic != target.id) {
                return self.report(connection, "parent_conflict").await;
            }
            if matches!(kind, "parent" | "blocks" | "precedes") && closes_cycle(&source, &target, parent).await? {
                return self.report(connection, "cycle").await;
            }
            if parent {
                // Historical import: don't dispatch ordinary issue notifications.
                db::query!(
                    "UPDATE issues SET parent_id={target_id} WHERE id={source_id} AND parent_id IS NULL RETURNING id"
                )
                .scalar::<i64>()
                .await?
                .or_abort(409)?;
                target_id
            } else {
                let creator = ctx.actor;
                db::query!(
                    "INSERT INTO issue_links (source_issue_id, target_issue_id, link_type, delay_days, created_by)
                     VALUES ({source_id}, {target_id}, {kind}, {days}, {creator}) RETURNING id"
                )
                .scalar::<i64>()
                .await?
                .or_abort(409)?
            }
        };
        db::query!(
            "INSERT INTO sync_relation_effects
             (connection_id, issue_id, issue_to_id, relation_type, relation_id, delay_days, target_id)
             VALUES ({connection}, {from}, {to}, {kind}, {id}, {days}, {native_id})"
        )
        .statement()
        .await?;
        db::query!(
            "DELETE FROM sync_relation_reports WHERE connection_id={connection} AND issue_id={from}
             AND issue_to_id={to} AND relation_type={kind}"
        )
        .statement()
        .await?;
        Ok(())
    }
}

/// Validate the full approved source -> native map, including isolated issues,
/// and pin the endpoints until both the graph and its ledger commit together.
async fn aliases(ctx: &Context) -> laravel::Result<()> {
    let org = ctx.org;
    let connection = ctx.connection;
    let issues = serde_json::to_string(&ctx.issues).map_err(|_| laravel::abort(422))?;
    let projects = serde_json::to_string(&ctx.projects).map_err(|_| laravel::abort(422))?;
    let count = db::query!(
        "WITH approved AS (
            SELECT o.* FROM jsonb_each_text({issues}::text::jsonb) m
            JOIN sync_issue_origins o ON o.source_id=m.key AND o.issue_id=m.value::bigint
            JOIN issues i ON i.id=o.issue_id AND i.organization_id={org}
            JOIN projects p ON p.id=i.project_id AND p.organization_id={org}
            WHERE o.connection_id={connection} AND i.deleted_at IS NULL AND i.archived_at IS NULL
              AND p.archived_at IS NULL
              AND p.id IN (SELECT value::bigint FROM jsonb_each_text({projects}::text::jsonb))
            ORDER BY i.id FOR UPDATE OF o, i
         ), inserted AS (
            INSERT INTO sync_redmine_issue_redirects (connection_id, source_id, issue_id)
            SELECT connection_id, source_id, issue_id FROM approved ON CONFLICT DO NOTHING
         ) SELECT count(*) FROM approved"
    )
    .scalar::<i64>()
    .await?;
    abort_unless(count == Some(ctx.issues.len() as i64), 409)
}

/// Runs in the graph transaction. Stabilize input ordering across paginated REST
/// deliveries and unordered snapshots, linking the hierarchy before dependencies.
pub async fn apply(ctx: &Context, input: &[Value]) -> laravel::Result<()> {
    let (org, connection) = (ctx.org, ctx.connection);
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
        "SELECT c.id FROM sync_connections c JOIN organizations o ON o.id=c.organization_id
         WHERE c.id={connection} AND o.id={org} AND c.provider='redmine' AND c.can_read
         FOR NO KEY UPDATE OF o FOR SHARE OF c"
    )
    .scalar::<i64>()
    .await?
    .or_abort(403)?;
    let mut edges = BTreeMap::new();
    for record in input {
        let edge = Edge::parse(record)?;
        if let Some(previous) = edges.insert((edge.kind != "parent", edge.from, edge.to, edge.kind), edge) {
            abort_unless(previous == edge, 409)?;
        }
    }
    aliases(ctx).await?;
    let actor = User::find_or_fail(ctx.actor as u64).await?;
    for edge in edges.into_values() {
        edge.apply(ctx, &actor).await?;
    }
    Ok(())
}
