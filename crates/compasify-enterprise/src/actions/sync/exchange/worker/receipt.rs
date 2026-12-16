use super::{Operation, Session, hash};
use laravel::{abort_unless, db, prelude::*};
use sync_redmine::bridge::Remote;

pub(super) async fn journal_floor(connection: i64) -> laravel::Result<i64> {
    db::query!(
        "SELECT COALESCE(max(source_id),0) FROM sync_graph_content
        WHERE connection_id={connection} AND kind='journal'"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)
}

// A withdrawn or hidden entry remains a consumed identity. Do not use
// this bound for replay: supplemental rows must still match their own IDs.
pub(super) async fn allocation_floor(connection: i64) -> laravel::Result<i64> {
    let historical = journal_floor(connection).await?;
    let supplemental = db::query!(
        "SELECT COALESCE(max(source_id),0) FROM sync_exchange_notes
        WHERE connection_id={connection}"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)?;
    Ok(historical.max(supplemental))
}

// Confirm the exact typed mutation, not just the current issue body. A later
// change by someone else cannot impersonate an operation or create a note.
async fn acknowledge(s: &Session, op: &Operation, r: &Remote) -> laravel::Result<()> {
    let receipt = r.receipt.as_ref().or_abort(409)?;
    abort_unless(
        receipt.op == op.key(s)
            && receipt.issue_id == r.id
            && receipt.project_id == r.project_id
            && Some(receipt.prior_revision) == op.remote_revision
            && receipt.revision > receipt.prior_revision
            && receipt.revision <= r.revision
            && Some(hex::encode(receipt.checksum())) == op.sent_hash,
        409,
    )?;
    let digest = if op.field == "note" {
        let source = receipt.note_id.or_abort(409)?;
        abort_unless(source > journal_floor(s.id).await?, 409)?;
        let row = r.notes.iter().find(|n| n.id == source).or_abort(409)?;
        abort_unless(
            !row.private
                && row.origin.as_ref() == Some(&receipt.op)
                && row.author_id == r.actor_id
                && Some(hash(&row.body)) == op.original,
            409,
        )?;
        let connection = s.id;
        let issue = op.issue_id;
        let comment = op.comment_id.or_abort(409)?;
        let digest = super::apply::note_digest(row);
        let origin = &receipt.op;
        db::query!(
            "INSERT INTO sync_exchange_notes(connection_id,issue_id,source_id,comment_id,digest,origin)
          VALUES({connection},{issue},{source},{comment},{digest},{origin})"
        )
        .statement()
        .await?;
        String::new()
    } else {
        // subject uses its native text; native status IDs need the pinned mapping.
        let original = op.original.as_ref().or_abort(409)?;
        if op.field == "subject" {
            original.clone()
        } else {
            let code = s
                .map
                .statuses
                .iter()
                .find(|(_, id)| hash(&id.to_string()) == *original)
                .or_abort(409)?
                .0;
            hash(&code.to_string())
        }
    };
    op.settle(s, &digest).await?;
    s.audit("exchange.confirmed", Some(op.id), &op.field).await
}

pub(super) async fn deliver(s: &Session, op: &Operation, first_attempt: bool) -> laravel::Result<()> {
    // If either side is no longer readable leave a durable unresolved intent.
    // It is not eligible for a mode change, a cutover or any blind retry.
    let Ok((base, live)) = db::transaction(async |_| Box::pin(op.current(s)).await).await else {
        return Ok(());
    };
    let remote = &live.remote;
    if remote.receipt.is_some() {
        return acknowledge(s, op, remote).await;
    }
    if !first_attempt {
        return Ok(());
    }
    let id = op.id;
    let fresh = db::transaction(async |_| op.propose(s, &base, &live).await).await;
    use integration_sync::conflict::Resolution;
    if let Ok(p) = fresh
        && ((op.choice.is_none() && p.resolution == Resolution::Compasify)
            || (op.choice.as_deref() == Some("compasify") && p.resolution == Resolution::Review))
        && op.seal.as_ref() == Some(&p.seal)
        && Some(remote.revision) == op.remote_revision
        && Some(hex::encode(p.change.checksum())) == op.sent_hash
    {
        let key = op.key(s);
        let floor = allocation_floor(s.id).await?;
        if s.bridge.send_above(remote, &p.change, &key, floor).is_err() {
            return Ok(());
        }
        if let Ok(after) = s.bridge.read(remote.id, &key)
            && after.receipt.is_some()
        {
            acknowledge(s, op, &after).await?;
        }
    } else {
        // Readback proved absence. Invalidate the attempted proposal; it
        // cannot overwrite a newer local edit or inherit a stale approval.
        let issue = op.issue_id;
        let connection = s.id;
        let field = &op.field;
        db::query!(
            "UPDATE sync_exchange_intents SET state=CASE WHEN {field}<>'note' AND EXISTS(
             SELECT FROM sync_exchange_intents WHERE connection_id={connection} AND issue_id={issue}
              AND field={field} AND id>{id} AND origin='local') THEN 'cancelled' ELSE 'blocked' END,
             sent_hash=NULL,remote_revision=NULL,seal=NULL,choice=NULL,approver=NULL WHERE id={id}"
        )
        .update()
        .await?;
    }
    Ok(())
}
