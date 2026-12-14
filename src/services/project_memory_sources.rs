//! Current source visibility shared by Project Memory, Context Packs and run references.
use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::prelude::*;

use crate::models::{Issue, IssuePolicy, Page, PersonalApiToken, Project, ProjectMemory, User};
use crate::services::page_search::{DocsVisibility, project_ids_for_pages};
use crate::services::permissions::IssueSecurityService;

pub(crate) fn is_internal_source(source_ref: &str) -> bool {
    source_ref.starts_with("issue:") || source_ref.starts_with("doc:")
}

pub(crate) struct SourceScopes {
    issues: bool,
    pub(crate) docs: bool,
}

impl SourceScopes {
    pub(crate) fn all() -> Self {
        Self {
            issues: true,
            docs: true,
        }
    }

    pub(crate) fn from_grants(user: &User, scopes: &[String]) -> Self {
        let allowed = |scope: &str| {
            if user.is_agent() {
                scopes.iter().any(|granted| granted == scope)
            } else {
                PersonalApiToken::scope_satisfied(scopes, scope)
            }
        };
        Self {
            issues: allowed("read:issues"),
            docs: allowed("read:docs"),
        }
    }

    pub(crate) fn allows(&self, source: &str) -> bool {
        (self.issues || !source.starts_with("issue:")) && (self.docs || !source.starts_with("doc:"))
    }
}

pub(crate) struct ResolvedSource {
    pub(crate) canonical: String,
    pub(crate) url: String,
}

pub(crate) async fn resolve_proposed_source(
    user: &User,
    project: &Project,
    source: &str,
) -> laravel::Result<Option<ResolvedSource>> {
    if let Some(key) = source.strip_prefix("issue:")
        && stable_id(key).is_none()
    {
        let key = key.trim().to_ascii_uppercase();
        let issue = Issue::first_where(
            Issue::project_id.eq(project.id)
                & Issue::organization_id.eq(project.organization_id)
                & Issue::key.eq(key)
                & Issue::archived_at.is_null()
                & Issue::deleted_at.is_null(),
        )
        .await?;
        let Some(issue) = issue else {
            return Ok(None);
        };
        return Ok(user
            .can(IssuePolicy::view, &issue)
            .await?
            .then(|| issue_source(project.id, issue.id)));
    }
    visible_source(user, project, source).await
}

fn stable_id(value: &str) -> Option<u64> {
    value
        .trim()
        .parse::<i64>()
        .ok()
        .filter(|id| *id > 0)
        .map(|id| id as u64)
}

fn issue_source(project_id: u64, issue_id: u64) -> ResolvedSource {
    ResolvedSource {
        canonical: format!("issue:{issue_id}"),
        url: format!("/projects/{project_id}/memory/issues/{issue_id}"),
    }
}

pub(crate) async fn visible_source(
    user: &User,
    project: &Project,
    source: &str,
) -> laravel::Result<Option<ResolvedSource>> {
    let mut visibility = None;
    Ok(resolve_sources(user, project, &[source.to_owned()], &mut visibility)
        .await?
        .remove(source))
}

pub(crate) async fn visible_sources(
    user: &User,
    project: &Project,
    entries: &db::Builder<ProjectMemory>,
    scopes: SourceScopes,
) -> laravel::Result<HashMap<String, ResolvedSource>> {
    let source = ProjectMemory::source_ref;
    let condition = match (scopes.issues, scopes.docs) {
        (false, false) => return Ok(HashMap::new()),
        (true, false) => source.like("issue:%"),
        (false, true) => source.like("doc:%"),
        (true, true) => source.like("issue:%") | source.like("doc:%"),
    };
    const BATCH_SIZE: usize = 256;
    let query = entries
        .clone()
        .filter(condition)
        .distinct()
        .order_by(source.asc())
        .limit(BATCH_SIZE as u64);
    let mut after = String::new();
    let mut visibility = None;
    let mut links = HashMap::new();
    loop {
        let batch: Vec<String> = query.clone().filter(source.gt(&after)).pluck(source).await?;
        links.extend(resolve_sources(user, project, &batch, &mut visibility).await?);
        if batch.len() < BATCH_SIZE {
            return Ok(links);
        }
        after = batch.into_iter().last().unwrap_or_default();
    }
}

async fn resolve_sources(
    user: &User,
    project: &Project,
    sources: &[String],
    docs_visibility: &mut Option<DocsVisibility>,
) -> laravel::Result<HashMap<String, ResolvedSource>> {
    let mut links = HashMap::new();
    let doc_refs: Vec<_> = sources
        .iter()
        .filter_map(|source| stable_id(source.strip_prefix("doc:")?).map(|id| (source, id)))
        .collect();
    if !doc_refs.is_empty() {
        if docs_visibility.is_none() {
            *docs_visibility = Some(DocsVisibility::for_project(user, project).await?);
        }
        let visibility = docs_visibility.as_ref().expect("visibility was loaded");
        let ids: Vec<_> = doc_refs.iter().map(|(_, id)| *id).collect();
        let projects = project_ids_for_pages(&ids).await?;
        let pages = Page::query()
            .filter(
                Page::id.is_in(&ids) & Page::archived_at.is_null() & Page::scope.eq(crate::models::PageScope::Project),
            )
            .get()
            .await?;
        let visible: HashMap<_, _> = pages
            .into_iter()
            .filter(|page| projects.get(&page.id) == Some(&project.id) && visibility.can_view(page, Some(project.id)))
            .map(|page| (page.id, page))
            .collect();
        for (source, id) in doc_refs {
            if let Some(page) = visible.get(&id) {
                links.insert(
                    source.clone(),
                    ResolvedSource {
                        canonical: format!("doc:{id}"),
                        url: page.url_for(Some(project.id)),
                    },
                );
            }
        }
    }
    // A stored key cannot establish which issue was originally cited, even with a redirect.
    let issue_refs: Vec<_> = sources
        .iter()
        .filter_map(|source| stable_id(source.strip_prefix("issue:")?).map(|id| (source, id)))
        .collect();
    if issue_refs.is_empty() {
        return Ok(links);
    }
    let ids = issue_refs.iter().map(|(_, id)| *id);
    let issues = Issue::query()
        .filter(
            Issue::id.is_in(ids)
                & Issue::project_id.eq(project.id)
                & Issue::organization_id.eq(project.organization_id)
                & Issue::archived_at.is_null()
                & Issue::deleted_at.is_null(),
        )
        .get()
        .await?;
    let visible: HashSet<_> = IssueSecurityService::filter_visible_issues(user, project.organization_id, issues)
        .await?
        .into_iter()
        .map(|issue| issue.id)
        .collect();
    for (source, id) in issue_refs {
        if visible.contains(&id) {
            links.insert(source.clone(), issue_source(project.id, id));
        }
    }
    Ok(links)
}
