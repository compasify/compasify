use laravel::db::{self, AssertSqlSafe};
use laravel::prelude::*;
use serde::Serialize;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{OrganizationMember, Project, Team, User};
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
    pub avatar_url: Option<String>,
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

#[derive(db::FromRow)]
struct IssueSearchRow {
    id: i64,
    key: String,
    summary: String,
    status_name: String,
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

    let caller_member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?;
    if caller_member.is_some_and(|m| m.role.is_guest()) {
        let pages = PageSearchService::search(&user, org.id, &term, 8, false).await?;
        return Ok(Json(QuickSearchResponse {
            query: q,
            projects: Vec::new(),
            teams: Vec::new(),
            people: Vec::new(),
            issues: Vec::new(),
            pages,
        }));
    }

    let browsable = PermissionService::browsable_projects(&user, org.id).await?;
    let issues = search_issues(&user, org.id, &browsable, &term).await?;
    let projects: Vec<QuickSearchProjectItem> = browsable
        .into_iter()
        .filter(|p| term.is_empty() || p.name.to_lowercase().contains(&term) || p.key.to_lowercase().contains(&term))
        .take(8)
        .map(|p| {
            let avatar_url = p.avatar_url();
            QuickSearchProjectItem {
                url: format!("/projects/{}/issues", p.id),
                id: p.id,
                key: p.key,
                name: p.name,
                avatar_url,
                avatar_color: p.avatar_color,
                template: format!("{:?}", p.template).to_lowercase(),
            }
        })
        .collect();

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

async fn search_issues(
    user: &User,
    organization_id: u64,
    projects: &[Project],
    term: &str,
) -> laravel::Result<Vec<QuickSearchIssueItem>> {
    if projects.is_empty() {
        return Ok(Vec::new());
    }
    let project_params = (4..4 + projects.len())
        .map(|i| format!("${i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut next_param = 4 + projects.len();
    let (security_sql, security_binds) =
        IssueSecurityService::sql_filter_for_user(user.id, organization_id, projects, &mut next_param).await?;
    let sql = format!(
        "SELECT i.id, i.key, i.summary, s.name AS status_name
         FROM issues i JOIN statuses s ON s.id = i.status_id
         WHERE i.organization_id = $1 AND i.project_id IN ({project_params})
           AND i.archived_at IS NULL AND i.deleted_at IS NULL AND {security_sql}
           AND (i.key ILIKE $2 OR i.summary ILIKE $2)
         ORDER BY (lower(i.key) = $3) DESC, i.updated_at DESC, i.id DESC LIMIT 8"
    );
    let escaped = term.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    let conn = db::default_connection()?;
    let mut query = conn
        .query(AssertSqlSafe(sql))
        .bind(organization_id as i64)
        .bind(format!("%{escaped}%"))
        .bind(term.to_owned());
    for project in projects {
        query = query.bind(project.id as i64);
    }
    for binding in security_binds {
        query = query.bind(binding);
    }
    let rows = query.select_as::<IssueSearchRow>().await?;
    Ok(rows
        .into_iter()
        .map(|row| QuickSearchIssueItem {
            url: format!("/browse/{}", row.key),
            id: row.id as u64,
            key: row.key,
            summary: row.summary,
            status_name: row.status_name,
        })
        .collect())
}
