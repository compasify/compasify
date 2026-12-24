use std::collections::BTreeSet;

use jql::{Expr, FieldRef, Literal, Value as JqlValue, WasTarget, parse_jql};
use laravel::auth::Access;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};

use crate::models::{Page, PagePolicy, SavedFilter, SavedFilterPolicy, StatusCategory, User};
use crate::services::jql_executor::{JqlExecError, JqlExecutor, NavigatorIssueDto};
use crate::services::permissions::PermissionService;
use crate::services::tiptap;

pub const ALLOWED_JQL_COLUMNS: &[&str] = &[
    "key",
    "summary",
    "status",
    "priority",
    "assignee",
    "story_points",
    "due_date",
    "labels",
    "sprint",
    "issue_type",
];

fn is_allowed_jql_column(key: &str) -> bool {
    if ALLOWED_JQL_COLUMNS.contains(&key) {
        return true;
    }
    key.strip_prefix("cf_")
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
}

pub const DEFAULT_JQL_COLUMNS: &[&str] = &["key", "summary", "status", "priority", "assignee"];
pub const MAX_JQL_QUERY_LEN: usize = 1_000;
pub const MAX_JQL_LIMIT: u64 = 50;
pub const DEFAULT_JQL_LIMIT: u64 = 25;
pub const PREVIEW_EXCERPT_CHARS: usize = 220;

#[derive(Debug, Clone, Serialize)]
pub struct JqlIssuesResult {
    pub issues: Vec<Value>,
    pub total: u64,
    pub jql: String,
    pub saved_filter_id: Option<u64>,
    pub columns: Vec<String>,
    pub project_ids: Vec<u64>,
}

#[derive(Debug, Clone)]
pub enum JqlQueryError {
    Invalid(String),
}

pub fn normalize_columns(raw: Option<&str>) -> Vec<String> {
    let Some(raw) = raw else {
        return DEFAULT_JQL_COLUMNS.iter().map(|s| (*s).to_owned()).collect();
    };
    let mut out = Vec::new();
    for part in raw.split(',') {
        let key = part.trim().to_ascii_lowercase();
        if is_allowed_jql_column(&key) && !out.contains(&key) {
            out.push(key);
        }
    }
    if out.is_empty() {
        DEFAULT_JQL_COLUMNS.iter().map(|s| (*s).to_owned()).collect()
    } else {
        out
    }
}

pub fn normalize_columns_from_value(raw: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(arr) = raw.as_array() {
        for item in arr {
            if let Some(s) = item.as_str() {
                let key = s.trim().to_ascii_lowercase();
                if is_allowed_jql_column(&key) && !out.contains(&key) {
                    out.push(key);
                }
            }
        }
    }
    if out.is_empty() {
        DEFAULT_JQL_COLUMNS.iter().map(|s| (*s).to_owned()).collect()
    } else {
        out
    }
}

pub fn clamp_limit(limit: Option<u64>) -> u64 {
    limit.unwrap_or(DEFAULT_JQL_LIMIT).clamp(1, MAX_JQL_LIMIT)
}

pub fn status_category_color(category: StatusCategory) -> &'static str {
    match category {
        StatusCategory::ToDo => "#64748B",
        StatusCategory::InProgress => "#0C66E4",
        StatusCategory::Done => "#1F845A",
    }
}

pub fn project_issue_dto(dto: &NavigatorIssueDto) -> Value {
    let assignee = dto.assignee.as_ref().map(|u| {
        json!({
            "id": u.id,
            "name": u.name,
            "avatar_url": u.avatar_url,
        })
    });

    json!({
        "id": dto.id,
        "key": dto.key,
        "summary": dto.summary,
        "url": format!("/browse/{}", dto.key),
        "project_id": dto.project_id,
        "status": {
            "id": dto.status.id,
            "name": dto.status.name,
            "slug": dto.status.slug,
            "color": status_category_color(dto.status.category),
            "category": dto.status.category,
        },
        "priority": {
            "id": dto.priority.id,
            "name": dto.priority.name,
            "slug": dto.priority.slug,
            "color": dto.priority.color,
            "icon": dto.priority.icon,
        },
        "assignee": assignee,
        "story_points": dto.story_points,
        "due_date": dto.due_date,
        "issue_type": {
            "name": dto.issue_type.name,
            "slug": dto.issue_type.slug,
            "color": dto.issue_type.color,
        },
        "labels": dto.labels.iter().map(|l| json!({
            "id": l.id,
            "name": l.name,
            "color": l.color,
        })).collect::<Vec<_>>(),
        "sprint": dto.sprint.as_ref().map(|s| json!({
            "id": s.id,
            "name": s.name,
            "state": s.state,
        })),
        "custom_fields": dto.custom_fields,
    })
}

pub fn build_excerpt(content_stripped: Option<&str>, content_json: &Value, max_chars: usize) -> String {
    let raw = match content_stripped.map(str::trim).filter(|s| !s.is_empty()) {
        Some(text) => text.to_owned(),
        None => tiptap::extract_text(content_json),
    };
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() || max_chars == 0 {
        return String::new();
    }
    let char_count = collapsed.chars().count();
    if char_count <= max_chars {
        return collapsed;
    }
    let prefix: String = collapsed.chars().take(max_chars).collect();
    format!("{}...", prefix.trim_end())
}

pub fn extract_referenced_project_tokens(jql_str: &str) -> Vec<String> {
    let Ok(parsed) = parse_jql(jql_str) else {
        return Vec::new();
    };
    let mut tokens = Vec::new();
    if let Some(expr) = parsed.filter.as_ref() {
        collect_project_tokens_from_expr(expr, &mut tokens);
    }
    tokens
}

fn collect_project_tokens_from_expr(expr: &Expr, out: &mut Vec<String>) {
    match expr {
        Expr::And(a, b) | Expr::Or(a, b) => {
            collect_project_tokens_from_expr(a, out);
            collect_project_tokens_from_expr(b, out);
        }
        Expr::Not(inner) => collect_project_tokens_from_expr(inner, out),
        Expr::Comparison { field, value, .. } if is_project_field(field) => {
            push_jql_value_token(value, out);
        }
        Expr::InList { field, values, .. } if is_project_field(field) => {
            for value in values {
                push_jql_value_token(value, out);
            }
        }
        Expr::Was { field, target, .. } if is_project_field(field) => match target {
            WasTarget::Value(value) => push_jql_value_token(value, out),
            WasTarget::InList(values) => {
                for value in values {
                    push_jql_value_token(value, out);
                }
            }
        },
        _ => {}
    }
}

fn is_project_field(field: &FieldRef) -> bool {
    matches!(field, FieldRef::Standard(name) if name.eq_ignore_ascii_case("project"))
}

fn push_jql_value_token(value: &JqlValue, out: &mut Vec<String>) {
    if let JqlValue::Literal(Literal::String(s)) = value {
        let trimmed = s.trim();
        if !trimmed.is_empty() && !out.iter().any(|existing| existing.eq_ignore_ascii_case(trimmed)) {
            out.push(trimmed.to_owned());
        }
    }
}

pub async fn execute_jql_issues(
    user: &User,
    organization_id: u64,
    jql: Option<&str>,
    saved_filter_id: Option<u64>,
    columns: Option<&str>,
    limit: Option<u64>,
) -> laravel::Result<Result<JqlIssuesResult, JqlQueryError>> {
    let (effective_jql, filter_columns) = if let Some(filter_id) = saved_filter_id {
        let filter = SavedFilter::find(filter_id).await?.or_abort(404)?;
        user.authorize(SavedFilterPolicy::view, &filter).await?;
        if filter.organization_id != organization_id {
            return Err(laravel::abort(404));
        }
        (filter.jql, Some(filter.columns))
    } else if let Some(raw_jql) = jql {
        let trimmed = raw_jql.trim();
        if trimmed.is_empty() {
            return Ok(Err(JqlQueryError::Invalid(
                "Provide a JQL query or select a saved filter.".to_owned(),
            )));
        }
        if trimmed.chars().count() > MAX_JQL_QUERY_LEN {
            return Ok(Err(JqlQueryError::Invalid(format!(
                "JQL query must be {MAX_JQL_QUERY_LEN} characters or fewer."
            ))));
        }
        (trimmed.to_owned(), None)
    } else {
        return Ok(Err(JqlQueryError::Invalid(
            "Provide a JQL query or select a saved filter.".to_owned(),
        )));
    };

    if effective_jql.trim().is_empty() {
        return Ok(Err(JqlQueryError::Invalid("JQL query cannot be empty.".to_owned())));
    }

    let resolved_columns = match columns.map(str::trim).filter(|s| !s.is_empty()) {
        Some(csv) => normalize_columns(Some(csv)),
        None => match filter_columns.as_ref() {
            Some(val) => normalize_columns_from_value(val),
            None => normalize_columns(None),
        },
    };
    let resolved_limit = clamp_limit(limit);

    let paginator = match JqlExecutor::search_paginated(user, organization_id, &effective_jql, 1, resolved_limit).await
    {
        Ok(p) => p,
        Err(JqlExecError::Jql(err)) => return Ok(Err(JqlQueryError::Invalid(err.to_string()))),
        Err(JqlExecError::Framework(err)) => return Err(err),
    };

    let mut project_id_set = BTreeSet::new();
    let mut projected_issues = Vec::with_capacity(paginator.items().len());
    for dto in paginator.items() {
        project_id_set.insert(dto.project_id);
        projected_issues.push(project_issue_dto(dto));
    }

    let referenced_tokens = extract_referenced_project_tokens(&effective_jql);
    if !referenced_tokens.is_empty() {
        let browsable = PermissionService::browsable_projects(user, organization_id).await?;
        for project in browsable {
            if referenced_tokens
                .iter()
                .any(|tok| tok.eq_ignore_ascii_case(&project.key) || tok.eq_ignore_ascii_case(&project.name))
            {
                project_id_set.insert(project.id);
            }
        }
    }

    Ok(Ok(JqlIssuesResult {
        issues: projected_issues,
        total: paginator.total(),
        jql: effective_jql,
        saved_filter_id,
        columns: resolved_columns,
        project_ids: project_id_set.into_iter().collect(),
    }))
}

pub async fn list_visible_saved_filters(user: &User, organization_id: u64) -> laravel::Result<Vec<Value>> {
    let filters = SavedFilter::query()
        .filter(SavedFilter::organization_id.eq(organization_id))
        .order_by(SavedFilter::name.asc())
        .get()
        .await?;

    let mut visible = Vec::new();
    for filter in filters {
        if SavedFilterPolicy::view(user, &filter).await? == Access::allow() {
            visible.push(json!({
                "id": filter.id,
                "name": filter.name,
                "jql": filter.jql,
                "columns": normalize_columns_from_value(&filter.columns),
            }));
        }
    }
    Ok(visible)
}

pub async fn build_page_preview(user: &User, page: &Page) -> laravel::Result<Value> {
    if page.is_deleted() || page.moved_to_page_id.is_some() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, page).await?;

    let is_guest = PagePolicy::membership(user, page.organization_id)
        .await?
        .is_some_and(|m| m.role.is_guest());

    let project_id = if is_guest { None } else { page.project_id().await? };
    let url = if is_guest {
        format!("/docs/{}", page.id)
    } else {
        page.url_for(project_id)
    };

    let space_json = page.resolve_space().await?.map(|space| {
        json!({
            "id": space.id,
            "key": space.key,
            "name": space.name,
            "icon_emoji": space.icon_emoji,
        })
    });

    let owner_json = User::find(page.owned_by_id).await?.map(|owner| {
        json!({
            "id": owner.id,
            "name": owner.name,
            "avatar_url": owner.avatar_url(),
        })
    });

    let excerpt = build_excerpt(
        page.content_stripped.as_deref(),
        &page.content_json,
        PREVIEW_EXCERPT_CHARS,
    );

    Ok(json!({
        "id": page.id,
        "title": page.title,
        "icon_emoji": page.icon_emoji,
        "url": url,
        "space": space_json,
        "owner": owner_json,
        "verification_status": page.verification_status,
        "verified_until": page.verified_until,
        "approval_status": page.approval_status,
        "excerpt": excerpt,
        "updated_at": page.updated_at,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_columns_filters_allowlist_and_dedups() {
        assert_eq!(
            normalize_columns(Some(" key, SUMMARY, unknown_col, key, due_date ")),
            vec!["key", "summary", "due_date"]
        );
        assert_eq!(
            normalize_columns(Some("invalid,only")),
            vec!["key", "summary", "status", "priority", "assignee"]
        );
        assert_eq!(
            normalize_columns(None),
            vec!["key", "summary", "status", "priority", "assignee"]
        );
    }

    #[test]
    fn normalize_columns_from_value_handles_saved_filter_columns() {
        let raw = json!(["key", "summary", "issue_type", "priority", "updated", "story_points"]);
        assert_eq!(
            normalize_columns_from_value(&raw),
            vec!["key", "summary", "issue_type", "priority", "story_points"]
        );
        assert_eq!(
            normalize_columns_from_value(&json!([])),
            vec!["key", "summary", "status", "priority", "assignee"]
        );
    }

    #[test]
    fn clamp_limit_enforces_bounds() {
        assert_eq!(clamp_limit(None), 25);
        assert_eq!(clamp_limit(Some(0)), 1);
        assert_eq!(clamp_limit(Some(12)), 12);
        assert_eq!(clamp_limit(Some(200)), 50);
    }

    #[test]
    fn build_excerpt_collapses_whitespace_and_truncates() {
        let doc = json!({
            "type": "doc",
            "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Fallback body" }] }]
        });
        assert_eq!(
            build_excerpt(Some("  Hello   world \n\n docs "), &doc, 220),
            "Hello world docs"
        );
        assert_eq!(build_excerpt(None, &doc, 220), "Fallback body");

        let long_text = "a".repeat(250);
        let truncated = build_excerpt(Some(&long_text), &doc, 220);
        assert_eq!(truncated.chars().count(), 223);
        assert!(truncated.ends_with("..."));
    }

    #[test]
    fn extract_referenced_project_tokens_reads_ast_predicates() {
        let tokens = extract_referenced_project_tokens(
            r#"project = ENG AND (project IN ("OPS", "ENG") OR status = "In Progress")"#,
        );
        assert_eq!(tokens, vec!["ENG", "OPS"]);
    }
}
