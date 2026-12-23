use std::sync::Arc;
use std::time::Duration;

use integration_sync::Timestamp;
use rustls_pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use url::Url;

use super::*;
#[path = "../../integration-sdk/tests/support/test_certificates.rs"]
mod certificates;
use certificates::{TEST_CA_PEM, TEST_LEAF_CERT_PEM, TEST_LEAF_KEY_PEM};

fn config(origin: &str) -> Settings {
    Settings {
        base_url: format!("{origin}/redmine"),
        auth_type: Auth::ApiKey,
        username: None,
        password: "synthetic-token".into(),
        custom_ca_pem: None,
        acknowledge_http: true,
    }
}

fn operator(origin: &str) -> Operator {
    Operator {
        http_origins: vec![origin.into()],
        private_origins: vec![origin.into()],
    }
}

enum Reply {
    Json(Value),
    Status(&'static str, String),
    Stall,
}

async fn mock(replies: Vec<Reply>) -> (Client, JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let client = Client::new(config(&origin), &operator(&origin)).unwrap();
    let task = tokio::spawn(async move {
        let mut requests = Vec::new();
        for reply in replies {
            let (mut socket, _) = tokio::time::timeout(Duration::from_secs(6), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let mut header = Vec::new();
            while !header.ends_with(b"\r\n\r\n") {
                header.push(socket.read_u8().await.unwrap());
            }
            let text = String::from_utf8(header).unwrap();
            assert!(text.to_ascii_lowercase().contains("x-redmine-api-key: synthetic-token"));
            let path = text.split_whitespace().nth(1).unwrap();
            assert!(!path.contains("synthetic-token"));
            requests.push(path.to_owned());
            let (status, extra, body) = match reply {
                Reply::Json(value) => ("200 OK", String::new(), value.to_string()),
                Reply::Status(status, headers) => (status, headers, String::new()),
                Reply::Stall => {
                    tokio::spawn(async move {
                        tokio::time::sleep(Duration::from_millis(750)).await;
                        drop(socket);
                    });
                    continue;
                }
            };
            let response = format!(
                "HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
        }
        requests
    });
    (client, task)
}

#[test]
fn private_and_cleartext_require_distinct_explicit_operator_approvals() {
    let local = "http://127.0.0.1:8800";
    let mut rules = operator(local);
    rules.private_origins.clear();
    assert!(Client::new(config(local), &rules).is_err());
    let mut settings = config(local);
    settings.acknowledge_http = false;
    assert!(Client::new(settings, &operator(local)).is_err());
    assert!(Client::new(config(local), &operator("http://127.0.0.1:8801")).is_err());
    let metadata = "http://169.254.169.254";
    assert!(Client::new(config(metadata), &operator(metadata)).is_err());
    let mut malformed = config("https://example.invalid");
    malformed.custom_ca_pem = Some("not a certificate".into());
    assert!(Client::new(malformed, &Operator::default()).is_err());
}

#[tokio::test]
async fn discovers_only_authorized_metadata_and_requires_explicit_ids() {
    let projects = json!({"total_count":2,"limit":100,"offset":0,"projects":[
        {"id":7,"name":"Parent"},{"id":8,"name":"Child","parent":{"id":7}}
    ]});
    let (client, server) = mock(vec![
        Reply::Json(json!({"user":{"id":42,"mail":"not-returned"}})),
        Reply::Json(projects.clone()),
        Reply::Json(projects),
        Reply::Json(json!({"trackers":[]})),
        Reply::Status("404 Not Found", "".into()),
    ])
    .await;
    let index = client.discover().await.unwrap();
    assert_eq!(index.version, None);
    assert_eq!(index.capabilities["trackers"], "read");
    assert_eq!(index.capabilities["issue_statuses"], "unknown");
    assert_eq!(index.projects[1].parent_id, Some(7));
    assert_eq!(index.approve(&[8, 7, 8]).unwrap(), [7, 8]);
    assert!(index.approve(&[9]).is_err());
    assert!(!serde_json::to_string(&index).unwrap().contains("not-returned"));
    assert_eq!(server.await.unwrap().len(), 5);
}

struct FirstOnly(std::sync::atomic::AtomicBool);

#[async_trait::async_trait]
impl Gate for FirstOnly {
    async fn allowed(&self) -> bool {
        !self.0.swap(true, std::sync::atomic::Ordering::SeqCst)
    }
}

#[tokio::test]
async fn revocation_stops_the_next_page_or_retry_before_credentials_are_sent() {
    for reply in [page(&[1, 2], 0), Reply::Status("503 Busy", "".into())] {
        let (client, server) = mock(vec![reply]).await;
        let guarded = client.guarded(FirstOnly(Default::default()));
        assert!(matches!(
            guarded
                .issues(
                    7,
                    Window {
                        previous: None,
                        upper: upper()
                    }
                )
                .await,
            Err(Failure::Denied)
        ));
        assert_eq!(server.await.unwrap().len(), 1);
    }
}

#[tokio::test]
async fn rejects_project_ids_that_change_when_rendered_in_the_wizard() {
    let projects = json!({"total_count":1,"limit":100,"offset":0,"projects":[
        {"id":9_007_199_254_740_993_i64,"name":"Unsafe"}
    ]});
    let (client, server) = mock(vec![
        Reply::Json(json!({"user":{"id":42}})),
        Reply::Json(projects.clone()),
        Reply::Json(projects),
    ])
    .await;
    assert!(matches!(client.discover().await, Err(Failure::InvalidResponse)));
    assert_eq!(server.await.unwrap().len(), 3);
}

fn page(ids: &[i64], offset: usize) -> Reply {
    let rows = ids
        .iter()
        .map(|id| {
            json!({"id":id,"project":{"id":7},
        "updated_on":if *id==9 {"2026-12-14T00:00:00Z"} else {"2026-12-13T01:00:00Z"},
        "status":{"is_closed":*id==3}})
        })
        .collect::<Vec<_>>();
    Reply::Json(json!({"issues":rows,"offset":offset,"limit":2,"total_count":4}))
}

fn upper() -> Timestamp {
    "2026-12-13T01:01:00Z".parse().unwrap()
}

#[tokio::test]
async fn repeated_equal_count_shifts_and_equal_timestamps_are_reconciled_before_replay() {
    let (client, server) = mock(vec![
        page(&[1, 2], 0),
        page(&[2, 9], 2), // duplicated boundary
        page(&[1, 2], 0),
        page(&[8, 9], 2), // equal count, wrong ID set
        page(&[1, 2], 0),
        page(&[3, 9], 2),
        page(&[1, 2], 0),
        page(&[3, 9], 2),
        page(&[1, 2], 0),
        page(&[3, 9], 2),
        page(&[1, 2], 0),
        page(&[3, 9], 2),
    ])
    .await;
    for previous in [None, Some(upper())] {
        let rows = client
            .issues(
                7,
                Window {
                    previous,
                    upper: upper(),
                },
            )
            .await
            .unwrap();
        assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(rows[2].body["status"]["is_closed"], true);
    }
    let requests = server.await.unwrap();
    for (index, request) in requests.iter().enumerate() {
        let url = Url::parse(&format!("http://fixture.invalid{request}")).unwrap();
        let args = url.query_pairs().collect::<std::collections::HashMap<_, _>>();
        assert_eq!(args["status_id"], "*");
        assert_eq!(args["subproject_id"], "!*");
        assert_eq!(args["sort"], "updated_on:asc,id:asc");
        assert_eq!(args.contains_key("updated_on"), index >= 8);
        if index >= 8 {
            assert_eq!(args["updated_on"], ">=2026-12-12");
        }
    }
}

#[tokio::test]
async fn too_many_issues_are_read_in_date_windows_including_a_day_above_the_limit() {
    let total = |count: u64| {
        let rows: Vec<Value> = Vec::new();
        Reply::Json(json!({"issues": rows, "offset": 0, "limit": 100, "total_count": count}))
    };
    let window = Window {
        previous: None,
        upper: upper(),
    };
    let (client, server) = mock(vec![total(10_001), total(10_001), page(&[1, 2], 0), page(&[3, 9], 2)]).await;
    assert!(matches!(client.issues(7, window).await, Err(Failure::Limit)));
    let mut walk = Client::issue_walk(window).unwrap();
    assert!(matches!(
        client.issues_within(7, window, &walk).await,
        Err(Failure::Limit)
    ));
    assert!(walk.shrink());
    // The second pass finds the server gone, which only proves the first pass was accepted.
    assert!(client.issues_within(7, window, &walk).await.is_err());
    let requests = server.await.unwrap();
    assert!(!requests[0].contains("updated_on="));
    let filter = |request: &str| {
        Url::parse(&format!("http://fixture.invalid{request}"))
            .unwrap()
            .query_pairs()
            .find(|(key, _)| key == "updated_on")
            .map(|(_, value)| value.into_owned())
    };
    assert_eq!(filter(&requests[1]).as_deref(), Some("><1970-01-01|2026-12-14"));
    let half = filter(&requests[2]).unwrap();
    assert!(half.starts_with("><1970-01-01|") && half != "><1970-01-01|2026-12-14");
}

#[tokio::test]
async fn wiki_and_time_entry_failures_are_reported_instead_of_returned_as_empty() {
    let (client, server) = mock(vec![
        Reply::Status("403 Denied", "".into()),
        Reply::Status("404 Missing", "".into()),
        Reply::Json(json!({"wiki_pages": [
            {"title": "Home"}, {"title": "a/b"}, {"title": "Child", "parent": {"title": "Home"}}
        ]})),
    ])
    .await;
    assert_eq!(client.time_entries(7, None).await.unwrap_err(), Failure::Denied);
    assert_eq!(client.wiki_index(7).await.unwrap_err(), Failure::Missing);
    let index = client.wiki_index(7).await.unwrap();
    assert_eq!(index.unsupported, 1);
    assert_eq!(index.pages[1].parent_title.as_deref(), Some("Home"));
    assert_eq!(server.await.unwrap().len(), 3);
}

#[tokio::test]
async fn honors_retry_after_retries_transient_failures_but_never_retries_denial() {
    let (mut client, server) = mock(vec![
        Reply::Stall,
        Reply::Status("429 Too Many Requests", "Retry-After: 1\r\n".into()),
        Reply::Json(json!({"ok":true})),
        Reply::Status("503 Busy", "Retry-After: 3600\r\n".into()),
        Reply::Status("401 Denied", "".into()),
        Reply::Status("403 Denied", "".into()),
    ])
    .await;
    client.timeout = Duration::from_millis(250);
    let start = std::time::Instant::now();
    assert_eq!(client.json("test.json", &[]).await.unwrap().0["ok"], true);
    assert!(start.elapsed() >= Duration::from_secs(1));
    assert_eq!(
        client.json("test.json", &[]).await.unwrap_err(),
        Failure::RetryAfter(3600)
    );
    for _ in 0..2 {
        assert_eq!(client.json("test.json", &[]).await.unwrap_err(), Failure::Denied);
    }
    assert_eq!(server.await.unwrap().len(), 6);
}

#[tokio::test]
async fn caps_attempts_even_if_source_never_recovers() {
    let (client, server) = mock((0..3).map(|_| Reply::Status("503 Busy", "".into())).collect()).await;
    assert_eq!(client.json("test.json", &[]).await.unwrap_err(), Failure::RetryAfter(0));
    assert_eq!(server.await.unwrap().len(), 3);
}

#[tokio::test]
async fn redirect_and_unrelated_attachment_destinations_receive_no_credentials() {
    let recipient = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let external = format!("http://{}/outside", recipient.local_addr().unwrap());
    let (client, server) = mock(vec![
        Reply::Status("302 Found", format!("Location: {external}\r\n")),
        Reply::Status("302 Found", format!("Location: {external}\r\n")),
    ])
    .await;
    assert_eq!(client.json("test.json", &[]).await.unwrap_err(), Failure::Redirect);
    assert_eq!(
        client.attachment(8, "attachments/download/8/a.txt").await.unwrap_err(),
        Failure::Redirect
    );
    for path in [&external, "/outside", "attachments/download/80/other"] {
        assert_eq!(client.attachment(8, path).await.unwrap_err(), Failure::Destination);
    }
    assert_eq!(server.await.unwrap().len(), 2);
    assert!(
        tokio::time::timeout(Duration::from_millis(100), recipient.accept())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn strict_tls_rejects_wrong_ca_and_basic_auth_works_only_with_trusted_certificate() {
    let certificates = CertificateDer::pem_slice_iter(TEST_LEAF_CERT_PEM.as_bytes())
        .map(std::result::Result::unwrap)
        .collect::<Vec<_>>();
    let key = PrivateKeyDer::from_pem_slice(TEST_LEAF_KEY_PEM.as_bytes()).unwrap();
    let config_tls = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certificates, key)
        .unwrap();
    let tls = tokio_rustls::TlsAcceptor::from(Arc::new(config_tls));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("https://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        loop {
            let (socket, _) = listener.accept().await.unwrap();
            let Ok(mut encrypted) = tls.accept(socket).await else {
                continue;
            };
            let mut header = Vec::new();
            while !header.ends_with(b"\r\n\r\n") {
                header.push(encrypted.read_u8().await.unwrap());
            }
            assert!(
                String::from_utf8(header)
                    .unwrap()
                    .to_ascii_lowercase()
                    .contains("authorization: basic ")
            );
            encrypted
                .write_all(
                    b"HTTP/1.1 200 OK\r\nX-Redmine-Version: 6.0.1\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                )
                .await
                .unwrap();
            let _ = encrypted.shutdown().await;
            break;
        }
    });
    let rules = operator(&origin);
    let untrusted = Client::new(config(&origin), &rules).unwrap();
    assert!(untrusted.json("test.json", &[]).await.is_err());
    let mut settings = config(&origin);
    settings.custom_ca_pem = Some(TEST_CA_PEM.to_owned());
    settings.auth_type = Auth::Basic;
    settings.username = Some("fixture".into());
    let trusted = Client::new(settings, &rules).unwrap();
    assert_eq!(
        trusted.json("test.json", &[]).await.unwrap().1.as_deref(),
        Some("6.0.1")
    );
    task.await.unwrap();
}
