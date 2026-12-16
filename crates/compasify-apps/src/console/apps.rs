//! The server CLI is a transport, not a second release policy. The same
//! package action as the web controller owns authorization, storage and audit.
use crate::{
    actions::apps::packages::{authorize_cli, execute},
    models::User,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use integration_sdk::{app_grants::Source, app_package::import_path};
use laravel::{
    abort_with,
    config::Section,
    console::{Console, command},
};
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

#[derive(Clone, Section)]
pub struct PackageInbox {
    #[env("APP_PACKAGES_DIR", default = "app-packages")]
    pub directory: PathBuf,
}

async fn action(user: &User, input: Value) -> laravel::Result<Value> {
    Box::pin(execute(user, Source::Cli, input)).await
}

async fn run(console: &mut Console, actor: &str, input: Value) -> laravel::Result<()> {
    let user = authorize_cli(actor).await?;
    console.line(action(&user, input).await?.to_string());
    Ok(())
}

/// List private releases and their review status.
#[command("app:list")]
pub async fn list(#[arg(long)] actor: String, console: &mut Console) -> laravel::Result<()> {
    run(console, &actor, json!({"action":"list"})).await
}

/// Bind a public key after independent verification of its publisher.
#[command("app:trust")]
pub async fn trust(
    publisher: String,
    #[arg(long)] public_key: String,
    #[arg(long, required = true)] verified: bool,
    #[arg(long)] actor: String,
    console: &mut Console,
) -> laravel::Result<()> {
    run(
        console,
        &actor,
        json!({"action":"trust","publisher":publisher,"public_key":public_key,"verified":verified}),
    )
    .await
}

/// Revoke trust in a signing key.
#[command("app:revoke")]
pub async fn revoke(
    #[arg(long)] public_key: String,
    #[arg(long)] actor: String,
    console: &mut Console,
) -> laravel::Result<()> {
    run(console, &actor, json!({"action":"revoke","public_key":public_key})).await
}

async fn release_action(
    console: &mut Console,
    actor: &str,
    operation: &str,
    release: &str,
    digest: Option<String>,
    reason: Option<String>,
) -> laravel::Result<()> {
    let (app, version) = release
        .split_once('@')
        .filter(|(a, v)| !a.is_empty() && !v.is_empty() && !v.contains('@'))
        .ok_or_else(|| abort_with(422, "Expected APP@VERSION"))?;
    let mut input = json!({"action":operation,"app":app,"version":version});
    if let Some(value) = digest {
        input["digest"] = Value::String(value);
    }
    if let Some(value) = reason {
        input["reason"] = Value::String(value);
    }
    run(console, actor, input).await
}

/// Show the scan, permissions and digest of APP@VERSION.
#[command("app:show")]
pub async fn show(
    #[arg(value_name = "APP@VERSION")] release: String,
    #[arg(long)] actor: String,
    console: &mut Console,
) -> laravel::Result<()> {
    release_action(console, &actor, "show", &release, None, None).await
}

/// Rescan the pinned package.
#[command("app:rescan")]
pub async fn rescan(
    #[arg(value_name = "APP@VERSION")] release: String,
    #[arg(long, value_name = "sha256:HEX")] digest: String,
    #[arg(long)] actor: String,
    console: &mut Console,
) -> laravel::Result<()> {
    release_action(console, &actor, "rescan", &release, Some(digest), None).await
}

/// Approve the exact digest reviewed by the operator.
#[command("app:approve")]
pub async fn approve(
    #[arg(value_name = "APP@VERSION")] release: String,
    #[arg(long, value_name = "sha256:HEX")] digest: String,
    #[arg(long)] actor: String,
    console: &mut Console,
) -> laravel::Result<()> {
    release_action(console, &actor, "approve", &release, Some(digest), None).await
}

/// Reject the reviewed digest with an explicit reason.
#[command("app:reject")]
pub async fn reject(
    #[arg(value_name = "APP@VERSION")] release: String,
    #[arg(long, value_name = "sha256:HEX")] digest: String,
    #[arg(long)] reason: String,
    #[arg(long)] actor: String,
    console: &mut Console,
) -> laravel::Result<()> {
    release_action(console, &actor, "reject", &release, Some(digest), Some(reason)).await
}

/// Request deployment of the approved digest.
#[command("app:deploy")]
pub async fn deploy(
    #[arg(value_name = "APP@VERSION")] release: String,
    #[arg(long, value_name = "sha256:HEX")] digest: String,
    #[arg(long)] actor: String,
    console: &mut Console,
) -> laravel::Result<()> {
    release_action(console, &actor, "deploy", &release, Some(digest), None).await
}

/// Request a rollback to a previously approved digest.
#[command("app:rollback")]
pub async fn rollback(
    #[arg(value_name = "APP@VERSION")] release: String,
    #[arg(long, value_name = "sha256:HEX")] digest: String,
    #[arg(long)] actor: String,
    console: &mut Console,
) -> laravel::Result<()> {
    release_action(console, &actor, "rollback", &release, Some(digest), None).await
}

/// Stop distribution without deleting immutable packages.
#[command("app:withdraw")]
pub async fn withdraw(app: String, #[arg(long)] actor: String, console: &mut Console) -> laravel::Result<()> {
    run(console, &actor, json!({"action":"withdraw","app":app})).await
}

/// Apply a system policy to an already deployed app.
#[command("app:install-system")]
pub async fn install_system(
    app: String,
    #[arg(long, value_parser = ["default", "required"])] mode: String,
    #[arg(long)] auto_enable: bool,
    #[arg(long)] actor: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let required = match mode.as_str() {
        "default" => false,
        "required" => true,
        _ => return Err(abort_with(422, "Specify --mode default or --mode required")),
    };
    run(
        console,
        &actor,
        json!({
            "action":"install_system","app":app,"required":required,"auto_enable":auto_enable
        }),
    )
    .await
}

/// Remove a policy. Explicitly choose what happens to existing installs.
#[command("app:uninstall-system")]
pub async fn uninstall_system(
    app: String,
    #[arg(long, conflicts_with = "uninstall_all", required_unless_present = "uninstall_all")] keep_installs: bool,
    #[arg(long)] uninstall_all: bool,
    #[arg(long)] actor: String,
    console: &mut Console,
) -> laravel::Result<()> {
    if keep_installs == uninstall_all {
        return Err(abort_with(422, "Specify --keep-installs or --uninstall-all"));
    }
    run(
        console,
        &actor,
        json!({"action":"uninstall_system","app":app,"uninstall":uninstall_all}),
    )
    .await
}

async fn import_one(user: &User, path: PathBuf, inbox: bool) -> laravel::Result<Value> {
    // Only an explicit app:import may repack a verified, extracted directory.
    let bytes = tokio::task::spawn_blocking(move || {
        if inbox && !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
            return None;
        }
        import_path(&path).ok()
    })
    .await;
    let Ok(Some(bytes)) = bytes else {
        action(user, json!({"action":"invalid_import"})).await?;
        return Err(abort_with(422, "Invalid or unreadable signed package"));
    };
    action(user, json!({"action":"import","cpk":STANDARD.encode(bytes)})).await
}

/// Import and scan a .cpk file or signed directory. Never auto-approve.
#[command("app:import")]
pub async fn import(path: PathBuf, #[arg(long)] actor: String, console: &mut Console) -> laravel::Result<()> {
    let user = authorize_cli(&actor).await?;
    console.line(import_one(&user, path, false).await?.to_string());
    Ok(())
}

// Bound both discovery and work. Never follow an inbox symlink or recurse.
fn candidates(dir: PathBuf) -> std::io::Result<Vec<PathBuf>> {
    if !fs::symlink_metadata(&dir)?.is_dir() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let mut paths = Vec::new();
    for (index, entry) in fs::read_dir(dir)?.enumerate() {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "cpk") {
            paths.push(path);
        }
        if index >= 4096 || paths.len() > 256 {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
    }
    paths.sort_unstable();
    Ok(paths)
}

/// Scan APP_PACKAGES_DIR. Keep all inputs; any failed import sets nonzero exit status.
#[command("app:sync")]
pub async fn sync(#[arg(long)] actor: String, console: &mut Console) -> laravel::Result<()> {
    let user = authorize_cli(&actor).await?;
    let cfg = laravel::config();
    let directory = &cfg.section::<PackageInbox>().directory;
    if directory.as_os_str().is_empty() {
        action(&user, json!({"action":"invalid_sync"})).await?;
        return Err(abort_with(422, "Empty APP_PACKAGES_DIR"));
    }
    let inbox = cfg.app.base_path.join(directory);
    let Ok(Ok(files)) = tokio::task::spawn_blocking(move || candidates(inbox)).await else {
        console.error(
            "Check APP_PACKAGES_DIR: expected a readable directory with at most 4096 entries and 256 .cpk files.",
        );
        action(&user, json!({"action":"invalid_sync"})).await?;
        return Err(abort_with(422, "Invalid package inbox"));
    };
    let mut failed = false;
    for path in &files {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        // Each file goes through the same action as app:import, including
        // fresh actor checks. Never approve, deploy, delete or rename a file.
        let result = match import_one(&user, path.clone(), true).await {
            Ok(receipt) => json!({"file":file,"result":receipt}),
            Err(err) => {
                failed = true;
                let status = err.status().as_u16();
                let reason = match status {
                    403 => "authorization denied",
                    409 => "package conflict",
                    422 => "invalid or unreadable signed package",
                    _ => "package import failed",
                };
                console.line(json!({"file":file,"status":status,"error":reason}).to_string());
                if status == 403 || status >= 500 {
                    break;
                }
                continue;
            }
        };
        console.line(result.to_string());
    }
    if failed {
        action(&user, json!({"action":"invalid_sync"})).await?;
        return Err(abort_with(422, "Package synchronization incomplete"));
    }
    action(&user, json!({"action":"sync"})).await?;
    console.line(json!({"ok":true,"processed":files.len()}).to_string());
    Ok(())
}
