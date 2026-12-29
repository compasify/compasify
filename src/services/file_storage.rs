pub use compasify_core::services::file_storage::{
    OrgStorageSummary, StorageDriver, StorageEnvironment, StorageSettings, StoredFile, UploadPolicy, UploadRejection,
    ValidatedUpload, active_disk, delete_reference, delete_stored, disk_for_stored, effective_org_quota_bytes,
    encrypt_s3_secret, enforce_limits, file_reference, inspect_magic_bytes, merge_settings, org_storage_summary,
    org_used_storage_bytes, packages, resolve_settings, response_for_reference, response_for_stored, split_reference,
    store_upload_as, store_validated_bytes,
};

pub(crate) mod imported {
    pub use compasify_core::services::file_storage::imported::{Owner, blob_response};
    use laravel::http::Response;

    use crate::models::Attachment;

    pub(crate) async fn issue_response(a: &Attachment, download: Option<&str>) -> laravel::Result<Response> {
        blob_response(
            Owner::Issue(a.issue_id as i64, a.id as i64),
            &a.storage_disk,
            &a.storage_path,
            a.size_bytes,
            &a.mime_type,
            &a.filename,
            download,
        )
        .await
    }
}
