use std::collections::{HashMap, HashSet};

use laravel::auth::Access;
use laravel::db;
use serde::Serialize;

use crate::models::{
    GroupMember, Page, PageAccess, PagePolicy, PageScope, PageShare, PageShareRole, PageShareSubjectType, Project,
    ProjectPage, ProjectPolicy, ProjectRoleAssignment, SubjectType, User,
};
use crate::services::permissions::PermissionService;

/// Precomputed per-viewer page visibility so lists and trees avoid running the full policy per row.
pub struct DocsVisibility {
    pub user_id: u64,
    pub organization_id: u64,
    pub is_member: bool,
    pub browsable_projects: HashMap<u64, Project>,
    shares: HashMap<u64, PageShareRole>,
}

impl DocsVisibility {
    pub async fn for_user(user: &User, organization_id: u64) -> laravel::Result<Self> {
        Self::for_scope(user, organization_id, None).await
    }

    pub(crate) async fn for_project(user: &User, project: &Project) -> laravel::Result<Self> {
        Self::for_scope(user, project.organization_id, Some(project)).await
    }

    async fn for_scope(user: &User, organization_id: u64, project: Option<&Project>) -> laravel::Result<Self> {
        let is_member = PagePolicy::membership(user, organization_id).await?.is_some();
        if !is_member {
            return Ok(Self {
                user_id: user.id,
                organization_id,
                is_member,
                browsable_projects: HashMap::new(),
                shares: HashMap::new(),
            });
        }

        // Direct read authorization can allow a project that is omitted from active-project lists.
        let projects = match project {
            Some(project) => (ProjectPolicy::browse(user, project).await? == Access::allow())
                .then(|| project.clone())
                .into_iter()
                .collect(),
            None => PermissionService::browsable_projects(user, organization_id).await?,
        };
        let browsable_projects: HashMap<_, _> = projects.into_iter().map(|project| (project.id, project)).collect();

        let mut shares: HashMap<u64, PageShareRole> = HashMap::new();
        let user_shares = PageShare::query()
            .filter(
                PageShare::organization_id.eq(organization_id)
                    & PageShare::subject_type.eq(PageShareSubjectType::User)
                    & PageShare::subject_id.eq(user.id),
            )
            .get()
            .await?;
        for share in user_shares {
            let entry = shares.entry(share.page_id).or_insert(share.role);
            *entry = (*entry).max(share.role);
        }

        let roles_by_project = Self::roles_by_project(user, browsable_projects.keys().copied().collect()).await?;
        let all_role_ids: Vec<u64> = roles_by_project
            .values()
            .flatten()
            .copied()
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        if !all_role_ids.is_empty() {
            let role_shares = PageShare::query()
                .filter(
                    PageShare::organization_id.eq(organization_id)
                        & PageShare::subject_type.eq(PageShareSubjectType::ProjectRole)
                        & PageShare::subject_id.is_in(all_role_ids),
                )
                .get()
                .await?;
            if !role_shares.is_empty() {
                let page_ids: Vec<u64> = role_shares.iter().map(|s| s.page_id).collect();
                let page_projects = project_ids_for_pages(&page_ids).await?;
                for share in role_shares {
                    let holds_role = page_projects
                        .get(&share.page_id)
                        .and_then(|pid| roles_by_project.get(pid))
                        .is_some_and(|roles| roles.contains(&share.subject_id));
                    if holds_role {
                        let entry = shares.entry(share.page_id).or_insert(share.role);
                        *entry = (*entry).max(share.role);
                    }
                }
            }
        }

        Ok(Self {
            user_id: user.id,
            organization_id,
            is_member,
            browsable_projects,
            shares,
        })
    }

    pub fn can_view(&self, page: &Page, project_id: Option<u64>) -> bool {
        if page.is_deleted() || !self.is_member || page.organization_id != self.organization_id {
            return false;
        }
        if page.scope == PageScope::Project && !project_id.is_some_and(|pid| self.browsable_projects.contains_key(&pid))
        {
            return false;
        }
        page.access == PageAccess::Public || page.owned_by_id == self.user_id || self.shares.contains_key(&page.id)
    }

    pub fn shared_page_ids(&self) -> Vec<u64> {
        self.shares.keys().copied().collect()
    }

    async fn roles_by_project(user: &User, project_ids: Vec<u64>) -> laravel::Result<HashMap<u64, HashSet<u64>>> {
        let mut roles: HashMap<u64, HashSet<u64>> = HashMap::new();
        if project_ids.is_empty() {
            return Ok(roles);
        }

        let mut assignments = ProjectRoleAssignment::query()
            .filter(
                ProjectRoleAssignment::project_id.is_in(&project_ids)
                    & ProjectRoleAssignment::subject_type.eq(SubjectType::User)
                    & ProjectRoleAssignment::subject_id.eq(user.id),
            )
            .get()
            .await?;
        let group_ids: Vec<u64> = GroupMember::query()
            .filter(GroupMember::user_id.eq(user.id))
            .pluck(GroupMember::group_id)
            .await?;
        if !group_ids.is_empty() {
            assignments.extend(
                ProjectRoleAssignment::query()
                    .filter(
                        ProjectRoleAssignment::project_id.is_in(&project_ids)
                            & ProjectRoleAssignment::subject_type.eq(SubjectType::Group)
                            & ProjectRoleAssignment::subject_id.is_in(group_ids),
                    )
                    .get()
                    .await?,
            );
        }
        for assignment in assignments {
            roles
                .entry(assignment.project_id)
                .or_default()
                .insert(assignment.project_role_id);
        }
        Ok(roles)
    }
}

pub async fn project_ids_for_pages(page_ids: &[u64]) -> laravel::Result<HashMap<u64, u64>> {
    if page_ids.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(ProjectPage::query()
        .filter(ProjectPage::page_id.is_in(page_ids))
        .get()
        .await?
        .into_iter()
        .map(|pp| (pp.page_id, pp.project_id))
        .collect())
}

#[derive(Clone, Debug, Serialize)]
pub struct PageSearchHit {
    pub id: u64,
    pub title: String,
    pub scope: String,
    pub project_id: Option<u64>,
    pub project_key: Option<String>,
    pub icon_emoji: Option<String>,
    pub access: String,
    pub snippet: Option<String>,
    pub url: String,
}

#[derive(db::FromRow)]
struct SearchRow {
    id: i64,
}

pub struct PageSearchService;

impl PageSearchService {
    pub async fn search(
        user: &User,
        organization_id: u64,
        query: &str,
        limit: usize,
        include_archived: bool,
    ) -> laravel::Result<Vec<PageSearchHit>> {
        let term = query.trim();
        if term.is_empty() {
            return Ok(Vec::new());
        }

        let visibility = DocsVisibility::for_user(user, organization_id).await?;
        if !visibility.is_member {
            return Ok(Vec::new());
        }

        let oid = organization_id as i64;
        let uid = user.id as i64;
        let like = term.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
        let mut project_ids: Vec<i64> = visibility.browsable_projects.keys().map(|id| *id as i64).collect();
        if project_ids.is_empty() {
            project_ids.push(-1);
        }
        let mut shared_ids: Vec<i64> = visibility.shared_page_ids().into_iter().map(|id| id as i64).collect();
        if shared_ids.is_empty() {
            shared_ids.push(-1);
        }
        let fetch_limit = (limit.max(1) * 4) as i64;

        let rows = db::query!(
            "SELECT p.id
             FROM pages p
             LEFT JOIN project_pages pp ON pp.page_id = p.id
             WHERE p.organization_id = {oid}
               AND p.deleted_at IS NULL
               AND p.moved_to_page_id IS NULL
               AND ({include_archived}::boolean OR p.archived_at IS NULL)
               AND (
                   p.search_tsv @@ websearch_to_tsquery('english', {term}::text)
                   OR p.title ILIKE concat('%', {like}::text, '%')
                   OR coalesce(p.content_stripped, '') ILIKE concat('%', {like}::text, '%')
                   OR p.title % {term}::text
               )
               AND (
                   (p.scope = 'workspace' AND p.access = 'public')
                   OR (p.scope = 'project' AND p.access = 'public' AND pp.project_id IN ({...project_ids}))
                   OR (p.owned_by_id = {uid} AND (p.scope = 'workspace' OR pp.project_id IN ({...project_ids})))
                   OR (p.id IN ({...shared_ids}) AND (p.scope = 'workspace' OR pp.project_id IN ({...project_ids})))
               )
             ORDER BY ts_rank(p.search_tsv, websearch_to_tsquery('english', {term}::text)) DESC,
                      similarity(p.title, {term}::text) DESC,
                      p.updated_at DESC
             LIMIT {fetch_limit}"
        )
        .select_as::<SearchRow>()
        .await?;

        let ids: Vec<u64> = rows.iter().map(|r| r.id as u64).collect();
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut pages: HashMap<u64, Page> = Page::query()
            .filter(Page::id.is_in(&ids))
            .get()
            .await?
            .into_iter()
            .map(|p| (p.id, p))
            .collect();
        let page_projects = project_ids_for_pages(&ids).await?;

        let mut hits = Vec::new();
        for id in ids {
            if hits.len() >= limit {
                break;
            }
            let Some(page) = pages.remove(&id) else {
                continue;
            };
            if page.moved_to_page_id.is_some() {
                continue;
            }
            let project_id = page_projects.get(&page.id).copied();
            if !visibility.can_view(&page, project_id) || PagePolicy::view(user, &page).await? != Access::allow() {
                continue;
            }
            let project_key = project_id
                .and_then(|pid| visibility.browsable_projects.get(&pid))
                .map(|p| p.key.clone());
            hits.push(PageSearchHit {
                url: page.url_for(project_id),
                snippet: page.content_stripped.as_deref().and_then(|text| snippet(text, term)),
                id: page.id,
                title: page.title.clone(),
                scope: page.scope.as_str().to_owned(),
                project_id,
                project_key,
                icon_emoji: page.icon_emoji.clone(),
                access: page.access.as_str().to_owned(),
            });
        }
        Ok(hits)
    }
}

pub fn snippet(text: &str, term: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().map(|c| if c == '\n' { ' ' } else { c }).collect();
    if chars.iter().all(|c| c.is_whitespace()) {
        return None;
    }
    let fold = |c: &char| c.to_lowercase().next().unwrap_or(*c);
    let hay: Vec<char> = chars.iter().map(fold).collect();
    let needle: Vec<char> = term.trim().chars().map(|c| fold(&c)).collect();

    let position = if needle.is_empty() {
        None
    } else {
        hay.windows(needle.len()).position(|w| w == needle.as_slice())
    };
    let start = position.map_or(0, |p| p.saturating_sub(60));
    let end = (start + 180).min(chars.len());
    let mut excerpt: String = chars[start..end].iter().collect();
    excerpt = excerpt.trim().to_owned();
    if start > 0 {
        excerpt.insert(0, '…');
    }
    if end < chars.len() {
        excerpt.push('…');
    }
    Some(excerpt)
}
