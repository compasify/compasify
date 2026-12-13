use laravel::db::Transaction;

/// The ordinary REST identity remains read-only. Only registered, isolated
/// rehearsals can add an exchange. Queue rows never contain field/note bodies.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE sync_exchange_modes (
            connection_id bigint PRIMARY KEY REFERENCES sync_connections(id) ON DELETE CASCADE,
            revision_id bigint NOT NULL, generation bigint NOT NULL CHECK(generation>0),
            instance text NOT NULL UNIQUE, mode text NOT NULL CHECK(mode IN ('mirror','bidirectional','paused')),
            strategy text NOT NULL CHECK(strategy IN ('queue','source_wins','compasify_wins','last_write_wins')),
            applying xid8,
            FOREIGN KEY(connection_id,revision_id) REFERENCES sync_mapping_revisions(connection_id,id)
        )",
        "CREATE TABLE sync_exchange_baselines (
            connection_id bigint NOT NULL REFERENCES sync_exchange_modes(connection_id) ON DELETE CASCADE,
            issue_id bigint NOT NULL, source_id bigint NOT NULL, project_id bigint NOT NULL,
            source_project bigint NOT NULL, subject text NOT NULL, status text NOT NULL,
            PRIMARY KEY(connection_id,issue_id), UNIQUE(connection_id,source_id)
        )",
        "CREATE TABLE sync_exchange_intents (
            id bigserial PRIMARY KEY,
            connection_id bigint NOT NULL, generation bigint NOT NULL, revision_id bigint NOT NULL,
            issue_id bigint NOT NULL, comment_id bigint,
            origin text NOT NULL CHECK(origin IN ('local','scan')),
            field text NOT NULL CHECK(field IN ('subject','status','note','journals')),
            state text NOT NULL DEFAULT 'pending'
                CHECK(state IN ('pending','uncertain','review','blocked','done','cancelled')),
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(), last_checked timestamptz,
            audience text, original text, seal text, sent_hash text, remote_revision bigint,
            force_review boolean NOT NULL DEFAULT false, choice text CHECK(choice IN ('source','compasify')), approver bigint,
            CHECK((field='note')=(comment_id IS NOT NULL)),
            FOREIGN KEY(connection_id,issue_id) REFERENCES sync_exchange_baselines(connection_id,issue_id) ON DELETE CASCADE,
            FOREIGN KEY(connection_id,revision_id) REFERENCES sync_mapping_revisions(connection_id,id)
        )",
        "CREATE INDEX sync_exchange_ready ON sync_exchange_intents(connection_id,generation,state,id)
            WHERE state NOT IN ('done','cancelled')",
        "CREATE TABLE sync_exchange_notes (
            connection_id bigint NOT NULL, issue_id bigint NOT NULL, source_id bigint NOT NULL,
            comment_id bigint NOT NULL UNIQUE, digest text NOT NULL, origin text NOT NULL,
            PRIMARY KEY(connection_id,source_id),
            FOREIGN KEY(connection_id,issue_id) REFERENCES sync_exchange_baselines(connection_id,issue_id) ON DELETE CASCADE
        )",
        // Freeze the proven lower bound when the local change commits. A note
        // created while restricted cannot later become eligible on ACL expansion.
        "CREATE FUNCTION sync_exchange_audience(target bigint) RETURNS text STABLE LANGUAGE sql AS $$
            SELECT encode(sha256(convert_to(jsonb_agg(jsonb_build_array(m.id,u.id,m.role,u.auth_source,
                u.suspended_at IS NULL) ORDER BY m.id)::text,'UTF8')),'hex')
            FROM issues i JOIN organization_members m ON m.organization_id=i.organization_id
            JOIN users u ON u.id=m.user_id WHERE i.id=target AND i.security_level_id IS NULL
               AND i.deleted_at IS NULL AND i.archived_at IS NULL
        $$",
        "CREATE FUNCTION sync_exchange_queue(target bigint, kind text, note bigint, body text)
        RETURNS void LANGUAGE plpgsql AS $$
        DECLARE session_row sync_exchange_modes; carry boolean:=false;
        BEGIN
            SELECT m.* INTO session_row FROM sync_exchange_modes m
                JOIN sync_exchange_baselines b USING(connection_id)
                WHERE b.issue_id=target AND m.mode='bidirectional' FOR SHARE OF m NOWAIT;
            IF NOT FOUND OR session_row.applying=pg_current_xact_id() THEN RETURN; END IF;
            IF note IS NULL THEN
                SELECT EXISTS(SELECT FROM sync_exchange_intents WHERE connection_id=session_row.connection_id
                    AND issue_id=target AND field=kind AND force_review
                    AND state IN ('pending','review','blocked','uncertain')) INTO carry;
                UPDATE sync_exchange_intents SET state='cancelled'
                WHERE connection_id=session_row.connection_id AND issue_id=target AND field=kind
                  AND state IN ('pending','review','blocked');
            END IF;
            INSERT INTO sync_exchange_intents(connection_id,generation,revision_id,issue_id,comment_id,
                origin,field,audience,original,force_review)
                VALUES(session_row.connection_id,session_row.generation,session_row.revision_id,target,note,
                    'local',kind,sync_exchange_audience(target),encode(sha256(convert_to(body,'UTF8')),'hex'),carry);
        END $$",
        "CREATE FUNCTION sync_exchange_capture() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            IF TG_TABLE_NAME='comments' THEN
                PERFORM sync_exchange_queue(NEW.issue_id,'note',NEW.id,NEW.body_text);
            ELSE
                IF OLD.summary IS DISTINCT FROM NEW.summary THEN
                    PERFORM sync_exchange_queue(NEW.id,'subject',NULL,NEW.summary);
                END IF;
                IF OLD.status_id IS DISTINCT FROM NEW.status_id THEN
                    PERFORM sync_exchange_queue(NEW.id,'status',NULL,NEW.status_id::text);
                END IF;
            END IF;
            RETURN NULL;
        END $$",
        "CREATE TRIGGER sync_exchange_capture AFTER UPDATE OF summary,status_id ON issues
            FOR EACH ROW EXECUTE FUNCTION sync_exchange_capture()",
        "CREATE TRIGGER sync_exchange_capture AFTER INSERT ON comments
            FOR EACH ROW EXECUTE FUNCTION sync_exchange_capture()",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
