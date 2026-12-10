use laravel::auth::Access;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{Issue, IssueKeyRedirect, IssuePolicy, OrganizationMember, User};

pub async fn show(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let upper_key = key.trim().to_uppercase();

    let mut issue =
        if let Some(found) = Issue::first_where(Issue::organization_id.eq(org.id) & Issue::key.eq(&upper_key)).await? {
            found
        } else if let Some(redir) = IssueKeyRedirect::first_where(
            IssueKeyRedirect::organization_id.eq(org.id) & IssueKeyRedirect::old_key.eq(&upper_key),
        )
        .await?
        {
            Issue::find_or_fail(redir.issue_id).await?
        } else {
            let member_org_ids: Vec<u64> = OrganizationMember::query()
                .filter(OrganizationMember::user_id.eq(user.id))
                .pluck(OrganizationMember::organization_id)
                .await?
                .into_iter()
                .filter(|&oid| oid != org.id)
                .collect();

            let mut matched = None;
            if !member_org_ids.is_empty() {
                let candidates = Issue::query()
                    .filter(Issue::organization_id.is_in(&member_org_ids) & Issue::key.eq(&upper_key))
                    .get()
                    .await?;
                for cand in candidates {
                    if IssuePolicy::view(&user, &cand).await? == Access::allow() {
                        matched = Some(cand);
                        break;
                    }
                }
                if matched.is_none() {
                    let redirs = IssueKeyRedirect::query()
                        .filter(
                            IssueKeyRedirect::organization_id.is_in(&member_org_ids)
                                & IssueKeyRedirect::old_key.eq(&upper_key),
                        )
                        .get()
                        .await?;
                    for redir in redirs {
                        if let Some(cand) = Issue::find(redir.issue_id).await?
                            && IssuePolicy::view(&user, &cand).await? == Access::allow()
                        {
                            matched = Some(cand);
                            break;
                        }
                    }
                }
            }

            if let Some(found) = matched {
                found
            } else {
                return Err(laravel::abort(404));
            }
        };

    user.authorize(IssuePolicy::view, &issue).await?;

    issue
        .load((Issue::status, Issue::priority, Issue::issue_type, Issue::assignee))
        .await?;

    Ok(Json(json!({
        "id": issue.id,
        "key": issue.key,
        "summary": issue.summary,
        "status": *issue.status,
        "priority": *issue.priority,
        "issue_type": *issue.issue_type,
        "assignee": issue.assignee.as_ref().map(User::to_summary),
        "url": format!("/browse/{}", issue.key),
    })))
}
