use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        // The historical author is evidence, not a user account. Private journals
        // have no corresponding comment, activity, search index or notification.
        "CREATE TABLE sync_graph_content (
            id bigserial PRIMARY KEY,
            connection_id bigint NOT NULL REFERENCES sync_connections(id) ON DELETE CASCADE,
            kind text NOT NULL CHECK (kind IN ('journal','time_entry','wiki','attachment')),
            source_id bigint NOT NULL CHECK (source_id > 0),
            author_id bigint NOT NULL REFERENCES sync_historical_authors(id) ON DELETE CASCADE,
            created_on timestamptz NOT NULL,
            source_checksum text NOT NULL,
            projection_checksum text,
            issue_id bigint REFERENCES issues(id) ON DELETE SET NULL,
            position integer CHECK (position >= 0),
            private_cipher text,
            comment_id bigint UNIQUE REFERENCES comments(id) ON DELETE SET NULL,
            activity_id bigint REFERENCES sync_graph_activities(id) ON DELETE SET NULL,
            worklog_id bigint UNIQUE REFERENCES worklogs(id) ON DELETE SET NULL,
            page_id bigint REFERENCES pages(id) ON DELETE SET NULL,
            attachment_id bigint UNIQUE REFERENCES attachments(id) ON DELETE SET NULL,
            asset_id bigint UNIQUE REFERENCES page_assets(id) ON DELETE SET NULL,
            UNIQUE (connection_id, kind, source_id),
            UNIQUE (connection_id, issue_id, position),
            CHECK (private_cipher IS NULL OR (kind='journal' AND comment_id IS NULL))
        )",
        "CREATE INDEX sync_graph_content_issue ON sync_graph_content (issue_id)",
        "ALTER TABLE issue_activities ADD COLUMN sync_content_id bigint REFERENCES sync_graph_content(id) ON DELETE SET NULL",
        "CREATE INDEX sync_graph_content_details ON issue_activities(sync_content_id) WHERE sync_content_id IS NOT NULL",
        // File bytes commit and roll back WITH the native attachment. Deleting
        // the source connection must not break a still-existing local document.
        "CREATE TABLE sync_graph_blobs (
            storage_path text PRIMARY KEY,
            attachment_id bigint UNIQUE REFERENCES attachments(id) ON DELETE CASCADE,
            asset_id bigint UNIQUE REFERENCES page_assets(id) ON DELETE CASCADE,
            sha256 text NOT NULL CHECK (length(sha256)=64),
            payload_cipher text NOT NULL,
            CHECK (num_nonnulls(attachment_id, asset_id)=1)
        )",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
