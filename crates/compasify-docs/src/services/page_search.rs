use std::collections::{HashMap, HashSet};

use laravel::auth::Access;
use laravel::db;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::models::{
    DocsPermission, Page, PagePolicy, PageScope, PageSpace, PageSpaceKind, PageSpacePolicy, Project, ProjectPage,
    ProjectPolicy, User,
};
use crate::services::docs_permissions;
use crate::services::permissions::{PermissionService, agent_scope_for_user};

/// Precomputed per-viewer page visibility enforced via PostgreSQL `WITH RECURSIVE accessible_tree`.
pub struct DocsVisibility {
    pub user_id: u64,
    pub organization_id: u64,
    pub is_member: bool,
    pub is_guest: bool,
    pub browsable_projects: HashMap<u64, Project>,
    pub viewable_spaces: HashMap<u64, PageSpace>,
    pub visible_page_ids: HashSet<u64>,
    project_scoped: Option<u64>,
}

#[derive(db::FromRow)]
struct IdRow {
    id: i64,
}

#[derive(db::FromRow)]
struct SearchCandidateRow {
    id: i64,
    rank_score: Option<f32>,
    title_hit: Option<bool>,
    body_hit: Option<bool>,
    attachment_hit: Option<bool>,
    comment_hit: Option<bool>,
}

#[derive(db::FromRow)]
struct AssetSnippetRow {
    page_id: i64,
    filename: String,
    extracted_text: String,
}

#[derive(db::FromRow)]
struct CommentSnippetRow {
    page_id: i64,
    body_text: String,
}

impl DocsVisibility {
    pub async fn for_user(user: &User, organization_id: u64) -> laravel::Result<Self> {
        Self::for_scope(user, organization_id, None, None).await
    }

    pub async fn for_project(user: &User, project: &Project) -> laravel::Result<Self> {
        Self::for_scope(user, project.organization_id, Some(project), None).await
    }

    pub async fn for_user_org_or_space(
        user: &User,
        organization_id: u64,
        space: Option<&PageSpace>,
    ) -> laravel::Result<Self> {
        Self::for_scope(user, organization_id, None, space).await
    }

    async fn for_scope(
        user: &User,
        organization_id: u64,
        project: Option<&Project>,
        space: Option<&PageSpace>,
    ) -> laravel::Result<Self> {
        let Some(member) = PagePolicy::membership(user, organization_id).await? else {
            return Ok(Self::empty(user.id, organization_id, false, false));
        };
        let is_guest = member.role.is_guest();

        if let Some(sp) = space
            && sp.organization_id != organization_id
        {
            return Ok(Self::empty(user.id, organization_id, true, is_guest));
        }
        if let Some(proj) = project
            && proj.organization_id != organization_id
        {
            return Ok(Self::empty(user.id, organization_id, true, is_guest));
        }

        // Direct read authorization can allow a project that is omitted from active-project lists.
        let projects = if is_guest {
            Vec::new()
        } else {
            match project {
                Some(proj) => (ProjectPolicy::browse(user, proj).await? == Access::allow())
                    .then(|| proj.clone())
                    .into_iter()
                    .collect(),
                None => PermissionService::browsable_projects(user, organization_id).await?,
            }
        };
        let mut browsable_projects: HashMap<u64, Project> = projects.into_iter().map(|p| (p.id, p)).collect();
        if user.is_agent()
            && let Some(agent) = agent_scope_for_user(user).await?
        {
            browsable_projects.retain(|pid, _| *pid == agent.project_id_u64());
        } else if user.is_agent() {
            browsable_projects.clear();
        }

        let candidate_spaces: Vec<PageSpace> = if let Some(sp) = space {
            vec![sp.clone()]
        } else if let Some(proj) = project {
            PageSpace::query()
                .filter(PageSpace::project_id.eq(proj.id))
                .get()
                .await?
        } else {
            PageSpace::query()
                .filter(PageSpace::organization_id.eq(organization_id))
                .get()
                .await?
        };

        let mut viewable_spaces: HashMap<u64, PageSpace> = HashMap::new();
        let mut default_workspace_space_id: Option<i64> = None;
        let mut spaces_with_project: HashSet<u64> = HashSet::new();

        for sp in candidate_spaces {
            if let Some(pid) = sp.project_id {
                spaces_with_project.insert(pid);
            }
            if sp.kind == PageSpaceKind::Workspace && sp.is_default && default_workspace_space_id.is_none() {
                default_workspace_space_id = Some(sp.id as i64);
            }
            if PageSpacePolicy::has_permission(user, &sp, DocsPermission::ViewSpace).await? {
                viewable_spaces.insert(sp.id, sp);
            }
        }

        if space.is_some() && viewable_spaces.is_empty() {
            return Ok(Self::empty(user.id, organization_id, true, is_guest));
        }

        let default_ws_viewable = default_workspace_space_id
            .map(|id| viewable_spaces.contains_key(&(id as u64)))
            .unwrap_or(!is_guest && !user.is_agent());

        let allow_legacy_workspace = match (space, project) {
            (Some(sp), _) => sp.kind == PageSpaceKind::Workspace && sp.is_default && default_ws_viewable,
            (None, Some(_)) => false,
            (None, None) => default_ws_viewable,
        };

        let mut legacy_project_ids: Vec<i64> = if is_guest {
            Vec::new()
        } else {
            browsable_projects
                .keys()
                .copied()
                .filter(|pid| {
                    if spaces_with_project.contains(pid) {
                        viewable_spaces.values().any(|s| s.project_id == Some(*pid))
                    } else {
                        true
                    }
                })
                .map(|pid| pid as i64)
                .collect()
        };
        if legacy_project_ids.is_empty() {
            legacy_project_ids.push(-1);
        }

        let mut viewable_space_ids: Vec<i64> = viewable_spaces.keys().map(|id| *id as i64).collect();
        if viewable_space_ids.is_empty() {
            viewable_space_ids.push(-1);
        }

        let viewable_spaces_csv = join_i64_csv(&viewable_space_ids);
        let legacy_projects_csv = join_i64_csv(&legacy_project_ids);
        let oid = organization_id as i64;
        let uid = user.id as i64;
        let filter_space_id = space.map(|s| s.id as i64);
        let filter_project_id = project.map(|p| p.id as i64);

        let rows = db::query!(
            "WITH RECURSIVE accessible_tree AS (
                 SELECT p.id,
                        p.space_id,
                        p.scope,
                        0 AS depth,
                        ARRAY[p.id] AS path
                 FROM pages p
                 WHERE p.organization_id = {oid}
                   AND p.parent_id IS NULL
                   AND p.deleted_at IS NULL
                   AND (
                       (p.space_id IS NOT NULL AND p.space_id = ANY(string_to_array({viewable_spaces_csv}::text, ',')::bigint[]))
                       OR (p.space_id IS NULL AND p.scope = 'workspace' AND {allow_legacy_workspace}::boolean)
                       OR (p.space_id IS NULL AND p.scope = 'project' AND EXISTS (
                           SELECT 1 FROM project_pages pp
                           WHERE pp.page_id = p.id
                             AND pp.project_id = ANY(string_to_array({legacy_projects_csv}::text, ',')::bigint[])
                       ))
                   )
                   AND (
                       p.access = 'public'
                       OR p.owned_by_id = {uid}
                       OR EXISTS (
                           SELECT 1 FROM page_shares ps
                           WHERE ps.page_id = p.id
                             AND (
                                 (ps.subject_type = 'user' AND ps.subject_id = {uid})
                                 OR (ps.subject_type = 'group' AND ps.subject_id IN (
                                     SELECT gm.group_id FROM group_members gm WHERE gm.user_id = {uid}
                                 ))
                                 OR (ps.subject_type = 'project_role' AND EXISTS (
                                     SELECT 1 FROM project_pages pp
                                     INNER JOIN project_role_assignments pra ON pra.project_id = pp.project_id
                                     WHERE pp.page_id = p.id
                                       AND pra.project_role_id = ps.subject_id
                                       AND (
                                           (pra.subject_type = 'user' AND pra.subject_id = {uid})
                                           OR (pra.subject_type = 'group' AND pra.subject_id IN (
                                               SELECT gm2.group_id FROM group_members gm2 WHERE gm2.user_id = {uid}
                                           ))
                                       )
                                 ))
                             )
                       )
                   )
                 UNION ALL
                 SELECT c.id,
                        c.space_id,
                        c.scope,
                        t.depth + 1 AS depth,
                        t.path || c.id AS path
                 FROM pages c
                 INNER JOIN accessible_tree t ON c.parent_id = t.id
                 WHERE c.organization_id = {oid}
                   AND c.deleted_at IS NULL
                   AND t.depth < 64
                   AND NOT (c.id = ANY(t.path))
                   AND (
                       (c.space_id IS NOT NULL AND c.space_id = ANY(string_to_array({viewable_spaces_csv}::text, ',')::bigint[]))
                       OR (c.space_id IS NULL AND c.scope = 'workspace' AND {allow_legacy_workspace}::boolean)
                       OR (c.space_id IS NULL AND c.scope = 'project' AND EXISTS (
                           SELECT 1 FROM project_pages pp
                           WHERE pp.page_id = c.id
                             AND pp.project_id = ANY(string_to_array({legacy_projects_csv}::text, ',')::bigint[])
                       ))
                   )
                   AND (
                       c.access = 'public'
                       OR c.owned_by_id = {uid}
                       OR EXISTS (
                           SELECT 1 FROM page_shares ps
                           WHERE ps.page_id = c.id
                             AND (
                                 (ps.subject_type = 'user' AND ps.subject_id = {uid})
                                 OR (ps.subject_type = 'group' AND ps.subject_id IN (
                                     SELECT gm.group_id FROM group_members gm WHERE gm.user_id = {uid}
                                 ))
                                 OR (ps.subject_type = 'project_role' AND EXISTS (
                                     SELECT 1 FROM project_pages pp
                                     INNER JOIN project_role_assignments pra ON pra.project_id = pp.project_id
                                     WHERE pp.page_id = c.id
                                       AND pra.project_role_id = ps.subject_id
                                       AND (
                                           (pra.subject_type = 'user' AND pra.subject_id = {uid})
                                           OR (pra.subject_type = 'group' AND pra.subject_id IN (
                                               SELECT gm2.group_id FROM group_members gm2 WHERE gm2.user_id = {uid}
                                           ))
                                       )
                                 ))
                             )
                       )
                   )
             )
             SELECT t.id
             FROM accessible_tree t
             WHERE (
                 {filter_space_id}::bigint IS NULL
                 OR COALESCE(
                     t.space_id,
                     CASE
                         WHEN t.scope = 'workspace' THEN {default_workspace_space_id}::bigint
                         ELSE (
                             SELECT ps2.id FROM page_spaces ps2
                             INNER JOIN project_pages pp2 ON pp2.project_id = ps2.project_id
                             WHERE pp2.page_id = t.id
                             LIMIT 1
                         )
                     END
                 ) = {filter_space_id}::bigint
             )
             AND (
                 {filter_project_id}::bigint IS NULL
                 OR EXISTS (
                     SELECT 1 FROM project_pages pp3
                     WHERE pp3.page_id = t.id AND pp3.project_id = {filter_project_id}::bigint
                 )
             )
             AND (
                 NOT {is_guest}::boolean
                 OR EXISTS (
                     SELECT 1 FROM space_guest_memberships sgm
                     WHERE sgm.user_id = {uid}
                       AND sgm.space_id = COALESCE(
                           t.space_id,
                           CASE
                               WHEN t.scope = 'workspace' THEN {default_workspace_space_id}::bigint
                               ELSE (
                                   SELECT ps3.id FROM page_spaces ps3
                                   INNER JOIN project_pages pp4 ON pp4.project_id = ps3.project_id
                                   WHERE pp4.page_id = t.id
                                   LIMIT 1
                               )
                           END
                       )
                       AND (sgm.expires_at IS NULL OR sgm.expires_at > NOW())
                       AND (sgm.page_id IS NULL OR sgm.page_id = ANY(t.path))
                 )
             )"
        )
        .select_as::<IdRow>()
        .await?;

        let hidden_drafts = docs_permissions::hidden_draft_ids(user, organization_id).await?;
        let visible_page_ids: HashSet<u64> = rows
            .into_iter()
            .map(|r| r.id as u64)
            .filter(|id| !hidden_drafts.contains(id))
            .collect();

        Ok(Self {
            user_id: user.id,
            organization_id,
            is_member: true,
            is_guest,
            browsable_projects,
            viewable_spaces,
            visible_page_ids,
            project_scoped: project.map(|p| p.id),
        })
    }

    fn empty(user_id: u64, organization_id: u64, is_member: bool, is_guest: bool) -> Self {
        Self {
            user_id,
            organization_id,
            is_member,
            is_guest,
            browsable_projects: HashMap::new(),
            viewable_spaces: HashMap::new(),
            visible_page_ids: HashSet::new(),
            project_scoped: None,
        }
    }

    pub fn can_view(&self, page: &Page, project_id: Option<u64>) -> bool {
        if page.is_deleted() || !self.is_member || page.organization_id != self.organization_id {
            return false;
        }
        if let Some(scoped_pid) = self.project_scoped
            && project_id != Some(scoped_pid)
        {
            return false;
        }
        if !self.is_guest
            && page.scope == PageScope::Project
            && page.space_id.is_none()
            && !project_id.is_some_and(|pid| self.browsable_projects.contains_key(&pid))
        {
            return false;
        }
        self.visible_page_ids.contains(&page.id)
    }

    pub fn visible_ids(&self) -> Vec<u64> {
        self.visible_page_ids.iter().copied().collect()
    }

    pub fn visible_ids_csv(&self) -> String {
        if self.visible_page_ids.is_empty() {
            return "-1".to_owned();
        }
        self.visible_page_ids
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",")
    }
}

pub fn join_i64_csv(ids: &[i64]) -> String {
    if ids.is_empty() {
        return "-1".to_owned();
    }
    ids.iter().map(|id| id.to_string()).collect::<Vec<_>>().join(",")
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
    pub space_id: Option<u64>,
    pub space_key: Option<String>,
    pub project_id: Option<u64>,
    pub project_key: Option<String>,
    pub icon_emoji: Option<String>,
    pub access: String,
    pub content_type: String,
    pub approval_status: String,
    pub verification_status: String,
    pub snippet: Option<String>,
    pub url: String,
    pub updated_at: Timestamp,
    pub rank: f32,
    pub match_source: String,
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
        if visibility.visible_page_ids.is_empty() {
            log_zero_result_query(organization_id, None, Some(user.id), term).await;
            return Ok(Vec::new());
        }

        let oid = organization_id as i64;
        let like = escape_like(term);
        let folded_term = fold_vietnamese_ascii(term);
        let folded_like = escape_like(&folded_term);
        let visible_csv = visibility.visible_ids_csv();
        let fetch_limit = (limit.max(1) * 4) as i64;

        let rows = db::query!(
            "SELECT p.id,
                    (
                        GREATEST(ts_rank(p.search_tsv, websearch_to_tsquery('compasify_search', {term}::text)), 0)::real
                        + COALESCE(MAX(ts_rank(pc.search_tsv, websearch_to_tsquery('compasify_search', {term}::text))) * 0.6::real, 0)::real
                        + COALESCE(MAX(ts_rank(ast.search_tsv, websearch_to_tsquery('compasify_search', {term}::text))) * 0.6::real, 0)::real
                        + COALESCE(similarity(p.title, {term}::text), 0)::real * 0.5::real
                        + CASE
                            WHEN to_tsvector('compasify_search', coalesce(p.title, '')) @@ websearch_to_tsquery('compasify_search', {term}::text)
                              OR p.title ILIKE concat('%', {like}::text, '%')
                              OR p.title ILIKE concat('%', {folded_like}::text, '%')
                            THEN 1.0::real
                            WHEN to_tsvector('compasify_search', coalesce(p.content_stripped, '')) @@ websearch_to_tsquery('compasify_search', {term}::text)
                              OR coalesce(p.content_stripped, '') ILIKE concat('%', {like}::text, '%')
                              OR coalesce(p.content_stripped, '') ILIKE concat('%', {folded_like}::text, '%')
                            THEN 0.4::real
                            ELSE 0.0::real
                          END
                    )::real AS rank_score,
                    BOOL_OR(
                        to_tsvector('compasify_search', coalesce(p.title, '')) @@ websearch_to_tsquery('compasify_search', {term}::text)
                        OR p.title ILIKE concat('%', {like}::text, '%')
                        OR p.title ILIKE concat('%', {folded_like}::text, '%')
                        OR p.title % {term}::text
                    ) AS title_hit,
                    BOOL_OR(
                        to_tsvector('compasify_search', coalesce(p.content_stripped, '')) @@ websearch_to_tsquery('compasify_search', {term}::text)
                        OR coalesce(p.content_stripped, '') ILIKE concat('%', {like}::text, '%')
                        OR coalesce(p.content_stripped, '') ILIKE concat('%', {folded_like}::text, '%')
                    ) AS body_hit,
                    BOOL_OR(
                        ast.id IS NOT NULL AND (
                            ast.search_tsv @@ websearch_to_tsquery('compasify_search', {term}::text)
                            OR ast.extracted_text ILIKE concat('%', {like}::text, '%')
                            OR ast.extracted_text ILIKE concat('%', {folded_like}::text, '%')
                        )
                    ) AS attachment_hit,
                    BOOL_OR(
                        pc.id IS NOT NULL AND (
                            pc.search_tsv @@ websearch_to_tsquery('compasify_search', {term}::text)
                            OR pc.body_text ILIKE concat('%', {like}::text, '%')
                            OR pc.body_text ILIKE concat('%', {folded_like}::text, '%')
                        )
                    ) AS comment_hit
             FROM pages p
             LEFT JOIN page_comments pc
                    ON pc.page_id = p.id AND pc.organization_id = {oid}
             LEFT JOIN page_asset_search_texts ast
                    ON ast.page_id = p.id AND ast.organization_id = {oid} AND ast.extraction_status = 'completed'
             WHERE p.organization_id = {oid}
               AND p.deleted_at IS NULL
               AND p.moved_to_page_id IS NULL
               AND ({include_archived}::boolean OR p.archived_at IS NULL)
               AND p.id = ANY(string_to_array({visible_csv}::text, ',')::bigint[])
               AND (
                   p.search_tsv @@ websearch_to_tsquery('compasify_search', {term}::text)
                   OR p.title ILIKE concat('%', {like}::text, '%')
                   OR p.title ILIKE concat('%', {folded_like}::text, '%')
                   OR coalesce(p.content_stripped, '') ILIKE concat('%', {like}::text, '%')
                   OR coalesce(p.content_stripped, '') ILIKE concat('%', {folded_like}::text, '%')
                   OR p.title % {term}::text
                   OR pc.search_tsv @@ websearch_to_tsquery('compasify_search', {term}::text)
                   OR coalesce(pc.body_text, '') ILIKE concat('%', {like}::text, '%')
                   OR coalesce(pc.body_text, '') ILIKE concat('%', {folded_like}::text, '%')
                   OR (ast.extraction_status = 'completed' AND (
                       ast.search_tsv @@ websearch_to_tsquery('compasify_search', {term}::text)
                       OR ast.extracted_text ILIKE concat('%', {like}::text, '%')
                       OR ast.extracted_text ILIKE concat('%', {folded_like}::text, '%')
                   ))
               )
             GROUP BY p.id
             ORDER BY rank_score DESC, p.updated_at DESC, p.id DESC
             LIMIT {fetch_limit}"
        )
        .select_as::<SearchCandidateRow>()
        .await?;

        let candidates: Vec<SearchCandidate> = rows
            .into_iter()
            .map(|r| SearchCandidate {
                id: r.id as u64,
                rank: r.rank_score.unwrap_or(0.0),
                title_hit: r.title_hit.unwrap_or(false),
                body_hit: r.body_hit.unwrap_or(false),
                attachment_hit: r.attachment_hit.unwrap_or(false),
                comment_hit: r.comment_hit.unwrap_or(false),
            })
            .collect();

        let hits = hydrate_search_hits(user, &visibility, candidates, Some(term), limit).await?;
        if hits.is_empty() {
            log_zero_result_query(organization_id, None, Some(user.id), term).await;
        }
        Ok(hits)
    }
}

#[derive(Clone, Debug)]
pub struct SearchCandidate {
    pub id: u64,
    pub rank: f32,
    pub title_hit: bool,
    pub body_hit: bool,
    pub attachment_hit: bool,
    pub comment_hit: bool,
}

pub async fn hydrate_search_hits(
    user: &User,
    visibility: &DocsVisibility,
    candidates: Vec<SearchCandidate>,
    term: Option<&str>,
    limit: usize,
) -> laravel::Result<Vec<PageSearchHit>> {
    if candidates.is_empty() {
        return Ok(Vec::new());
    }

    let ids: Vec<u64> = candidates.iter().map(|c| c.id).collect();
    let mut pages: HashMap<u64, Page> = Page::query()
        .filter(Page::id.is_in(&ids))
        .get()
        .await?
        .into_iter()
        .map(|p| (p.id, p))
        .collect();
    let page_projects = project_ids_for_pages(&ids).await?;

    let attachment_page_ids: Vec<i64> = if term.is_some() {
        candidates
            .iter()
            .filter(|c| c.attachment_hit)
            .map(|c| c.id as i64)
            .collect()
    } else {
        Vec::new()
    };
    let comment_page_ids: Vec<i64> = if term.is_some() {
        candidates
            .iter()
            .filter(|c| c.comment_hit)
            .map(|c| c.id as i64)
            .collect()
    } else {
        Vec::new()
    };

    let attachment_texts: HashMap<u64, Vec<(String, String)>> = if !attachment_page_ids.is_empty() {
        let csv = join_i64_csv(&attachment_page_ids);
        let oid = visibility.organization_id as i64;
        let rows = db::query!(
            "SELECT ast.page_id, pa.filename, ast.extracted_text
             FROM page_asset_search_texts ast
             INNER JOIN page_assets pa ON pa.id = ast.page_asset_id
             WHERE ast.organization_id = {oid}
               AND ast.extraction_status = 'completed'
               AND ast.page_id = ANY(string_to_array({csv}::text, ',')::bigint[])
             ORDER BY pa.id ASC"
        )
        .select_as::<AssetSnippetRow>()
        .await?;
        let mut map: HashMap<u64, Vec<(String, String)>> = HashMap::new();
        for row in rows {
            map.entry(row.page_id as u64)
                .or_default()
                .push((row.filename, row.extracted_text));
        }
        map
    } else {
        HashMap::new()
    };

    let comment_texts: HashMap<u64, Vec<String>> = if !comment_page_ids.is_empty() {
        let csv = join_i64_csv(&comment_page_ids);
        let oid = visibility.organization_id as i64;
        let rows = db::query!(
            "SELECT pc.page_id, pc.body_text
             FROM page_comments pc
             WHERE pc.organization_id = {oid}
               AND pc.page_id = ANY(string_to_array({csv}::text, ',')::bigint[])
             ORDER BY pc.created_at DESC"
        )
        .select_as::<CommentSnippetRow>()
        .await?;
        let mut map: HashMap<u64, Vec<String>> = HashMap::new();
        for row in rows {
            map.entry(row.page_id as u64).or_default().push(row.body_text);
        }
        map
    } else {
        HashMap::new()
    };

    let mut hits = Vec::new();
    for cand in candidates {
        if hits.len() >= limit {
            break;
        }
        let Some(page) = pages.remove(&cand.id) else {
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
        let space_key = page
            .space_id
            .and_then(|sid| visibility.viewable_spaces.get(&sid))
            .map(|s| s.key.clone());

        let (match_source, hit_snippet) = build_match_source_and_snippet(
            &page,
            &cand,
            term,
            attachment_texts.get(&page.id).map(Vec::as_slice).unwrap_or(&[]),
            comment_texts.get(&page.id).map(Vec::as_slice).unwrap_or(&[]),
        );

        hits.push(PageSearchHit {
            id: page.id,
            title: page.title.clone(),
            scope: page.scope.as_str().to_owned(),
            space_id: page.space_id,
            space_key,
            project_id,
            project_key,
            icon_emoji: page.icon_emoji.clone(),
            access: page.access.as_str().to_owned(),
            content_type: page.content_type.as_str().to_owned(),
            approval_status: page.approval_status.as_str().to_owned(),
            verification_status: page.verification_status.as_str().to_owned(),
            snippet: hit_snippet,
            url: page.url_for(project_id),
            updated_at: page.updated_at,
            rank: cand.rank,
            match_source,
        });
    }

    Ok(hits)
}

fn build_match_source_and_snippet(
    page: &Page,
    cand: &SearchCandidate,
    term: Option<&str>,
    attachments: &[(String, String)],
    comments: &[String],
) -> (String, Option<String>) {
    let body = page.content_stripped.as_deref().unwrap_or("");
    let match_source = if cand.title_hit {
        "title"
    } else if cand.body_hit {
        "body"
    } else if cand.attachment_hit {
        "attachment"
    } else if cand.comment_hit {
        "comment"
    } else {
        "body"
    };

    let Some(query_term) = term.map(str::trim).filter(|s| !s.is_empty()) else {
        return (match_source.to_owned(), snippet(body, ""));
    };

    if cand.body_hit
        && let Some(s) = snippet_if_matched(body, query_term)
    {
        return (match_source.to_owned(), Some(s));
    }

    if cand.attachment_hit {
        for (filename, extracted) in attachments {
            if let Some(excerpt) = snippet_if_matched(extracted, query_term) {
                return (
                    match_source.to_owned(),
                    Some(format!("[Attachment: {filename}] {excerpt}")),
                );
            }
        }
        if let Some((filename, extracted)) = attachments.first()
            && let Some(excerpt) = snippet(extracted, query_term)
        {
            return (
                match_source.to_owned(),
                Some(format!("[Attachment: {filename}] {excerpt}")),
            );
        }
    }

    if cand.comment_hit {
        for comment_body in comments {
            if let Some(excerpt) = snippet_if_matched(comment_body, query_term) {
                return (match_source.to_owned(), Some(excerpt));
            }
        }
        if let Some(comment_body) = comments.first()
            && let Some(excerpt) = snippet(comment_body, query_term)
        {
            return (match_source.to_owned(), Some(excerpt));
        }
    }

    (match_source.to_owned(), snippet(body, query_term))
}

pub async fn log_zero_result_query(organization_id: u64, space_id: Option<u64>, user_id: Option<u64>, raw_query: &str) {
    let trimmed = raw_query.trim();
    if trimmed.is_empty() {
        return;
    }
    let query_text: String = trimmed.chars().take(255).collect();
    let normalized_full = fold_vietnamese_ascii(trimmed)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    let normalized_query: String = normalized_full.chars().take(255).collect();
    if normalized_query.is_empty() {
        return;
    }

    let oid = organization_id as i64;
    let sid = space_id.map(|id| id as i64);
    let uid = user_id.map(|id| id as i64);
    let now: Timestamp = laravel::now().into();

    if let Err(err) = db::query!(
        "INSERT INTO search_zero_results
            (organization_id, space_id, user_id, query_text, normalized_query, created_at)
         VALUES ({oid}, {sid}::bigint, {uid}::bigint, {query_text}, {normalized_query}, {now})"
    )
    .insert()
    .await
    {
        tracing::warn!(organization_id, error = %err, "Failed to log zero-result search query");
    }
}

pub fn escape_like(term: &str) -> String {
    term.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

/// Folds Vietnamese diacritics (NFC and NFD) and `đ/Đ` into ASCII equivalents while preserving case.
pub fn fold_vietnamese_ascii(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        if is_combining_mark(c) {
            continue;
        }
        out.push(fold_char(c));
    }
    out
}

fn is_combining_mark(c: char) -> bool {
    matches!(
        c as u32,
        0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0xFE20..=0xFE2F
    )
}

fn fold_char(c: char) -> char {
    match c {
        'à' | 'á' | 'ạ' | 'ả' | 'ã' | 'â' | 'ầ' | 'ấ' | 'ậ' | 'ẩ' | 'ẫ' | 'ă' | 'ằ' | 'ắ' | 'ặ' | 'ẳ' | 'ẵ' | 'ä'
        | 'å' | 'ā' => 'a',
        'À' | 'Á' | 'Ạ' | 'Ả' | 'Ã' | 'Â' | 'Ầ' | 'Ấ' | 'Ậ' | 'Ẩ' | 'Ẫ' | 'Ă' | 'Ằ' | 'Ắ' | 'Ặ' | 'Ẳ' | 'Ẵ' | 'Ä'
        | 'Å' | 'Ā' => 'A',
        'è' | 'é' | 'ẹ' | 'ẻ' | 'ẽ' | 'ê' | 'ề' | 'ế' | 'ệ' | 'ể' | 'ễ' | 'ë' | 'ē' => 'e',
        'È' | 'É' | 'Ẹ' | 'Ẻ' | 'Ẽ' | 'Ê' | 'Ề' | 'Ế' | 'Ệ' | 'Ể' | 'Ễ' | 'Ë' | 'Ē' => 'E',
        'ì' | 'í' | 'ị' | 'ỉ' | 'ĩ' | 'î' | 'ï' | 'ī' => 'i',
        'Ì' | 'Í' | 'Ị' | 'Ỉ' | 'Ĩ' | 'Î' | 'Ï' | 'Ī' => 'I',
        'ò' | 'ó' | 'ọ' | 'ỏ' | 'õ' | 'ô' | 'ồ' | 'ố' | 'ộ' | 'ổ' | 'ỗ' | 'ơ' | 'ờ' | 'ớ' | 'ợ' | 'ở' | 'ỡ' | 'ö'
        | 'ø' | 'ō' => 'o',
        'Ò' | 'Ó' | 'Ọ' | 'Ỏ' | 'Õ' | 'Ô' | 'Ồ' | 'Ố' | 'Ộ' | 'Ổ' | 'Ỗ' | 'Ơ' | 'Ờ' | 'Ớ' | 'Ợ' | 'Ở' | 'Ỡ' | 'Ö'
        | 'Ø' | 'Ō' => 'O',
        'ù' | 'ú' | 'ụ' | 'ủ' | 'ũ' | 'ư' | 'ừ' | 'ứ' | 'ự' | 'ử' | 'ữ' | 'û' | 'ü' | 'ū' => 'u',
        'Ù' | 'Ú' | 'Ụ' | 'Ủ' | 'Ũ' | 'Ư' | 'Ừ' | 'Ứ' | 'Ự' | 'Ử' | 'Ữ' | 'Û' | 'Ü' | 'Ū' => 'U',
        'ỳ' | 'ý' | 'ỵ' | 'ỷ' | 'ỹ' | 'ÿ' => 'y',
        'Ỳ' | 'Ý' | 'Ỵ' | 'Ỷ' | 'Ỹ' | 'Ÿ' => 'Y',
        'đ' => 'd',
        'Đ' => 'D',
        'ç' => 'c',
        'Ç' => 'C',
        'ñ' => 'n',
        'Ñ' => 'N',
        _ => c,
    }
}

fn find_folded_match_char_index(chars: &[char], term: &str) -> Option<usize> {
    let mut hay: Vec<char> = Vec::with_capacity(chars.len());
    let mut hay_to_orig: Vec<usize> = Vec::with_capacity(chars.len());

    for (idx, &ch) in chars.iter().enumerate() {
        if is_combining_mark(ch) {
            continue;
        }
        for lower in fold_char(ch).to_lowercase() {
            hay.push(lower);
            hay_to_orig.push(idx);
        }
    }

    let fold_term = |s: &str| -> Vec<char> {
        s.chars()
            .filter(|c| !is_combining_mark(*c))
            .flat_map(|c| fold_char(c).to_lowercase())
            .collect()
    };

    let needle = fold_term(term.trim());
    if needle.is_empty() || hay.is_empty() {
        return None;
    }

    if let Some(pos) = hay.windows(needle.len()).position(|w| w == needle.as_slice()) {
        return hay_to_orig.get(pos).copied();
    }

    for word in term.split_whitespace() {
        let w = fold_term(word);
        if w.is_empty() {
            continue;
        }
        if let Some(pos) = hay.windows(w.len()).position(|win| win == w.as_slice()) {
            return hay_to_orig.get(pos).copied();
        }
    }

    None
}

pub fn snippet_if_matched(text: &str, term: &str) -> Option<String> {
    let chars: Vec<char> = text
        .chars()
        .map(|c| if matches!(c, '\n' | '\r') { ' ' } else { c })
        .collect();
    if chars.iter().all(|c| c.is_whitespace()) {
        return None;
    }
    let pos = find_folded_match_char_index(&chars, term)?;
    Some(extract_window(&chars, Some(pos)))
}

pub fn snippet(text: &str, term: &str) -> Option<String> {
    let chars: Vec<char> = text
        .chars()
        .map(|c| if matches!(c, '\n' | '\r') { ' ' } else { c })
        .collect();
    if chars.iter().all(|c| c.is_whitespace()) {
        return None;
    }
    let pos = if term.trim().is_empty() {
        None
    } else {
        find_folded_match_char_index(&chars, term)
    };
    Some(extract_window(&chars, pos))
}

fn extract_window(chars: &[char], position: Option<usize>) -> String {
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
    excerpt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_vietnamese_nfc_and_nfd_accurately() {
        assert_eq!(fold_vietnamese_ascii("Kiến trúc hệ thống"), "Kien truc he thong");
        assert_eq!(fold_vietnamese_ascii("Định hướng & đệ quy"), "Dinh huong & de quy");
        // NFD decomposed "Tiếng Việt"
        let nfd = "Tie\u{0302}\u{0301}ng Vie\u{0323}\u{0302}t";
        assert_eq!(fold_vietnamese_ascii(nfd), "Tieng Viet");
    }

    #[test]
    fn snippet_matches_unaccented_vietnamese_query() {
        let body = "Tài liệu thiết kế: Kiến trúc hệ thống phân tán cho Compasify Docs.";
        let out = snippet_if_matched(body, "kien truc he thong").expect("should match");
        assert!(out.contains("Kiến trúc hệ thống"));
    }
}
