//! Offline only. The creator submits a pinned, independently retained proof
//! of non-delivery. A different active organization owner confirms the exact
//! operation and hash. Cancellation retains all original evidence.
use super::*;

pub async fn review_absence(
    actor: Actor,
    id: i64,
    operation: i64,
    evidence: &str,
    approve: bool,
) -> laravel::Result<()> {
    abort_unless(integration_sdk::app_manifest::valid_digest(evidence), 422)?;
    let Actor { org, user } = actor;
    db::transaction(async |_|{
        SyncPolicy::authorize(user,org).await?;
        let creator=owner(id).await?;
        abort_unless(creator.org==org,403)?;
        db::query!("SELECT pg_advisory_xact_lock_shared(131313,hashtext('sync-redmine'))").statement().await?;
        db::query!("SELECT id FROM sync_connections WHERE id={id} AND organization_id={org} FOR UPDATE")
            .scalar::<i64>().await?.or_abort(403)?;
        abort_unless(!super::super::apps::live(id).await? && uncertain(id).await?==Some(operation),409)?;
        let sent=db::query!("SELECT sent_hash FROM sync_exchange_intents WHERE id={operation}
          AND connection_id={id} AND state='uncertain' AND sent_hash IS NOT NULL FOR UPDATE").scalar::<String>().await?.or_abort(409)?;
        let event=if approve{
            let submitter=creator.user;
            abort_unless(user!=submitter,403)?;
            SyncPolicy::authorize(submitter,org).await?;
            db::query!("SELECT id FROM organization_members WHERE organization_id={org} AND user_id={user} AND role='owner' FOR SHARE")
                .scalar::<i64>().await?.or_abort(403)?;
            db::query!("SELECT operation FROM sync_absence_reviews WHERE operation={operation}
             AND submitter={submitter} AND evidence={evidence} AND sent_hash={sent}").scalar::<i64>().await?.or_abort(409)?;
            db::query!("UPDATE sync_exchange_intents SET state='cancelled' WHERE id={operation}").update().await?;
            "exchange.absence_confirmed"
        }else{
            abort_unless(user==creator.user,403)?;
            db::query!("INSERT INTO sync_absence_reviews(operation,submitter,evidence,sent_hash)
              VALUES({operation},{user},{evidence},{sent}) ON CONFLICT DO NOTHING RETURNING operation")
              .scalar::<i64>().await?.or_abort(409)?;
            "exchange.absence_submitted"
        };
        AuditLogger::record(org as u64,Some(user as u64),"sync",event,Some("sync_connection"),Some(id as u64),
            "Reviewed external proof of non-delivery",json!({"operation":operation,"evidence":evidence,"sent":sent}),None).await?;
        Ok(())
    }).await
}
