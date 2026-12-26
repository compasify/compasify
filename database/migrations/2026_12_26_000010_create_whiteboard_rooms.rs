use laravel::db::Transaction;

/// What people share on a whiteboard besides its items: comments, votes, a timer, a private round and earlier versions.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "CREATE TABLE whiteboard_rooms (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            whiteboard_id bigint UNIQUE REFERENCES whiteboards(id) ON DELETE CASCADE,
            page_id bigint UNIQUE REFERENCES pages(id) ON DELETE CASCADE,
            timer_ends_at timestamptz,
            timer_left_seconds integer,
            private_by_id bigint REFERENCES users(id) ON DELETE SET NULL,
            is_private boolean NOT NULL DEFAULT false,
            private_items jsonb NOT NULL DEFAULT '{}',
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            CHECK ((whiteboard_id IS NULL) <> (page_id IS NULL))
        )",
        "CREATE TABLE whiteboard_comments (
            id bigserial PRIMARY KEY,
            whiteboard_room_id bigint NOT NULL REFERENCES whiteboard_rooms(id) ON DELETE CASCADE,
            parent_id bigint REFERENCES whiteboard_comments(id) ON DELETE CASCADE,
            author_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            element_id varchar(80),
            x double precision NOT NULL DEFAULT 0,
            y double precision NOT NULL DEFAULT 0,
            body text NOT NULL,
            resolved_at timestamptz,
            edited_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now()
        )",
        "CREATE INDEX whiteboard_comments_room_index ON whiteboard_comments (whiteboard_room_id, created_at)",
        "CREATE TABLE whiteboard_votings (
            id bigserial PRIMARY KEY,
            whiteboard_room_id bigint NOT NULL REFERENCES whiteboard_rooms(id) ON DELETE CASCADE,
            title varchar(160) NOT NULL,
            votes_each integer NOT NULL,
            is_anonymous boolean NOT NULL DEFAULT false,
            created_by_id bigint REFERENCES users(id) ON DELETE SET NULL,
            ended_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now()
        )",
        "CREATE UNIQUE INDEX whiteboard_votings_open_index
            ON whiteboard_votings (whiteboard_room_id) WHERE ended_at IS NULL",
        "CREATE TABLE whiteboard_votes (
            id bigserial PRIMARY KEY,
            whiteboard_voting_id bigint NOT NULL REFERENCES whiteboard_votings(id) ON DELETE CASCADE,
            user_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            element_id varchar(80) NOT NULL,
            count integer NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            UNIQUE (whiteboard_voting_id, user_id, element_id)
        )",
        "CREATE TABLE whiteboard_versions (
            id bigserial PRIMARY KEY,
            whiteboard_room_id bigint NOT NULL REFERENCES whiteboard_rooms(id) ON DELETE CASCADE,
            saved_by_id bigint REFERENCES users(id) ON DELETE SET NULL,
            elements_json jsonb NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now()
        )",
        "CREATE INDEX whiteboard_versions_room_index ON whiteboard_versions (whiteboard_room_id, id DESC)",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
