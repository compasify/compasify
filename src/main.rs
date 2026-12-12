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
        .spawn(|| app::configure().run())
        .expect("failed to spawn app-main thread")
        .join()
        .expect("app-main thread panicked")
}
