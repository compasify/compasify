use laravel::{
    abort_unless,
    console::{Console, command},
};

/// Compare an independently pinned, offline dossier. No DB or remote connector
/// is queried by this command. Structural agreement never authorizes rollout.
#[command("redmine:acceptance-check")]
pub async fn check(console: &mut Console) -> laravel::Result<()> {
    let pin = std::env::var("REDMINE_ACCEPTANCE_SHA256").unwrap_or_default();
    let report = tokio::task::spawn_blocking(move || sync_redmine::acceptance::verify(std::io::stdin().lock(), &pin))
        .await
        .map_err(|_| laravel::abort(503))?;
    let report = match report {
        Ok(report) => report,
        Err(error) => {
            console.line(
                serde_json::json!({
                    "matched":false,"release":false,"live_verified":false,"error":error.code()
                })
                .to_string(),
            );
            return Err(laravel::abort(422));
        }
    };
    // Only the adapter's fixed, aggregate report may leave this process.
    // Never print serde errors, identifiers, supplied digests or source text.
    let matched = report.matched;
    console.line(serde_json::to_string(&report).map_err(|_| laravel::abort(500))?);
    abort_unless(matched, 409)
}
