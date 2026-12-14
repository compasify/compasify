//! Exercise the registered console commands, not a CLI-only policy implementation.
use super::package::fixture;
use app::{console::apps, models::User};
use laravel::{
    console::clap::{CommandFactory, Parser},
    db, storage,
    testing::prelude::*,
};
use serde_json::Value;
use std::{fs, path::PathBuf};

#[test]
fn package_commands_require_actor_pins_and_explicit_policy_choices() {
    for command in [
        apps::list::command(),
        apps::show::command(),
        apps::trust::command(),
        apps::revoke::command(),
        apps::import::command(),
        apps::sync::command(),
        apps::rescan::command(),
        apps::approve::command(),
        apps::reject::command(),
        apps::deploy::command(),
        apps::rollback::command(),
        apps::withdraw::command(),
        apps::install_system::command(),
        apps::uninstall_system::command(),
    ] {
        let requires = |flag: &str| {
            command
                .get_arguments()
                .any(|a| a.get_long() == Some(flag) && a.is_required_set())
        };
        assert!(requires("actor"), "{}", command.get_name());
        if matches!(
            command.get_name(),
            "app:rescan" | "app:approve" | "app:reject" | "app:deploy" | "app:rollback"
        ) {
            assert!(requires("digest"), "{}", command.get_name());
        }
        command.debug_assert();
    }
    let actor = "admin@example.invalid";
    let base = ["app:uninstall-system", "fixture-cli", "--actor", actor];
    assert!(apps::uninstall_system::try_parse_from(base).is_err());
    let parse = |choices: &[&str]| {
        let mut args = base.to_vec();
        args.extend_from_slice(choices);
        apps::uninstall_system::try_parse_from(args)
    };
    assert!(parse(&["--keep-installs", "--uninstall-all"]).is_err());
    assert!(parse(&["--keep-installs"]).is_ok());
    assert!(parse(&["--uninstall-all"]).is_ok());
    let install = |mode| {
        apps::install_system::try_parse_from(["app:install-system", "fixture-cli", "--mode", mode, "--actor", actor])
    };
    assert!(install("default").is_ok());
    assert!(install("required").is_ok());
    assert!(install("invalid").is_err());
}

fn with_inbox() -> Application {
    let path = std::env::temp_dir().join(format!("compasify-packages-{:032x}", rand::random::<u128>()));
    app::testing::configure()
        .with_env("APP_PACKAGES_DIR", path.to_str().unwrap())
        .create()
}

struct Inbox(PathBuf);

impl Drop for Inbox {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("fixture.cpk"));
        let _ = fs::remove_file(self.0.join("incomplete.cpk"));
        let _ = fs::remove_dir(self.0.join("folder.cpk"));
        let _ = fs::remove_dir(&self.0);
    }
}

#[laravel::test(app = with_inbox)]
async fn package_cli_sync_reuses_admission_and_preserves_inbox(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let _s3 = storage::fake("s3")?;
    let admin = User::factory().super_admin().create().await?;
    let member = User::factory().create().await?;
    let email = admin.email.as_str();

    let dir = laravel::config().section::<apps::PackageInbox>().directory.clone();
    assert_eq!(dir.parent(), Some(std::env::temp_dir().as_path()));
    fs::create_dir(&dir)?;
    let _inbox = Inbox(dir.clone());
    let file = dir.join("fixture.cpk");
    let (key, signed) = fixture("fixture-cli");
    fs::write(&file, &signed)?;
    let import = |actor: &str| app.command_args(["app:import", file.to_str().unwrap(), "--actor", actor]);
    let sync = || app.command_args(["app:sync", "--actor", email]);

    app.command("app:list")
        .await
        .assert_failed()
        .assert_error_output_contains("--actor");
    import(&member.email).await.assert_failed();
    app.command_args(["app:sync", "--actor", &member.email])
        .await
        .assert_failed();
    app.assert_database_empty("app_packages").await;

    app.command_args([
        "app:trust",
        "acme",
        "--public-key",
        &key,
        "--verified",
        "--actor",
        email,
    ])
    .await
    .assert_successful();
    let result = import(email).await;
    let receipt: Value = serde_json::from_str(result.assert_successful().output())?;
    let digest = receipt["digest"].as_str().unwrap();
    let bare = digest.strip_prefix("sha256:").unwrap();
    assert_eq!(bare.len(), 64);
    assert_eq!(receipt["state"], "scanned");
    let release = "fixture-cli@1.0.0";
    app.command_args(["app:show", release, "--actor", email])
        .await
        .assert_successful()
        .assert_output_contains(bare);
    app.command_args(["app:list", "--actor", email])
        .await
        .assert_successful()
        .assert_output_contains("fixture-cli");

    for _ in 0..2 {
        sync().await.assert_successful().assert_output_contains("fixture.cpk");
    }
    app.assert_database_count("app_packages", 1).await;
    app.assert_database_has(
        "app_packages",
        json!({"app":"fixture-cli","version":"1.0.0","state":"scanned","digest":bare}),
    )
    .await;
    app.assert_database_has(
        "app_package_audit",
        json!({"source":"cli","actor":admin.id,"action":"import","outcome":"ok","digest":bare}),
    )
    .await;
    let hosts = db::query!(
        "SELECT count(*) FROM app_package_audit
         WHERE source='cli' AND action='import' AND outcome='ok' AND length(host)>0"
    )
    .scalar::<i64>()
    .await?;
    assert!(hosts.is_some_and(|n| n > 0));

    let bad = dir.join("incomplete.cpk");
    fs::write(&bad, b"incomplete")?;
    fs::create_dir(dir.join("folder.cpk"))?;
    sync()
        .await
        .assert_failed()
        .assert_output_contains("incomplete.cpk")
        .assert_output_contains("folder.cpk");
    assert_eq!(fs::read(&bad)?, b"incomplete");
    assert_eq!(fs::read(&file)?, signed);
    app.assert_database_count("app_packages", 1).await;

    let wrong = format!("sha256:{}", "0".repeat(64));
    let approve = |pin: &str| app.command_args(["app:approve", release, "--digest", pin, "--actor", email]);
    approve(&wrong).await.assert_failed();
    app.assert_database_has("app_packages", json!({"app":"fixture-cli","state":"scanned"}))
        .await;
    approve(digest).await.assert_successful();
    app.assert_database_has(
        "app_packages",
        json!({"app":"fixture-cli","state":"approved","digest":bare}),
    )
    .await;
    app.command_args(["app:deploy", release, "--digest", digest, "--actor", email])
        .await
        .assert_failed();
    app.command_args(["app:revoke", "--public-key", &key, "--actor", email])
        .await
        .assert_successful();
    approve(digest).await.assert_failed();

    let id = admin.id as i64;
    db::query!("UPDATE users SET is_super_admin=false WHERE id={id}")
        .statement()
        .await?;
    app.command_args(["app:list", "--actor", email]).await.assert_failed();
    Ok(())
}
