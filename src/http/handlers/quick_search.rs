use laravel::db::{self, AssertSqlSafe};
use laravel::prelude::*;
use serde::Serialize;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{OrganizationMember, Project, Team, User};
use crate::services::issue_security::IssueSecurityService;
use crate::services::page_search::{PageSearchHit, PageSearchService, escape_like, fold_vietnamese_ascii};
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
    /// The issue's number in Redmine, present when that number is what matched.
    pub redmine_number: Option<String>,
    pub url: String,
}

#[derive(db::FromRow)]
struct IssueSearchRow {
    id: i64,
    key: String,
    summary: String,
    status_name: String,
}

#[derive(db::FromRow)]
struct RedmineOriginRow {
    issue_id: i64,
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

    let folded_term = fold(&term);
    let matches = |value: &str| term.is_empty() || fold(value).contains(&folded_term);

    let browsable = PermissionService::browsable_projects(&user, org.id).await?;
    let issues = search_issues(&user, org.id, &browsable, &term).await?;
    let projects: Vec<QuickSearchProjectItem> = browsable
        .into_iter()
        .filter(|p| matches(&p.name) || matches(&p.key))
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
        .filter(|t| matches(&t.name) || matches(&t.handle))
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
        .filter(|u| matches(&u.name) || matches(&u.email))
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

fn fold(value: &str) -> String {
    fold_vietnamese_ascii(value).to_lowercase()
}

/// Reads `1234` or `#1234` as an issue number.
fn issue_number(term: &str) -> Option<i64> {
    let digits = term.strip_prefix('#').unwrap_or(term);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|&number| number > 0)
}

async fn issues_with_redmine_number(organization_id: u64, number: i64) -> laravel::Result<Vec<i64>> {
    let org = organization_id as i64;
    let source = number.to_string();
    let rows = db::query!(
        "SELECT o.issue_id FROM sync_issue_origins o
         JOIN sync_connections c ON c.id = o.connection_id
         WHERE c.organization_id = {org} AND c.provider = 'redmine' AND o.source_id = {source}
         ORDER BY o.issue_id"
    )
    .select_as::<RedmineOriginRow>()
    .await?;
    Ok(rows.into_iter().map(|row| row.issue_id).collect())
}

fn numbered_params(first: usize, count: usize) -> String {
    (first..first + count)
        .map(|i| format!("${i}"))
        .collect::<Vec<_>>()
        .join(", ")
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
    let number = issue_number(term);
    let redmine_ids = match number {
        Some(number) => issues_with_redmine_number(organization_id, number).await?,
        None => Vec::new(),
    };

    let project_params = numbered_params(5, projects.len());
    let mut next_param = 5 + projects.len();
    let from_redmine = if redmine_ids.is_empty() {
        "i.id = 0".to_owned()
    } else {
        format!("i.id IN ({})", numbered_params(next_param, redmine_ids.len()))
    };
    next_param += redmine_ids.len();
    let (security_sql, security_binds) =
        IssueSecurityService::sql_filter_for_user(user.id, organization_id, projects, &mut next_param).await?;
    let sql = format!(
        "SELECT i.id, i.key, i.summary, s.name AS status_name
         FROM issues i JOIN statuses s ON s.id = i.status_id
         WHERE i.organization_id = $1 AND i.project_id IN ({project_params})
           AND i.archived_at IS NULL AND i.deleted_at IS NULL AND {security_sql}
           AND ({from_redmine} OR i.issue_number = $4 OR i.key ILIKE $2
                OR compasify_search_fold(i.summary) LIKE compasify_search_fold($2))
         ORDER BY (lower(i.key) = $3) DESC, ({from_redmine}) DESC, (i.issue_number = $4) IS TRUE DESC,
                  (i.summary ILIKE $2) DESC, i.updated_at DESC, i.id DESC LIMIT 8"
    );
    let conn = db::default_connection()?;
    let mut query = conn
        .query(AssertSqlSafe(sql))
        .bind(organization_id as i64)
        .bind(format!("%{}%", escape_like(term)))
        .bind(term.to_owned())
        .bind(number);
    for project in projects {
        query = query.bind(project.id as i64);
    }
    for &id in &redmine_ids {
        query = query.bind(id);
    }
    for binding in security_binds {
        query = query.bind(binding);
    }
    let rows = query.select_as::<IssueSearchRow>().await?;
    Ok(rows
        .into_iter()
        .map(|row| QuickSearchIssueItem {
            url: format!("/browse/{}", row.key),
            redmine_number: number
                .filter(|_| redmine_ids.contains(&row.id))
                .map(|number| number.to_string()),
            id: row.id as u64,
            key: row.key,
            summary: row.summary,
            status_name: row.status_name,
        })
        .collect())
}
