use laravel::db::Transaction;

/// Adds Visual File Proofing (attachment_versions, attachment_annotations),
/// Multi-Stage Formal Approvals (approval_requests, approval_stages, approval_decisions),
/// PMO Governance (project_lifecycle_stages, raid_items, project_meetings, meeting_agenda_items),
/// and Freeform Dashboard Grid coordinates.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE attachment_versions (
            id bigserial PRIMARY KEY,
            attachment_id bigint NOT NULL REFERENCES attachments(id) ON DELETE CASCADE,
            version_number integer NOT NULL DEFAULT 1,
            storage_disk text NOT NULL DEFAULT 'local',
            storage_path text NOT NULL,
            filename text NOT NULL,
            mime_type text NOT NULL,
            size_bytes bigint NOT NULL DEFAULT 0,
            uploaded_by bigint REFERENCES users(id) ON DELETE SET NULL,
            notes text,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            UNIQUE (attachment_id, version_number)
        )",
        "CREATE TABLE attachment_annotations (
            id bigserial PRIMARY KEY,
            attachment_id bigint NOT NULL REFERENCES attachments(id) ON DELETE CASCADE,
            version_number integer NOT NULL DEFAULT 1,
            author_id bigint REFERENCES users(id) ON DELETE SET NULL,
            parent_annotation_id bigint REFERENCES attachment_annotations(id) ON DELETE CASCADE,
            x_pct double precision NOT NULL DEFAULT 50,
            y_pct double precision NOT NULL DEFAULT 50,
            page_number integer,
            timestamp_ms bigint,
            body text NOT NULL,
            status text NOT NULL DEFAULT 'open'
                CHECK (status IN ('open', 'resolved')),
            resolved_by bigint REFERENCES users(id) ON DELETE SET NULL,
            resolved_at timestamptz,
            converted_issue_id bigint REFERENCES issues(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_attachment_annotations_att ON attachment_annotations (attachment_id, version_number)",
        "CREATE TABLE approval_requests (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint REFERENCES projects(id) ON DELETE CASCADE,
            entity_type text NOT NULL
                CHECK (entity_type IN ('issue', 'attachment', 'change_request', 'phase_gate', 'budget')),
            entity_id bigint NOT NULL,
            title text NOT NULL,
            description text,
            requester_id bigint REFERENCES users(id) ON DELETE SET NULL,
            status text NOT NULL DEFAULT 'pending'
                CHECK (status IN ('pending', 'approved', 'changes_requested', 'rejected')),
            current_stage integer NOT NULL DEFAULT 1,
            auto_transition_status_id bigint REFERENCES statuses(id) ON DELETE SET NULL,
            due_at timestamptz,
            decided_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_approval_requests_org_status ON approval_requests (organization_id, status, id DESC)",
        "CREATE TABLE approval_stages (
            id bigserial PRIMARY KEY,
            approval_request_id bigint NOT NULL REFERENCES approval_requests(id) ON DELETE CASCADE,
            stage_order integer NOT NULL DEFAULT 1,
            name text NOT NULL,
            rule_mode text NOT NULL DEFAULT 'all'
                CHECK (rule_mode IN ('all', 'any', 'quorum')),
            quorum_count integer NOT NULL DEFAULT 1,
            status text NOT NULL DEFAULT 'pending'
                CHECK (status IN ('pending', 'approved', 'changes_requested', 'rejected')),
            decided_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            UNIQUE (approval_request_id, stage_order)
        )",
        "CREATE TABLE approval_decisions (
            id bigserial PRIMARY KEY,
            approval_stage_id bigint NOT NULL REFERENCES approval_stages(id) ON DELETE CASCADE,
            reviewer_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            decision text NOT NULL DEFAULT 'pending'
                CHECK (decision IN ('pending', 'approved', 'changes_requested', 'rejected')),
            comment text,
            decided_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            UNIQUE (approval_stage_id, reviewer_id)
        )",
        "CREATE TABLE project_lifecycle_stages (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            name text NOT NULL,
            stage_order integer NOT NULL DEFAULT 0,
            is_gate boolean NOT NULL DEFAULT false,
            status text NOT NULL DEFAULT 'not_started'
                CHECK (status IN ('not_started', 'in_progress', 'completed', 'blocked')),
            gate_status text NOT NULL DEFAULT 'pending'
                CHECK (gate_status IN ('pending', 'go', 'no_go')),
            start_date date,
            end_date date,
            owner_id bigint REFERENCES users(id) ON DELETE SET NULL,
            approval_request_id bigint REFERENCES approval_requests(id) ON DELETE SET NULL,
            notes text,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_lifecycle_stages_project ON project_lifecycle_stages (project_id, stage_order)",
        "CREATE TABLE raid_items (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            kind text NOT NULL DEFAULT 'risk'
                CHECK (kind IN ('risk', 'assumption', 'issue', 'dependency')),
            title text NOT NULL,
            description text,
            probability integer NOT NULL DEFAULT 3 CHECK (probability BETWEEN 1 AND 5),
            impact integer NOT NULL DEFAULT 3 CHECK (impact BETWEEN 1 AND 5),
            risk_score integer NOT NULL DEFAULT 9,
            status text NOT NULL DEFAULT 'open'
                CHECK (status IN ('open', 'mitigating', 'accepted', 'closed')),
            mitigation_plan text,
            contingency_plan text,
            owner_id bigint REFERENCES users(id) ON DELETE SET NULL,
            linked_issue_id bigint REFERENCES issues(id) ON DELETE SET NULL,
            due_date date,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_raid_items_project ON raid_items (project_id, risk_score DESC)",
        "CREATE TABLE project_meetings (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            title text NOT NULL,
            series_key text,
            scheduled_at timestamptz NOT NULL,
            duration_minutes integer NOT NULL DEFAULT 30,
            status text NOT NULL DEFAULT 'planned'
                CHECK (status IN ('planned', 'in_progress', 'completed', 'cancelled')),
            location_url text,
            notes text,
            created_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_project_meetings_project ON project_meetings (project_id, scheduled_at DESC)",
        "CREATE TABLE meeting_agenda_items (
            id bigserial PRIMARY KEY,
            meeting_id bigint NOT NULL REFERENCES project_meetings(id) ON DELETE CASCADE,
            position integer NOT NULL DEFAULT 0,
            title text NOT NULL,
            duration_minutes integer NOT NULL DEFAULT 10,
            item_kind text NOT NULL DEFAULT 'topic'
                CHECK (item_kind IN ('topic', 'decision', 'action_item', 'backlog')),
            notes text,
            linked_issue_id bigint REFERENCES issues(id) ON DELETE SET NULL,
            linked_page_id bigint,
            assignee_id bigint REFERENCES users(id) ON DELETE SET NULL,
            is_completed boolean NOT NULL DEFAULT false,
            carried_over_from_id bigint REFERENCES meeting_agenda_items(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_meeting_agenda_meeting ON meeting_agenda_items (meeting_id, position)",
        "ALTER TABLE dashboards
            ADD COLUMN grid_mode text NOT NULL DEFAULT 'columns'
                CHECK (grid_mode IN ('columns', 'freeform'))",
        "ALTER TABLE dashboard_gadgets
            ADD COLUMN grid_x integer NOT NULL DEFAULT 0,
            ADD COLUMN grid_y integer NOT NULL DEFAULT 0,
            ADD COLUMN grid_w integer NOT NULL DEFAULT 6,
            ADD COLUMN grid_h integer NOT NULL DEFAULT 4",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
