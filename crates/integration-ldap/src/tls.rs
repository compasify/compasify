use std::sync::Arc;
use std::time::Duration;

use integration_sdk::{DirectoryTlsMode, SdkError, SdkResult, SelfHostedTlsConfig};
use ldap3::LdapConnSettings;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::{ClientConfig, DigitallySignedStruct, RootCertStore, SignatureScheme};
use rustls_pki_types::{CertificateDer, ServerName, UnixTime, pem::PemObject};

/// Danger verifier used ONLY when an organization admin explicitly enables `allow_insecure_tls`.
#[derive(Debug)]
struct DangerNoCertVerify {
    schemes: Vec<SignatureScheme>,
}

impl DangerNoCertVerify {
    fn new() -> Self {
        #[allow(deprecated)]
        let schemes = rustls::crypto::ring::default_provider()
            .signature_verification_algorithms
            .supported_schemes();
        Self { schemes }
    }
}

impl ServerCertVerifier for DangerNoCertVerify {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.schemes.clone()
    }
}

/// Ensures the `ring` crypto provider is installed as the process-wide `rustls` default.
pub fn ensure_rustls_ring_provider() {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
}

/// Builds a `rustls::RootCertStore` populated with native OS CA certificates plus any
/// admin-supplied custom CA PEM certificates.
pub fn build_ldap_root_cert_store(custom_ca_pem: Option<&str>) -> SdkResult<RootCertStore> {
    let mut store = RootCertStore::empty();

    let native = rustls_native_certs::load_native_certs();
    for cert in native.certs {
        let _ = RootCertStore::add(&mut store, cert);
    }

    if let Some(pem) = custom_ca_pem.map(str::trim).filter(|s| !s.is_empty()) {
        let mut parsed = 0_usize;
        for item in CertificateDer::pem_slice_iter(pem.as_bytes()) {
            let der = item
                .map_err(|err| SdkError::TlsError(format!("failed to parse LDAP custom CA PEM certificate: {err}")))?;
            RootCertStore::add(&mut store, der).map_err(|err| {
                SdkError::TlsError(format!("failed to add LDAP custom CA certificate to root store: {err}"))
            })?;
            parsed += 1;
        }
        if parsed == 0 {
            return Err(SdkError::TlsError(
                "LDAP custom CA PEM bundle contained zero valid X.509 certificates".to_owned(),
            ));
        }
    }

    Ok(store)
}

/// Builds a `rustls::ClientConfig` (`ring` provider) for `ldaps://` and `StartTLS` LDAP connections.
pub fn build_rustls_client_config(tls: &SelfHostedTlsConfig) -> SdkResult<Arc<ClientConfig>> {
    ensure_rustls_ring_provider();

    let root_store = build_ldap_root_cert_store(tls.custom_ca_pem.as_deref())?;
    let mut config = ClientConfig::builder()
        .with_root_certificates(root_store)
        .with_no_client_auth();

    if tls.allow_insecure_tls {
        config
            .dangerous()
            .set_certificate_verifier(Arc::new(DangerNoCertVerify::new()));
    }

    Ok(Arc::new(config))
}

/// Configures `ldap3::LdapConnSettings` with timeout, `StartTLS` flag, and custom `rustls::ClientConfig`.
pub fn build_ldap_conn_settings(tls_mode: DirectoryTlsMode, tls: &SelfHostedTlsConfig) -> SdkResult<LdapConnSettings> {
    let timeout = Duration::from_secs(tls.timeout_secs.clamp(3, 120));
    let client_config = build_rustls_client_config(tls)?;

    let settings = LdapConnSettings::new()
        .set_conn_timeout(timeout)
        .set_starttls(tls_mode == DirectoryTlsMode::StartTls)
        .set_no_tls_verify(tls.allow_insecure_tls)
        .set_config(client_config);

    Ok(settings)
}
