//! General-purpose sandboxed WASM Tool world (`compasify:app/app-tool@1.0.0`).
//! Provides bounded fuel/memory/epoch execution with host-mediated KV storage,
//! host-checked outbound requests, and filtered context — zero ambient WASI.

use crate::{Fault, bridge, egress, engine};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, oneshot};
use wasmtime::{
    Engine, Store, StoreLimits,
    component::{Component, HasSelf, Linker, types::ComponentItem},
};

mod wit {
    wasmtime::component::bindgen!({ path: "wit", world: "app-tool" });
}
use wit::compasify::app::{
    context,
    kv::{self, KvError},
    outbound::{self, ErrorCode, Method},
};

const KV_IMPORT: &str = "compasify:app/kv@1.0.0";
const OUTBOUND_IMPORT: &str = "compasify:app/outbound@1.0.0";
const CONTEXT_IMPORT: &str = "compasify:app/context@1.0.0";
const TOOL_EXPORT: &str = "compasify:app/tool@1.0.0";

const MAX_KV_CALLS: u16 = 32;
const MAX_OUTBOUND_CALLS: u8 = 4;
const MAX_SEND_BYTES: usize = 32 * 1024;
const MAX_RECEIVE_BYTES: usize = 64 * 1024;
const MAX_OUTPUT_BYTES: usize = 128 * 1024;
const CALL_LIMIT: Duration = Duration::from_millis(1500);

pub(crate) type Prepared = wit::AppToolPre<State>;

pub enum KvRequest {
    Get {
        key: String,
        reply: oneshot::Sender<Result<Option<String>, KvFault>>,
    },
    Set {
        key: String,
        value_json: String,
        reply: oneshot::Sender<Result<(), KvFault>>,
    },
    Delete {
        key: String,
        reply: oneshot::Sender<Result<bool, KvFault>>,
    },
    List {
        prefix: Option<String>,
        limit: u32,
        reply: oneshot::Sender<Result<Vec<String>, KvFault>>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KvFault {
    Forbidden,
    InvalidKey,
    QuotaExceeded,
    Internal,
}

impl From<KvFault> for KvError {
    fn from(value: KvFault) -> Self {
        match value {
            KvFault::Forbidden => KvError::Forbidden,
            KvFault::InvalidKey => KvError::InvalidKey,
            KvFault::QuotaExceeded => KvError::QuotaExceeded,
            KvFault::Internal => KvError::Internal,
        }
    }
}

pub struct ToolInvocation {
    pub tool_name: String,
    pub args_json: String,
    pub context_json: String,
}

fn link(engine: &Engine, component: &Component) -> Result<engine::Artifact, Fault> {
    let ty = component.component_type();
    for (name, _) in ty.imports(engine) {
        if !matches!(name, KV_IMPORT | OUTBOUND_IMPORT | CONTEXT_IMPORT) {
            return Err(Fault::Abi);
        }
    }
    if !ty.exports(engine).map(|(n, _)| n).eq([TOOL_EXPORT]) {
        return Err(Fault::Abi);
    }
    let ComponentItem::ComponentInstance(tool_iface) = ty.get_export(engine, TOOL_EXPORT).ok_or(Fault::Abi)?.ty else {
        return Err(Fault::Abi);
    };
    for (name, item) in tool_iface.exports(engine) {
        match item.ty {
            ComponentItem::Type(_) => {}
            ComponentItem::ComponentFunc(_) if name == "invoke" => {}
            _ => return Err(Fault::Abi),
        }
    }
    let mut linker = Linker::new(engine);
    wit::AppTool::add_to_linker::<_, HasSelf<State>>(&mut linker, |s| s).map_err(|_| Fault::Abi)?;
    let pre = linker.instantiate_pre(component).map_err(|_| Fault::Abi)?;
    Prepared::new(pre).map(engine::Artifact::Tool).map_err(|_| Fault::Abi)
}

async fn prepare(component: &[u8], expected: &str) -> Result<Prepared, Fault> {
    match engine::compile(component, expected, link).await? {
        engine::Artifact::Tool(prepared) => Ok(prepared),
        _ => Err(Fault::Abi),
    }
}

/// Verify that a compiled component matches the `app-tool` WIT contract without executing guest code.
pub async fn verify(component: &[u8], expected_sha256: &str) -> Result<(), Fault> {
    prepare(component, expected_sha256).await.map(|_| ())
}

/// Invoke a general WASM tool component inside a fresh bounded `Store`.
pub async fn invoke(
    component: &[u8],
    expected_sha256: &str,
    invocation: ToolInvocation,
    kv_tx: mpsc::Sender<KvRequest>,
    outbound_tx: Option<mpsc::Sender<egress::Request>>,
) -> Result<String, Fault> {
    if invocation.tool_name.trim().is_empty()
        || invocation.tool_name.len() > 128
        || invocation.args_json.len() > MAX_SEND_BYTES
        || invocation.context_json.len() > MAX_SEND_BYTES
    {
        return Err(Fault::Limit);
    }
    let prepared = prepare(component, expected_sha256).await?;
    let (live, cancelled) = oneshot::channel::<()>();
    let outcome = engine::bounded(move |deadline| {
        let mut store = Store::new(
            prepared.engine(),
            State::new(invocation.context_json, kv_tx, outbound_tx, deadline, cancelled),
        );
        store.limiter(|s| &mut s.limits);
        engine::budget(&mut store, deadline, engine::FUEL)?;
        let instance = prepared.instantiate(&mut store).map_err(|_| Fault::Trap)?;
        store.data_mut().active = true;
        let reply =
            instance
                .compasify_app_tool()
                .call_invoke(&mut store, &invocation.tool_name, &invocation.args_json);
        let state = store.data_mut();
        state.active = false;
        if let Some(fault) = state.failure {
            return Err(fault);
        }
        state.check_live()?;
        let output = reply.map_err(|_| Fault::Trap)?.map_err(|_| Fault::Denied)?;
        if output.len() > MAX_OUTPUT_BYTES {
            return Err(Fault::Limit);
        }
        Ok(output)
    })
    .await;
    drop(live);
    outcome
}

pub(crate) struct State {
    limits: StoreLimits,
    context_json: String,
    kv_tx: mpsc::Sender<KvRequest>,
    outbound_tx: Option<mpsc::Sender<egress::Request>>,
    deadline: Instant,
    cancelled: oneshot::Receiver<()>,
    active: bool,
    kv_remaining: u16,
    outbound_remaining: u8,
    failure: Option<Fault>,
}

impl State {
    fn new(
        context_json: String,
        kv_tx: mpsc::Sender<KvRequest>,
        outbound_tx: Option<mpsc::Sender<egress::Request>>,
        deadline: Instant,
        cancelled: oneshot::Receiver<()>,
    ) -> Self {
        Self {
            limits: bridge::limits(),
            context_json,
            kv_tx,
            outbound_tx,
            deadline,
            cancelled,
            active: false,
            kv_remaining: MAX_KV_CALLS,
            outbound_remaining: MAX_OUTBOUND_CALLS,
            failure: None,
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

    fn wait_reply<T>(&mut self, mut rx: oneshot::Receiver<T>) -> Result<T, Fault> {
        let end = self.deadline.min(Instant::now() + CALL_LIMIT);
        loop {
            self.check_live()?;
            if Instant::now() >= end {
                return Err(Fault::Timeout);
            }
            match rx.try_recv() {
                Ok(value) => return Ok(value),
                Err(oneshot::error::TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(1)),
                Err(oneshot::error::TryRecvError::Closed) => return Err(Fault::Denied),
            }
        }
    }

    fn take_kv_budget(&mut self) -> Result<(), KvError> {
        if self.check_live().is_err() || !self.active || self.failure.is_some() {
            return Err(KvError::Forbidden);
        }
        if self.kv_remaining == 0 {
            return Err(KvError::QuotaExceeded);
        }
        self.kv_remaining -= 1;
        Ok(())
    }
}

impl context::Host for State {
    fn get_context(&mut self) -> String {
        self.context_json.clone()
    }
}

impl kv::Host for State {
    fn get(&mut self, key: String) -> Result<Option<String>, KvError> {
        self.take_kv_budget()?;
        let (reply, rx) = oneshot::channel();
        self.kv_tx
            .try_send(KvRequest::Get { key, reply })
            .map_err(|_| KvError::Internal)?;
        match self.wait_reply(rx) {
            Ok(inner) => inner.map_err(KvError::from),
            Err(fault) => {
                self.failure.get_or_insert(fault);
                Err(KvError::Internal)
            }
        }
    }

    fn set(&mut self, key: String, value_json: String) -> Result<(), KvError> {
        self.take_kv_budget()?;
        let (reply, rx) = oneshot::channel();
        self.kv_tx
            .try_send(KvRequest::Set { key, value_json, reply })
            .map_err(|_| KvError::Internal)?;
        match self.wait_reply(rx) {
            Ok(inner) => inner.map_err(KvError::from),
            Err(fault) => {
                self.failure.get_or_insert(fault);
                Err(KvError::Internal)
            }
        }
    }

    fn delete(&mut self, key: String) -> Result<bool, KvError> {
        self.take_kv_budget()?;
        let (reply, rx) = oneshot::channel();
        self.kv_tx
            .try_send(KvRequest::Delete { key, reply })
            .map_err(|_| KvError::Internal)?;
        match self.wait_reply(rx) {
            Ok(inner) => inner.map_err(KvError::from),
            Err(fault) => {
                self.failure.get_or_insert(fault);
                Err(KvError::Internal)
            }
        }
    }

    fn list_keys(&mut self, prefix: Option<String>, limit: u32) -> Result<Vec<String>, KvError> {
        self.take_kv_budget()?;
        let (reply, rx) = oneshot::channel();
        self.kv_tx
            .try_send(KvRequest::List { prefix, limit, reply })
            .map_err(|_| KvError::Internal)?;
        match self.wait_reply(rx) {
            Ok(inner) => inner.map_err(KvError::from),
            Err(fault) => {
                self.failure.get_or_insert(fault);
                Err(KvError::Internal)
            }
        }
    }
}

impl outbound::Host for State {
    fn send(&mut self, request: outbound::Request) -> Result<u16, ErrorCode> {
        if self.check_live().is_err() || !self.active || self.failure.is_some() {
            return Err(ErrorCode::Denied);
        }
        if self.outbound_remaining == 0 || request.body.len() > MAX_SEND_BYTES {
            return Err(ErrorCode::Limit);
        }
        let Some(tx) = self.outbound_tx.as_ref() else {
            return Err(ErrorCode::Denied);
        };
        let method = match request.verb {
            Method::Get if request.body.is_empty() => "GET",
            Method::Post => "POST",
            _ => return Err(ErrorCode::Denied),
        };
        self.outbound_remaining -= 1;
        let (reply, rx) = oneshot::channel();
        tx.try_send(egress::Request {
            destination: request.destination,
            method: method.into(),
            path: request.path,
            secret_ref: request.secret_ref,
            body: request.body,
            reply,
        })
        .map_err(|_| ErrorCode::Denied)?;

        match self.wait_reply(rx) {
            Ok(Ok((_, bytes))) if bytes.len() > MAX_RECEIVE_BYTES => Err(ErrorCode::Limit),
            Ok(Ok((status @ 200..=599, _))) => Ok(status),
            Ok(_) => Err(ErrorCode::Denied),
            Err(fault) => {
                self.failure.get_or_insert(fault);
                match fault {
                    Fault::Timeout => Err(ErrorCode::Timeout),
                    Fault::Limit => Err(ErrorCode::Limit),
                    _ => Err(ErrorCode::Denied),
                }
            }
        }
    }
}
