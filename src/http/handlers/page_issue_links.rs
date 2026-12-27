use laravel::http::{Created, Response};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::issues::create::{CreateIssueParams, create_user_issue};
use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{Issue, IssueType, Page, PageLog, PageLogEntityType, PagePolicy, Project, ProjectPolicy, User};
use crate::services::docs;
use crate::services::docs_issue_cql::{self, CqlQueryError};
use crate::services::issue_security::IssueSecurityService;
use crate::services::permissions::PermissionService;

#[laravel::query]
pub struct CqlIssuesQuery {
    pub cql: Option<String>,
    pub saved_filter_id: Option<u64>,
    pub columns: Option<String>,
    pub limit: Option<u64>,
}

#[laravel::query]
pub struct IssueSearchQuery {
    #[default]
    pub q: String,
    pub project_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ConvertToIssueInput {
    pub project_id: u64,
    pub issue_type_id: Option<u64>,
    pub priority_id: Option<u64>,
    #[validate(required, max_length(255))]
    pub summary: String,
    pub description_json: Option<Value>,
    pub assignee_id: Option<u64>,
}

pub async fn search_issues(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<IssueSearchQuery>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let term = query.q.trim().trim_start_matches('#').to_lowercase();

    let mut project_ids: Vec<u64> = PermissionService::browsable_projects(&user, org.id)
        .await?
        .into_iter()
        .map(|p| p.id)
        .collect();
    if let Some(pid) = query.project_id {
        project_ids.retain(|id| *id == pid);
    }
    if project_ids.is_empty() {
        return Ok(Json(json!({ "issues": [] })));
    }

    let mut candidates = Issue::query()
        .filter(Issue::project_id.is_in(&project_ids) & Issue::deleted_at.is_null() & Issue::archived_at.is_null());
    if !term.is_empty() {
        candidates = candidates.filter(Issue::key.contains(&term) | Issue::summary.contains(&term));
    }
    let raw = candidates
        .with((Issue::status, Issue::issue_type))
        .order_by(Issue::updated_at.desc())
        .limit(40)
        .get()
        .await?;

    let issues: Vec<Value> = IssueSecurityService::filter_visible_issues(&user, org.id, raw)
        .await?
        .into_iter()
        .take(10)
        .map(|issue| {
            json!({
                "id": issue.id,
                "key": issue.key,
                "project_id": issue.project_id,
                "summary": issue.summary,
                "status": *issue.status,
                "issue_type": *issue.issue_type,
                "url": format!("/browse/{}", issue.key),
            })
        })
        .collect();
    Ok(Json(json!({ "issues": issues })))
}

/// Lists the issue among those the page mentions.
pub async fn log_page_issue(page: &Page, issue: &Issue, user: &User) -> laravel::Result<()> {
    let already_logged = PageLog::query()
        .filter(PageLog::page_id.eq(page.id) & PageLog::target_issue_id.eq(issue.id))
        .exists()
        .await?;
    if !already_logged {
        create!(PageLog {
            organization_id: page.organization_id,
            page_id: page.id,
            entity_type: PageLogEntityType::Issue,
            entity_identifier: Some(issue.key.as_str()),
            entity_id: Some(issue.id),
            target_issue_id: Some(issue.id),
            created_by_id: Some(user.id),
            created_at: laravel::now(),
        })
        .await?;
    }
    Ok(())
}

pub async fn convert_to_issue(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<ConvertToIssueInput>,
) -> laravel::Result<Response> {
    user.authorize(PagePolicy::update, &page).await?;
    let (form, _request) = input.into_parts();

    let project = Project::find(form.project_id).await?.or_abort(422)?;
    if project.organization_id != page.organization_id {
        invalid!(project_id => "The selected project does not exist.");
    }
    user.authorize(ProjectPolicy::create_issues, &project).await?;

    let summary: String = form.summary.trim().chars().take(255).collect();
    if summary.is_empty() {
        invalid!(summary => "Summary is required.");
    }
    let issue_type_id = match form.issue_type_id {
        Some(id) => id,
        None => {
            IssueType::default_for_project(&project, "task")
                .await?
                .or_abort(422)?
                .id
        }
    };

    let issue = create_user_issue(CreateIssueParams {
        project,
        reporter: user.clone(),
        issue_type_id,
        status_id: None,
        priority_id: form.priority_id,
        summary,
        description_json: form.description_json,
        assignee_id: form.assignee_id,
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: None,
        original_estimate_minutes: None,
        start_date: None,
        due_date: None,
        labels: Vec::new(),
        component_ids: Vec::new(),
        fix_version_ids: Vec::new(),
        affects_version_ids: Vec::new(),
        automation_depth: 0,
    })
    .await?;

    log_page_issue(&page, &issue, &user).await?;

    let key = issue.key.clone();
    let issue_id = issue.id;
    let preview = docs::issue_preview(&user, issue)
        .await?
        .unwrap_or_else(|| json!({ "id": issue_id, "key": key, "restricted": true }));
    Ok(Created(json!({ "issue": preview, "issue_id": issue_id, "issue_key": key })).into_response())
}

pub async fn cql_issues(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<CqlIssuesQuery>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    match docs_issue_cql::execute_cql_issues(
        &user,
        org.id,
        query.cql.as_deref(),
        query.saved_filter_id,
        query.columns.as_deref(),
        query.limit,
    )
    .await?
    {
        Ok(result) => Ok(Json(result).into_response()),
        Err(CqlQueryError::Invalid(message)) => {
            Ok((StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "cql_error": message }))).into_response())
        }
    }
}

pub async fn saved_filters(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let filters = docs_issue_cql::list_visible_saved_filters(&user, org.id).await?;
    Ok(Json(json!({ "filters": filters })))
}

pub async fn page_preview(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Json<Value>> {
    let preview = docs_issue_cql::build_page_preview(&user, &page).await?;
    Ok(Json(preview))
}
