//! All inserts are made under catalog::lock(app) in a short transaction,
//! never inside the guest or network call. A reservation survives cancellation.
//! Before a mutating send the receipt is already uncertain. A crash cannot
//! convert an unknown remote effect into a replayable operation.
use super::*;
use integration_sdk::app_egress::{Request, Response};

pub(super) async fn reserve(run: i64, ordinal: i32, origin: &str, request: &Request) -> laravel::Result<bool> {
    let destination = i32::from(request.destination);
    let method = request.method.as_str();
    let sent = request.body.len() as i64;
    abort_unless(
        (1..=4).contains(&ordinal)
            && destination == 0
            && matches!(method, "GET" | "POST")
            && sent <= 16_384
            && (method == "POST" || sent == 0),
        422,
    )?;
    let hash = cpk::digest(origin.as_bytes());
    let allowed = db::query!("SELECT app_http_reserve({run},{ordinal},{destination},{hash},{method},{sent})")
        .scalar::<bool>()
        .await?;
    if allowed == Some(true) {
        return Ok(true);
    }
    // Commit a quota refusal instead of rolling it back as an error.
    let limited = db::query!("SELECT NOT budgeted FROM app_http_calls WHERE run_id={run} AND ordinal={ordinal}")
        .scalar::<bool>()
        .await?;
    abort_unless(limited == Some(true), 409)?;
    Ok(false)
}

pub(super) async fn launch(run: i64, ordinal: i32) -> laravel::Result<()> {
    db::query!(
        "UPDATE app_http_calls c SET
        outcome=CASE WHEN c.method='POST' THEN 'uncertain' ELSE 'in_flight' END
        FROM app_runs r WHERE c.run_id={run} AND c.ordinal={ordinal} AND c.outcome='reserved'
        AND c.run_id=r.id AND r.status='running' AND r.deadline>clock_timestamp() RETURNING c.run_id"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)?;
    Ok(())
}

pub(super) async fn delivered(run: i64, ordinal: i32, response: &Response) -> laravel::Result<()> {
    let bytes = response.bytes_received as i64;
    let status = i32::from(response.status);
    db::query!(
        "UPDATE app_http_calls c SET outcome='ok',status_code={status},response_bytes={bytes},
        elapsed_ms=GREATEST(0,EXTRACT(epoch FROM clock_timestamp()-c.started_at)*1000)::bigint
        FROM app_runs r WHERE c.run_id={run} AND c.ordinal={ordinal} AND c.outcome IN ('in_flight','uncertain')
        AND c.run_id=r.id AND r.status='running' AND r.deadline>clock_timestamp() RETURNING c.run_id"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)?;
    Ok(())
}

pub(super) async fn failed(run: i64, ordinal: i32, reason: &'static str) -> laravel::Result<()> {
    db::query!(
        "UPDATE app_http_calls SET outcome=CASE WHEN outcome='uncertain' THEN 'uncertain' ELSE {reason} END,
        elapsed_ms=GREATEST(0,EXTRACT(epoch FROM clock_timestamp()-started_at)*1000)::bigint
        WHERE run_id={run} AND ordinal={ordinal} AND outcome IN ('reserved','in_flight','uncertain')"
    )
    .statement()
    .await?;
    Ok(())
}

pub(super) async fn cancel(run: i64) -> laravel::Result<()> {
    let app = APP;
    db::query!(
        "UPDATE app_runs SET status=CASE WHEN deadline<=clock_timestamp() THEN 'expired' ELSE 'error' END,
        elapsed_ms=GREATEST(0,EXTRACT(epoch FROM clock_timestamp()-started_at)*1000)::bigint
        WHERE id={run} AND app={app} AND status IN ('queued','running')"
    )
    .statement()
    .await?;
    Ok(())
}
