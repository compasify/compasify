use laravel::db::Transaction;

/// Adds Product Discovery (customer_accounts, discovery_ideas, customer_requests),
/// Project Health Pulse (project_health_updates, hill_chart_scopes, hill_chart_snapshots,
/// async_checkins, async_checkin_responses), and Public Roadmaps / DeployBoards
/// (public_boards, public_board_interactions).
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE customer_accounts (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            name text NOT NULL,
            domain text,
            tier text NOT NULL DEFAULT 'growth'
                CHECK (tier IN ('enterprise', 'growth', 'starter', 'prospect')),
            arr_cents bigint NOT NULL DEFAULT 0,
            currency_code text NOT NULL DEFAULT 'USD',
            external_source text,
            external_id text,
            owner_id bigint REFERENCES users(id) ON DELETE SET NULL,
            metadata jsonb NOT NULL DEFAULT '{}'::jsonb,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_customer_accounts_org ON customer_accounts (organization_id, arr_cents DESC)",
        "CREATE TABLE discovery_ideas (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            title text NOT NULL,
            description text,
            status text NOT NULL DEFAULT 'discovery'
                CHECK (status IN ('parking_lot', 'discovery', 'prioritized', 'in_delivery', 'shipped', 'archived')),
            scoring_model text NOT NULL DEFAULT 'rice'
                CHECK (scoring_model IN ('rice', 'wsjf', 'ice', 'custom')),
            reach double precision NOT NULL DEFAULT 1,
            impact double precision NOT NULL DEFAULT 1,
            confidence double precision NOT NULL DEFAULT 1,
            effort double precision NOT NULL DEFAULT 1,
            computed_score double precision NOT NULL DEFAULT 1,
            custom_scores jsonb NOT NULL DEFAULT '{}'::jsonb,
            promoted_issue_id bigint REFERENCES issues(id) ON DELETE SET NULL,
            linked_issue_ids jsonb NOT NULL DEFAULT '[]'::jsonb,
            votes_count integer NOT NULL DEFAULT 0,
            created_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_discovery_ideas_project ON discovery_ideas (project_id, computed_score DESC)",
        "CREATE TABLE customer_requests (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            customer_account_id bigint REFERENCES customer_accounts(id) ON DELETE SET NULL,
            discovery_idea_id bigint REFERENCES discovery_ideas(id) ON DELETE CASCADE,
            issue_id bigint REFERENCES issues(id) ON DELETE CASCADE,
            requester_name text,
            requester_email text,
            source text NOT NULL DEFAULT 'manual'
                CHECK (source IN ('inbox', 'form', 'chatops', 'public_board', 'ticket', 'deal', 'manual')),
            summary text NOT NULL,
            impact_weight integer NOT NULL DEFAULT 1,
            notified_at timestamptz,
            created_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_customer_requests_idea ON customer_requests (discovery_idea_id)",
        "CREATE INDEX idx_customer_requests_issue ON customer_requests (issue_id)",
        "CREATE TABLE project_health_updates (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            author_id bigint REFERENCES users(id) ON DELETE SET NULL,
            status text NOT NULL DEFAULT 'on_track'
                CHECK (status IN ('on_track', 'at_risk', 'off_track', 'paused')),
            summary text NOT NULL,
            highlights text,
            risks text,
            metrics_snapshot jsonb NOT NULL DEFAULT '{}'::jsonb,
            update_cadence_days integer NOT NULL DEFAULT 7,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_project_health_updates_project ON project_health_updates (project_id, created_at DESC)",
        "CREATE TABLE hill_chart_scopes (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            name text NOT NULL,
            color text NOT NULL DEFAULT '#0C66E4',
            position integer NOT NULL DEFAULT 10 CHECK (position >= 0 AND position <= 100),
            linked_issue_id bigint REFERENCES issues(id) ON DELETE SET NULL,
            updated_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_hill_chart_scopes_project ON hill_chart_scopes (project_id)",
        "CREATE TABLE hill_chart_snapshots (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            label text NOT NULL,
            scopes_snapshot jsonb NOT NULL DEFAULT '[]'::jsonb,
            created_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE async_checkins (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            title text NOT NULL,
            prompt text NOT NULL,
            cadence text NOT NULL DEFAULT 'daily' CHECK (cadence IN ('daily', 'weekly')),
            is_active boolean NOT NULL DEFAULT true,
            created_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE async_checkin_responses (
            id bigserial PRIMARY KEY,
            checkin_id bigint NOT NULL REFERENCES async_checkins(id) ON DELETE CASCADE,
            user_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            body text NOT NULL,
            mood text NOT NULL DEFAULT 'ok' CHECK (mood IN ('great', 'ok', 'blocked')),
            created_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE public_boards (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            slug text NOT NULL UNIQUE,
            title text NOT NULL,
            description text,
            board_mode text NOT NULL DEFAULT 'all'
                CHECK (board_mode IN ('board', 'roadmap', 'changelog', 'all')),
            is_published boolean NOT NULL DEFAULT true,
            password_hash text,
            branding_config jsonb NOT NULL DEFAULT '{}'::jsonb,
            allow_upvotes boolean NOT NULL DEFAULT true,
            allow_comments boolean NOT NULL DEFAULT false,
            allow_intake boolean NOT NULL DEFAULT true,
            created_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_public_boards_project ON public_boards (project_id)",
        "CREATE TABLE public_board_interactions (
            id bigserial PRIMARY KEY,
            public_board_id bigint NOT NULL REFERENCES public_boards(id) ON DELETE CASCADE,
            issue_id bigint NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
            kind text NOT NULL CHECK (kind IN ('upvote', 'reaction', 'comment')),
            emoji text,
            author_name text,
            author_email text,
            body text,
            is_approved boolean NOT NULL DEFAULT false,
            fingerprint text,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_public_board_interactions_board ON public_board_interactions (public_board_id, issue_id, kind)",
    ] {
        tx.query(sql).statement().await?;
    }

    Ok(())
}
