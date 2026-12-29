pub mod imported;
pub mod packages;

use laravel::config::filesystems::S3Disk;
use laravel::db;
use laravel::http::UploadedFile;
use laravel::storage::{self, Disk, FileResponse};
use serde::Serialize;

use crate::config::services::app_secret_cipher;
use crate::models::{Organization, SystemSetting};

const DEFAULT_MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
const DEFAULT_ORG_QUOTA_BYTES: u64 = 1024 * 1024 * 1024;
const EDITOR_IMAGE_MAX_BYTES: u64 = 5 * 1024 * 1024;
const S3_REFERENCE_PREFIX: &str = "s3:";
const S3_SECRET_AAD: &[u8] = b"system_settings:s3_secret_access_key";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StorageDriver {
    Local,
    S3,
}

impl StorageDriver {
    pub fn parse(raw: &str) -> Self {
        if raw.trim().eq_ignore_ascii_case("s3") {
            Self::S3
        } else {
            Self::Local
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::S3 => "s3",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UploadPolicy {
    Attachment,
    EditorImage,
    PageAsset,
}

#[derive(Clone, Debug)]
pub struct StorageSettings {
    pub driver: StorageDriver,
    pub s3_endpoint: Option<String>,
    pub s3_bucket: Option<String>,
    pub s3_region: String,
    pub s3_access_key_id: Option<String>,
    pub s3_secret_access_key: Option<String>,
    pub s3_use_path_style: bool,
    pub s3_public_url: Option<String>,
    pub max_upload_file_bytes: u64,
    pub default_org_storage_quota_bytes: u64,
}

#[derive(Clone, Debug)]
pub struct ValidatedUpload {
    pub mime_type: String,
    pub extension: String,
    pub size_bytes: i64,
}

#[derive(Clone, Debug)]
pub struct StoredFile {
    pub storage_disk: String,
    pub storage_path: String,
    pub mime_type: String,
    pub extension: String,
    pub size_bytes: i64,
}

#[derive(Clone, Debug)]
pub struct UploadRejection {
    pub message: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct OrgStorageSummary {
    pub driver: StorageDriver,
    pub used_bytes: u64,
    pub quota_bytes: u64,
    pub max_file_bytes: u64,
}

/// Storage options set in the environment. System Settings uses them for every option left empty.
#[derive(Clone, Debug)]
pub struct StorageEnvironment {
    pub driver: StorageDriver,
    pub s3_endpoint: Option<String>,
    pub s3_bucket: Option<String>,
    pub s3_region: Option<String>,
    pub s3_access_key_id: Option<String>,
    pub s3_secret_access_key: Option<String>,
    pub s3_use_path_style: bool,
    pub s3_public_url: Option<String>,
    pub max_upload_file_bytes: Option<u64>,
    pub default_org_storage_quota_bytes: Option<u64>,
}

impl StorageEnvironment {
    pub fn load() -> Self {
        Self::from_lookup(env_non_empty)
    }

    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Self {
        let bytes = |key| get(key).and_then(|v| v.parse().ok());
        Self {
            driver: get("STORAGE_DRIVER")
                .or_else(|| get("FILESYSTEM_DISK"))
                .map_or(StorageDriver::Local, |raw| StorageDriver::parse(&raw)),
            s3_endpoint: get("AWS_ENDPOINT"),
            s3_bucket: get("AWS_BUCKET"),
            s3_region: get("AWS_DEFAULT_REGION"),
            s3_access_key_id: get("AWS_ACCESS_KEY_ID"),
            s3_secret_access_key: get("AWS_SECRET_ACCESS_KEY"),
            s3_use_path_style: get("AWS_USE_PATH_STYLE_ENDPOINT")
                .is_some_and(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes")),
            s3_public_url: get("AWS_URL"),
            max_upload_file_bytes: bytes("STORAGE_MAX_FILE_BYTES"),
            default_org_storage_quota_bytes: bytes("STORAGE_DEFAULT_ORG_QUOTA_BYTES"),
        }
    }
}

pub async fn resolve_settings() -> laravel::Result<StorageSettings> {
    let row = SystemSetting::find(1).await?;
    Ok(merge_settings(row.as_ref(), StorageEnvironment::load()))
}

/// A value saved in System Settings wins; an empty one falls back to the environment.
pub fn merge_settings(row: Option<&SystemSetting>, env: StorageEnvironment) -> StorageSettings {
    let saved = |field: fn(&SystemSetting) -> &Option<String>| row.and_then(|r| non_empty(field(r).as_deref()));

    StorageSettings {
        driver: saved(|r| &r.storage_driver).map_or(env.driver, |raw| StorageDriver::parse(&raw)),
        s3_endpoint: saved(|r| &r.s3_endpoint).or(env.s3_endpoint),
        s3_bucket: saved(|r| &r.s3_bucket).or(env.s3_bucket),
        s3_region: saved(|r| &r.s3_region)
            .or(env.s3_region)
            .unwrap_or_else(|| "us-east-1".to_owned()),
        s3_access_key_id: saved(|r| &r.s3_access_key_id).or(env.s3_access_key_id),
        s3_secret_access_key: decrypt_secret(row.and_then(|r| r.s3_secret_access_key_encrypted.as_deref()))
            .or(env.s3_secret_access_key),
        s3_use_path_style: row.is_some_and(|r| r.s3_use_path_style) || env.s3_use_path_style,
        s3_public_url: saved(|r| &r.s3_public_url).or(env.s3_public_url),
        max_upload_file_bytes: row
            .and_then(|r| (r.max_upload_file_bytes > 0).then_some(r.max_upload_file_bytes as u64))
            .or(env.max_upload_file_bytes)
            .unwrap_or(DEFAULT_MAX_FILE_BYTES),
        default_org_storage_quota_bytes: row
            .and_then(|r| (r.default_org_storage_quota_bytes >= 0).then_some(r.default_org_storage_quota_bytes as u64))
            .or(env.default_org_storage_quota_bytes)
            .unwrap_or(DEFAULT_ORG_QUOTA_BYTES),
    }
}

pub fn encrypt_s3_secret(plaintext: &str) -> laravel::Result<String> {
    let cipher = app_secret_cipher()
        .map_err(|err| laravel::Error::msg(format!("Failed to initialize storage secret cipher: {err}")))?;
    cipher
        .encrypt_str(plaintext, S3_SECRET_AAD)
        .map_err(|err| laravel::Error::msg(format!("Failed to encrypt storage secret: {err}")))
}

pub fn active_disk(settings: &StorageSettings) -> laravel::Result<(String, Disk)> {
    match settings.driver {
        StorageDriver::Local => Ok(("local".to_owned(), storage::disk("local")?)),
        StorageDriver::S3 => {
            if let Some(ref bucket) = settings.s3_bucket
                && (settings.s3_endpoint.is_some() || settings.s3_access_key_id.is_some())
            {
                let mut s3 = S3Disk::new(bucket.clone(), settings.s3_region.clone());
                if let (Some(key), Some(secret)) = (&settings.s3_access_key_id, &settings.s3_secret_access_key) {
                    s3 = s3.credentials(key.clone(), secret.clone());
                }
                if let Some(ref endpoint) = settings.s3_endpoint {
                    s3 = s3.endpoint(endpoint.clone());
                }
                if settings.s3_use_path_style {
                    s3 = s3.path_style();
                }
                if let Some(ref public_url) = settings.s3_public_url {
                    s3 = s3.public_url(public_url.clone());
                }
                return Ok(("s3".to_owned(), storage::build(s3)?));
            }
            Ok(("s3".to_owned(), storage::disk("s3")?))
        }
    }
}

pub async fn disk_for_stored(disk_name: &str) -> laravel::Result<Disk> {
    if disk_name.eq_ignore_ascii_case("s3") {
        let settings = resolve_settings().await?;
        let mut s3_settings = settings;
        s3_settings.driver = StorageDriver::S3;
        return Ok(active_disk(&s3_settings)?.1);
    }
    storage::disk(disk_name)
}

pub async fn response_for_stored(
    disk_name: &str,
    storage_path: &str,
    download_filename: Option<&str>,
) -> laravel::Result<FileResponse> {
    let disk = disk_for_stored(disk_name).await?;
    match download_filename {
        Some(name) => Ok(disk.download(storage_path)?.name(name)),
        None => disk.response(storage_path),
    }
}

pub async fn delete_stored(disk_name: &str, storage_path: &str) -> laravel::Result<()> {
    if disk_name == imported::DISK {
        // Same lifecycle as the physical native row, including trash recovery.
        // Its FK cascades only when the owner has actually been purged.
        return Ok(());
    }
    let disk = disk_for_stored(disk_name).await?;
    disk.delete(storage_path).await
}

/// Where new files go: the disk name to save with the file, and the disk itself.
pub async fn current_disk() -> laravel::Result<(String, Disk)> {
    active_disk(&resolve_settings().await?)
}

/// Names a file in columns that hold only a path. The disk is part of the value, so files saved
/// before the storage setting changed stay readable. Without a prefix, the file is on the local disk.
pub fn file_reference(disk_name: &str, path: &str) -> String {
    if disk_name.eq_ignore_ascii_case("s3") {
        format!("{S3_REFERENCE_PREFIX}{path}")
    } else {
        path.to_owned()
    }
}

/// The disk name and path behind a value made by [`file_reference`].
pub fn split_reference(reference: &str) -> (&str, &str) {
    match reference.strip_prefix(S3_REFERENCE_PREFIX) {
        Some(path) => ("s3", path),
        None => ("local", reference),
    }
}

/// Stores an upload on the current disk and returns its reference.
pub async fn store_upload_as(dir: &str, file: &UploadedFile, name: &str) -> laravel::Result<String> {
    let (disk_name, disk) = current_disk().await?;
    let path = disk.put_file_as(dir, file, name).await?;
    Ok(file_reference(&disk_name, &path))
}

pub async fn response_for_reference(reference: &str) -> laravel::Result<FileResponse> {
    let (disk_name, path) = split_reference(reference);
    response_for_stored(disk_name, path, None).await
}

pub async fn delete_reference(reference: &str) -> laravel::Result<()> {
    let (disk_name, path) = split_reference(reference);
    delete_stored(disk_name, path).await
}

pub async fn effective_org_quota_bytes(organization_id: u64, settings: &StorageSettings) -> laravel::Result<u64> {
    if let Some(org) = Organization::find(organization_id).await?
        && let Some(override_bytes) = org.settings.get("storage_quota_bytes").and_then(|v| v.as_i64())
    {
        return Ok(if override_bytes <= 0 { 0 } else { override_bytes as u64 });
    }
    Ok(settings.default_org_storage_quota_bytes)
}

pub async fn org_used_storage_bytes(organization_id: u64) -> laravel::Result<u64> {
    let oid = organization_id as i64;
    let attachment_bytes = db::query!(
        "SELECT COALESCE(SUM(a.size_bytes), 0)::bigint
         FROM attachments a
         INNER JOIN issues i ON i.id = a.issue_id
         WHERE i.organization_id = {oid}"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0)
    .max(0) as u64;

    let asset_bytes = db::query!(
        "SELECT COALESCE(SUM(size_bytes), 0)::bigint
         FROM page_assets
         WHERE organization_id = {oid}"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0)
    .max(0) as u64;

    let brand_bytes = db::query!(
        "SELECT COALESCE(SUM(size_bytes), 0)::bigint
         FROM design_brand_files
         WHERE organization_id = {oid}"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0)
    .max(0) as u64;

    let interface_bytes = db::query!(
        "SELECT COALESCE(SUM(size_bytes), 0)::bigint
         FROM page_interfaces
         WHERE organization_id = {oid}"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0)
    .max(0) as u64;

    let chat_bytes = db::query!(
        "SELECT COALESCE(SUM(a.size_bytes), 0)::bigint
         FROM chat_attachments a
         INNER JOIN chat_conversations c ON c.id = a.conversation_id
         WHERE c.organization_id = {oid}"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0)
    .max(0) as u64;

    Ok(attachment_bytes
        .saturating_add(asset_bytes)
        .saturating_add(brand_bytes)
        .saturating_add(interface_bytes)
        .saturating_add(chat_bytes))
}

pub async fn org_storage_summary(organization_id: u64) -> laravel::Result<OrgStorageSummary> {
    let settings = resolve_settings().await?;
    let used_bytes = org_used_storage_bytes(organization_id).await?;
    let quota_bytes = effective_org_quota_bytes(organization_id, &settings).await?;
    Ok(OrgStorageSummary {
        driver: settings.driver,
        used_bytes,
        quota_bytes,
        max_file_bytes: settings.max_upload_file_bytes,
    })
}

pub async fn store_validated_bytes(
    organization_id: u64,
    dir: &str,
    filename_override: Option<&str>,
    client_filename: &str,
    bytes: &[u8],
    policy: UploadPolicy,
) -> laravel::Result<Result<StoredFile, UploadRejection>> {
    let validated = match inspect_magic_bytes(bytes, client_filename, policy) {
        Ok(v) => v,
        Err(message) => return Ok(Err(UploadRejection { message })),
    };

    let settings = resolve_settings().await?;
    if let Err(message) = enforce_limits(organization_id, bytes.len() as u64, policy, &settings).await? {
        return Ok(Err(UploadRejection { message }));
    }

    let (disk_name, disk) = active_disk(&settings)?;
    let stored_name = match filename_override {
        Some(custom) => custom.to_owned(),
        None => format!("{}.{}", laravel::str::random(24), validated.extension),
    };
    let clean_dir = dir.trim_matches('/');
    let storage_path = if clean_dir.is_empty() {
        stored_name
    } else {
        format!("{clean_dir}/{stored_name}")
    };

    disk.put(&storage_path, bytes).await?;

    Ok(Ok(StoredFile {
        storage_disk: disk_name,
        storage_path,
        mime_type: validated.mime_type,
        extension: validated.extension,
        size_bytes: validated.size_bytes,
    }))
}

pub async fn enforce_limits(
    organization_id: u64,
    file_size: u64,
    policy: UploadPolicy,
    settings: &StorageSettings,
) -> laravel::Result<Result<(), String>> {
    let max_file = match policy {
        UploadPolicy::EditorImage => settings.max_upload_file_bytes.min(EDITOR_IMAGE_MAX_BYTES),
        UploadPolicy::Attachment | UploadPolicy::PageAsset => settings.max_upload_file_bytes,
    };
    if max_file > 0 && file_size > max_file {
        return Ok(Err(format!(
            "File exceeds the maximum allowed upload size of {} bytes.",
            max_file
        )));
    }

    let quota = effective_org_quota_bytes(organization_id, settings).await?;
    if quota > 0 {
        let used = org_used_storage_bytes(organization_id).await?;
        if used.saturating_add(file_size) > quota {
            return Ok(Err(format!(
                "Organization storage quota exceeded ({used} / {quota} bytes used)."
            )));
        }
    }

    Ok(Ok(()))
}

pub fn inspect_magic_bytes(
    bytes: &[u8],
    client_filename: &str,
    policy: UploadPolicy,
) -> Result<ValidatedUpload, String> {
    if bytes.is_empty() {
        return Err("Uploaded file cannot be empty.".to_owned());
    }

    let client_ext = extract_client_extension(client_filename);
    if is_blocked_extension(client_ext.as_deref()) {
        return Err("This file extension is not permitted for security reasons.".to_owned());
    }

    if is_dangerous_executable_or_script(bytes) {
        return Err("Executable, script, or active HTML content is not permitted.".to_owned());
    }

    let detected = detect_mime_from_magic(bytes, client_ext.as_deref());
    let Some((mime, ext)) = detected else {
        return Err("Unsupported or unrecognized file content signature.".to_owned());
    };

    if policy == UploadPolicy::EditorImage && !matches!(mime, "image/png" | "image/jpeg" | "image/gif" | "image/webp") {
        return Err("Editor uploads must be a valid PNG, JPEG, GIF, or WebP image.".to_owned());
    }

    if let Some(claimed) = client_ext.as_deref() {
        if matches!(claimed, "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp") && !mime.starts_with("image/") {
            return Err("File content does not match the claimed image extension.".to_owned());
        }
        if claimed == "pdf" && mime != "application/pdf" {
            return Err("File content does not match the claimed PDF extension.".to_owned());
        }
    }

    Ok(ValidatedUpload {
        mime_type: mime.to_owned(),
        extension: ext.to_owned(),
        size_bytes: bytes.len() as i64,
    })
}

fn extract_client_extension(filename: &str) -> Option<String> {
    let base = filename.rsplit(['/', '\\']).next().unwrap_or(filename).trim();
    let (_, ext) = base.rsplit_once('.')?;
    let clean: String = ext
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase();
    if clean.is_empty() { None } else { Some(clean) }
}

fn is_blocked_extension(ext: Option<&str>) -> bool {
    matches!(
        ext,
        Some(
            "exe"
                | "dll"
                | "com"
                | "bat"
                | "cmd"
                | "sh"
                | "bash"
                | "zsh"
                | "ps1"
                | "msi"
                | "scr"
                | "vbs"
                | "vbe"
                | "js"
                | "mjs"
                | "cjs"
                | "jse"
                | "html"
                | "htm"
                | "xhtml"
                | "svg"
                | "php"
                | "phtml"
                | "jsp"
                | "asp"
                | "aspx"
                | "jar"
                | "hta"
        )
    )
}

fn is_dangerous_executable_or_script(bytes: &[u8]) -> bool {
    if bytes.starts_with(b"MZ")
        || bytes.starts_with(b"\x7fELF")
        || bytes.starts_with(&[0xFE, 0xED, 0xFA, 0xCE])
        || bytes.starts_with(&[0xCE, 0xFA, 0xED, 0xFE])
        || bytes.starts_with(&[0xFE, 0xED, 0xFA, 0xCF])
        || bytes.starts_with(&[0xCF, 0xFA, 0xED, 0xFE])
        || bytes.starts_with(&[0xCA, 0xFE, 0xBA, 0xBE])
        || bytes.starts_with(b"#!")
    {
        return true;
    }

    let head_len = bytes.len().min(512);
    if let Ok(head) = std::str::from_utf8(&bytes[..head_len]) {
        let lower = head.trim_start().to_ascii_lowercase();
        if lower.starts_with("<!doctype html")
            || lower.starts_with("<html")
            || lower.starts_with("<script")
            || lower.starts_with("<svg")
            || lower.starts_with("<?php")
            || lower.contains("<script")
        {
            return true;
        }
    }

    false
}

fn detect_mime_from_magic(bytes: &[u8], client_ext: Option<&str>) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some(("image/png", "png"));
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(("image/jpeg", "jpg"));
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some(("image/gif", "gif"));
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(("image/webp", "webp"));
    }
    if bytes.starts_with(b"BM") && bytes.len() >= 14 {
        return Some(("image/bmp", "bmp"));
    }
    if bytes.starts_with(b"%PDF-") {
        return Some(("application/pdf", "pdf"));
    }
    if bytes.starts_with(&[0x50, 0x4B, 0x03, 0x04]) || bytes.starts_with(&[0x50, 0x4B, 0x05, 0x06]) {
        return Some(match client_ext {
            Some("docx") => (
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
                "docx",
            ),
            Some("xlsx") => (
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                "xlsx",
            ),
            Some("pptx") => (
                "application/vnd.openxmlformats-officedocument.presentationml.presentation",
                "pptx",
            ),
            _ => ("application/zip", "zip"),
        });
    }
    if bytes.starts_with(&[0x1F, 0x8B]) {
        return Some(("application/gzip", "gz"));
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        if &bytes[8..12] == b"avif" {
            return Some(("image/avif", "avif"));
        }
        return Some(("video/mp4", "mp4"));
    }
    if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return Some(("video/webm", "webm"));
    }
    if bytes.starts_with(b"OggS") {
        return Some(("audio/ogg", "ogg"));
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
        return Some(("audio/wav", "wav"));
    }
    if bytes.starts_with(b"ID3") || (bytes.len() >= 2 && bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0) {
        return Some(("audio/mpeg", "mp3"));
    }

    let sample_len = bytes.len().min(4096);
    if !bytes[..sample_len].contains(&0) && std::str::from_utf8(&bytes[..sample_len]).is_ok() {
        return Some(match client_ext {
            Some("csv") => ("text/csv", "csv"),
            Some("json") => ("application/json", "json"),
            Some("md" | "markdown") => ("text/markdown", "md"),
            Some("xml") => ("application/xml", "xml"),
            Some("yaml" | "yml") => ("text/yaml", "yaml"),
            _ => ("text/plain", "txt"),
        });
    }

    None
}

fn non_empty(val: Option<&str>) -> Option<String> {
    val.map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
}

fn env_non_empty(key: &str) -> Option<String> {
    std::env::var(key).ok().and_then(|v| non_empty(Some(&v)))
}

fn decrypt_secret(encrypted: Option<&str>) -> Option<String> {
    let raw = non_empty(encrypted)?;
    let cipher = app_secret_cipher().ok()?;
    cipher
        .decrypt_str(&raw, S3_SECRET_AAD)
        .ok()
        .filter(|s| !s.trim().is_empty())
}
