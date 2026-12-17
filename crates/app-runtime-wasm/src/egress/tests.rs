use super::*;
use crate::tests::COLD;
use integration_sdk::{app_manifest::AppManifest, app_package::digest};
use outbound::Host;

fn component(name: &str) -> Vec<u8> {
    let path = std::env::var_os(name).unwrap_or_else(|| panic!("build the wasm32-wasip2 guest and set {name}"));
    std::fs::read(path).expect("compiled guest")
}

fn message() -> outbound::Request {
    outbound::Request {
        destination: 0,
        verb: Method::Get,
        path: "/status".into(),
        secret_ref: Some("token".into()),
        body: Vec::new(),
    }
}

fn fixture() -> (State, oneshot::Sender<()>, mpsc::Receiver<Request>) {
    let (sender, rx) = mpsc::channel(1);
    let (live, cancelled) = oneshot::channel();
    (
        State::new(sender, Instant::now() + Duration::from_secs(2), cancelled),
        live,
        rx,
    )
}

#[test]
fn canonical_manifest_requests_only_the_outbound_destination() {
    let raw = include_bytes!("../../../compasify-apps/src/actions/apps/host/profiles/http-probe.json");
    let manifest = AppManifest::parse(raw).unwrap();
    assert_eq!(serde_json::to_vec(&manifest).unwrap(), raw);
    assert!(manifest.database.is_none());
    assert_eq!(manifest.outbound.len(), 1);
    assert_eq!(manifest.outbound[0].secret_ref.as_deref(), Some("token"));
}

#[tokio::test]
async fn isolated_world_can_return_only_the_status_from_a_scripted_host() {
    let _lock = COLD.lock().await;
    let bytes = component("COMPASIFY_TEST_HTTP_COMPONENT");
    let expected = digest(&bytes);
    let panel = component("COMPASIFY_TEST_COMPONENT");
    let other = digest(&panel);
    assert_eq!(verify(&bytes, &other).await, Err(Fault::Digest));
    verify(&bytes, &expected).await.unwrap();
    assert_eq!(crate::verify(&bytes, &expected).await, Err(Fault::Abi));
    crate::verify(&panel, &other).await.unwrap();
    assert_eq!(verify(&panel, &other).await, Err(Fault::Abi));

    let (tx, mut rx) = mpsc::channel::<Request>(1);
    let worker = tokio::spawn(async move {
        let request = rx.recv().await.unwrap();
        assert_eq!(request.destination, 0);
        assert_eq!(request.path, "/status");
        assert_eq!(request.method, "GET");
        assert_eq!(request.secret_ref.as_deref(), Some("token"));
        assert!(request.body.is_empty());
        request.reply.send(Ok((203, b"host-only data".to_vec()))).unwrap();
        assert!(rx.recv().await.is_none());
    });
    assert_eq!(invoke(&bytes, &expected, tx).await, Ok(203));
    worker.await.unwrap();
}

#[tokio::test]
async fn real_component_rejects_denials_oversize_responses_and_stalls() {
    let _lock = COLD.lock().await;
    let bytes = component("COMPASIFY_TEST_HTTP_COMPONENT");
    let expected = digest(&bytes);
    for (reply, fault) in [
        (Err(()), Fault::Denied),
        (Ok((200, vec![0; RECEIVE + 1])), Fault::Limit),
        (Ok((0, Vec::new())), Fault::Denied),
    ] {
        let (tx, mut rx) = mpsc::channel::<Request>(1);
        let worker = tokio::spawn(async move { rx.recv().await.unwrap().reply.send(reply).unwrap() });
        assert_eq!(invoke(&bytes, &expected, tx).await, Err(fault));
        worker.await.unwrap();
    }
    let (tx, mut rx) = mpsc::channel::<Request>(1);
    let worker = tokio::spawn(async move {
        let mut req = rx.recv().await.unwrap();
        req.reply.closed().await;
        assert!(rx.recv().await.is_none());
    });
    let started = Instant::now();
    assert_eq!(invoke(&bytes, &expected, tx).await, Err(Fault::Timeout));
    assert!(started.elapsed() < Duration::from_secs(2));
    worker.await.unwrap();
}

#[tokio::test]
async fn dropping_invocation_closes_a_pending_reply() {
    let _lock = COLD.lock().await;
    let bytes = component("COMPASIFY_TEST_HTTP_COMPONENT");
    let (tx, mut rx) = mpsc::channel::<Request>(1);
    let worker = tokio::spawn(async move { invoke(&bytes, &digest(&bytes), tx).await });
    let mut request = rx.recv().await.unwrap();
    worker.abort();
    assert!(worker.await.unwrap_err().is_cancelled());
    tokio::time::timeout(Duration::from_millis(500), request.reply.closed())
        .await
        .unwrap();
    assert!(rx.recv().await.is_none());
}

#[test]
fn no_authority_before_activation_or_after_failure() {
    let (mut state, _live, mut rx) = fixture();
    assert!(matches!(state.send(message()), Err(ErrorCode::Denied)));
    state.active = true;
    assert!(matches!(state.send(message()), Err(ErrorCode::Denied)));
    assert!(rx.try_recv().is_err());
}

#[test]
fn body_and_profile_are_validated_before_dispatch() {
    for invalid in [
        outbound::Request {
            destination: 1,
            ..message()
        },
        outbound::Request {
            secret_ref: None,
            ..message()
        },
        outbound::Request {
            path: "/info".into(),
            ..message()
        },
        outbound::Request {
            body: vec![1],
            ..message()
        },
        outbound::Request {
            verb: Method::Post,
            body: vec![1; SEND + 1],
            ..message()
        },
    ] {
        let (mut state, _live, mut rx) = fixture();
        state.active = true;
        assert!(state.send(invalid).is_err());
        assert!(rx.try_recv().is_err());
        assert!(state.failure.is_some());
    }
}

#[test]
fn four_calls_per_fresh_store_then_stop() {
    let (mut state, _live, mut rx) = fixture();
    state.active = true;
    let worker = std::thread::spawn(move || {
        for _ in 0..CALLS {
            let request = rx.blocking_recv().unwrap();
            request.reply.send(Ok((200, Vec::new()))).unwrap();
        }
        assert!(rx.blocking_recv().is_none());
    });
    for _ in 0..CALLS {
        assert_eq!(state.send(message()).unwrap(), 200);
    }
    assert!(matches!(state.send(message()), Err(ErrorCode::Limit)));
    drop(state);
    worker.join().unwrap();
}
