use super::{Live, Operation, Session};
use crate::{
    actions::issues::update::update_summary_in_tx,
    services::{
        tiptap,
        workflow_engine::{TransitionInput, WorkflowEngine},
    },
};
use laravel::{abort_unless, db, prelude::*};
use sync_redmine::bridge::Note;

pub(super) fn note_digest(row: &Note) -> String {
    super::super::super::graph::digest(&(row.id, row.author_id, &row.body, row.created_at, &row.origin))
}

/// Never project rich text, hidden metadata, edits or another actor's note
/// through the sandbox's single connector identity.
pub(super) async fn local_note(op: &Operation, live: &Live) -> laravel::Result<String> {
    let comment = op.comment_id.or_abort(409)?;
    let issue = op.issue_id;
    let author = live.actor.id as i64;
    #[derive(db::FromRow)]
    struct Text {
        body_text: String,
        body_json: serde_json::Value,
    }
    let note = db::query!(
        "SELECT body_text,body_json FROM comments c WHERE id={comment} AND issue_id={issue}
        AND author_id={author} AND edited_at IS NULL
        AND NOT EXISTS(SELECT FROM sync_graph_content WHERE comment_id=c.id)
        AND NOT EXISTS(SELECT FROM sync_exchange_notes WHERE comment_id=c.id) FOR UPDATE OF c"
    )
    .select_one_as::<Text>()
    .await?
    .or_abort(409)?;
    abort_unless(
        !note.body_text.trim().is_empty()
            && note.body_text.len() <= 65_536
            && note.body_json == tiptap::plain_text_to_doc(&note.body_text),
        403,
    )?;
    Ok(note.body_text)
}

async fn mark(s: &Session) -> laravel::Result<()> {
    let id = s.id;
    db::query!(
        "UPDATE sync_exchange_modes SET applying=pg_current_xact_id()
       WHERE connection_id={id}"
    )
    .update()
    .await?;
    Ok(())
}

async fn verify(s: &Session, source: i64, epoch: u64) -> laravel::Result<()> {
    abort_unless(s.bridge.read(source, "").is_ok_and(|r| r.epoch() == epoch), 409)?;
    let id = s.id;
    db::query!("UPDATE sync_exchange_modes SET applying=NULL WHERE connection_id={id}")
        .update()
        .await?;
    Ok(())
}

pub(super) async fn field(s: &Session, op: &Operation, mut live: Live) -> laravel::Result<()> {
    mark(s).await?;
    match op.field.as_str() {
        "subject" => {
            abort_unless(
                update_summary_in_tx(&mut live.issue, live.actor.id, &live.remote.subject).await?,
                409,
            )?;
        }
        "status" => {
            let target = *s.map.statuses.get(&live.remote.status_id).or_abort(409)? as u64;
            let input = TransitionInput {
                to_status_id: Some(target),
                ..Default::default()
            };
            let outcome = Box::pin(WorkflowEngine::execute_transition_in_tx(live.issue, &live.actor, input))
                .await
                .map_err(|_| laravel::abort(409))?;
            abort_unless(
                outcome.issue.status_id == target
                    && outcome.created_comment_id.is_none()
                    && !outcome.assignee_changed
                    && outcome.updated_fields.iter().all(|k| k == "status_id"),
                409,
            )?;
        }
        _ => return Err(laravel::abort(422)),
    }
    verify(s, live.remote.id, live.remote.epoch()).await
}

/// The sandbox journal is an additive feed *after* the original mirror.
/// Absence, edits, private notes and foreign origins require reconciliation.
pub(super) async fn journals(s: &Session, op: &Operation, live: &Live) -> laravel::Result<()> {
    let id = s.id;
    let issue = op.issue_id;
    let mut seen = std::collections::BTreeSet::new();
    abort_unless(live.remote.notes.len() <= 1000, 413)?;
    mark(s).await?;
    let floor = super::receipt::journal_floor(id).await?;
    for n in &live.remote.notes {
        abort_unless(n.id > floor, 409)?;
        let source = n.id;
        let author = *s.map.users.get(&n.author_id).or_abort(403)?;
        let digest = note_digest(n);
        let text = &n.body;
        abort_unless(
            source > 0 && seen.insert(source) && !n.private && !text.trim().is_empty() && text.len() <= 65_536,
            403,
        )?;
        #[derive(db::FromRow)]
        struct Existing {
            comment_id: i64,
            digest: String,
            origin: String,
        }
        let saved = db::query!(
            "SELECT comment_id,digest,origin FROM sync_exchange_notes WHERE connection_id={id}
            AND issue_id={issue} AND source_id={source} FOR UPDATE"
        )
        .select_one_as::<Existing>()
        .await?;
        if let Some(record) = saved {
            let comment = record.comment_id;
            abort_unless(
                record.digest == digest && record.origin == n.origin.as_deref().unwrap_or("source"),
                409,
            )?;
            db::query!(
                "SELECT id FROM comments WHERE id={comment} AND issue_id={issue} AND author_id={author}
                AND edited_at IS NULL AND body_text={text} FOR SHARE"
            )
            .scalar::<i64>()
            .await?
            .or_abort(409)?;
            continue;
        }
        // An unacknowledged local append must never be imported as a second note.
        abort_unless(n.origin.is_none(), 409)?;
        let collision = db::query!(
            "SELECT EXISTS(SELECT FROM sync_graph_content WHERE connection_id={id}
            AND kind='journal' AND source_id={source})"
        )
        .scalar::<bool>()
        .await?
        .or_abort(409)?;
        abort_unless(!collision, 409)?;
        let body = tiptap::plain_text_to_doc(text);
        let created = n.created_at;
        let comment = db::query!(
            "INSERT INTO comments(issue_id,author_id,body_json,body_text,created_at,updated_at)
            VALUES({issue},{author},{body}::jsonb,{text},{created},{created}) RETURNING id"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        db::query!(
            "INSERT INTO sync_exchange_notes(connection_id,issue_id,source_id,comment_id,digest,origin)
            VALUES({id},{issue},{source},{comment},{digest},'source')"
        )
        .statement()
        .await?;
        s.audit("exchange.received", Some(op.id), "note").await?;
    }
    let count = db::query!("SELECT count(*) FROM sync_exchange_notes WHERE connection_id={id} AND issue_id={issue}")
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
    abort_unless(seen.len() == count as usize, 409)?;
    verify(s, live.remote.id, live.remote.epoch()).await
}
