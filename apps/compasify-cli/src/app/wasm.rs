//! Exercise the very same SDK scenarios used in the native Test Cases suite.
//! The compiled Component can interact only with this invocation's fixture.
use super::{AppManifest, Result, cpk, project};
use app_runtime_wasm::{Fault, Request, invoke, verify};
use compasify_app_sdk::{native::Host, testing::scenarios};
use tokio::sync::mpsc;

// Select a local fixture by ABI only. This never grants registry ownership,
// publication trust, or access to the production host.
fn select_suite(manifest: &AppManifest) -> Result<()> {
    if manifest.contract.entry == "run"
        && manifest.contract.input == "test-cases-command-v1"
        && manifest.contract.output == "test-cases-result-v1"
    {
        return Ok(());
    }
    Err("no SDK parity suite registered for this contract (expected the Test Cases v1 ABI)".into())
}

pub(super) async fn run(manifest: &AppManifest) -> Result<()> {
    select_suite(manifest)?;
    if !project::is_project()? {
        return Err("app test --wasm requires a trusted Cargo project".into());
    }
    let bytes = project::build(manifest)?;
    // Validate the migration snapshots and panel that would ship as well.
    cpk::pack_project(std::path::Path::new("."), manifest, &bytes, None)?;
    let hash = cpk::digest(&bytes);
    verify(&bytes, &hash)
        .await
        .map_err(|_| "Component ABI verification failed")?;
    let suite = scenarios();
    if suite.is_empty() {
        return Err("missing SDK parity scenarios".into());
    }
    let count = suite.len();
    for scenario in suite {
        let (tx, mut rx) = mpsc::channel::<Request>(1);
        let mut host = scenario.host;
        let driver = async {
            while let Some(request) = rx.recv().await {
                if request.reply.send(host.dispatch(request.call)).is_err() {
                    return false;
                }
            }
            host.verified()
        };
        let (actual, complete) = tokio::join!(invoke(&bytes, &hash, scenario.input, tx), driver);
        if !complete || actual != scenario.expected.map_err(Fault::Database) {
            return Err(format!("Wasm parity failed: {}", scenario.name).into());
        }
    }
    println!("{count} SDK scenarios passed via Wasmtime (fixture host); component sha256:{hash}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conformance_suite_matches_the_whole_contract_not_the_publisher_or_id() {
        let app = AppManifest::parse(br#"{"manifest_version":1,"id":"sample-checks","version":"1.0.0","targets":["native","wasm"],"contract":{"entry":"run","input":"test-cases-command-v1","output":"test-cases-result-v1"},"capabilities":["issue:read"]}"#).unwrap();
        select_suite(&app).unwrap();
        let mut different = app.clone();
        different.contract.input = "other".into();
        assert!(select_suite(&different).is_err());
        let mut different = app.clone();
        different.contract.output = "other".into();
        assert!(select_suite(&different).is_err());
        let mut different = app;
        different.contract.entry = "other".into();
        assert!(select_suite(&different).is_err());
    }
}
