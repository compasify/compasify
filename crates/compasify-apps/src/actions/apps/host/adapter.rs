//! Two transport adapters, one host. The caller owns the sole effect
//! transaction and enforces all user, project, scope, result and quota gates.
//! Native code is trusted operator-compiled code, not a second sandbox.
use compasify_app_sdk::native::{Answer, Call, Host, Input, Invoke, Output, Request};
use integration_sdk::app_database::DatabaseError;
use tokio::sync::{mpsc, oneshot};

pub(in crate::actions::apps) enum Artifact {
    Native(Invoke),
    #[cfg(feature = "wasm-apps")]
    Wasm(Vec<u8>),
}

struct Channel(mpsc::Sender<Request>);
impl Host for Channel {
    fn dispatch(&mut self, call: Call) -> Result<Answer, DatabaseError> {
        let (reply, receive) = oneshot::channel();
        self.0
            .try_send(Request { call, reply })
            .map_err(|_| DatabaseError::TransactionAborted)?;
        receive.blocking_recv().map_err(|_| DatabaseError::TransactionAborted)?
    }
}

pub(in crate::actions::apps) async fn invoke(
    artifact: Artifact,
    input: Input,
    tx: mpsc::Sender<Request>,
) -> Result<Output, ()> {
    match artifact {
        Artifact::Native(call) => {
            // Only pinned functions are callable. A panic closes this run and
            // the channel. Neither adapter receives the application's session.
            tokio::task::spawn_blocking(move || call(input, &mut Channel(tx)))
                .await
                .map_err(|_| ())?
                .map_err(|_| ())
        }
        #[cfg(feature = "wasm-apps")]
        Artifact::Wasm(component) => {
            let hash = integration_sdk::app_package::digest(&component);
            app_runtime_wasm::invoke(&component, &hash, input, tx)
                .await
                .map_err(|_| ())
        }
    }
}
