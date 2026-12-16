use std::collections::{HashMap, HashSet};

use laravel::auth::Access;
use laravel::db;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::models::{
    IssuePolicy, Page, PageAccess, PageLabel, PageLabelAssignment, PagePolicy, PageScope, User, UserSummary,
};
use crate::services::docs_cql::{self, CqlExecError};
use crate::services::page_search::{DocsVisibility, project_ids_for_pages};
use crate::services::{docs, tiptap};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExcerptResolution {
    pub restricted: bool,
    pub page_id: u64,
    pub page_title: Option<String>,
    pub page_url: Option<String>,
    pub excerpt_name: Option<String>,
    pub content_doc: Option<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ContentByLabelEntry {
    pub id: u64,
    pub title: String,
    pub icon_emoji: Option<String>,
    pub url: String,
    pub excerpt_text: Option<String>,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ContentByLabelDetailedEntry {
    pub id: u64,
    pub title: String,
    pub icon_emoji: Option<String>,
    pub scope: PageScope,
    pub access: PageAccess,
    pub url: String,
    pub excerpt_text: Option<String>,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PagePropertiesReportEntry {
    pub id: u64,
    pub title: String,
    pub url: String,
    pub properties: Value,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PagePropertiesReportDetailedEntry {
    pub id: u64,
    pub title: String,
    pub icon_emoji: Option<String>,
    pub url: String,
    pub properties: Value,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InlineTaskReportEntry {
    pub id: u64,
    pub page_id: u64,
    pub page_title: String,
    pub page_url: String,
    pub task_key: String,
    pub body_text: String,
    pub checked: bool,
    pub assignee_id: Option<u64>,
    pub assignee_name: Option<String>,
    pub due_date: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InlineTaskReportDetailedEntry {
    pub id: u64,
    pub page_id: u64,
    pub page_title: String,
    pub page_url: String,
    pub task_key: String,
    pub body_text: String,
    pub checked: bool,
    pub assignee_id: Option<u64>,
    pub assignee: Option<UserSummary>,
    pub assignee_name: Option<String>,
    pub due_date: Option<String>,
    pub position: i32,
}

#[derive(Clone, Debug, Default)]
pub struct MacroRenderContext {
    pub excerpts: HashMap<(u64, String), ExcerptResolution>,
    pub content_by_label: HashMap<String, Vec<ContentByLabelEntry>>,
    pub page_properties_reports: HashMap<String, Vec<PagePropertiesReportEntry>>,
    pub inline_tasks_reports: HashMap<String, Vec<InlineTaskReportEntry>>,
}

impl MacroRenderContext {
    pub fn excerpt_key(page_id: u64, excerpt_name: Option<&str>) -> (u64, String) {
        (page_id, excerpt_name.unwrap_or_default().trim().to_ascii_lowercase())
    }

    pub fn content_by_label_key(node: &Value) -> String {
        let attrs = node.get("attrs");
        let labels = attrs
            .and_then(|a| a.get("labels"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_ascii_lowercase())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        let scope = attrs
            .and_then(|a| a.get("scope"))
            .and_then(Value::as_str)
            .unwrap_or("space");
        let parent_id = attrs
            .and_then(|a| a.get("parent_page_id"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let limit = attrs.and_then(|a| a.get("limit")).and_then(Value::as_u64).unwrap_or(20);
        let show_excerpt = attrs
            .and_then(|a| a.get("show_excerpt"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let cql = attrs
            .and_then(|a| a.get("cql"))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if cql.is_empty() {
            format!("cbl:{labels}|{scope}|{parent_id}|{limit}|{show_excerpt}")
        } else {
            format!("cbl:{labels}|{scope}|{parent_id}|{limit}|{show_excerpt}|{cql}")
        }
    }

    pub fn page_properties_report_key(node: &Value) -> String {
        let attrs = node.get("attrs");
        let labels = attrs
            .and_then(|a| a.get("labels"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_ascii_lowercase())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        let parent_id = attrs
            .and_then(|a| a.get("parent_page_id"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let columns = attrs
            .and_then(|a| a.get("columns"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_owned())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        let limit = attrs.and_then(|a| a.get("limit")).and_then(Value::as_u64).unwrap_or(20);
        format!("ppr:{labels}|{parent_id}|{columns}|{limit}")
    }

    pub fn inline_tasks_report_key(node: &Value) -> String {
        let attrs = node.get("attrs");
        let scope = attrs
            .and_then(|a| a.get("scope"))
            .and_then(Value::as_str)
            .unwrap_or("space");
        let status = attrs
            .and_then(|a| a.get("status"))
            .and_then(Value::as_str)
            .unwrap_or("pending");
        let assignee_id = attrs
            .and_then(|a| a.get("assignee_id"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let limit = attrs.and_then(|a| a.get("limit")).and_then(Value::as_u64).unwrap_or(50);
        format!("itr:{scope}|{status}|{assignee_id}|{limit}")
    }
}

fn restricted_excerpt(target_page_id: u64, excerpt_name: Option<String>) -> ExcerptResolution {
    ExcerptResolution {
        restricted: true,
        page_id: target_page_id,
        page_title: None,
        page_url: None,
        excerpt_name,
        content_doc: None,
    }
}

pub async fn resolve_excerpt_for_viewer(
    user: &User,
    target_page_id: u64,
    excerpt_name: Option<&str>,
) -> laravel::Result<ExcerptResolution> {
    let norm_name = excerpt_name.map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);

    if target_page_id == 0 {
        return Ok(restricted_excerpt(target_page_id, norm_name));
    }

    let Some(page) = Page::find(target_page_id).await? else {
        return Ok(restricted_excerpt(target_page_id, norm_name));
    };
    if page.is_deleted() || page.moved_to_page_id.is_some() || PagePolicy::view(user, &page).await? != Access::allow() {
        return Ok(restricted_excerpt(target_page_id, norm_name));
    }

    let excerpts = tiptap::extract_excerpts(&page.content_json);
    let matched = match norm_name.as_deref() {
        Some(target) => excerpts.into_iter().find(|e| {
            e.name
                .as_deref()
                .map(str::trim)
                .is_some_and(|n| n.eq_ignore_ascii_case(target))
        }),
        None => excerpts.into_iter().next(),
    };

    let content_doc = match &matched {
        Some(ex) => {
            let raw = json!({ "type": "doc", "content": ex.content });
            let sanitized = tiptap::sanitize_doc_for_page(&raw);
            let filtered = filter_excerpt_doc_for_viewer(user, page.organization_id, &sanitized).await?;
            Some(tiptap::sanitize_doc_for_page(&filtered))
        }
        None => None,
    };

    let project_id = page.project_id().await?;
    let page_url = page.url_for(project_id);

    Ok(ExcerptResolution {
        restricted: false,
        page_id: page.id,
        page_title: Some(page.title),
        page_url: Some(page_url),
        excerpt_name: matched.and_then(|e| e.name).or(norm_name),
        content_doc,
    })
}

async fn filter_excerpt_doc_for_viewer(user: &User, organization_id: u64, doc: &Value) -> laravel::Result<Value> {
    let keys = tiptap::extract_issue_keys(doc);
    let resolved_issues = docs::resolve_issue_keys(organization_id, &keys).await?;
    let mut allowed_keys = HashSet::new();
    for key in keys {
        if let Some(issue) = resolved_issues.get(&key)
            && IssuePolicy::view(user, issue).await? == Access::allow()
        {
            allowed_keys.insert(key);
        }
    }

    Ok(strip_excerpt_node(doc, &allowed_keys, true))
}

fn strip_excerpt_node(node: &Value, allowed_issue_keys: &HashSet<String>, is_block_parent: bool) -> Value {
    let Some(obj) = node.as_object() else {
        return node.clone();
    };
    let node_type = obj.get("type").and_then(Value::as_str).unwrap_or("");
    let next_is_block_parent = !matches!(node_type, "paragraph" | "heading");

    if node_type == "issueEmbed" {
        let key = obj
            .get("attrs")
            .and_then(|a| a.get("issue_key"))
            .and_then(Value::as_str)
            .map(|s| s.trim().to_uppercase())
            .unwrap_or_default();
        if allowed_issue_keys.contains(&key) {
            return node.clone();
        }
        return if is_block_parent {
            json!({
                "type": "paragraph",
                "content": [{ "type": "text", "text": "[Restricted Issue]" }]
            })
        } else {
            json!({ "type": "text", "text": "[Restricted Issue]" })
        };
    }

    let mut out = Map::new();
    for (k, v) in obj {
        if k == "content" {
            if let Some(arr) = v.as_array() {
                let mut filtered = Vec::with_capacity(arr.len());
                for child in arr {
                    if child.get("type").and_then(Value::as_str) == Some("excerptInclude") {
                        // Do not recurse into or expose nested excerptInclude nodes at depth = 1.
                        continue;
                    }
                    filtered.push(strip_excerpt_node(child, allowed_issue_keys, next_is_block_parent));
                }
                if filtered.is_empty() && node_type == "doc" {
                    filtered.push(json!({ "type": "paragraph" }));
                }
                out.insert(k.clone(), Value::Array(filtered));
            }
        } else {
            out.insert(k.clone(), v.clone());
        }
    }
    Value::Object(out)
}

pub async fn query_content_by_label(
    user: &User,
    organization_id: u64,
    labels: &[String],
    scope: &str,
    parent_page_id: Option<u64>,
    current_page: Option<&Page>,
    limit: usize,
    show_excerpt: bool,
) -> laravel::Result<Vec<ContentByLabelDetailedEntry>> {
    query_content_by_label_with_cql(
        user,
        organization_id,
        labels,
        scope,
        parent_page_id,
        current_page,
        limit,
        show_excerpt,
        None,
    )
    .await
}

pub async fn query_content_by_label_with_cql(
    user: &User,
    organization_id: u64,
    labels: &[String],
    scope: &str,
    parent_page_id: Option<u64>,
    current_page: Option<&Page>,
    limit: usize,
    show_excerpt: bool,
    cql: Option<&str>,
) -> laravel::Result<Vec<ContentByLabelDetailedEntry>> {
    let limit = limit.clamp(1, 50);
    let normalized_labels = normalize_labels(labels);
    let trimmed_cql = cql.map(str::trim).filter(|s| !s.is_empty());
    if normalized_labels.is_empty() && trimmed_cql.is_none() {
        return Ok(Vec::new());
    }

    let visibility = DocsVisibility::for_user(user, organization_id).await?;
    if !visibility.is_member || visibility.visible_page_ids.is_empty() {
        return Ok(Vec::new());
    }

    let mut candidate_set: Option<HashSet<u64>> = None;

    if !normalized_labels.is_empty() {
        let org_labels = PageLabel::query()
            .filter(PageLabel::organization_id.eq(organization_id))
            .get()
            .await?;
        let label_ids: Vec<u64> = org_labels
            .into_iter()
            .filter(|l| normalized_labels.contains(&l.name.trim().to_ascii_lowercase()))
            .map(|l| l.id)
            .collect();
        if label_ids.is_empty() {
            return Ok(Vec::new());
        }

        let assigned_page_ids: Vec<u64> = PageLabelAssignment::query()
            .filter(
                PageLabelAssignment::organization_id.eq(organization_id)
                    & PageLabelAssignment::page_label_id.is_in(&label_ids),
            )
            .pluck(PageLabelAssignment::page_id)
            .await?;
        let unique_ids: HashSet<u64> = assigned_page_ids
            .into_iter()
            .filter(|id| visibility.visible_page_ids.contains(id))
            .collect();
        if unique_ids.is_empty() {
            return Ok(Vec::new());
        }
        candidate_set = Some(unique_ids);
    }

    if let Some(cql_query) = trimmed_cql {
        let cql_ids = match docs_cql::search_matching_page_ids(user, &visibility, cql_query, 200, false).await {
            Ok(ids) => ids,
            Err(CqlExecError::Cql(_)) => return Ok(Vec::new()),
            Err(CqlExecError::Framework(err)) => return Err(err),
        };
        let cql_set: HashSet<u64> = cql_ids.into_iter().collect();
        if cql_set.is_empty() {
            return Ok(Vec::new());
        }
        candidate_set = Some(match candidate_set {
            Some(existing) => existing.intersection(&cql_set).copied().collect(),
            None => cql_set,
        });
    }

    let mut candidate_ids: Vec<u64> = candidate_set
        .unwrap_or_else(|| visibility.visible_page_ids.clone())
        .into_iter()
        .collect();
    if candidate_ids.is_empty() {
        return Ok(Vec::new());
    }

    enum SpaceScopeFilter {
        SpaceId(u64),
        Legacy(PageScope, Option<u64>),
    }

    let scope_filter: Option<SpaceScopeFilter> = match scope {
        "all" => None,
        "subtree" => {
            let Some(root_id) = parent_page_id.or_else(|| current_page.map(|p| p.id)) else {
                return Ok(Vec::new());
            };
            let Some(root_page) = Page::find(root_id).await? else {
                return Ok(Vec::new());
            };
            if root_page.organization_id != organization_id
                || root_page.is_deleted()
                || PagePolicy::view(user, &root_page).await? != Access::allow()
            {
                return Ok(Vec::new());
            }
            let desc: HashSet<u64> = docs::descendant_ids(root_id).await?.into_iter().collect();
            candidate_ids.retain(|id| desc.contains(id));
            None
        }
        _ => {
            if let Some(cp) = current_page {
                let sid = match cp.space_id {
                    Some(id) => Some(id),
                    None => cp.resolve_space().await?.map(|s| s.id),
                };
                match sid {
                    Some(id) => Some(SpaceScopeFilter::SpaceId(id)),
                    None => Some(SpaceScopeFilter::Legacy(cp.scope, cp.project_id().await?)),
                }
            } else if let Some(pid) = parent_page_id {
                let Some(parent) = Page::find(pid).await? else {
                    return Ok(Vec::new());
                };
                if parent.organization_id != organization_id
                    || parent.is_deleted()
                    || PagePolicy::view(user, &parent).await? != Access::allow()
                {
                    return Ok(Vec::new());
                }
                let sid = match parent.space_id {
                    Some(id) => Some(id),
                    None => parent.resolve_space().await?.map(|s| s.id),
                };
                match sid {
                    Some(id) => Some(SpaceScopeFilter::SpaceId(id)),
                    None => Some(SpaceScopeFilter::Legacy(parent.scope, parent.project_id().await?)),
                }
            } else {
                None
            }
        }
    };

    if candidate_ids.is_empty() {
        return Ok(Vec::new());
    }

    let pages = Page::query()
        .filter(
            Page::id.is_in(&candidate_ids)
                & Page::organization_id.eq(organization_id)
                & Page::deleted_at.is_null()
                & Page::moved_to_page_id.is_null()
                & Page::archived_at.is_null(),
        )
        .order_by(Page::updated_at.desc())
        .order_by(Page::id.desc())
        .get()
        .await?;

    let page_ids: Vec<u64> = pages.iter().map(|p| p.id).collect();
    let page_projects = project_ids_for_pages(&page_ids).await?;

    let mut out = Vec::new();
    for page in pages {
        if out.len() >= limit {
            break;
        }
        let project_id = page_projects.get(&page.id).copied();
        match scope_filter {
            Some(SpaceScopeFilter::SpaceId(target_sid)) => {
                if page.space_id != Some(target_sid) {
                    continue;
                }
            }
            Some(SpaceScopeFilter::Legacy(target_scope, target_project_id)) => {
                if page.scope != target_scope || project_id != target_project_id {
                    continue;
                }
            }
            None => {}
        }
        if !visibility.can_view(&page, project_id) || PagePolicy::view(user, &page).await? != Access::allow() {
            continue;
        }

        let excerpt_text = if show_excerpt {
            extract_safe_excerpt_text(user, &page).await?
        } else {
            None
        };

        out.push(ContentByLabelDetailedEntry {
            id: page.id,
            title: page.title.clone(),
            icon_emoji: page.icon_emoji.clone(),
            scope: page.scope,
            access: page.access,
            url: page.url_for(project_id),
            excerpt_text,
            updated_at: page.updated_at.to_string(),
        });
    }

    Ok(out)
}

async fn extract_safe_excerpt_text(user: &User, page: &Page) -> laravel::Result<Option<String>> {
    let excerpts = tiptap::extract_excerpts(&page.content_json);
    if let Some(ex) = excerpts.into_iter().find(|e| !e.hidden) {
        let raw = json!({ "type": "doc", "content": ex.content });
        let filtered = filter_excerpt_doc_for_viewer(user, page.organization_id, &raw).await?;
        let text = tiptap::extract_text(&filtered);
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return Ok(Some(trimmed.chars().take(240).collect()));
        }
    }
    Ok(page
        .content_stripped
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(180).collect()))
}

pub async fn query_properties_report(
    user: &User,
    organization_id: u64,
    labels: &[String],
    parent_page_id: Option<u64>,
    limit: usize,
) -> laravel::Result<Vec<PagePropertiesReportDetailedEntry>> {
    let limit = limit.clamp(1, 50);
    let normalized_labels = normalize_labels(labels);

    let visibility = DocsVisibility::for_user(user, organization_id).await?;
    if !visibility.is_member || visibility.visible_page_ids.is_empty() {
        return Ok(Vec::new());
    }

    let mut subtree_filter: Option<HashSet<u64>> = None;
    if let Some(pid) = parent_page_id {
        let Some(parent) = Page::find(pid).await? else {
            return Ok(Vec::new());
        };
        if parent.organization_id != organization_id
            || parent.is_deleted()
            || PagePolicy::view(user, &parent).await? != Access::allow()
        {
            return Ok(Vec::new());
        }
        subtree_filter = Some(docs::descendant_ids(pid).await?.into_iter().collect());
    }

    let label_page_filter: Option<HashSet<u64>> = if !normalized_labels.is_empty() {
        let org_labels = PageLabel::query()
            .filter(PageLabel::organization_id.eq(organization_id))
            .get()
            .await?;
        let label_ids: Vec<u64> = org_labels
            .into_iter()
            .filter(|l| normalized_labels.contains(&l.name.trim().to_ascii_lowercase()))
            .map(|l| l.id)
            .collect();
        if label_ids.is_empty() {
            return Ok(Vec::new());
        }
        let ids: HashSet<u64> = PageLabelAssignment::query()
            .filter(
                PageLabelAssignment::organization_id.eq(organization_id)
                    & PageLabelAssignment::page_label_id.is_in(&label_ids),
            )
            .pluck(PageLabelAssignment::page_id)
            .await?
            .into_iter()
            .collect();
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        Some(ids)
    } else {
        None
    };

    if label_page_filter.is_none() && subtree_filter.is_none() {
        return Ok(Vec::new());
    }

    let candidate_ids: Option<Vec<u64>> = match (label_page_filter, subtree_filter) {
        (Some(l), Some(s)) => Some(l.intersection(&s).copied().collect()),
        (Some(l), None) => Some(l.into_iter().collect()),
        (None, Some(s)) => Some(s.into_iter().collect()),
        (None, None) => None,
    };

    if let Some(ref ids) = candidate_ids
        && ids.is_empty()
    {
        return Ok(Vec::new());
    }

    let mut query = Page::query().filter(
        Page::organization_id.eq(organization_id)
            & Page::deleted_at.is_null()
            & Page::moved_to_page_id.is_null()
            & Page::archived_at.is_null(),
    );
    if let Some(ref ids) = candidate_ids {
        query = query.filter(Page::id.is_in(ids));
    }
    let pages = query
        .order_by(Page::updated_at.desc())
        .order_by(Page::id.desc())
        .get()
        .await?;

    let page_ids: Vec<u64> = pages.iter().map(|p| p.id).collect();
    let page_projects = project_ids_for_pages(&page_ids).await?;

    let mut rows = Vec::new();
    for page in pages {
        if rows.len() >= limit {
            break;
        }
        let project_id = page_projects.get(&page.id).copied();
        if !visibility.can_view(&page, project_id) || PagePolicy::view(user, &page).await? != Access::allow() {
            continue;
        }
        rows.push(PagePropertiesReportDetailedEntry {
            id: page.id,
            title: page.title.clone(),
            icon_emoji: page.icon_emoji.clone(),
            url: page.url_for(project_id),
            properties: page.properties.clone(),
            updated_at: page.updated_at.to_string(),
        });
    }

    Ok(rows)
}

#[derive(db::FromRow)]
struct InlineTaskJoinRow {
    id: i64,
    page_id: i64,
    task_key: String,
    body_text: String,
    checked: bool,
    assignee_id: Option<i64>,
    due_date: Option<String>,
    position: i32,
}

pub async fn query_inline_tasks(
    user: &User,
    organization_id: u64,
    scope: &str,
    status: &str,
    assignee_id: Option<u64>,
    scope_page: Option<&Page>,
    limit: usize,
) -> laravel::Result<Vec<InlineTaskReportDetailedEntry>> {
    let limit = limit.clamp(1, 100);
    let visibility = DocsVisibility::for_user(user, organization_id).await?;
    if !visibility.is_member || visibility.visible_page_ids.is_empty() {
        return Ok(Vec::new());
    }

    let checked_filter: Option<bool> = match status {
        "pending" => Some(false),
        "completed" => Some(true),
        _ => None,
    };

    let effective_assignee: Option<i64> = match scope {
        "mine" => {
            if let Some(aid) = assignee_id
                && aid != user.id
            {
                return Ok(Vec::new());
            }
            Some(user.id as i64)
        }
        _ => assignee_id.map(|id| id as i64),
    };

    let page_filter: Option<i64> = if scope == "page" {
        let Some(sp) = scope_page else {
            return Ok(Vec::new());
        };
        if sp.organization_id != organization_id
            || sp.is_deleted()
            || PagePolicy::view(user, sp).await? != Access::allow()
        {
            return Ok(Vec::new());
        }
        Some(sp.id as i64)
    } else {
        None
    };

    enum TaskSpaceFilter {
        SpaceId(u64),
        Legacy(PageScope, Option<u64>),
    }

    let space_filter: Option<TaskSpaceFilter> = if scope == "space" {
        if let Some(sp) = scope_page {
            if sp.organization_id != organization_id
                || sp.is_deleted()
                || PagePolicy::view(user, sp).await? != Access::allow()
            {
                return Ok(Vec::new());
            }
            let sid = match sp.space_id {
                Some(id) => Some(id),
                None => sp.resolve_space().await?.map(|s| s.id),
            };
            match sid {
                Some(id) => Some(TaskSpaceFilter::SpaceId(id)),
                None => Some(TaskSpaceFilter::Legacy(sp.scope, sp.project_id().await?)),
            }
        } else {
            None
        }
    } else {
        None
    };

    let oid = organization_id as i64;
    let visible_csv = visibility.visible_ids_csv();
    let (filter_by_space_id, target_space_i64, filter_legacy_space, target_scope_str, target_project_i64) =
        match space_filter {
            Some(TaskSpaceFilter::SpaceId(sid)) => (true, Some(sid as i64), false, "", None),
            Some(TaskSpaceFilter::Legacy(s, pid)) => (false, None, true, s.as_str(), pid.map(|id| id as i64)),
            None => (false, None, false, "", None),
        };

    let rows = db::query!(
        "SELECT t.id, t.page_id, t.task_key, t.body_text, t.checked, t.assignee_id, t.due_date, t.position
         FROM page_inline_tasks t
         INNER JOIN pages p ON p.id = t.page_id
         LEFT JOIN project_pages pp ON pp.page_id = p.id
         WHERE t.organization_id = {oid}
           AND p.organization_id = {oid}
           AND p.deleted_at IS NULL
           AND p.moved_to_page_id IS NULL
           AND p.archived_at IS NULL
           AND p.id = ANY(string_to_array({visible_csv}::text, ',')::bigint[])
           AND ({checked_filter}::boolean IS NULL OR t.checked = {checked_filter}::boolean)
           AND ({effective_assignee}::bigint IS NULL OR t.assignee_id = {effective_assignee}::bigint)
           AND ({page_filter}::bigint IS NULL OR t.page_id = {page_filter}::bigint)
           AND ({filter_by_space_id}::boolean = FALSE OR p.space_id = {target_space_i64}::bigint)
           AND ({filter_legacy_space}::boolean = FALSE OR (p.scope = {target_scope_str}::varchar AND pp.project_id IS NOT DISTINCT FROM {target_project_i64}::bigint))
         ORDER BY p.updated_at DESC, t.position ASC, t.id ASC"
    )
    .select_as::<InlineTaskJoinRow>()
    .await?;

    if rows.is_empty() {
        return Ok(Vec::new());
    }

    let page_ids: Vec<u64> = rows
        .iter()
        .map(|r| r.page_id as u64)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let pages: HashMap<u64, Page> = Page::query()
        .filter(Page::id.is_in(&page_ids))
        .get()
        .await?
        .into_iter()
        .map(|p| (p.id, p))
        .collect();
    let page_projects = project_ids_for_pages(&page_ids).await?;

    let assignee_ids: Vec<u64> = rows
        .iter()
        .filter_map(|r| r.assignee_id.map(|id| id as u64))
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let assignees: HashMap<u64, User> = if assignee_ids.is_empty() {
        HashMap::new()
    } else {
        User::query()
            .filter(User::id.is_in(&assignee_ids))
            .get()
            .await?
            .into_iter()
            .map(|u| (u.id, u))
            .collect()
    };

    let mut page_auth_cache: HashMap<u64, bool> = HashMap::new();
    let mut out = Vec::new();
    for row in rows {
        if out.len() >= limit {
            break;
        }
        let pid = row.page_id as u64;
        let Some(page) = pages.get(&pid) else {
            continue;
        };
        let project_id = page_projects.get(&pid).copied();
        match space_filter {
            Some(TaskSpaceFilter::SpaceId(target_sid)) => {
                if page.space_id != Some(target_sid) {
                    continue;
                }
            }
            Some(TaskSpaceFilter::Legacy(target_scope, target_project_id)) => {
                if page.scope != target_scope || project_id != target_project_id {
                    continue;
                }
            }
            None => {}
        }

        let allowed = match page_auth_cache.get(&pid).copied() {
            Some(v) => v,
            None => {
                let ok =
                    visibility.can_view(page, project_id) && PagePolicy::view(user, page).await? == Access::allow();
                page_auth_cache.insert(pid, ok);
                ok
            }
        };
        if !allowed {
            continue;
        }

        let assignee_u64 = row.assignee_id.map(|id| id as u64);
        let assignee_user = assignee_u64.and_then(|aid| assignees.get(&aid));

        out.push(InlineTaskReportDetailedEntry {
            id: row.id as u64,
            page_id: pid,
            page_title: page.title.clone(),
            page_url: page.url_for(project_id),
            task_key: row.task_key,
            body_text: row.body_text,
            checked: row.checked,
            assignee_id: assignee_u64,
            assignee: assignee_user.map(User::to_summary),
            assignee_name: assignee_user.map(|u| u.name.clone()),
            due_date: row.due_date,
            position: row.position,
        });
    }

    Ok(out)
}

pub async fn resolve_for_document(
    user: &User,
    current_page: &Page,
    doc: &Value,
) -> laravel::Result<MacroRenderContext> {
    let mut ctx = MacroRenderContext::default();
    let mut nodes = Vec::new();
    collect_macro_nodes(doc, &mut nodes);

    for node in nodes {
        let Some(node_type) = node.get("type").and_then(Value::as_str) else {
            continue;
        };
        let attrs = node.get("attrs");
        match node_type {
            "excerptInclude" => {
                let Some(target_page_id) = attrs.and_then(|a| a.get("page_id")).and_then(Value::as_u64) else {
                    continue;
                };
                let excerpt_name = attrs.and_then(|a| a.get("excerpt_name")).and_then(Value::as_str);
                let key = MacroRenderContext::excerpt_key(target_page_id, excerpt_name);
                if !ctx.excerpts.contains_key(&key) {
                    let resolved = resolve_excerpt_for_viewer(user, target_page_id, excerpt_name).await?;
                    ctx.excerpts.insert(key, resolved);
                }
            }
            "contentByLabel" => {
                let key = MacroRenderContext::content_by_label_key(node);
                if !ctx.content_by_label.contains_key(&key) {
                    let labels = extract_str_array(attrs, "labels");
                    let scope = attrs
                        .and_then(|a| a.get("scope"))
                        .and_then(Value::as_str)
                        .unwrap_or("space");
                    let parent_page_id = attrs.and_then(|a| a.get("parent_page_id")).and_then(Value::as_u64);
                    let limit = attrs.and_then(|a| a.get("limit")).and_then(Value::as_u64).unwrap_or(20) as usize;
                    let show_excerpt = attrs
                        .and_then(|a| a.get("show_excerpt"))
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let cql = attrs.and_then(|a| a.get("cql")).and_then(Value::as_str);
                    let items = query_content_by_label_with_cql(
                        user,
                        current_page.organization_id,
                        &labels,
                        scope,
                        parent_page_id,
                        Some(current_page),
                        limit,
                        show_excerpt,
                        cql,
                    )
                    .await?
                    .into_iter()
                    .map(|e| ContentByLabelEntry {
                        id: e.id,
                        title: e.title,
                        icon_emoji: e.icon_emoji,
                        url: e.url,
                        excerpt_text: e.excerpt_text,
                        updated_at: e.updated_at,
                    })
                    .collect();
                    ctx.content_by_label.insert(key, items);
                }
            }
            "pagePropertiesReport" => {
                let key = MacroRenderContext::page_properties_report_key(node);
                if !ctx.page_properties_reports.contains_key(&key) {
                    let labels = extract_str_array(attrs, "labels");
                    let parent_page_id = attrs.and_then(|a| a.get("parent_page_id")).and_then(Value::as_u64);
                    let limit = attrs.and_then(|a| a.get("limit")).and_then(Value::as_u64).unwrap_or(20) as usize;
                    let rows =
                        query_properties_report(user, current_page.organization_id, &labels, parent_page_id, limit)
                            .await?
                            .into_iter()
                            .map(|r| PagePropertiesReportEntry {
                                id: r.id,
                                title: r.title,
                                url: r.url,
                                properties: r.properties,
                                updated_at: r.updated_at,
                            })
                            .collect();
                    ctx.page_properties_reports.insert(key, rows);
                }
            }
            "inlineTasksReport" => {
                let key = MacroRenderContext::inline_tasks_report_key(node);
                if !ctx.inline_tasks_reports.contains_key(&key) {
                    let scope = attrs
                        .and_then(|a| a.get("scope"))
                        .and_then(Value::as_str)
                        .unwrap_or("space");
                    let status = attrs
                        .and_then(|a| a.get("status"))
                        .and_then(Value::as_str)
                        .unwrap_or("pending");
                    let assignee_id = attrs.and_then(|a| a.get("assignee_id")).and_then(Value::as_u64);
                    let limit = attrs.and_then(|a| a.get("limit")).and_then(Value::as_u64).unwrap_or(50) as usize;
                    let tasks = query_inline_tasks(
                        user,
                        current_page.organization_id,
                        scope,
                        status,
                        assignee_id,
                        Some(current_page),
                        limit,
                    )
                    .await?
                    .into_iter()
                    .map(|t| InlineTaskReportEntry {
                        id: t.id,
                        page_id: t.page_id,
                        page_title: t.page_title,
                        page_url: t.page_url,
                        task_key: t.task_key,
                        body_text: t.body_text,
                        checked: t.checked,
                        assignee_id: t.assignee_id,
                        assignee_name: t.assignee_name,
                        due_date: t.due_date,
                    })
                    .collect();
                    ctx.inline_tasks_reports.insert(key, tasks);
                }
            }
            _ => {}
        }
    }

    Ok(ctx)
}

fn collect_macro_nodes<'a>(node: &'a Value, out: &mut Vec<&'a Value>) {
    if matches!(
        node.get("type").and_then(Value::as_str),
        Some("excerptInclude" | "contentByLabel" | "pagePropertiesReport" | "inlineTasksReport")
    ) {
        out.push(node);
    }
    if let Some(children) = node.get("content").and_then(Value::as_array) {
        for child in children {
            collect_macro_nodes(child, out);
        }
    }
}

fn extract_str_array(attrs: Option<&Value>, key: &str) -> Vec<String> {
    attrs
        .and_then(|a| a.get(key))
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default()
}

fn normalize_labels(labels: &[String]) -> HashSet<String> {
    labels
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}
