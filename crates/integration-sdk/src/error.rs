use thiserror::Error;

/// Unified error type returned by `integration-sdk` primitives and plugin implementations.
#[derive(Debug, Error)]
pub enum SdkError {
    #[error("invalid configuration: {0}")]
    InvalidConfig(String),

    #[error("SSRF policy blocked target '{0}': {1}")]
    SsrfBlocked(String, String),

    #[error("TLS configuration error: {0}")]
    TlsError(String),

    #[error("encryption error: {0}")]
    CryptoError(String),

    #[error("HTTP transport error: {0}")]
    Transport(String),

    #[error("authentication failed: {0}")]
    AuthFailed(String),

    #[error("directory error: {0}")]
    Directory(String),

    #[error("plugin '{plugin_id}' does not support action '{action_id}'")]
    UnsupportedAction { plugin_id: String, action_id: String },

    #[error("not found: {0}")]
    NotFound(String),
}

/// Convenience result alias for `integration-sdk` operations.
pub type SdkResult<T> = Result<T, SdkError>;
