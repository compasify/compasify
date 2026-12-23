-- Makes the database usable again by the release before shared approvals. Nothing runs this for
-- you. Stop the app, queue and scheduler, take a backup, then run it once:
--
--   psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -f scripts/rollback-shared-approvals.sql
--
-- page_approvals and page_approval_reviewers were not written by the new release and are not
-- touched. docs/UPGRADE.md says what is kept, what is lost and how to upgrade again.

BEGIN;

-- The old release does not know this reason and fails to load any row that has it.
UPDATE page_versions
SET snapshot_reason = 'manual',
    version_name = COALESCE(version_name, 'Sent for approval')
WHERE snapshot_reason = 'approval';

-- A page with an open request in the old records is in review again.
UPDATE pages p
SET approval_status = 'in_review', edited_after_approval = FALSE, updated_at = CURRENT_TIMESTAMP
WHERE p.approval_status <> 'in_review'
  AND EXISTS (SELECT 1 FROM page_approvals a WHERE a.page_id = p.id AND a.status = 'in_review');

-- A page sent for approval only by the new release has nothing to review in the old records.
UPDATE pages p
SET approval_status = 'draft', edited_after_approval = FALSE, updated_at = CURRENT_TIMESTAMP
WHERE p.approval_status = 'in_review'
  AND NOT EXISTS (SELECT 1 FROM page_approvals a WHERE a.page_id = p.id AND a.status = 'in_review');

-- The old list of approvals has no type filter and would show page titles and notes to every
-- member. Steps, decisions and history go with the requests.
DELETE FROM approval_requests WHERE entity_type = 'page';

-- The old release counts every row of a step, so a removed reviewer would block it for good.
DELETE FROM approval_decisions WHERE decision IN ('removed', 'handed_over');

-- The next upgrade runs these two again: the copy picks up what the old release recorded, and the
-- repair covers the requests it stored.
DELETE FROM migrations
WHERE migration IN (
    '2026_12_22_000004_move_page_approvals_to_shared_requests',
    '2026_12_22_000005_repair_project_approval_links'
);

COMMIT;
