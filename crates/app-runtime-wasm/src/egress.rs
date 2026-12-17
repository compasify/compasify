//! Outbound status profile. This linker has no database or WASI imports.
//! A caller must bind a new one-shot dispatch channel to a reviewed, enabled
//! installation. Nothing here performs network I/O or accepts a credential.
use crate::{Fault, bridge, engine};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, oneshot};
use wasmtime::{
    Engine, Store, StoreLimits,
    component::{Component, HasSelf, Linker, types::ComponentItem},
};

mod wit {
    wasmtime::component::bindgen!({ path: "wit", world: "http-probe" });
}
use wit::compasify::app::outbound::{self, ErrorCode, Method};

const IMPORT: &str = "compasify:app/outbound@1.0.0";
const EXPORT: &str = "compasify:app/status@1.0.0";
const CALLS: u8 = 4;
const SEND: usize = 16 * 1024;
const RECEIVE: usize = 64 * 1024;
const CALL_LIMIT: Duration = Duration::from_millis(1500);
pub(crate) type Prepared = wit::HttpProbePre<State>;

/// Host-only envelope. The recipient must recheck the current entitlement,
/// endpoint and quota before dispatch, stop when reply.closed() resolves,
/// and enforce its own transport bounds before buffering a response.
pub struct Request {
    pub destination: u16,
    pub method: String,
    pub path: String,
    pub secret_ref: Option<String>,
    pub body: Vec<u8>,
    pub reply: oneshot::Sender<Result<(u16, Vec<u8>), ()>>,
}

fn link(engine: &Engine, component: &Component) -> Result<engine::Artifact, Fault> {
    let ty = component.component_type();
    if !ty.imports(engine).map(|(n, _)| n).eq([IMPORT]) || !ty.exports(engine).map(|(n, _)| n).eq([EXPORT]) {
        return Err(Fault::Abi);
    }
    let ComponentItem::ComponentInstance(status) = ty.get_export(engine, EXPORT).ok_or(Fault::Abi)?.ty else {
        return Err(Fault::Abi);
    };
    for (name, item) in status.exports(engine) {
        match item.ty {
            ComponentItem::Type(_) => {}
            ComponentItem::ComponentFunc(_) if name == "probe" => {}
            _ => return Err(Fault::Abi),
        }
    }
    let mut linker = Linker::new(engine);
    wit::HttpProbe::add_to_linker::<_, HasSelf<State>>(&mut linker, |s| s).map_err(|_| Fault::Abi)?;
    let pre = linker.instantiate_pre(component).map_err(|_| Fault::Abi)?;
    Prepared::new(pre).map(engine::Artifact::Http).map_err(|_| Fault::Abi)
}

async fn prepare(component: &[u8], expected: &str) -> Result<Prepared, Fault> {
    match engine::compile(component, expected, link).await? {
        engine::Artifact::Http(prepared) => Ok(prepared),
        engine::Artifact::Panel(_) | engine::Artifact::Tool(_) => Err(Fault::Abi),
    }
}

/// Interface verification only; not proof that an installation may send.
pub async fn verify(component: &[u8], expected: &str) -> Result<(), Fault> {
    prepare(component, expected).await.map(|_| ())
}

pub async fn invoke(component: &[u8], expected: &str, sender: mpsc::Sender<Request>) -> Result<u16, Fault> {
    let prepared = prepare(component, expected).await?;
    // A dropped async invocation must not leave a blocking worker issuing
    // additional requests. The recipient also observes a cancelled reply.
    let (live, cancelled) = oneshot::channel::<()>();
    let outcome = engine::bounded(move |deadline| {
        let mut store = Store::new(prepared.engine(), State::new(sender, deadline, cancelled));
        store.limiter(|s| &mut s.limits);
        engine::budget(&mut store, deadline, engine::FUEL)?;
        let instance = prepared.instantiate(&mut store).map_err(|_| Fault::Trap)?;
        store.data_mut().active = true;
        let reply = instance.compasify_app_status().call_probe(&mut store);
        let state = store.data_mut();
        state.active = false;
        if let Some(fault) = state.failure {
            return Err(fault);
        }
        state.check_live()?;
        let status = reply.map_err(|_| Fault::Trap)?.map_err(|_| Fault::Denied)?;
        if Some(status) != state.last_status {
            return Err(Fault::Denied);
        }
        Ok(status)
    })
    .await;
    drop(live);
    outcome
}

pub(crate) struct State {
    limits: StoreLimits,
    deadline: Instant,
    sender: mpsc::Sender<Request>,
    cancelled: oneshot::Receiver<()>,
    active: bool,
    remaining: u8,
    failure: Option<Fault>,
    last_status: Option<u16>,
}

impl State {
    fn new(sender: mpsc::Sender<Request>, deadline: Instant, cancelled: oneshot::Receiver<()>) -> Self {
        Self {
            limits: bridge::limits(),
            deadline,
            sender,
            cancelled,
            active: false,
            remaining: CALLS,
            failure: None,
            last_status: None,
        }
    }

    fn check_live(&mut self) -> Result<(), Fault> {
        if Instant::now() >= self.deadline
            || !matches!(self.cancelled.try_recv(), Err(oneshot::error::TryRecvError::Empty))
        {
            return Err(Fault::Timeout);
        }
        Ok(())
    }

    fn exchange(&mut self, request: outbound::Request) -> Result<u16, Fault> {
        self.check_live()?;
        if !self.active || self.failure.is_some() {
            return Err(Fault::Denied);
        }
        if self.remaining == 0 || request.body.len() > SEND {
            return Err(Fault::Limit);
        }
        // This world is only for the signed status profile, not an arbitrary
        // URL fetcher. The host additionally binds the exact method and route.
        if request.destination != 0 || request.path != "/status" || request.secret_ref.as_deref() != Some("token") {
            return Err(Fault::Denied);
        }
        let method = match request.verb {
            Method::Get if request.body.is_empty() => "GET",
            Method::Post => "POST",
            _ => return Err(Fault::Denied),
        };
        self.remaining -= 1;
        let end = self.deadline.min(Instant::now() + CALL_LIMIT);
        let (reply, mut response) = oneshot::channel();
        self.sender
            .try_send(Request {
                destination: request.destination,
                method: method.into(),
                path: request.path,
                secret_ref: request.secret_ref,
                body: request.body,
                reply,
            })
            .map_err(|_| Fault::Denied)?;

        // Host functions execute only on bounded blocking workers. Epochs
        // interrupt guest code, not host I/O. An error poisons this store.
        loop {
            self.check_live()?;
            if Instant::now() >= end {
                return Err(Fault::Timeout);
            }
            match response.try_recv() {
                Ok(Ok((_, bytes))) if bytes.len() > RECEIVE => return Err(Fault::Limit),
                Ok(Ok((status @ 200..=599, _))) => {
                    self.last_status = Some(status);
                    return Ok(status);
                }
                Err(oneshot::error::TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(1)),
                _ => return Err(Fault::Denied),
            }
        }
    }
}

impl outbound::Host for State {
    fn send(&mut self, request: outbound::Request) -> Result<u16, ErrorCode> {
        self.exchange(request).map_err(|error| {
            self.failure.get_or_insert(error);
            match error {
                Fault::Limit => ErrorCode::Limit,
                Fault::Timeout => ErrorCode::Timeout,
                _ => ErrorCode::Denied,
            }
        })
    }
}

#[cfg(test)]
mod tests;
