use crate::actions::sync::{graph::Bindings, snapshot, wizard::Actor};
use laravel::{
    abort_unless,
    console::{Console, command},
};
use sync_redmine::snapshot::{self as reader, Trust};

/// Verify and stage an operator-approved export from stdin. Never starts a cutover.
#[command("redmine:snapshot-stage")]
pub async fn stage(
    organization: i64,
    actor: i64,
    connection: i64,
    #[arg(long, default_value_t = 250000)] max_rows: usize,
    console: &mut Console,
) -> laravel::Result<()> {
    let actor = Actor {
        org: organization,
        user: actor,
    };
    crate::models::SyncPolicy::authorize(actor.user, actor.org).await?;
    let trust: Trust = env("REDMINE_SNAPSHOT_TRUST")?;
    let bindings: Bindings = env("REDMINE_SNAPSHOT_BINDINGS")?;
    let verified = tokio::task::spawn_blocking(move || reader::read(std::io::stdin().lock(), &trust))
        .await
        .map_err(|_| laravel::abort(503))?
        .map_err(|_| laravel::abort(422))?;
    let preview = Box::pin(snapshot::stage(actor, connection, verified, bindings, max_rows)).await?;
    console.line(serde_json::to_string(&preview).map_err(|_| laravel::abort(500))?);
    Ok(())
}

/// Confirm a specific review seal or withdraw an uncommitted operation with restoration verification.
#[command("redmine:snapshot-cutover")]
pub async fn cutover(
    organization: i64,
    actor: i64,
    operation: i64,
    #[arg(long)] seal: String,
    #[arg(long)] confirm: bool,
    #[arg(long)] withdraw: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    abort_unless(confirm != withdraw, 422)?;
    let actor = Actor {
        org: organization,
        user: actor,
    };
    if withdraw {
        snapshot::withdraw(actor, operation, &seal).await?;
        console.line("Withdrawn; no domain writes committed.");
    } else {
        snapshot::dispatch(actor, operation, &seal).await?;
        console.line("Accepted. Verify sync_snapshot_runs.state before switching traffic.");
    }
    Ok(())
}

fn env<T: serde::de::DeserializeOwned>(name: &str) -> laravel::Result<T> {
    let raw = std::env::var(name).map_err(|_| laravel::abort(422))?;
    serde_json::from_str(&raw).map_err(|_| laravel::abort(422))
}

/// Explicitly register an offline-only namespace. Use the existing ID instead for a mirror.
#[command("redmine:snapshot-register")]
pub async fn register(
    organization: i64,
    actor: i64,
    #[arg(long)] confirm: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    abort_unless(confirm, 422)?;
    let trust: Trust = env("REDMINE_SNAPSHOT_TRUST")?;
    let connection = snapshot::register(
        Actor {
            org: organization,
            user: actor,
        },
        &trust.instance_fingerprint,
    )
    .await?;
    console.line(format!("Offline Redmine connection: {connection}"));
    Ok(())
}

/// Inspect a specific operation without reading its source records.
#[command("redmine:snapshot-status")]
pub async fn status(organization: i64, actor: i64, operation: i64, console: &mut Console) -> laravel::Result<()> {
    let summary = snapshot::status(
        Actor {
            org: organization,
            user: actor,
        },
        operation,
    )
    .await?;
    console.line(summary.to_string());
    Ok(())
}
