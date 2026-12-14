//! Only for a trusted Rust checkout: building a local Cargo workspace is not a sandbox.
//! No native application or user-provided runner is loaded by the CLI.
use super::{AppManifest, Result, cpk};
use serde_json::Value;
use std::{fs, io::Read, path::Path, process::Command};

const TARGET: &str = "wasm32-wasip2";

pub(super) fn is_project() -> Result<bool> {
    match fs::symlink_metadata("Cargo.toml") {
        Ok(info) if info.is_file() => Ok(true),
        Ok(_) => Err("expected a regular Cargo.toml".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn cargo(args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("cargo")
        .args(args)
        .args(["--manifest-path", "Cargo.toml", "--locked", "--offline"])
        .env_remove("COMPASIFY_TOKEN")
        .env_remove("COMPASIFY_URL")
        .output()?;
    if !output.status.success() {
        return Err(
            "offline Cargo operation failed: check the lockfile, SDK, wasm32-wasip2 target and project build".into(),
        );
    }
    Ok(output.stdout)
}

fn check_package(package: &Value, manifest: &AppManifest) -> Result<()> {
    if package["name"] != manifest.id || package["version"] != manifest.version {
        return Err("Cargo package name and version must match compasify-app.json".into());
    }
    let targets = package["targets"].as_array().ok_or("missing Cargo targets")?;
    if targets.iter().any(|t| {
        t["kind"]
            .as_array()
            .is_none_or(|k| k.iter().any(|v| v == "custom-build" || v == "proc-macro"))
    }) || !targets.iter().any(|t| {
        t["crate_types"]
            .as_array()
            .is_some_and(|a| a.iter().any(|v| v == "cdylib"))
            && t["kind"].as_array().is_some_and(|a| a.iter().any(|v| v == "cdylib"))
    }) {
        return Err("expected a cdylib without a build script or procedural macro".into());
    }

    // A normal dependency must not opt into the native fixture host
    // indirectly via a feature group (including the default feature).
    for values in package["features"]
        .as_object()
        .ok_or("missing Cargo features")?
        .values()
    {
        for item in values.as_array().ok_or("invalid Cargo feature group")? {
            let item = item.as_str().ok_or("invalid Cargo feature")?;
            if item.contains('/') || item.starts_with("dep:") {
                return Err("app features may not forward dependency features".into());
            }
        }
    }
    let mut direct = 0;
    for dep in package["dependencies"].as_array().ok_or("missing Cargo dependencies")? {
        let regular = dep["kind"].is_null() && dep["target"].is_null();
        let dev = dep["kind"] == "dev";
        if !(regular || dev)
            || dep["name"] != "compasify-app-sdk"
            || dep["req"] != "=0.1.0"
            || dep["optional"] != false
            || !dep["rename"].is_null()
            || !dep["path"].is_null()
            || !dep["registry"].is_null()
            || dep["source"] != "registry+https://github.com/rust-lang/crates.io-index"
            || dep["features"]
                .as_array()
                .is_none_or(|fs| fs.iter().any(|f| !dev || f != "testing"))
        {
            return Err("app dependencies must be compasify-app-sdk = \"=0.1.0\" only (testing is dev-only)".into());
        }
        direct += usize::from(regular);
    }
    if direct != 1 {
        return Err("expected one direct compasify-app-sdk = \"=0.1.0\" dependency".into());
    }
    Ok(())
}

#[cfg(feature = "wasm-tests")]
pub(super) fn test(manifest: &AppManifest) -> Result<()> {
    // Project identity and dependencies were checked by build().
    cargo(&["test", "--jobs", "1", "--package", &manifest.id, "--lib", "--tests"])
        .map_err(|_| "local Cargo tests failed before signing")?;
    Ok(())
}

pub(super) fn build(manifest: &AppManifest) -> Result<Vec<u8>> {
    let path = fs::canonicalize("Cargo.toml")?;
    let meta: Value = serde_json::from_slice(&cargo(&["metadata", "--format-version=1", "--no-deps"])?)?;
    let package = meta["packages"]
        .as_array()
        .ok_or("missing workspace packages")?
        .iter()
        .find(|p| {
            p["manifest_path"]
                .as_str()
                .is_some_and(|s| fs::canonicalize(s).is_ok_and(|p| p == path))
        })
        .ok_or("app must be a member of its workspace")?;
    check_package(package, manifest)?;
    let id = package["id"].as_str().ok_or("missing Cargo id")?;
    let output = cargo(&[
        "build",
        "--jobs",
        "1",
        "--lib",
        "--release",
        "--target",
        TARGET,
        "--message-format=json-render-diagnostics",
    ])?;
    let mut artifact = None;
    for line in output.split(|v| *v == b'\n').filter(|l| !l.is_empty()) {
        let msg: Value = serde_json::from_slice(line)?;
        if msg["reason"] != "compiler-artifact" || msg["package_id"] != id {
            continue;
        }
        for name in msg["filenames"].as_array().ok_or("missing Cargo artifacts")? {
            let name = name.as_str().ok_or("invalid Cargo artifact")?;
            if name.ends_with(".wasm") && artifact.replace(name.to_owned()).is_some() {
                return Err("ambiguous Wasm artifact".into());
            }
        }
    }
    let path = artifact.ok_or("Cargo did not emit a Wasm Component")?;
    // Cargo may hardlink a final artifact into its own deps directory. Only
    // this exact reported output is read; project inputs keep CPK1 checks.
    let path = Path::new(&path);
    let dir = Path::new(meta["target_directory"].as_str().ok_or("missing target directory")?)
        .join(TARGET)
        .join("release");
    if !path.symlink_metadata()?.is_file()
        || path.parent().map(fs::canonicalize).transpose()? != Some(dir.canonicalize()?)
    {
        return Err("unexpected Cargo artifact location".into());
    }
    let mut component = Vec::new();
    fs::File::open(path)?
        .take(cpk::MAX_BYTES as u64 + 1)
        .read_to_end(&mut component)?;
    if !component.starts_with(cpk::EMPTY_COMPONENT) || component.len() > cpk::MAX_BYTES {
        return Err("expected a bounded wasm32-wasip2 Component".into());
    }
    Ok(component)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dual_crate_requires_matching_identity_and_pinned_sdk_only() {
        let app=AppManifest::parse(br#"{"manifest_version":1,"id":"sample","version":"1.0.0","targets":["native","wasm"],"contract":{"entry":"run","input":"read","output":"text"},"capabilities":["issue:read"]}"#).unwrap();
        let sdk = json!({"name":"compasify-app-sdk", "req":"=0.1.0", "source":"registry+https://github.com/rust-lang/crates.io-index",
          "kind":null, "target":null, "optional":false, "features":[]});
        let package = json!({"name":"sample","version":"1.0.0","targets":[{"kind":["cdylib","rlib"],"crate_types":["cdylib","rlib"]}],"dependencies":[sdk],"features":{"sdk-examples":[]}});
        check_package(&package, &app).unwrap();
        for (pointer, value) in [
            ("/name", json!("another")),
            ("/version", json!("2.0.0")),
            ("/dependencies/0/name", json!("reqwest")),
            ("/dependencies/0/name", json!("postgres")),
            ("/dependencies/0/features", json!(["testing"])),
            ("/dependencies/0/req", json!("=0.2.0")),
            ("/targets/0/kind", json!(["custom-build"])),
            ("/targets/0/kind", json!(["proc-macro"])),
            ("/features", json!({"default":["compasify-app-sdk/testing"]})),
            ("/features", json!({"extra":["dep:compasify-app-sdk"]})),
        ] {
            let mut invalid = package.clone();
            *invalid.pointer_mut(pointer).unwrap() = value;
            assert!(check_package(&invalid, &app).is_err(), "{pointer}");
        }
    }
}
