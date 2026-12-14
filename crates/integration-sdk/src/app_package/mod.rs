//! CPK1: canonical signed inventory shared by the developer CLI, intake and
//! the review worker. This is not a Wasm compiler or a trust store.
mod directory;
#[cfg(test)]
mod tests;
mod zip;

use crate::{
    app_database::Table,
    app_manifest::{AppManifest, Capability, FILE_NAME, MAX_MANIFEST_BYTES, Runtime},
};
use base64::{Engine, engine::general_purpose::STANDARD};
pub use directory::{import_path, pack, pack_project, read_file};
use ring::{
    rand::SystemRandom,
    signature::{ED25519, Ed25519KeyPair, KeyPair, UnparsedPublicKey},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

pub const MAX_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_FILES: usize = 64;
pub const COMPONENT: &str = "component.wasm";
pub const PANEL: &str = "ui/panel.js";
pub const SIGNATURE: &str = "signature.json";
pub const EMPTY_COMPONENT: &[u8] = b"\0asm\x0d\0\x01\0";

#[derive(Debug, thiserror::Error)]
pub enum PackageError {
    #[error("package too large or too many files")]
    Limit,
    #[error("expected canonical CPK1 ZIP (stored entries only)")]
    Archive,
    #[error("unexpected path, missing or invalid content")]
    Content,
    #[error("native-only apps cannot be packed into a .cpk")]
    NativeOnly,
    #[error("invalid manifest or migration")]
    Schema,
    #[error("invalid signing key or signature")]
    Signature,
    #[error("package verification timed out")]
    Timeout,
    #[error("cannot read package input")]
    Io(#[from] std::io::Error),
}

use PackageError::*;
type Result<T> = std::result::Result<T, PackageError>;
type Files = BTreeMap<String, Vec<u8>>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Proof {
    public_key: String,
    signature: String,
}

/// Exact material covered by the signature. Never re-open a developer path
/// between ABI validation, deployment and execution.
pub struct Verified {
    pub component: Vec<u8>,
    pub panel: Option<Vec<u8>>,
    pub migrations: Vec<Vec<u8>>,
    pub manifest: AppManifest,
    pub digest: String,
    pub public_key: String,
    /// Exact match on a valid component with no imports, exports or code.
    /// This profile is exclusively for testing the review workflow. It has no
    /// entry point. New ABI support requires a new scanner and new approval.
    pub empty_component: bool,
}

pub fn digest(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub fn generate_key() -> Result<(String, String)> {
    let doc = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).map_err(|_| Signature)?;
    let key = Ed25519KeyPair::from_pkcs8(doc.as_ref()).map_err(|_| Signature)?;
    let body = STANDARD.encode(doc.as_ref());
    Ok((
        format!("-----BEGIN PRIVATE KEY-----\n{body}\n-----END PRIVATE KEY-----\n"),
        hex::encode(key.public_key()),
    ))
}

pub fn valid_public_key(value: &str) -> bool {
    if !crate::app_manifest::valid_digest(value) {
        return false;
    }
    let mut bytes = [0_u8; 32];
    hex::decode_to_slice(value, &mut bytes).is_ok()
        && ed25519_dalek::VerifyingKey::from_bytes(&bytes).is_ok_and(|key| !key.is_weak())
}

fn credential(bytes: &[u8]) -> bool {
    [
        b"PRIVATE KEY-----".as_slice(),
        b"-----BEGIN OPENSSH",
        b"\"client_secret\":",
        b"AWS_SECRET_ACCESS_KEY=",
        b"-----BEGIN PGP PRIVATE",
        b"Authorization: Bearer ",
    ]
    .iter()
    .any(|needle| bytes.windows(needle.len()).any(|part| part == *needle))
}

fn file<'a>(files: &'a Files, name: &str) -> Result<&'a [u8]> {
    files
        .get(name)
        .filter(|v| !v.is_empty())
        .map(Vec::as_slice)
        .ok_or(Content)
}

fn manifest(files: &Files) -> Result<AppManifest> {
    let raw = file(files, FILE_NAME)?;
    let manifest = AppManifest::parse(raw).map_err(|_| Schema)?;
    if !manifest.targets.contains(&Runtime::Wasm) || serde_json::to_vec(&manifest).map_err(|_| Schema)? != raw {
        return Err(Schema);
    }
    if !file(files, COMPONENT)?.starts_with(EMPTY_COMPONENT) {
        return Err(Content);
    }
    let mut allowed = BTreeSet::from([FILE_NAME.to_owned(), COMPONENT.into()]);
    if manifest.slot.is_some() {
        std::str::from_utf8(file(files, PANEL)?).map_err(|_| Content)?;
        allowed.insert(PANEL.into());
    }
    if let Some(db) = &manifest.database {
        for m in &db.migrations {
            let name = format!("migrations/{}.json", m.version);
            let bytes = file(files, &name)?;
            if bytes.len() > MAX_MANIFEST_BYTES || digest(bytes) != m.digest {
                return Err(Schema);
            }
            let mut snapshot = db.clone();
            snapshot.tables = serde_json::from_slice::<Vec<Table>>(bytes).map_err(|_| Schema)?;
            snapshot.migrations.truncate(m.version as usize);
            snapshot.version = m.version;
            snapshot.validate().map_err(|_| Schema)?;
            if m.version == db.version && snapshot.tables != db.tables {
                return Err(Schema);
            }
            if snapshot
                .tables
                .iter()
                .flat_map(|t| &t.columns)
                .any(|c| c.reference.is_some())
                && !manifest.capabilities.contains(&Capability::IssueRead)
            {
                return Err(Schema);
            }
            allowed.insert(name);
        }
    }
    if allowed.len() != files.len() || files.iter().any(|(k, v)| !allowed.contains(k) || credential(v)) {
        return Err(Content);
    }
    Ok(manifest)
}

fn message(files: &Files, manifest: &AppManifest, public_key: &str) -> Result<Vec<u8>> {
    let inventory = files
        .iter()
        .map(|(path, data)| (path, data.len(), digest(data)))
        .collect::<Vec<_>>();
    serde_json::to_vec(&("compasify:cpk:1", public_key, manifest, inventory)).map_err(|_| Content)
}

fn seal(mut files: Files, pem: &str) -> Result<Vec<u8>> {
    let body = pem
        .trim()
        .strip_prefix("-----BEGIN PRIVATE KEY-----")
        .and_then(|s| s.strip_suffix("-----END PRIVATE KEY-----"))
        .ok_or(Signature)?;
    let der = STANDARD
        .decode(body.split_whitespace().collect::<String>())
        .map_err(|_| Signature)?;
    let key = Ed25519KeyPair::from_pkcs8(&der).map_err(|_| Signature)?;
    let public_key = hex::encode(key.public_key());
    let payload = message(&files, &manifest(&files)?, &public_key)?;
    let proof = Proof {
        public_key,
        signature: hex::encode(key.sign(&payload)),
    };
    files.insert(SIGNATURE.into(), serde_json::to_vec(&proof).map_err(|_| Signature)?);
    zip::encode(&files)
}

fn unsigned(mut files: Files) -> Result<Vec<u8>> {
    manifest(&files)?;
    let proof = Proof {
        public_key: "0".repeat(64),
        signature: "0".repeat(128),
    };
    files.insert(SIGNATURE.into(), serde_json::to_vec(&proof).map_err(|_| Signature)?);
    zip::encode(&files)?;
    files.remove(SIGNATURE);
    zip::encode(&files)
}

/// Read the canonical package identity, not a second mutable disk snapshot.
/// This function does not establish trust; use verify before intake.
pub fn identity(archive: &[u8]) -> Result<(String, String)> {
    let files = zip::decode(archive)?;
    let spec = AppManifest::parse(file(&files, FILE_NAME)?).map_err(|_| Schema)?;
    Ok((spec.id, spec.version))
}

/// Development intake has a distinct type, not a Verified or a fake signer.
/// All archive and declarative checks are identical to private packages.
pub struct Development {
    pub manifest: AppManifest,
    pub digest: String,
    pub component: Vec<u8>,
    pub panel: Option<Vec<u8>>,
}

pub fn development(archive: &[u8]) -> Result<Development> {
    let files = zip::decode(archive)?;
    if files.contains_key(SIGNATURE) {
        return Err(Signature);
    }
    let manifest = manifest(&files)?;
    let component = file(&files, COMPONENT)?;
    if component == EMPTY_COMPONENT {
        return Err(Content);
    }
    Ok(Development {
        manifest,
        digest: digest(archive),
        component: component.to_vec(),
        panel: files.get(PANEL).cloned(),
    })
}

/// Sign an unsigned CPK1. Do not silently replace an existing signature.
pub fn sign(archive: &[u8], pem: &str) -> Result<Vec<u8>> {
    seal(zip::decode(archive)?, pem)
}

/// Verify content and proof of possession. The signer is NOT trusted merely
/// because the signature is valid. Callers must independently bind the key.
pub fn verify(archive: &[u8]) -> Result<Verified> {
    let start = Instant::now();
    let mut files = zip::decode(archive)?;
    let raw = files.remove(SIGNATURE).filter(|v| v.len() < 512).ok_or(Signature)?;
    let proof: Proof = serde_json::from_slice(&raw).map_err(|_| Signature)?;
    if !valid_public_key(&proof.public_key)
        || serde_json::to_vec(&proof).map_err(|_| Signature)? != raw
        || proof.signature != proof.signature.to_ascii_lowercase()
    {
        return Err(Signature);
    }
    let key = hex::decode(&proof.public_key).map_err(|_| Signature)?;
    let signature = hex::decode(&proof.signature).map_err(|_| Signature)?;
    let manifest = manifest(&files)?;
    UnparsedPublicKey::new(&ED25519, key)
        .verify(&message(&files, &manifest, &proof.public_key)?, &signature)
        .map_err(|_| Signature)?;
    let result = Verified {
        component: file(&files, COMPONENT)?.to_vec(),
        panel: files.get(PANEL).cloned(),
        migrations: manifest
            .database
            .iter()
            .flat_map(|db| db.migrations.iter())
            .map(|m| file(&files, &format!("migrations/{}.json", m.version)).map(|b| b.to_vec()))
            .collect::<Result<Vec<_>>>()?,
        manifest,
        public_key: proof.public_key,
        digest: digest(archive),
        empty_component: file(&files, COMPONENT)? == EMPTY_COMPONENT,
    };
    if start.elapsed() > Duration::from_secs(8) {
        return Err(Timeout);
    }
    Ok(result)
}
