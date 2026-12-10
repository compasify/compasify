use std::process::ExitCode;

// mimalloc handles a server's many small, short-lived allocations across threads faster than the system allocator...
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    std::thread::Builder::new()
        .name("app-main".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(|| app::configure().run())
        .expect("failed to spawn app-main thread")
        .join()
        .expect("app-main thread panicked")
}
