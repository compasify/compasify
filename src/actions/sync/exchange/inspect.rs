use super::{Session, hash};
use crate::models::{Issue, IssuePolicy, User};
use integration_sync::conflict::permits;
use laravel::{abort_unless, db, prelude::*};
use std::collections::BTreeSet;
use sync_redmine::bridge::Remote;

#[derive(db::FromRow)]
pub(super) struct Baseline {
    pub issue_id: i64,
    pub source_id: i64,
    pub project_id: i64,
    pub source_project: i64,
    pub subject: String,
    pub status: String,
}

pub(super) struct Live {
    pub issue: Issue,
    pub actor: User,
    pub audience: String,
    pub status: i64,
    pub remote: Remote,
}

pub(super) async fn enrol(s: &Session) -> laravel::Result<()> {
    let id = s.id;
    let rows = db::query!(
        "SELECT b.issue_id,o.source_id::bigint AS source_id,p.project_id,p.source_id AS source_project,
        ''::text AS subject,''::text AS status FROM sync_graph_issues b JOIN sync_issue_origins o
        USING(connection_id,issue_id) JOIN issues i ON i.id=b.issue_id JOIN sync_graph_projects p
        ON p.connection_id=b.connection_id AND p.project_id=i.project_id
        WHERE b.connection_id={id} ORDER BY b.issue_id LIMIT 101 FOR UPDATE OF b,o,i,p"
    )
    .select_as::<Baseline>()
    .await?;
    let count = db::query!(
        "SELECT count(*) FROM external_entity_mappings WHERE connection_id={id}
        AND source_entity_type='issue'"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)?;
    abort_unless((1..=100).contains(&count) && count as usize == rows.len(), 409)?;
    for b in rows {
        let live = inspect(s, &b, "", "all").await?;
        abort_unless(
            live.remote.subject == live.issue.summary && live.remote.status_id == live.status,
            409,
        )?;
        let Baseline {
            issue_id,
            source_id,
            project_id,
            source_project,
            ..
        } = b;
        let subject = hash(&live.issue.summary);
        let status = hash(&live.status.to_string());
        let saved = db::query!(
            "INSERT INTO sync_exchange_baselines
            (connection_id,issue_id,source_id,project_id,source_project,subject,status)
            VALUES({id},{issue_id},{source_id},{project_id},{source_project},{subject},{status})
            ON CONFLICT(connection_id,issue_id) DO UPDATE SET subject=EXCLUDED.subject,status=EXCLUDED.status
            WHERE sync_exchange_baselines.source_id=EXCLUDED.source_id AND
              sync_exchange_baselines.project_id=EXCLUDED.project_id AND
              sync_exchange_baselines.source_project=EXCLUDED.source_project RETURNING issue_id"
        )
        .scalar::<i64>()
        .await?;
        abort_unless(saved == Some(issue_id), 409)?;
    }
    Ok(())
}

// Deliberately narrow: all current organization members must be proven,
// mapped, unsuspended human administrators and each must pass IssuePolicy.
// This makes the upper and lower bounds identical, without relying on group,
// assignee, or project-role grants. Lock parent before enumerating child FKs.
async fn audience(s: &Session, issue: &Issue) -> laravel::Result<BTreeSet<i64>> {
    let org = s.owner.org;
    let id = s.id;
    db::query!("SELECT id FROM organizations WHERE id={org} FOR UPDATE")
        .scalar::<i64>()
        .await?
        .or_abort(403)?;
    #[derive(db::FromRow)]
    struct Member {
        user_id: i64,
        eligible: bool,
    }
    let members = db::query!(
        "SELECT m.user_id, (m.role IN ('admin','owner') AND u.auth_source<>'agent'
         AND u.suspended_at IS NULL) AS eligible FROM organization_members m JOIN users u ON u.id=m.user_id
         WHERE m.organization_id={org} ORDER BY m.id LIMIT 101 FOR SHARE OF m,u"
    )
    .select_as::<Member>()
    .await?;
    abort_unless(
        (1..=100).contains(&members.len()) && members.len() == s.map.users.len(),
        403,
    )?;
    let mut active = BTreeSet::new();
    for m in members {
        abort_unless(m.eligible, 403)?;
        let user = m.user_id;
        let source = *s
            .map
            .users
            .iter()
            .find(|(_, v)| **v == user)
            .map(|(k, _)| k)
            .or_abort(403)?;
        let key = source.to_string();
        db::query!(
            "SELECT e.compasify_entity_id FROM external_entity_mappings e
            JOIN organization_members m ON m.organization_id=e.organization_id AND m.user_id=e.compasify_entity_id
            WHERE e.connection_id={id} AND e.organization_id={org} AND e.compasify_entity_id={user}
            AND e.source_id={key} AND e.source_entity_type='user' AND e.compasify_entity_type='user'
            AND e.target_version=md5(m.id::text||':'||m.role) FOR SHARE OF e"
        )
        .scalar::<i64>()
        .await?
        .or_abort(403)?;
        User::find_or_fail(user as u64)
            .await?
            .authorize(IssuePolicy::view, issue)
            .await?;
        active.insert(source);
    }
    Ok(active)
}

pub(super) async fn inspect(s: &Session, b: &Baseline, op: &str, field: &str) -> laravel::Result<Live> {
    let id = s.id;
    let org = s.owner.org;
    let target = b.issue_id;
    let project = b.project_id;
    let source = b.source_id;
    let key = source.to_string();
    let scope = b.source_project;
    let receipt_only = s.receipt_only;
    abort_unless(s.map.projects.get(&scope) == Some(&project), 409)?;
    db::query!(
        "SELECT i.id FROM issues i JOIN projects p ON p.id=i.project_id
        JOIN sync_issue_origins o ON o.issue_id=i.id
        JOIN external_entity_mappings e ON e.connection_id=o.connection_id AND e.source_id=o.source_id
        JOIN sync_graph_issues g ON g.connection_id=o.connection_id AND g.issue_id=i.id
        JOIN sync_graph_projects gp ON gp.connection_id=g.connection_id AND gp.project_id=p.id
        JOIN sync_redmine_projects rp ON rp.connection_id=gp.connection_id AND rp.project_id=gp.source_id
        JOIN sync_redmine_inventory v ON v.connection_id=rp.connection_id AND v.project_id=rp.project_id
        WHERE i.id={target} AND p.id={project} AND p.archived_at IS NULL AND i.organization_id={org}
        AND p.organization_id={org} AND i.deleted_at IS NULL AND i.archived_at IS NULL AND i.security_level_id IS NULL
        AND o.connection_id={id} AND o.source_id={key} AND gp.source_id={scope} AND v.source_id={source}
        AND ({receipt_only} OR v.verified) AND NOT v.pending_detail AND e.organization_id={org} AND e.compasify_entity_id=i.id
        AND e.source_entity_type='issue' AND e.compasify_entity_type='issue'
        FOR UPDATE OF i FOR SHARE OF p,o,e,g,gp,rp,v"
    )
    .scalar::<i64>()
    .await?
    .or_abort(403)?;
    let issue = Issue::find_or_fail(target as u64).await?;
    let proven = audience(s, &issue).await?;
    let actor = User::find_or_fail(s.owner.user as u64).await?;
    let reviewer = User::find_or_fail(s.reviewer.user as u64).await?;
    let audience = db::query!("SELECT sync_exchange_audience({target})")
        .scalar::<String>()
        .await?
        .or_abort(403)?;
    let status = *s
        .map
        .statuses
        .iter()
        .find(|(_, v)| **v == issue.status_id as i64)
        .map(|(k, _)| k)
        .or_abort(409)?;
    let remote = s.bridge.read(source, op).map_err(|_| laravel::abort(403))?;
    // A renewed principal must never trust the old scan. For readback
    // only, require a fresh receipt and the same exact ACL/instance proof.
    abort_unless(!receipt_only || remote.receipt.is_some(), 403)?;
    let viewers = remote.viewers.as_ref().or_abort(403)?;
    abort_unless(
        remote.id == source
            && remote.project_id == scope
            && remote.version == 1
            && remote.active
            && remote.conditional
            && remote.can_read
            && remote.epoch() > 0
            && s.map.users.get(&remote.actor_id) == Some(&s.owner.user)
            && permits(&proven, Some(viewers))
            && permits(viewers, Some(&proven)),
        403,
    )?;
    for user in [&actor, &reviewer] {
        user.authorize(IssuePolicy::view, &issue).await?;
        if matches!(field, "subject" | "all") {
            user.authorize(IssuePolicy::update, &issue).await?;
            abort_unless(
                (receipt_only || remote.can_subject)
                    && remote.subject == remote.subject.trim()
                    && !remote.subject.is_empty()
                    && remote.subject.chars().count() <= 255
                    && !remote.subject.chars().any(char::is_control),
                403,
            )?;
        }
        if matches!(field, "status" | "all") {
            user.authorize(IssuePolicy::transition, &issue).await?;
            abort_unless(receipt_only || remote.can_status, 403)?;
            for code in [status, remote.status_id] {
                let native = *s.map.statuses.get(&code).or_abort(409)?;
                let source = code.to_string();
                db::query!(
                    "SELECT t.id FROM statuses t JOIN external_entity_mappings e
                    ON e.compasify_entity_id=t.id AND e.organization_id=t.organization_id
                    WHERE t.id={native} AND t.organization_id={org} AND e.connection_id={id}
                    AND e.source_entity_type='status' AND e.source_id={source} AND e.compasify_entity_type='status'
                    AND e.target_version=md5(to_jsonb(t)::text) FOR SHARE OF t,e"
                )
                .scalar::<i64>()
                .await?
                .or_abort(403)?;
            }
        }
        if matches!(field, "note" | "journals" | "all") {
            user.authorize(IssuePolicy::comment, &issue).await?;
            abort_unless(receipt_only || remote.can_note, 403)?;
        }
    }
    Ok(Live {
        issue,
        actor,
        audience,
        status,
        remote,
    })
}
