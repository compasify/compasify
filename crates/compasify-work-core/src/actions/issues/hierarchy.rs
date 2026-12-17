use laravel::db;
use laravel::time::civil::Date;
use laravel::validation::invalid;

use crate::models::{Issue, RollupProgressMode};

pub const MAX_HIERARCHY_DEPTH: i32 = 8;

/// Verifies that attaching `issue_id` under `new_parent_id` does not create a
/// cycle and keeps the full ancestor + descendant chain within `MAX_HIERARCHY_DEPTH`.
pub async fn check_hierarchy_cycle_and_depth(
    issue_id: u64,
    new_parent_id: u64,
    organization_id: u64,
) -> laravel::Result<()> {
    if issue_id == new_parent_id {
        invalid!(parent_id => "An issue cannot be its own parent.");
    }
    let iid = issue_id as i64;
    let pid = new_parent_id as i64;
    let org = organization_id as i64;

    // Walk ancestors upward from new_parent_id: check if issue_id is reached (cycle)
    // and count ancestor depth above new_parent_id.
    #[derive(db::FromRow)]
    struct AncestorCheck {
        has_cycle: bool,
        ancestor_depth: i32,
    }
    let anc = db::query!(
        "WITH RECURSIVE anc(id, parent_id, depth, visited) AS (
             SELECT id, parent_id, 1, ARRAY[id]
               FROM issues
              WHERE id = {pid} AND organization_id = {org} AND deleted_at IS NULL
             UNION ALL
             SELECT p.id, p.parent_id, a.depth + 1, a.visited || p.id
               FROM anc a
               JOIN issues p ON p.id = a.parent_id AND p.organization_id = {org} AND p.deleted_at IS NULL
              WHERE a.parent_id IS NOT NULL
                AND NOT (p.id = ANY(a.visited))
                AND a.depth < 32
         )
         SELECT
             EXISTS(SELECT 1 FROM anc WHERE id = {iid}) AS has_cycle,
             COALESCE(MAX(depth), 0)::integer AS ancestor_depth
           FROM anc"
    )
    .select_one_as::<AncestorCheck>()
    .await?;

    let anc = anc.unwrap_or(AncestorCheck {
        has_cycle: false,
        ancestor_depth: 0,
    });
    if anc.has_cycle {
        invalid!(parent_id => "Setting this parent would create a hierarchy cycle.");
    }

    // Measure max depth of issue_id's own existing subtree (1 for leaf).
    let subtree_depth = db::query!(
        "WITH RECURSIVE sub(id, depth, visited) AS (
             SELECT id, 1, ARRAY[id]
               FROM issues
              WHERE id = {iid} AND organization_id = {org} AND deleted_at IS NULL
             UNION ALL
             SELECT c.id, s.depth + 1, s.visited || c.id
               FROM sub s
               JOIN issues c ON c.parent_id = s.id AND c.organization_id = {org} AND c.deleted_at IS NULL
              WHERE NOT (c.id = ANY(s.visited))
                AND s.depth < 32
         )
         SELECT COALESCE(MAX(depth), 1)::integer FROM sub"
    )
    .scalar::<i32>()
    .await?
    .unwrap_or(1);

    if anc.ancestor_depth + subtree_depth > MAX_HIERARCHY_DEPTH {
        invalid!(parent_id => "Work item hierarchy cannot exceed 8 levels.");
    }
    Ok(())
}

/// Checks depth when creating a brand-new child under `parent_id`.
pub async fn check_new_child_depth(parent_id: u64, organization_id: u64) -> laravel::Result<()> {
    let pid = parent_id as i64;
    let org = organization_id as i64;
    let ancestor_depth = db::query!(
        "WITH RECURSIVE anc(id, parent_id, depth, visited) AS (
             SELECT id, parent_id, 1, ARRAY[id]
               FROM issues
              WHERE id = {pid} AND organization_id = {org} AND deleted_at IS NULL
             UNION ALL
             SELECT p.id, p.parent_id, a.depth + 1, a.visited || p.id
               FROM anc a
               JOIN issues p ON p.id = a.parent_id AND p.organization_id = {org} AND p.deleted_at IS NULL
              WHERE a.parent_id IS NOT NULL
                AND NOT (p.id = ANY(a.visited))
                AND a.depth < 32
         )
         SELECT COALESCE(MAX(depth), 0)::integer FROM anc"
    )
    .scalar::<i32>()
    .await?
    .unwrap_or(0);

    if ancestor_depth + 1 > MAX_HIERARCHY_DEPTH {
        invalid!(parent_id => "Work item hierarchy cannot exceed 8 levels.");
    }
    Ok(())
}

/// Recomputes persisted rollup columns (`rolled_up_*`, `rollup_children_*`) for
/// `parent_id` and every ancestor above it in the `parent_id` tree.
pub async fn recalculate_ancestor_rollups(start_parent_id: Option<u64>) -> laravel::Result<()> {
    let Some(first_parent_id) = start_parent_id else {
        return Ok(());
    };
    let start_id = first_parent_id as i64;
    let ancestor_rows = db::query!(
        "WITH RECURSIVE anc(id, parent_id, depth, visited) AS (
             SELECT id, parent_id, 1, ARRAY[id]
               FROM issues
              WHERE id = {start_id} AND deleted_at IS NULL
             UNION ALL
             SELECT p.id, p.parent_id, a.depth + 1, a.visited || p.id
               FROM anc a
               JOIN issues p ON p.id = a.parent_id AND p.deleted_at IS NULL
              WHERE a.parent_id IS NOT NULL
                AND NOT (p.id = ANY(a.visited))
                AND a.depth < 16
         )
         SELECT id FROM anc ORDER BY depth ASC"
    )
    .select()
    .await?;

    for row in ancestor_rows {
        let aid: i64 = row.try_get("id")?;
        recalculate_single_parent_rollup(aid as u64).await?;
    }
    Ok(())
}

pub async fn recalculate_single_parent_rollup(parent_id: u64) -> laravel::Result<()> {
    let Some(parent) = Issue::find(parent_id).await? else {
        return Ok(());
    };
    let pid = parent_id as i64;

    #[derive(db::FromRow)]
    struct DescendantRow {
        start_date: Option<Date>,
        due_date: Option<Date>,
        original_estimate_minutes: Option<i32>,
        time_spent_minutes: i32,
        manual_percent_complete: Option<i32>,
        is_done: bool,
    }

    let descendants = db::query!(
        "WITH RECURSIVE sub(id, depth, visited) AS (
             SELECT id, 1, ARRAY[id]
               FROM issues
              WHERE parent_id = {pid} AND deleted_at IS NULL AND archived_at IS NULL
             UNION ALL
             SELECT c.id, s.depth + 1, s.visited || c.id
               FROM sub s
               JOIN issues c ON c.parent_id = s.id AND c.deleted_at IS NULL AND c.archived_at IS NULL
              WHERE NOT (c.id = ANY(s.visited))
                AND s.depth < 16
         )
         SELECT
             i.start_date,
             i.due_date,
             i.original_estimate_minutes,
             i.time_spent_minutes,
             i.manual_percent_complete,
             (st.category = 'done') AS is_done
           FROM sub
           JOIN issues i ON i.id = sub.id
           JOIN statuses st ON st.id = i.status_id"
    )
    .select_as::<DescendantRow>()
    .await?;

    if descendants.is_empty() {
        db::query!(
            "UPDATE issues
                SET rolled_up_start_date = NULL,
                    rolled_up_due_date = NULL,
                    rolled_up_estimate_minutes = NULL,
                    rolled_up_spent_minutes = NULL,
                    rolled_up_percent_done = NULL,
                    rollup_children_total = 0,
                    rollup_children_done = 0
              WHERE id = {pid}"
        )
        .statement()
        .await?;
        return Ok(());
    }

    let mut min_start: Option<Date> = None;
    let mut max_due: Option<Date> = None;
    let mut total_est: i64 = 0;
    let mut has_est = false;
    let mut total_spent: i64 = 0;
    let mut total_count: i32 = 0;
    let mut done_count: i32 = 0;
    let mut weighted_num: f64 = 0.0;
    let mut weighted_den: f64 = 0.0;
    let mut avg_sum: f64 = 0.0;

    for d in &descendants {
        total_count += 1;
        if d.is_done {
            done_count += 1;
        }
        if let Some(sd) = d.start_date {
            min_start = Some(match min_start {
                Some(cur) if cur < sd => cur,
                _ => sd,
            });
        }
        if let Some(dd) = d.due_date {
            max_due = Some(match max_due {
                Some(cur) if cur > dd => cur,
                _ => dd,
            });
        }
        if let Some(est) = d.original_estimate_minutes {
            total_est += i64::from(est.max(0));
            has_est = true;
        }
        total_spent += i64::from(d.time_spent_minutes.max(0));

        let pct = if d.is_done {
            100.0
        } else {
            f64::from(d.manual_percent_complete.unwrap_or(0).clamp(0, 100))
        };
        avg_sum += pct;
        let weight = f64::from(d.original_estimate_minutes.unwrap_or(0).max(0));
        if weight > 0.0 {
            weighted_num += weight * pct;
            weighted_den += weight;
        }
    }

    let pct_done = match parent.rollup_progress_mode {
        RollupProgressMode::Weighted if weighted_den > 0.0 => (weighted_num / weighted_den).round() as i32,
        RollupProgressMode::Average => (avg_sum / f64::from(total_count)).round() as i32,
        _ => ((f64::from(done_count) / f64::from(total_count)) * 100.0).round() as i32,
    }
    .clamp(0, 100);

    let rolled_est = has_est.then_some(total_est.clamp(0, i64::from(i32::MAX)) as i32);
    let rolled_spent = Some(total_spent.clamp(0, i64::from(i32::MAX)) as i32);

    db::query!(
        "UPDATE issues
            SET rolled_up_start_date = {min_start},
                rolled_up_due_date = {max_due},
                rolled_up_estimate_minutes = {rolled_est},
                rolled_up_spent_minutes = {rolled_spent},
                rolled_up_percent_done = {pct_done},
                rollup_children_total = {total_count},
                rollup_children_done = {done_count}
          WHERE id = {pid}"
    )
    .statement()
    .await?;

    Ok(())
}
