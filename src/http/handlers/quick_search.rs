use laravel::prelude::*;
use serde::Serialize;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{Issue, OrganizationMember, Team, User};
use crate::services::issue_security::IssueSecurityService;
use crate::services::page_search::{PageSearchHit, PageSearchService};
use crate::services::permissions::PermissionService;

#[laravel::query]
pub struct QuickSearchQuery {
    #[default]
    pub q: String,
}

#[derive(Serialize)]
pub struct QuickSearchProjectItem {
    pub id: u64,
    pub key: String,
    pub name: String,
    pub avatar_color: String,
    pub template: String,
    pub url: String,
}

#[derive(Serialize)]
pub struct QuickSearchTeamItem {
    pub id: u64,
    pub name: String,
    pub handle: String,
    pub avatar_color: String,
    pub url: String,
}

#[derive(Serialize)]
pub struct QuickSearchPersonItem {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub job_title: Option<String>,
    pub avatar_url: Option<String>,
}

#[derive(Serialize)]
pub struct QuickSearchIssueItem {
    pub id: u64,
    pub key: String,
    pub summary: String,
    pub status_name: String,
    pub url: String,
}

pub type QuickSearchPageItem = PageSearchHit;

#[derive(Serialize)]
pub struct QuickSearchResponse {
    pub query: String,
    pub projects: Vec<QuickSearchProjectItem>,
    pub teams: Vec<QuickSearchTeamItem>,
    pub people: Vec<QuickSearchPersonItem>,
    pub issues: Vec<QuickSearchIssueItem>,
    pub pages: Vec<QuickSearchPageItem>,
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    Query(QuickSearchQuery { q }): Query<QuickSearchQuery>,
) -> laravel::Result<Json<QuickSearchResponse>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let term = q.trim().to_lowercase();

    let browsable = PermissionService::browsable_projects(&user, org.id).await?;
    let browsable_ids: Vec<u64> = browsable.iter().map(|p| p.id).collect();
    let projects: Vec<QuickSearchProjectItem> = browsable
        .into_iter()
        .filter(|p| term.is_empty() || p.name.to_lowercase().contains(&term) || p.key.to_lowercase().contains(&term))
        .take(8)
        .map(|p| QuickSearchProjectItem {
            url: format!("/projects/{}/issues", p.id),
            id: p.id,
            key: p.key,
            name: p.name,
            avatar_color: p.avatar_color,
            template: format!("{:?}", p.template).to_lowercase(),
        })
        .collect();

    let issues: Vec<QuickSearchIssueItem> = if browsable_ids.is_empty() {
        Vec::new()
    } else {
        let raw_issues = Issue::query()
            .filter(Issue::project_id.is_in(&browsable_ids) & Issue::archived_at.is_null())
            .with(Issue::status)
            .order_by(Issue::updated_at.desc())
            .limit(80)
            .get()
            .await?;
        IssueSecurityService::filter_visible_issues(&user, org.id, raw_issues)
            .await?
            .into_iter()
            .filter(|i| {
                term.is_empty() || i.key.to_lowercase().contains(&term) || i.summary.to_lowercase().contains(&term)
            })
            .take(8)
            .map(|i| QuickSearchIssueItem {
                url: format!("/browse/{}", i.key),
                id: i.id,
                key: i.key,
                summary: i.summary,
                status_name: i.status.name.clone(),
            })
            .collect()
    };

    let all_teams = Team::query()
        .filter(Team::organization_id.eq(org.id))
        .order_by(Team::name)
        .get()
        .await?;
    let teams: Vec<QuickSearchTeamItem> = all_teams
        .into_iter()
        .filter(|t| term.is_empty() || t.name.to_lowercase().contains(&term) || t.handle.to_lowercase().contains(&term))
        .take(6)
        .map(|t| QuickSearchTeamItem {
            url: format!("/teams/{}", t.id),
            id: t.id,
            name: t.name,
            handle: t.handle,
            avatar_color: t.avatar_color,
        })
        .collect();

    let org_members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let people: Vec<QuickSearchPersonItem> = org_members
        .into_iter()
        .map(|m| m.user)
        .filter(|u| term.is_empty() || u.name.to_lowercase().contains(&term) || u.email.to_lowercase().contains(&term))
        .take(6)
        .map(|u| QuickSearchPersonItem {
            avatar_url: u.avatar_url(),
            id: u.id,
            name: u.name.clone(),
            email: u.email.clone(),
            job_title: u.job_title.clone(),
        })
        .collect();

    let pages = PageSearchService::search(&user, org.id, &term, 8, false).await?;

    Ok(Json(QuickSearchResponse {
        query: q,
        projects,
        teams,
        people,
        issues,
        pages,
    }))
}
