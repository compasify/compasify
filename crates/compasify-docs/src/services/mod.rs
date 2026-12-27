pub mod database_formula;
pub mod design_library;
pub mod docs;
pub mod docs_analytics;
pub mod docs_approval_content;
pub mod docs_approvals;
pub mod docs_archive_export;
pub mod docs_asset_text;
pub mod docs_change_requests;
pub mod docs_collab;
pub mod docs_cql;
pub mod docs_design_assist;
pub mod docs_designs;
pub mod docs_freshness;
pub mod docs_git_sync;
pub mod docs_governance;
pub mod docs_home;
pub mod docs_import;
pub mod docs_interface_rooms;
pub mod docs_interfaces;
pub mod docs_macros;
pub mod docs_markdown;
pub mod docs_notifications;
pub mod docs_permissions;
pub mod docs_presentations;
pub mod docs_publishing;
pub mod docs_spaces;
pub mod docs_spreadsheets;
pub mod docs_template_locale;
pub mod docs_templates;
pub mod page_ai;
pub mod page_redirects;
pub mod page_search;

pub use compasify_core::services::{audit_logger, dev_mailbox, permissions};
pub use compasify_docs_export::{docx as docx_export, openapi as docs_openapi, pdf as docs_export};
pub use compasify_richtext::{diff as docs_diff, tiptap};

pub mod file_storage {
    pub use compasify_core::services::file_storage::{
        OrgStorageSummary, StorageDriver, StorageSettings, StoredFile, UploadPolicy, UploadRejection, ValidatedUpload,
        active_disk, delete_stored, disk_for_stored, effective_org_quota_bytes, encrypt_s3_secret, enforce_limits,
        inspect_magic_bytes, org_storage_summary, org_used_storage_bytes, packages, resolve_settings,
        response_for_stored, store_validated_bytes,
    };

    pub mod imported {
        pub use compasify_core::services::file_storage::imported::{DISK, Owner, blob_response, persist, read, stage};
        use laravel::http::Response;

        use crate::models::PageAsset;

        pub async fn page_bytes(asset: &PageAsset) -> laravel::Result<Vec<u8>> {
            read(
                Owner::Page(asset.page_id as i64, asset.id as i64),
                &asset.storage_path,
                asset.size_bytes,
            )
            .await
        }

        pub async fn page_response(a: &PageAsset, download: Option<&str>) -> laravel::Result<Response> {
            blob_response(
                Owner::Page(a.page_id as i64, a.id as i64),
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
}
