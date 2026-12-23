use laravel::db::Transaction;

/// Copies page approvals into the shared approval tables and checks that nothing was lost; any
/// mismatch rolls the whole migration back. `page_approvals` and `page_approval_reviewers` are
/// left untouched.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // One open request per page survives. A request that everyone approved and an edit later
    // reset to draft was still an approval; any other draft had been replaced.
    tx.query(
        "INSERT INTO approval_requests (organization_id, entity_type, entity_id, title, description, requester_id,
             status, current_stage, due_at, decided_at, subject_meta, exclusive, invalidated_at,
             legacy_page_approval_id, created_at, updated_at)
         WITH legacy AS (
             SELECT a.*,
                 ROW_NUMBER() OVER (PARTITION BY a.page_id, a.status ORDER BY a.created_at DESC, a.id DESC) AS recency,
                 EXISTS (SELECT 1 FROM page_approval_reviewers r WHERE r.page_approval_id = a.id)
                     AND NOT EXISTS (SELECT 1 FROM page_approval_reviewers r
                                     WHERE r.page_approval_id = a.id AND r.decision <> 'approved') AS unanimous
             FROM page_approvals a
         ), mapped AS (
             SELECT l.*, CASE
                 WHEN l.status = 'in_review' THEN CASE WHEN l.recency = 1 THEN 'pending' ELSE 'superseded' END
                 WHEN l.status IN ('approved', 'changes_requested') THEN l.status::text
                 WHEN l.unanimous THEN 'approved'
                 ELSE 'superseded' END AS next_status
             FROM legacy l
         )
         SELECT m.organization_id, 'page', m.page_id, p.title, NULLIF(btrim(m.note), ''), m.requested_by_id,
             m.next_status, 1, m.due_at,
             CASE WHEN m.next_status <> 'pending' THEN COALESCE(m.decided_at, m.updated_at) END,
             jsonb_build_object('content_version', m.content_version_at_request,
                 'content_version_at_decision', m.content_version_at_decision,
                 'edited_after_approval', m.edited_after_approval),
             true,
             CASE WHEN m.status = 'draft' AND m.next_status = 'approved'
                 THEN COALESCE(m.updated_at, CURRENT_TIMESTAMP) END,
             m.id, COALESCE(m.created_at, CURRENT_TIMESTAMP),
             COALESCE(m.updated_at, m.created_at, CURRENT_TIMESTAMP)
         FROM mapped m
         JOIN pages p ON p.id = m.page_id
         ORDER BY m.created_at, m.id",
    )
    .statement()
    .await?;

    tx.query(
        "INSERT INTO approval_stages (approval_request_id, stage_order, name, rule_mode, quorum_count, status,
             decided_at, created_at)
         SELECT id, 1, 'Review', 'all', 1,
             CASE WHEN status IN ('approved', 'changes_requested') THEN status ELSE 'pending' END,
             CASE WHEN status IN ('approved', 'changes_requested') THEN decided_at END,
             created_at
         FROM approval_requests
         WHERE legacy_page_approval_id IS NOT NULL
         ORDER BY id",
    )
    .statement()
    .await?;

    tx.query(
        "INSERT INTO approval_decisions (approval_stage_id, reviewer_id, decision, comment, decided_at, created_at)
         SELECT s.id, r.user_id, r.decision, r.comment, r.decided_at, COALESCE(r.created_at, q.created_at)
         FROM page_approval_reviewers r
         JOIN approval_requests q ON q.legacy_page_approval_id = r.page_approval_id
         JOIN approval_stages s ON s.approval_request_id = q.id
         ORDER BY r.id",
    )
    .statement()
    .await?;

    // An open request whose page moved on since it was sent: nobody knows which text was approved,
    // so those reviewers are asked again. What they had answered stays in the history.
    tx.query(
        "INSERT INTO approval_events (approval_request_id, kind, payload)
         SELECT q.id, 'migrated', jsonb_strip_nulls(jsonb_build_object(
             'legacy_page_approval_id', a.id,
             'legacy_status', a.status,
             'content_version_at_request', a.content_version_at_request,
             'reset_decisions', (
                 SELECT jsonb_agg(jsonb_build_object('reviewer_id', r.user_id, 'decision', r.decision,
                            'comment', r.comment, 'decided_at', r.decided_at) ORDER BY r.id)
                 FROM page_approval_reviewers r
                 WHERE r.page_approval_id = a.id AND r.decision = 'approved'
                   AND q.status = 'pending' AND a.content_version_at_request <> p.content_version),
             'note', 'Decisions an administrator recorded for a reviewer cannot be told apart'))
         FROM approval_requests q
         JOIN page_approvals a ON a.id = q.legacy_page_approval_id
         JOIN pages p ON p.id = a.page_id
         ORDER BY q.id",
    )
    .statement()
    .await?;

    let reset = tx
        .query(
            "UPDATE approval_decisions d
             SET decision = 'pending', comment = NULL, decided_at = NULL
             FROM approval_stages s, approval_requests q, pages p
             WHERE d.approval_stage_id = s.id AND s.approval_request_id = q.id AND p.id = q.entity_id
               AND q.entity_type = 'page' AND q.status = 'pending' AND q.legacy_page_approval_id IS NOT NULL
               AND d.decision = 'approved' AND (q.subject_meta->>'content_version')::int <> p.content_version",
        )
        .update()
        .await?;

    // Keep the text each open request is now about. Whiteboards, databases and Smart Links keep
    // their content outside the page text, which this cannot lay out; they get no copy.
    tx.query(
        "WITH captured AS (
             INSERT INTO page_versions (organization_id, page_id, version_number, title, content_json, content_html,
                 content_stripped, snapshot_reason, created_by_id, created_at)
             SELECT p.organization_id, p.id,
                 COALESCE((SELECT MAX(v.version_number) FROM page_versions v WHERE v.page_id = p.id), 0) + 1,
                 p.title, p.content_json, p.content_html, p.content_stripped, 'approval', q.requester_id,
                 CURRENT_TIMESTAMP
             FROM approval_requests q
             JOIN pages p ON p.id = q.entity_id
             WHERE q.entity_type = 'page' AND q.status = 'pending' AND q.legacy_page_approval_id IS NOT NULL
               AND p.content_type NOT IN ('whiteboard', 'database', 'smart_link')
             RETURNING id, page_id, version_number
         )
         UPDATE approval_requests q
         SET subject_revision = captured.id::text,
             subject_meta = q.subject_meta
                 || jsonb_build_object('content_version', p.content_version,
                        'version_number', captured.version_number, 'space_id', p.space_id)
         FROM captured
         JOIN pages p ON p.id = captured.page_id
         WHERE q.entity_type = 'page' AND q.entity_id = captured.page_id AND q.status = 'pending'",
    )
    .statement()
    .await?;

    // A page is in review exactly when it has an open request.
    tx.query(
        "UPDATE pages p
         SET approval_status = 'in_review', edited_after_approval = FALSE
         WHERE p.approval_status <> 'in_review' AND EXISTS (
             SELECT 1 FROM approval_requests q
             WHERE q.entity_type = 'page' AND q.entity_id = p.id AND q.status = 'pending')",
    )
    .update()
    .await?;
    // Marked in review with nothing to review. Draft retention goes by `updated_at`, so touch it:
    // a page only now returned to draft must not count as long abandoned.
    let stranded: Vec<i64> = tx
        .query(
            "UPDATE pages p
             SET approval_status = 'draft', edited_after_approval = FALSE, updated_at = CURRENT_TIMESTAMP
             WHERE p.approval_status = 'in_review' AND NOT EXISTS (
                 SELECT 1 FROM approval_requests q
                 WHERE q.entity_type = 'page' AND q.entity_id = p.id AND q.status = 'pending')
             RETURNING p.id",
        )
        .select_as::<ReturnedPage>()
        .await?
        .into_iter()
        .map(|page| page.id)
        .collect();

    for (what, expected, actual) in [
        (
            "requests",
            "SELECT COUNT(*) FROM page_approvals",
            "SELECT COUNT(*) FROM approval_requests WHERE legacy_page_approval_id IS NOT NULL",
        ),
        (
            "decisions",
            "SELECT COUNT(*) FROM page_approval_reviewers",
            "SELECT COUNT(*) FROM approval_decisions d
             JOIN approval_stages s ON s.id = d.approval_stage_id
             JOIN approval_requests q ON q.id = s.approval_request_id
             WHERE q.legacy_page_approval_id IS NOT NULL",
        ),
        (
            "open requests",
            "SELECT COUNT(DISTINCT page_id) FROM page_approvals WHERE status = 'in_review'",
            "SELECT COUNT(*) FROM approval_requests
             WHERE legacy_page_approval_id IS NOT NULL AND status = 'pending'",
        ),
        (
            "kept copies",
            "SELECT COUNT(DISTINCT a.page_id) FROM page_approvals a
             JOIN pages p ON p.id = a.page_id
             WHERE a.status = 'in_review' AND p.content_type NOT IN ('whiteboard', 'database', 'smart_link')",
            "SELECT COUNT(*) FROM approval_requests
             WHERE legacy_page_approval_id IS NOT NULL AND status = 'pending' AND subject_revision IS NOT NULL",
        ),
        (
            "pages in review",
            "SELECT COUNT(*) FROM approval_requests WHERE entity_type = 'page' AND status = 'pending'",
            "SELECT COUNT(*) FROM pages WHERE approval_status = 'in_review'",
        ),
    ] {
        let expected = count(tx, expected).await?;
        let actual = count(tx, actual).await?;
        if expected != actual {
            return Err(laravel::abort_with(
                500,
                format!("Page approval migration lost {what}: expected {expected}, found {actual}."),
            ));
        }
    }
    let pending = count(
        tx,
        "SELECT COUNT(*) FROM page_approval_reviewers WHERE decision = 'pending'",
    )
    .await?;
    let migrated_pending = count(
        tx,
        "SELECT COUNT(*) FROM approval_decisions d
         JOIN approval_stages s ON s.id = d.approval_stage_id
         JOIN approval_requests q ON q.id = s.approval_request_id
         WHERE q.legacy_page_approval_id IS NOT NULL AND d.decision = 'pending'",
    )
    .await?;
    if migrated_pending != pending + reset as i64 {
        return Err(laravel::abort_with(
            500,
            format!("Page approval migration changed pending decisions: {pending} + {reset} != {migrated_pending}."),
        ));
    }

    tracing::info!(
        reset_decisions = reset,
        pages_returned_to_draft = ?stranded,
        "Moved page approvals to the shared approval tables"
    );
    Ok(())
}

#[derive(laravel::db::FromRow)]
struct ReturnedPage {
    id: i64,
}

async fn count(tx: &mut Transaction<'_>, sql: &'static str) -> laravel::Result<i64> {
    Ok(tx.query(sql).scalar::<i64>().await?.unwrap_or(0))
}
