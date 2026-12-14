//! A transaction-owned disk for migration files. No object can survive a failed
//! import, become visible before commit or be read through another native owner.
use crate::config::services::app_secret_cipher;
use crate::models::{Attachment, PageAsset};
use base64::{engine::general_purpose::STANDARD, read::DecoderReader};
use laravel::{
    abort_unless, db,
    http::{IntoResponse, Response},
    prelude::*,
};
use sha2::{Digest, Sha256};
use std::io::Read;

pub(crate) const DISK: &str = "sync-blob";
const MAX: u64 = 16 * 1024 * 1024;

#[derive(Clone, Copy)]
pub(crate) enum Owner {
    Issue(i64, i64),
    Page(i64, i64),
}

impl Owner {
    fn aad(self, path: &str) -> String {
        match self {
            Self::Issue(parent, id) => format!("sync:issue:{parent}:{id}:{path}"),
            Self::Page(parent, id) => format!("sync:page:{parent}:{id}:{path}"),
        }
    }
}

/// Stream into one bounded, request-local temporary buffer. No disk names or
/// URLs come from the source. Errors drop the buffer before a native row exists.
pub(crate) fn stage(encoded: &str, size: i64, hash: &str) -> laravel::Result<Vec<u8>> {
    abort_unless((1..=MAX as i64).contains(&size), 413)?;
    abort_unless(
        encoded.len() == (size as usize).div_ceil(3) * 4 && hash.len() == 64,
        422,
    )?;
    let mut reader = DecoderReader::new(encoded.as_bytes(), &STANDARD);
    let mut bytes = Vec::with_capacity(size as usize);
    let mut chunk = [0; 8192];
    let mut digest = Sha256::new();
    loop {
        let n = reader.read(&mut chunk).map_err(|_| laravel::abort(422))?;
        if n == 0 {
            break;
        }
        abort_unless(bytes.len() + n <= size as usize, 422)?;
        digest.update(&chunk[..n]);
        bytes.extend_from_slice(&chunk[..n]);
    }
    abort_unless(
        bytes.len() == size as usize && hex::encode(digest.finalize()) == hash,
        422,
    )?;
    Ok(bytes)
}

pub(crate) async fn persist(owner: Owner, path: &str, hash: &str, encoded: &str) -> laravel::Result<()> {
    let (attachment, asset) = match owner {
        Owner::Issue(_, id) => (Some(id), None),
        Owner::Page(_, id) => (None, Some(id)),
    };
    let cipher = app_secret_cipher()
        .map_err(|_| laravel::abort(503))?
        .encrypt_str(encoded, owner.aad(path).as_bytes())
        .map_err(|_| laravel::abort(503))?;
    db::query!(
        "INSERT INTO sync_graph_blobs (storage_path,attachment_id,asset_id,sha256,payload_cipher)
         VALUES ({path},{attachment},{asset},{hash},{cipher})"
    )
    .statement()
    .await?;
    Ok(())
}

#[derive(db::FromRow)]
struct Blob {
    sha256: String,
    payload_cipher: String,
}

pub(crate) async fn read(owner: Owner, path: &str, size: i64) -> laravel::Result<Vec<u8>> {
    let (attachment, asset) = match owner {
        Owner::Issue(_, id) => (Some(id), None),
        Owner::Page(_, id) => (None, Some(id)),
    };
    let blob = db::query!(
        "SELECT sha256,payload_cipher FROM sync_graph_blobs WHERE storage_path={path}
         AND (attachment_id={attachment} OR asset_id={asset}) AND octet_length(payload_cipher)<=30000000"
    )
    .select_one_as::<Blob>()
    .await?
    .or_abort(404)?;
    let encoded = app_secret_cipher()
        .map_err(|_| laravel::abort(503))?
        .decrypt_str(&blob.payload_cipher, owner.aad(path).as_bytes())
        .map_err(|_| laravel::abort(409))?;
    stage(&encoded, size, &blob.sha256)
}

pub(crate) async fn page_bytes(asset: &PageAsset) -> laravel::Result<Vec<u8>> {
    read(
        Owner::Page(asset.page_id as i64, asset.id as i64),
        &asset.storage_path,
        asset.size_bytes,
    )
    .await
}

// Called only after the normal web/API owner policy. Ordinary disk responses
// retain the framework's streaming and range-request handling.
pub(crate) async fn issue_response(a: &Attachment, download: Option<&str>) -> laravel::Result<Response> {
    if a.storage_disk != DISK {
        return Ok(super::response_for_stored(&a.storage_disk, &a.storage_path, download)
            .await?
            .into_response());
    }
    let bytes = read(
        Owner::Issue(a.issue_id as i64, a.id as i64),
        &a.storage_path,
        a.size_bytes,
    )
    .await?;
    Ok(response(bytes, &a.mime_type, &a.filename, download.is_some()))
}

pub(crate) async fn page_response(a: &PageAsset, download: Option<&str>) -> laravel::Result<Response> {
    if a.storage_disk != DISK {
        return Ok(super::response_for_stored(&a.storage_disk, &a.storage_path, download)
            .await?
            .into_response());
    }
    Ok(response(
        page_bytes(a).await?,
        &a.mime_type,
        &a.filename,
        download.is_some(),
    ))
}

fn response(bytes: Vec<u8>, mime: &str, filename: &str, download: bool) -> Response {
    let inline = !download
        && matches!(
            mime,
            "image/jpeg" | "image/png" | "image/webp" | "image/gif" | "video/mp4" | "video/webm"
        );
    let disposition = if inline { "inline" } else { "attachment" };
    let encoded: String = url::form_urlencoded::byte_serialize(filename.as_bytes()).collect();
    Response::new(bytes)
        .with_header("content-type", if inline { mime } else { "application/octet-stream" })
        .with_header(
            "content-disposition",
            format!("{disposition}; filename*=UTF-8''{}", encoded.replace('+', "%20")),
        )
        .with_header("content-security-policy", "sandbox; default-src 'none'")
        .with_header("cache-control", "private, no-store")
        .with_header("x-content-type-options", "nosniff")
}
