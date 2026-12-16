//! Private ranges and trust roots are system decisions, scoped to one
//! installation and one canonical endpoint. An organization can never
//! promote an ordinary configuration field to a network exception.
use super::super::egress;
use super::*;
use integration_sdk::app_egress::{Policy, origin, validate_policy};

pub(super) async fn set_policy(
    actor: i64,
    installation: i64,
    generation: i64,
    endpoint: String,
    allowlist: Vec<String>,
    ca_pem: Option<String>,
) -> laravel::Result<()> {
    #[derive(db::FromRow)]
    struct Place {
        org: i64,
        scope: i64,
    }
    let app = egress::APP;
    let row = db::query!(
        "SELECT org,scope FROM app_bindings WHERE installation={installation} AND app={app} AND generation={generation}"
    )
    .select_as::<Place>()
    .await?
    .into_iter()
    .next()
    .or_abort(409)?;
    let t = Target {
        org: row.org,
        scope: row.scope,
        app,
    };
    let b = t.binding().await?.or_abort(409)?;
    let v = version(app, b.release).await?;
    // Rotate under a new generation, with no credential in place. An org
    // administrator must explicitly provision it after the trust change.
    abort_unless(
        b.installation == installation
            && b.generation == generation
            && !b.enabled
            && b.secrets.is_empty()
            && egress::available(&v.manifest)
            && origin(&v.manifest, &b.config, 0).ok().as_deref() == Some(endpoint.as_str()),
        409,
    )?;
    let policy = Policy { allowlist, ca_pem };
    validate_policy(&policy).map_err(|_| laravel::abort(422))?;
    let ranges = json!(policy.allowlist).to_string();
    let ca = policy.ca_pem;
    db::query!(
        "INSERT INTO app_http_policies(installation,origin,private_ranges,custom_ca_pem,actor)
        VALUES({installation},{endpoint},{ranges}::text::jsonb,{ca},{actor})
        ON CONFLICT(installation) DO UPDATE SET origin=excluded.origin,private_ranges=excluded.private_ranges,
        custom_ca_pem=excluded.custom_ca_pem,actor=excluded.actor,approved_at=clock_timestamp()"
    )
    .statement()
    .await?;
    lifecycle::persist(t, &b, actor, "http_policy").await
}

#[cfg(feature = "wasm-apps")]
pub(in crate::actions::apps) async fn network_config(
    permit: &integration_sdk::app_grants::Permit,
    decrypt: bool,
) -> laravel::Result<egress::Binding> {
    #[derive(db::FromRow)]
    struct Approval {
        origin: String,
        ranges: String,
        custom_ca_pem: Option<String>,
    }
    let t = Target::new(permit.installation_scope(), egress::APP)?;
    let q = permit.request();
    let b = t.binding().await?.or_abort(409)?;
    let id = b.installation;
    let v = version(t.app, b.release).await?;
    abort_unless(
        q.app_id == egress::APP
            && q.installation_id == id as u64
            && q.generation == b.generation as u64
            && q.digest == v.digest
            && b.enabled
            && b.complete(&v)
            && egress::available(&v.manifest),
        403,
    )?;
    egress::ready(b.release).await?;
    let endpoint = origin(&v.manifest, &b.config, 0).map_err(|_| laravel::abort(409))?;
    let row = db::query!(
        "SELECT origin,private_ranges::text AS ranges,custom_ca_pem FROM app_http_policies
        WHERE installation={id} FOR SHARE"
    )
    .select_as::<Approval>()
    .await?
    .into_iter()
    .next();
    let policy = if let Some(row) = row {
        abort_unless(row.origin == endpoint, 403)?;
        Policy {
            allowlist: parse(&row.ranges)?,
            ca_pem: row.custom_ca_pem,
        }
    } else {
        Policy {
            allowlist: vec![],
            ca_pem: None,
        }
    };
    validate_policy(&policy).map_err(|_| laravel::abort(403))?;
    let token = if decrypt {
        Some(
            configuration::open(t, id, &b.config)
                .await?
                .remove("token")
                .or_abort(409)?,
        )
    } else {
        None
    };
    Ok(egress::Binding {
        manifest: v.manifest,
        origin: endpoint,
        config: b.config,
        policy,
        token,
    })
}
