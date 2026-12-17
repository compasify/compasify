use crate::{
    Fault, Output, Request,
    bridge::State,
    cache, egress, panel, tool,
    wit::{TestCases, TestCasesPre},
};
use integration_sdk::app_package::digest;
use std::sync::{
    LazyLock,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};
use tokio::sync::{Semaphore, mpsc};
use wasmparser::{Parser, Payload};
use wasmtime::{
    Config, Engine, OptLevel, Store,
    component::{Component, HasSelf, Linker, types::ComponentItem},
};

pub(crate) type Prepared = TestCasesPre<State>;
/// A digest may be seen in either review flow. A cache hit is never a grant
/// to use an artifact compiled for a different component world.
#[derive(Clone)]
pub(crate) enum Artifact {
    Panel(Prepared),
    Http(egress::Prepared),
    Tool(tool::Prepared),
}

const IMPORT: &str = "compasify:app/database@1.0.0";
const EXPORT: &str = "compasify:app/panel@1.0.0";
const MAX_COMPONENT: usize = 512 * 1024;
const COMPILE: Duration = Duration::from_secs(3);
const RUN: Duration = Duration::from_secs(2);
pub(crate) const FUEL: u64 = 8_000_000;
const TICK_MS: u64 = 10;

// No unbounded queues; a timed-out blocking worker retains its permit until
// it has actually exited. Do not continue processing after compiler overrun.
static COMPILER: Semaphore = Semaphore::const_new(1);
static WORKERS: Semaphore = Semaphore::const_new(4);
static STOPPED: AtomicBool = AtomicBool::new(false);
static ENGINE: LazyLock<Result<Engine, Fault>> = LazyLock::new(|| {
    let mut config = Config::new();
    config
        .wasm_component_model(true)
        .wasm_memory64(false)
        .wasm_multi_memory(false)
        .max_wasm_stack(512 * 1024)
        .memory_reservation(16 * 1024 * 1024)
        .consume_fuel(true)
        .epoch_interruption(true)
        .cranelift_opt_level(OptLevel::None);
    let engine = Engine::new(&config).map_err(|_| Fault::Internal)?;
    let clock = engine.clone();
    std::thread::Builder::new()
        .name("app-epoch".into())
        .spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(TICK_MS));
                clock.increment_epoch();
            }
        })
        .map_err(|_| Fault::Internal)?;
    Ok(engine)
});

fn inspect(bytes: &[u8]) -> Result<(), Fault> {
    // Bound the compiler's input as well as code/data sizes of nested modules.
    let mut sections = 0;
    let mut functions = 0;
    let mut modules = 0;
    let mut code = 0;
    for part in Parser::new(0).parse_all(bytes) {
        sections += 1;
        if sections > 4096 {
            return Err(Fault::Limit);
        }
        match part.map_err(|_| Fault::Abi)? {
            Payload::ModuleSection { .. } | Payload::ComponentSection { .. } => {
                modules += 1;
                if modules > 8 {
                    return Err(Fault::Limit);
                }
            }
            Payload::CodeSectionEntry(body) => {
                functions += 1;
                let size = body.range().len();
                code += size;
                if functions > 1024 || size > 32 * 1024 || code > 192 * 1024 {
                    return Err(Fault::Limit);
                }
                let mut locals = 0u32;
                for group in body.get_locals_reader().map_err(|_| Fault::Abi)? {
                    locals = locals.saturating_add(group.map_err(|_| Fault::Abi)?.0);
                    if locals > 1024 {
                        return Err(Fault::Limit);
                    }
                }
            }
            Payload::StartSection { .. } | Payload::ComponentStartSection { .. } => {
                return Err(Fault::Abi);
            }
            _ => {}
        }
    }
    Ok(())
}

fn link(engine: &Engine, component: &Component) -> Result<Prepared, Fault> {
    let ty = component.component_type();
    if !ty.imports(engine).map(|(n, _)| n).eq([IMPORT]) || !ty.exports(engine).map(|(n, _)| n).eq([EXPORT]) {
        return Err(Fault::Abi);
    }
    let ComponentItem::ComponentInstance(panel) = ty.get_export(engine, EXPORT).ok_or(Fault::Abi)?.ty else {
        return Err(Fault::Abi);
    };
    for (name, item) in panel.exports(engine) {
        match item.ty {
            ComponentItem::Type(_) => {}
            ComponentItem::ComponentFunc(_) if name == "run" => {}
            _ => return Err(Fault::Abi),
        }
    }
    // No WASI linker. WIT-generated pre-instantiation checks the types
    // of every host import and of the required run function without running it.
    let mut linker = Linker::new(engine);
    TestCases::add_to_linker::<_, HasSelf<State>>(&mut linker, |s| s).map_err(|_| Fault::Abi)?;
    let pre = linker.instantiate_pre(component).map_err(|_| Fault::Abi)?;
    TestCasesPre::new(pre).map_err(|_| Fault::Abi)
}

pub(crate) async fn prepare(bytes: &[u8], expected: &str) -> Result<Prepared, Fault> {
    match compile(bytes, expected, |engine, component| {
        link(engine, component).map(Artifact::Panel)
    })
    .await?
    {
        Artifact::Panel(prepared) => Ok(prepared),
        Artifact::Http(_) | Artifact::Tool(_) => Err(Fault::Abi),
    }
}

pub(crate) async fn compile(
    bytes: &[u8],
    expected: &str,
    bind: fn(&Engine, &Component) -> Result<Artifact, Fault>,
) -> Result<Artifact, Fault> {
    if STOPPED.load(Ordering::Acquire) {
        return Err(Fault::Timeout);
    }
    if bytes.len() > MAX_COMPONENT {
        return Err(Fault::Limit);
    }
    if !integration_sdk::app_manifest::valid_digest(expected) || digest(bytes) != expected {
        return Err(Fault::Digest);
    }
    if let Some(hit) = cache::hit(expected) {
        return Ok(hit);
    }
    let admission = COMPILER.try_acquire().map_err(|_| Fault::Busy)?;
    let key = expected.to_owned();
    let bytes = bytes.to_owned();
    let deadline = Instant::now() + COMPILE;
    // Outlive a dropped request (e.g. the transaction timed out) and guard
    // every path including engine creation, failed ABI checks and cache I/O.
    let (done, watch) = std::sync::mpsc::channel::<()>();
    std::thread::Builder::new()
        .name("app-compile-watch".into())
        .spawn(move || {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if matches!(
                watch.recv_timeout(remaining),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ) {
                STOPPED.store(true, Ordering::Release);
            }
        })
        .map_err(|_| Fault::Internal)?;
    let task = tokio::task::spawn_blocking(move || {
        let _permit = admission;
        let result = (|| {
            let engine = ENGINE.as_ref().map_err(|e| *e)?;
            inspect(&bytes)?;
            let compiled = match cache::restore(&key, engine) {
                Some(c) => c,
                None => Component::from_binary(engine, &bytes).map_err(|_| Fault::Abi)?,
            };
            let prepared = bind(engine, &compiled)?;
            if Instant::now() >= deadline {
                return Err(Fault::Timeout);
            }
            cache::remember(key, &compiled, &prepared)?;
            Ok(prepared)
        })();
        if Instant::now() >= deadline {
            STOPPED.store(true, Ordering::Release);
        }
        let _ = done.send(());
        if STOPPED.load(Ordering::Acquire) {
            Err(Fault::Timeout)
        } else {
            result
        }
    });
    // Wasmtime's synchronous compiler cannot be interrupted by an epoch.
    // On overrun, reject all admissions until operator investigation/restart.
    match tokio::time::timeout(COMPILE, task).await {
        Ok(result) => result.map_err(|_| Fault::Internal)?,
        Err(_) => {
            STOPPED.store(true, Ordering::Release);
            Err(Fault::Timeout)
        }
    }
}

pub(crate) async fn execute(
    prepared: Prepared,
    input: panel::Input,
    db: mpsc::Sender<Request>,
) -> Result<Output, Fault> {
    bounded(move |deadline| run_with_budget(&prepared, input, db, deadline, FUEL)).await
}

pub(crate) async fn bounded<T: Send + 'static>(
    run: impl FnOnce(Instant) -> Result<T, Fault> + Send + 'static,
) -> Result<T, Fault> {
    if STOPPED.load(Ordering::Acquire) {
        return Err(Fault::Timeout);
    }
    let admission = WORKERS.try_acquire().map_err(|_| Fault::Busy)?;
    let deadline = Instant::now() + RUN;
    let task = tokio::task::spawn_blocking(move || {
        let _permit = admission;
        run(deadline)
    });
    tokio::time::timeout(RUN, task)
        .await
        .map_err(|_| Fault::Timeout)?
        .map_err(|_| Fault::Internal)?
}

pub(crate) fn run_with_budget(
    prepared: &Prepared,
    input: panel::Input,
    db: mpsc::Sender<Request>,
    deadline: Instant,
    fuel: u64,
) -> Result<Output, Fault> {
    let mut store = Store::new(prepared.engine(), State::new(db, deadline));
    store.limiter(|state| &mut state.limits);
    budget(&mut store, deadline, fuel)?;
    let instance = prepared.instantiate(&mut store).map_err(|_| Fault::Trap)?;
    store.data_mut().activate();
    let result = instance.compasify_app_panel().call_run(&mut store, &input);
    store.data().finish()?;
    let reply = result
        .map_err(|_| Fault::Trap)?
        .map_err(|err| Fault::Database(err.into()))?;
    reply.try_into()
}

pub(crate) fn budget<T: 'static>(store: &mut Store<T>, deadline: Instant, fuel: u64) -> Result<(), Fault> {
    store.set_hostcall_fuel(256 * 1024);
    store.set_fuel(fuel).map_err(|_| Fault::Internal)?;
    let ticks = deadline.saturating_duration_since(Instant::now()).as_millis() as u64 / TICK_MS;
    if ticks == 0 {
        return Err(Fault::Timeout);
    }
    store.set_epoch_deadline(ticks);
    store.epoch_deadline_trap();
    Ok(())
}
