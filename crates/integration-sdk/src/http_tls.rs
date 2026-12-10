use std::time::Duration;

use rustls::RootCertStore;
use rustls_pki_types::{CertificateDer, pem::PemObject};
use serde::{Deserialize, Serialize};

use crate::error::{SdkError, SdkResult};
use crate::ssrf::ValidatedTarget;

/// TLS and timeout configuration for self-hosted HTTP integrations (OIDC IdPs, GitLab/GitHub Enterprise, Wikis, etc.).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelfHostedTlsConfig {
    pub custom_ca_pem: Option<String>,
    pub allow_insecure_tls: bool,
    pub timeout_secs: u64,
}

impl Default for SelfHostedTlsConfig {
    fn default() -> Self {
        Self {
            custom_ca_pem: None,
            allow_insecure_tls: false,
            timeout_secs: 15,
        }
    }
}

/// Builds a `rustls::RootCertStore` seeded with Mozilla WebPKI roots and optional custom CA PEMs.
pub fn build_root_cert_store(custom_ca_pem: Option<&str>) -> SdkResult<RootCertStore> {
    let mut store = RootCertStore::empty();
    store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    if let Some(pem) = custom_ca_pem.map(str::trim).filter(|s| !s.is_empty()) {
        let mut parsed = 0_usize;
        for cert in CertificateDer::pem_slice_iter(pem.as_bytes()) {
            let der =
                cert.map_err(|err| SdkError::TlsError(format!("failed to parse custom CA PEM certificate: {err}")))?;
            store
                .add(der)
                .map_err(|err| SdkError::TlsError(format!("failed to add custom CA certificate to store: {err}")))?;
            parsed += 1;
        }
        if parsed == 0 {
            return Err(SdkError::TlsError(
                "custom CA PEM bundle contained zero valid X.509 certificates".to_owned(),
            ));
        }
    }

    Ok(store)
}

/// Factory for hardened `reqwest::Client` instances backed by `rustls` (`ring`), custom CA
/// bundles, no-redirect SSRF protection, and optional DNS pinning.
#[derive(Debug, Clone, Copy, Default)]
pub struct SelfHostedHttpClient;

impl SelfHostedHttpClient {
    /// Builds a `reqwest::Client` enforcing `tls` settings, `Policy::none()` redirect safety,
    /// and optional DNS pinning from `pinned_target`.
    pub fn build_client(
        tls: &SelfHostedTlsConfig,
        pinned_target: Option<&ValidatedTarget>,
    ) -> SdkResult<reqwest::Client> {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();

        let timeout = Duration::from_secs(tls.timeout_secs.clamp(3, 120));
        let mut builder = reqwest::Client::builder()
            .tls_backend_rustls()
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none());

        if let Some(pem) = tls.custom_ca_pem.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let certs = reqwest::Certificate::from_pem_bundle(pem.as_bytes())
                .map_err(|err| SdkError::TlsError(format!("failed to parse custom CA PEM bundle: {err}")))?;
            if certs.is_empty() {
                return Err(SdkError::TlsError(
                    "custom CA PEM bundle contained zero valid X.509 certificates".to_owned(),
                ));
            }
            builder = builder.tls_certs_merge(certs);
        }

        if tls.allow_insecure_tls {
            builder = builder
                .tls_danger_accept_invalid_certs(true)
                .tls_danger_accept_invalid_hostnames(true);
        }

        if let Some(target) = pinned_target
            && !target.resolved_addrs.is_empty()
        {
            builder = builder.resolve_to_addrs(&target.host, &target.resolved_addrs);
        }

        builder
            .build()
            .map_err(|err| SdkError::TlsError(format!("failed to construct HTTP TLS client: {err}")))
    }
}
