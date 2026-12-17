use laravel::db;
use laravel::model::update;

use crate::models::{CustomerRequest, DiscoveryIdea, DiscoveryIdeaStatus, Issue, Version};

/// Close-the-Loop automation: when a tracked issue transitions to Done, marks
/// any linked `DiscoveryIdea` as `Shipped` and marks unnotified `CustomerRequest`s
/// (linked directly to the issue OR via that idea) as notified so customer teams
/// have an auditable close-the-loop log.
pub async fn close_loop_for_issue(issue: &Issue) -> laravel::Result<usize> {
    let now_ts = laravel::now().timestamp();
    let mut notified = 0_usize;

    // 1. Direct customer requests on this issue
    let direct_reqs = CustomerRequest::query()
        .filter(CustomerRequest::issue_id.eq(issue.id) & CustomerRequest::notified_at.is_null())
        .get()
        .await?;
    for mut req in direct_reqs {
        update!(req {
            notified_at: Some(now_ts),
        })
        .await?;
        notified += 1;
    }

    // 2. Discovery ideas promoted to this issue
    let ideas = DiscoveryIdea::query()
        .filter(DiscoveryIdea::promoted_issue_id.eq(issue.id))
        .get()
        .await?;
    for mut idea in ideas {
        if idea.status != DiscoveryIdeaStatus::Shipped {
            update!(idea {
                status: DiscoveryIdeaStatus::Shipped,
            })
            .await?;
        }
        let idea_reqs = CustomerRequest::query()
            .filter(CustomerRequest::discovery_idea_id.eq(idea.id) & CustomerRequest::notified_at.is_null())
            .get()
            .await?;
        for mut req in idea_reqs {
            update!(req {
                notified_at: Some(now_ts),
            })
            .await?;
            notified += 1;
        }
    }

    Ok(notified)
}

#[derive(db::FromRow)]
struct FixVersionIssueRow {
    issue_id: i64,
}

/// Close-the-Loop automation on Release publish: runs close-the-loop across
/// every issue included in `version`'s `issue_fix_versions`.
pub async fn close_loop_for_release(version: &Version) -> laravel::Result<usize> {
    let vid = version.id as i64;
    let rows: Vec<FixVersionIssueRow> = db::query!(
        "SELECT issue_id FROM issue_fix_versions WHERE version_id = {vid}"
    )
    .select_as()
    .await?;

    let mut total = 0_usize;
    for row in rows {
        if let Some(issue) = Issue::find(row.issue_id as u64).await? {
            total += close_loop_for_issue(&issue).await?;
        }
    }
    Ok(total)
}
