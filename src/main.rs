use std::process::ExitCode;

// mimalloc handles a server's many small, short-lived allocations across threads faster than the system allocator...
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    // Laravel creates its own Tokio workers. They don't inherit app-main's stack,
    // and Windows debug builds need extra room for nested issue update transactions.
    #[cfg(all(windows, debug_assertions))]
    if std::env::var_os("RUST_MIN_STACK").is_none() {
        // SAFETY: This block only compiles on Windows, where set_var is sound even with multiple threads.
        unsafe { std::env::set_var("RUST_MIN_STACK", (8 * 1024 * 1024).to_string()) };
    }

    std::thread::Builder::new()
        .name("app-main".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(run)
        .expect("failed to spawn app-main thread")
        .join()
        .expect("app-main thread panicked")
}

/// Laravel owns the core migration, confirmation and failure exit codes.
/// This second stage is only for a normal migration of the default connection.
/// It deliberately excludes help, schema-only, fresh and alternate databases.
fn run() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let migrate = args.first().is_some_and(|a| a == "migrate")
        && args[1..].iter().all(|a| {
            matches!(
                a.to_str(),
                Some("--force" | "--no-interaction" | "--quiet" | "-q" | "--seed" | "--no-ansi" | "--ansi")
            )
        });
    let status = app::configure().run();
    if status != ExitCode::SUCCESS || !migrate {
        return status;
    }
    let result = tokio::runtime::Builder::new_current_thread().enable_all().build();
    if let Ok(rt) = result
        && let Ok(application) = app::configure().try_create()
    {
        let deployed = rt.block_on(async {
            application.boot().await?;
            application.scope(app::actions::apps::host::after_migrate).await
        });
        if deployed.is_ok() {
            return ExitCode::SUCCESS;
        }
    }
    eprintln!(
        "Core migrations succeeded; approved native app deployment failed. Check the source digest, reviewer, NOLOGIN roles and backup/restore evidence before rerunning migrate."
    );
    ExitCode::FAILURE
}
