use std::net::SocketAddr;
use std::sync::Arc;

use integration_sdk::{SdkError, SelfHostedHttpClient, SelfHostedTlsConfig, SsrfPolicy};
use rustls::ServerConfig;
use rustls_pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

#[path = "support/test_certificates.rs"]
mod certificates;
use certificates::{TEST_CA_PEM, TEST_LEAF_CERT_PEM, TEST_LEAF_KEY_PEM};

async fn spawn_test_https_server() -> (SocketAddr, tokio::task::JoinHandle<()>) {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();

    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(TEST_LEAF_CERT_PEM.as_bytes())
        .map(|r| r.expect("valid leaf cert PEM"))
        .collect();
    let key = PrivateKeyDer::from_pem_slice(TEST_LEAF_KEY_PEM.as_bytes()).expect("valid private key PEM");

    let server_config = ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .expect("server TLS config should build");

    let acceptor = TlsAcceptor::from(Arc::new(server_config));
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind local TLS listener");
    let addr = listener.local_addr().expect("local_addr");

    let handle = tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                let Ok(mut tls_stream) = acceptor.accept(stream).await else {
                    return;
                };
                let mut buf = [0_u8; 2048];
                let n = tls_stream.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let response = if req.starts_with("GET /redirect ") {
                    "HTTP/1.1 302 Found\r\nLocation: http://169.254.169.254/latest\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                } else {
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
                };
                let _ = tls_stream.write_all(response.as_bytes()).await;
                let _ = tls_stream.shutdown().await;
            });
        }
    });

    (addr, handle)
}

#[tokio::test]
async fn self_hosted_http_client_supports_custom_ca_insecure_tls_and_no_redirects() {
    let (addr, server_handle) = spawn_test_https_server().await;
    let url = format!("https://127.0.0.1:{}/ok", addr.port());

    // 1. Default strict client rejects untrusted self-signed CA.
    let strict_client = SelfHostedHttpClient::build_client(&SelfHostedTlsConfig::default(), None).unwrap();
    let err = strict_client
        .get(&url)
        .send()
        .await
        .expect_err("default client must reject untrusted CA");
    assert!(err.is_connect() || err.is_request());

    // 2. Client with custom CA PEM trusts the local TLS server.
    let custom_ca_cfg = SelfHostedTlsConfig {
        custom_ca_pem: Some(TEST_CA_PEM.to_owned()),
        allow_insecure_tls: false,
        timeout_secs: 10,
    };
    let ca_client = SelfHostedHttpClient::build_client(&custom_ca_cfg, None).unwrap();
    let resp = ca_client
        .get(&url)
        .send()
        .await
        .expect("custom CA PEM must trust test server");
    assert_eq!(resp.status().as_u16(), 200);
    assert_eq!(resp.text().await.unwrap(), "ok");

    // 3. Redirects are NOT followed (SSRF pivot prevention).
    let redirect_url = format!("https://127.0.0.1:{}/redirect", addr.port());
    let redirect_resp = ca_client
        .get(&redirect_url)
        .send()
        .await
        .expect("redirect response should return 302 without following");
    assert_eq!(redirect_resp.status().as_u16(), 302);

    // 4. allow_insecure_tls bypasses CA verification when explicitly enabled by admin.
    let insecure_cfg = SelfHostedTlsConfig {
        custom_ca_pem: None,
        allow_insecure_tls: true,
        timeout_secs: 10,
    };
    let insecure_client = SelfHostedHttpClient::build_client(&insecure_cfg, None).unwrap();
    let resp = insecure_client
        .get(&url)
        .send()
        .await
        .expect("allow_insecure_tls should connect to untrusted server");
    assert_eq!(resp.status().as_u16(), 200);

    // 5. DNS pinning via ValidatedTarget.
    let policy = SsrfPolicy::new(vec!["localhost".to_owned()]);
    let mut target = policy
        .validate_http_url(&format!("https://localhost:{}/ok", addr.port()))
        .unwrap();
    target.resolved_addrs = vec![addr];
    let pinned_client = SelfHostedHttpClient::build_client(&custom_ca_cfg, Some(&target)).unwrap();
    let pinned_resp = pinned_client
        .get(&target.url)
        .send()
        .await
        .expect("pinned target should connect to local server");
    assert_eq!(pinned_resp.status().as_u16(), 200);

    // 6. Invalid custom CA PEM returns SdkError::TlsError.
    let bad_ca_cfg = SelfHostedTlsConfig {
        custom_ca_pem: Some("not-a-valid-pem-certificate".to_owned()),
        allow_insecure_tls: false,
        timeout_secs: 10,
    };
    let bad_res = SelfHostedHttpClient::build_client(&bad_ca_cfg, None);
    assert!(matches!(bad_res, Err(SdkError::TlsError(_))));

    server_handle.abort();
}
