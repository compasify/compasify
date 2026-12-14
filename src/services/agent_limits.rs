//! Cross-worker admission and cost accounting. This does not call model providers.
use laravel::db;
use laravel::prelude::*;

pub const WINDOW_SECONDS: i64 = 3_600;
pub const TOKEN_LIMIT: i64 = 50_000;
const FAILURE_WINDOW: i64 = 300;
const FAILURE_LIMIT: i32 = 5;
const PROBE_SECONDS: i64 = 60;
const ORPHAN_SECONDS: i64 = 600;

#[derive(db::FromRow)]
struct Circuit {
    failures: i32,
    failure_started_at: Option<i64>,
    open_until: Option<i64>,
    probe_until: Option<i64>,
    probe_key: Option<String>,
}

#[derive(db::FromRow)]
struct Reservation {
    project_id: i64,
    account_id: i64,
    operation_key: String,
    window_start: i64,
    upper_bound: i64,
    is_probe: bool,
    settled_at: Option<i64>,
}

#[derive(db::FromRow)]
struct Charge {
    charged: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admission {
    Reserved,
    AlreadyReserved,
    CircuitOpen,
    BudgetExhausted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Success { actual: i64 },
    Failed { actual: Option<i64> },
    Unknown,
    AbortedBeforeIo,
}

fn time() -> i64 {
    laravel::now().timestamp().as_second()
}

fn window(now: i64) -> i64 {
    now.div_euclid(WINDOW_SECONDS) * WINDOW_SECONDS
}

async fn lock_circuit(project: i64, account: i64) -> laravel::Result<Circuit> {
    db::query!(
        "INSERT INTO agent_circuits (project_id,account_id) VALUES ({project},{account}) ON CONFLICT DO NOTHING"
    )
    .insert()
    .await?;
    db::query!(
        "SELECT failures,failure_started_at,open_until,probe_until,probe_key FROM agent_circuits
         WHERE project_id = {project} AND account_id = {account} FOR UPDATE"
    )
    .select_one_as::<Circuit>()
    .await?
    .or_abort(500)
}

fn unavailable(circuit: &Circuit, now: i64) -> bool {
    circuit.open_until.is_some_and(|until| until > now) || circuit.probe_until.is_some_and(|until| until > now)
}

async fn lock_window(project: i64, account: i64, start: i64) -> laravel::Result<i64> {
    db::query!(
        "INSERT INTO agent_budget_windows (project_id,account_id,window_start)
         VALUES ({project},{account},{start}) ON CONFLICT DO NOTHING"
    )
    .insert()
    .await?;
    let row = db::query!(
        "SELECT charged FROM agent_budget_windows WHERE project_id = {project} AND account_id = {account}
         AND window_start = {start} FOR UPDATE"
    )
    .select_one_as::<Charge>()
    .await?
    .or_abort(500)?;
    Ok(row.charged)
}

async fn adjust_window(project: i64, account: i64, start: i64, delta: i64) -> laravel::Result<()> {
    for account in [0, account] {
        db::query!(
            "UPDATE agent_budget_windows SET charged = charged + {delta}
             WHERE project_id = {project} AND account_id = {account} AND window_start = {start}"
        )
        .update()
        .await?;
    }
    Ok(())
}

async fn audit(project: i64, account: i64, transition: &str, now: i64) -> laravel::Result<()> {
    db::query!(
        "INSERT INTO agent_circuit_audit (project_id,account_id,transition,recorded_at)
         VALUES ({project},{account},{transition},{now})"
    )
    .insert()
    .await?;
    Ok(())
}

/// Called under the claim/command transaction. Refusal must precede attempt
/// counters and effect execution. Checking a budget does not create a reservation.
pub async fn admit_consumer(project: u64, account: u64) -> laravel::Result<()> {
    let project = i64::try_from(project).map_err(|_| laravel::abort(403))?;
    let account = i64::try_from(account).map_err(|_| laravel::abort(403))?;
    let circuit = lock_circuit(project, account).await?;
    let now = time();
    // A switch back to external-only consumption leaves no provider to probe.
    // Keep the breaker in half-open state for the NEXT provider reservation;
    // never let normal delivery acknowledgements close it on a provider's behalf.
    if unavailable(&circuit, now)
        || (circuit.open_until.is_some()
            && db::query!(
                "SELECT subscription_id FROM agent_runner_bindings
                 WHERE project_id = {project} AND account_id = {account} AND enabled LIMIT 1"
            )
            .scalar::<i64>()
            .await?
            .is_some())
    {
        return Err(laravel::abort_with(
            429,
            "Agent circuit is temporarily open; a controlled probe is required.",
        ));
    }
    let start = window(now);
    let project_charge = lock_window(project, 0, start).await?;
    let agent_charge = lock_window(project, account, start).await?;
    laravel::abort_unless(project_charge < TOKEN_LIMIT && agent_charge < TOKEN_LIMIT, 429)
}

/// Must precede provider I/O; only Reserved allows the caller to dispatch.
/// A repeated key never authorizes a second provider call.
pub async fn reserve(project: i64, account: i64, key: &str, upper: i64) -> laravel::Result<Admission> {
    laravel::abort_unless(
        project > 0
            && account > 0
            && (1..=TOKEN_LIMIT).contains(&upper)
            && (1..=96).contains(&key.len())
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.')),
        422,
    )?;
    db::transaction(async |_| {
        let circuit = lock_circuit(project, account).await?;
        let now = time();
        if let Some(row) = db::query!(
            "SELECT project_id,account_id,operation_key,window_start,upper_bound,is_probe,settled_at
             FROM agent_budget_reservations WHERE project_id = {project} AND account_id = {account}
             AND operation_key = {key}"
        ).select_one_as::<Reservation>().await? {
            laravel::abort_unless(row.upper_bound == upper, 409)?;
            return Ok(Admission::AlreadyReserved);
        }
        if unavailable(&circuit, now) {
            return Ok(Admission::CircuitOpen);
        }
        let start = window(now);
        if lock_window(project, 0, start).await? > TOKEN_LIMIT - upper
            || lock_window(project, account, start).await? > TOKEN_LIMIT - upper
        {
            return Ok(Admission::BudgetExhausted);
        }
        let is_probe = circuit.open_until.is_some();
        if is_probe {
            let probe_until = now + PROBE_SECONDS;
            db::query!(
                "UPDATE agent_circuits SET probe_until = {probe_until},probe_key = {key}
                 WHERE project_id = {project} AND account_id = {account}"
            ).update().await?;
            audit(project, account, "half_open_probe", now).await?;
        }
        db::query!(
            "INSERT INTO agent_budget_reservations (project_id,account_id,operation_key,window_start,upper_bound,is_probe,started_at)
             VALUES ({project},{account},{key},{start},{upper},{is_probe},{now})"
        ).insert().await?;
        adjust_window(project, account, start, upper).await?;
        Ok(Admission::Reserved)
    }).await
}

/// Recheck breaker ownership after any wait for the issue, binding or delivery.
/// This only validates an existing reservation; it cannot authorize a replay.
#[cfg(feature = "agent-runtime")]
pub(crate) async fn require_dispatch(project: i64, account: i64, key: &str) -> laravel::Result<()> {
    let circuit = lock_circuit(project, account).await?;
    let row = db::query!(
        "SELECT project_id,account_id,operation_key,window_start,upper_bound,is_probe,settled_at
         FROM agent_budget_reservations WHERE project_id = {project} AND account_id = {account}
           AND operation_key = {key} AND settled_at IS NULL FOR UPDATE"
    )
    .select_one_as::<Reservation>()
    .await?
    .or_abort(409)?;
    let now = time();
    let current = if row.is_probe {
        circuit.probe_key.as_deref() == Some(key) && circuit.probe_until.is_some_and(|until| until > now)
    } else {
        circuit.open_until.is_none() && !unavailable(&circuit, now)
    };
    laravel::abort_unless(current, 409)
}

pub async fn settle(project: i64, account: i64, key: &str, outcome: Outcome) -> laravel::Result<bool> {
    db::transaction(async |_| {
        let circuit = lock_circuit(project, account).await?;
        let now = time();
        let row = db::query!(
            "SELECT project_id,account_id,operation_key,window_start,upper_bound,is_probe,settled_at
             FROM agent_budget_reservations WHERE project_id = {project} AND account_id = {account}
             AND operation_key = {key} FOR UPDATE"
        )
        .select_one_as::<Reservation>()
        .await?
        .or_abort(404)?;
        if row.settled_at.is_some() {
            return Ok(false);
        }
        let (kind, actual) = match outcome {
            Outcome::Success { actual } => ("success", actual),
            Outcome::Failed { actual } => ("failed", actual.unwrap_or(row.upper_bound)),
            Outcome::Unknown => ("unknown", row.upper_bound),
            Outcome::AbortedBeforeIo => ("aborted", 0),
        };
        laravel::abort_unless((0..=1_000_000).contains(&actual), 422)?;
        lock_window(project, 0, row.window_start).await?;
        lock_window(project, account, row.window_start).await?;
        adjust_window(project, account, row.window_start, actual - row.upper_bound).await?;
        db::query!(
            "UPDATE agent_budget_reservations SET actual = {actual},outcome = {kind},settled_at = {now}
             WHERE project_id = {project} AND account_id = {account} AND operation_key = {key}"
        )
        .update()
        .await?;

        let owns_probe = row.is_probe
            && circuit.probe_key.as_deref() == Some(key)
            && circuit.probe_until.is_some_and(|until| until > now);
        if row.is_probe && !owns_probe || circuit.open_until.is_some() && !row.is_probe {
            // A late completion cannot touch newer breaker authority.
            return Ok(true);
        }
        if kind == "aborted" {
            if owns_probe {
                db::query!(
                    "UPDATE agent_circuits SET probe_until = NULL,probe_key = NULL
                     WHERE project_id = {project} AND account_id = {account}"
                )
                .update()
                .await?;
            }
            return Ok(true);
        }
        if kind == "success" {
            db::query!(
                "UPDATE agent_circuits SET failures = 0,failure_started_at = NULL,open_until = NULL,
                   probe_until = NULL,probe_key = NULL WHERE project_id = {project} AND account_id = {account}"
            )
            .update()
            .await?;
            if owns_probe {
                audit(project, account, "closed", now).await?;
            }
        } else {
            let initial = circuit.failure_started_at.filter(|first| now - first < FAILURE_WINDOW);
            let failures = if initial.is_some() {
                circuit.failures.saturating_add(1)
            } else {
                1
            };
            let first = initial.unwrap_or(now);
            let until = (owns_probe || failures >= FAILURE_LIMIT).then_some(now + PROBE_SECONDS);
            db::query!(
                "UPDATE agent_circuits SET failures = {failures},failure_started_at = {first},open_until = {until},
                   probe_until = NULL,probe_key = NULL WHERE project_id = {project} AND account_id = {account}"
            )
            .update()
            .await?;
            if until.is_some() {
                audit(project, account, "opened", now).await?;
            }
        }
        Ok(true)
    })
    .await
}

pub async fn settle_unknown_batch() -> laravel::Result<()> {
    let before = time() - ORPHAN_SECONDS;
    let rows = db::query!(
        "SELECT project_id,account_id,operation_key,window_start,upper_bound,is_probe,settled_at FROM agent_budget_reservations
         WHERE settled_at IS NULL AND started_at <= {before} ORDER BY started_at,project_id,account_id LIMIT 50"
    ).select_as::<Reservation>().await?;
    for row in rows {
        settle(row.project_id, row.account_id, &row.operation_key, Outcome::Unknown).await?;
    }
    Ok(())
}
