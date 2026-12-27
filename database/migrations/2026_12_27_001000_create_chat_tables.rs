use laravel::db::Transaction;

/// Conversations between people of an organization. `seq` orders the messages of a conversation and
/// `change` numbers every change to them; both are handed out while the conversation row is locked,
/// so a browser that asks for everything after a number never misses a change that commits late.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "CREATE TABLE chat_conversations (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            kind varchar(16) NOT NULL CHECK (kind IN ('public', 'private', 'project', 'direct', 'group')),
            name varchar(80) NOT NULL DEFAULT '',
            topic varchar(250) NOT NULL DEFAULT '',
            project_id bigint UNIQUE REFERENCES projects(id) ON DELETE CASCADE,
            people_key varchar(250),
            last_seq bigint NOT NULL DEFAULT 0,
            last_change bigint NOT NULL DEFAULT 0,
            last_message_at timestamptz,
            created_by_id bigint REFERENCES users(id) ON DELETE SET NULL,
            archived_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            CHECK ((kind = 'project') = (project_id IS NOT NULL)),
            CHECK ((kind IN ('direct', 'group')) = (people_key IS NOT NULL)),
            UNIQUE (organization_id, people_key)
        )",
        "CREATE UNIQUE INDEX chat_conversations_public_name_index
            ON chat_conversations (organization_id, lower(name)) WHERE kind = 'public'",
        "CREATE TABLE chat_members (
            id bigserial PRIMARY KEY,
            conversation_id bigint NOT NULL REFERENCES chat_conversations(id) ON DELETE CASCADE,
            user_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            role varchar(16) NOT NULL DEFAULT 'member' CHECK (role IN ('owner', 'member')),
            last_read_seq bigint NOT NULL DEFAULT 0,
            notify varchar(16) NOT NULL DEFAULT 'all' CHECK (notify IN ('all', 'mentions', 'none')),
            is_starred boolean NOT NULL DEFAULT false,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            UNIQUE (conversation_id, user_id)
        )",
        "CREATE INDEX chat_members_user_index ON chat_members (user_id)",
        "CREATE TABLE chat_messages (
            id bigserial PRIMARY KEY,
            conversation_id bigint NOT NULL REFERENCES chat_conversations(id) ON DELETE CASCADE,
            author_id bigint REFERENCES users(id) ON DELETE SET NULL,
            parent_id bigint REFERENCES chat_messages(id) ON DELETE CASCADE,
            seq bigint NOT NULL,
            change bigint NOT NULL,
            client_id varchar(64) NOT NULL,
            body jsonb NOT NULL,
            plain_text text NOT NULL DEFAULT '',
            -- Kept ready, because folding every match of a common word again takes seconds.
            search_text text GENERATED ALWAYS AS (compasify_search_fold(plain_text)) STORED,
            reply_count integer NOT NULL DEFAULT 0,
            last_reply_at timestamptz,
            edited_at timestamptz,
            deleted_at timestamptz,
            pinned_at timestamptz,
            pinned_by_id bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            UNIQUE (conversation_id, author_id, client_id)
        )",
        "CREATE UNIQUE INDEX chat_messages_seq_index ON chat_messages (conversation_id, seq)",
        "CREATE INDEX chat_messages_timeline_index ON chat_messages (conversation_id, seq DESC) WHERE parent_id IS NULL",
        "CREATE INDEX chat_messages_change_index ON chat_messages (conversation_id, change)",
        "CREATE INDEX chat_messages_parent_index ON chat_messages (parent_id, seq) WHERE parent_id IS NOT NULL",
        "CREATE INDEX chat_messages_pinned_index ON chat_messages (conversation_id, pinned_at) WHERE pinned_at IS NOT NULL",
        "CREATE TABLE chat_mentions (
            message_id bigint NOT NULL REFERENCES chat_messages(id) ON DELETE CASCADE,
            user_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            PRIMARY KEY (user_id, message_id)
        )",
        "CREATE INDEX chat_mentions_message_index ON chat_mentions (message_id)",
        "CREATE TABLE chat_reactions (
            message_id bigint NOT NULL REFERENCES chat_messages(id) ON DELETE CASCADE,
            user_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            emoji varchar(32) NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            PRIMARY KEY (message_id, user_id, emoji)
        )",
        // A file is uploaded before its message is sent, so it starts without one.
        "CREATE TABLE chat_attachments (
            id bigserial PRIMARY KEY,
            conversation_id bigint NOT NULL REFERENCES chat_conversations(id) ON DELETE CASCADE,
            message_id bigint REFERENCES chat_messages(id) ON DELETE CASCADE,
            uploader_id bigint REFERENCES users(id) ON DELETE SET NULL,
            filename varchar(255) NOT NULL,
            storage_disk varchar(32) NOT NULL,
            storage_path varchar(500) NOT NULL,
            mime_type varchar(150) NOT NULL,
            size_bytes bigint NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now()
        )",
        "CREATE INDEX chat_attachments_message_index ON chat_attachments (message_id)",
        "CREATE INDEX chat_attachments_conversation_index ON chat_attachments (conversation_id)",
        "CREATE INDEX chat_attachments_unsent_index ON chat_attachments (created_at) WHERE message_id IS NULL",
        "CREATE TABLE chat_message_issues (
            message_id bigint NOT NULL REFERENCES chat_messages(id) ON DELETE CASCADE,
            issue_id bigint NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
            created_by_id bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            PRIMARY KEY (message_id, issue_id)
        )",
        "CREATE INDEX chat_message_issues_issue_index ON chat_message_issues (issue_id)",
        // Without pg_trgm search still finds the same messages, only slower.
        "DO $$
         BEGIN
             IF EXISTS (SELECT 1 FROM pg_extension WHERE extname = 'pg_trgm') THEN
                 CREATE INDEX chat_messages_search_index
                     ON chat_messages USING gin (search_text gin_trgm_ops)
                     WHERE deleted_at IS NULL;
             END IF;
         END $$",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
