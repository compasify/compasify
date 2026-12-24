use laravel::db::Transaction;

/// Remembers the merge requests of connected repositories even when they mention no issue, with who should review them.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "CREATE TABLE gitlab_merge_requests (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            gitlab_repo_mapping_id bigint NOT NULL REFERENCES gitlab_repo_mappings(id) ON DELETE CASCADE,
            iid bigint NOT NULL,
            repo_path varchar(500) NOT NULL,
            title text NOT NULL,
            state varchar(32) NOT NULL,
            draft boolean NOT NULL DEFAULT false,
            source_branch text NOT NULL,
            target_branch text NOT NULL,
            web_url text NOT NULL,
            author_username varchar(255),
            reviewers jsonb NOT NULL DEFAULT '[]',
            last_activity_at timestamptz NOT NULL DEFAULT now(),
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            UNIQUE (gitlab_repo_mapping_id, iid)
        )",
        "CREATE INDEX gitlab_merge_requests_open_index
            ON gitlab_merge_requests (organization_id) WHERE state = 'opened'",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
