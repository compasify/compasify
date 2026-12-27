use super::*;
use crate::actions::sync::apps::{self, Pin};

#[derive(Clone)]
struct Renewal {
    actor: Actor,
    id: i64,
    installation: i64,
    generation: i64,
    hash: String,
    challenge: String,
}

impl Renewal {
    async fn check(&self) -> laravel::Result<Pin> {
        let c = owned(self.actor, self.id).await?;
        abort_unless(
            c.generation == self.generation && c.instance_fingerprint == self.hash && !c.deferred,
            409,
        )?;
        super::super::snapshot::available(self.id).await?;
        let (pin, challenge) = apps::renewal(self.actor, self.id, self.installation).await?;
        abort_unless(challenge == self.challenge, 409)?;
        Ok(pin)
    }
}

#[async_trait::async_trait]
impl sync_redmine::Gate for Renewal {
    async fn allowed(&self) -> bool {
        db::transaction(async |_| self.check().await).await.is_ok()
    }
}

pub(super) async fn replace(actor: Actor, id: i64, expected: Pin, client: Client) -> laravel::Result<Value> {
    let installation = expected.installation;
    let hash = fingerprint(&client);
    let grant = db::transaction(async |_| {
        let conn = owned(actor, id).await?;
        abort_unless(conn.instance_fingerprint == hash && !conn.deferred, 403)?;
        super::super::snapshot::available(id).await?;
        let (pin, challenge) = apps::renewal(actor, id, installation).await?;
        abort_unless(pin == expected, 409)?;
        Ok(Renewal {
            actor,
            id,
            installation,
            generation: conn.generation,
            hash: hash.clone(),
            challenge,
        })
    })
    .await?;
    let settings = vault()?
        .encrypt_json(client.settings(), binding(actor.org, id, &hash, "settings").as_bytes())
        .map_err(|_| laravel::abort(503))?;
    let client = client.guarded(grant.clone());
    let result = tokio::time::timeout(std::time::Duration::from_secs(90), client.discover())
        .await
        .map_err(|_| laravel::abort(503))?
        .map_err(|_| laravel::abort(403))?;
    db::transaction(async |_| {
        let pin = grant.check().await?;
        let approved = ids(id).await?;
        abort_unless(approved.is_empty() || result.approve(&approved).is_ok(), 403)?;
        let sealed = vault()?
            .encrypt_json(&result, binding(actor.org, id, &hash, "discovery").as_bytes())
            .map_err(|_| laravel::abort(503))?;
        apps::attach(actor, id, "redmine", pin, None, true).await?;
        db::query!(
            "UPDATE sync_redmine_connections SET generation=generation+1,scheduled=false,
            state=CASE WHEN state='paused' THEN 'paused' ELSE 'ready' END,discovery_cipher={sealed},
            settings_cipher={settings},reauth_required=false,upper_bound=NULL,last_full_at=NULL,
            lease_until=NULL,error_code=NULL,retry_at=NULL WHERE connection_id={id}"
        )
        .update()
        .await?;
        // Keep watermarks and IDs, but never advertise another principal's inventory.
        db::query!("UPDATE sync_redmine_inventory SET verified=false,pending_detail=false WHERE connection_id={id}")
            .update()
            .await?;
        Ok(())
    })
    .await?;
    discovery(actor, id).await
}
