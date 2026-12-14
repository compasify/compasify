use std::collections::{HashMap, HashSet};
#[cfg(feature = "agent-runtime")]
use std::sync::LazyLock;

#[cfg(feature = "agent-runtime")]
use laravel::http::client::{Client, reqwest};
use laravel::prelude::*;
use serde::Serialize;
use serde_json::json;

#[cfg(feature = "agent-runtime")]
use crate::config::project_assistant::local_model;
use crate::models::{
    Issue, IssueLink, IssueLinkType, Project, ProjectPolicy, Sprint, SprintState, StatusCategory, User,
};
use crate::services::permissions::IssueSecurityService;

#[cfg(feature = "agent-runtime")]
static OLLAMA: LazyLock<Client> = LazyLock::new(|| {
    Client::new().timeout(30.seconds()).configure_transport(|transport| {
        transport
            .no_proxy()
            .retry(reqwest::retry::never())
            .redirect(reqwest::redirect::Policy::none())
    })
});

#[laravel::input]
#[validate(authenticated)]
pub struct DraftInput {
    #[validate(required, max_length(4000))]
    pub description: String,
    #[serde(default)]
    pub use_ai: bool,
}

#[derive(Serialize)]
struct IssueDraft {
    summary: String,
    description: String,
    generated_by_ai: bool,
}

pub async fn draft(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(form): Valid<DraftInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    user.authorize(ProjectPolicy::create_issues, &project).await?;
    super::require_active_project(&project)?;
    let text = form.description.trim();
    let Some(first_line) = text.lines().next() else {
        laravel::validation::invalid!(description => "Enter a description for the issue.");
    };

    let draft = if form.use_ai {
        generate_draft(&user, &project, text).await?
    } else {
        IssueDraft {
            summary: first_line.chars().take(255).collect(),
            description: text.to_owned(),
            generated_by_ai: false,
        }
    };
    Ok(private_json(draft))
}

pub(super) async fn ai_enabled(user: &User, project: &Project) -> laravel::Result<bool> {
    #[cfg(feature = "agent-runtime")]
    {
        if user.is_agent() || local_model().is_none() {
            return Ok(false);
        }
        Ok(
            crate::services::agent_runtime_settings::current_admission(project.id, user.id)
                .await?
                .is_some(),
        )
    }
    #[cfg(not(feature = "agent-runtime"))]
    {
        let _ = (user, project);
        Ok(false)
    }
}

#[cfg(not(feature = "agent-runtime"))]
async fn generate_draft(_: &User, _: &Project, _: &str) -> laravel::Result<IssueDraft> {
    Err(laravel::abort(403))
}

#[cfg(feature = "agent-runtime")]
async fn generate_draft(user: &User, project: &Project, text: &str) -> laravel::Result<IssueDraft> {
    use crate::services::agent_runtime_settings::current_admission;
    use compasify_agent_runtime::issue_draft;

    laravel::abort_unless(!user.is_agent(), 403)?;
    let fence = current_admission(project.id, user.id).await?.or_abort(403)?;
    let model = local_model().or_abort(503)?;
    let response = OLLAMA
        .post("http://127.0.0.1:11434/api/generate")
        .json(issue_draft::request_body(&model, text))
        .await
        .map_err(|_| laravel::abort(503))?;
    laravel::abort_unless(response.successful(), 503)?;
    let draft = issue_draft::decode(response.bytes()).or_abort(503)?;

    // Do not hold database locks during provider I/O or return a stale preview.
    let current = Project::find(project.id).await?.or_abort(404)?;
    super::require_active_project(&current)?;
    user.authorize(ProjectPolicy::browse, &current).await?;
    user.authorize(ProjectPolicy::create_issues, &current).await?;
    laravel::abort_unless(current_admission(current.id, user.id).await? == Some(fence), 403)?;
    Ok(IssueDraft {
        summary: draft.summary,
        description: draft.description,
        generated_by_ai: true,
    })
}

#[derive(Serialize)]
pub(super) struct SprintOption {
    id: u64,
    name: String,
    state: SprintState,
}

pub(super) async fn sprint_options(project: &Project) -> laravel::Result<Vec<SprintOption>> {
    Ok(Sprint::query()
        .filter(Sprint::project_id.eq(project.id))
        .order_by(Sprint::position.desc())
        .order_by(Sprint::id.desc())
        .get()
        .await?
        .into_iter()
        .map(|sprint| SprintOption {
            id: sprint.id,
            name: sprint.name,
            state: sprint.state,
        })
        .collect())
}

#[derive(Serialize)]
struct SprintRisk {
    id: u64,
    key: String,
    summary: String,
    reasons: Vec<&'static str>,
    blockers: Vec<(u64, String)>,
}

pub async fn sprint_summary(
    Authenticated(user): Authenticated<User>,
    project: Project,
    sprint: Sprint,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    laravel::abort_unless(sprint.project_id == project.id, 404)?;
    let issues = Issue::query()
        .filter(
            Issue::project_id.eq(project.id)
                & Issue::sprint_id.eq(sprint.id)
                & Issue::archived_at.is_null()
                & Issue::deleted_at.is_null(),
        )
        .order_by(Issue::issue_number.asc())
        .with(Issue::status)
        .get()
        .await?;
    let issues = IssueSecurityService::filter_visible_issues(&user, project.organization_id, issues).await?;
    let open: Vec<_> = issues
        .iter()
        .filter(|issue| issue.status.category != StatusCategory::Done)
        .collect();
    let risks = if sprint.state == SprintState::Closed {
        Vec::new()
    } else {
        sprint_risks(&user, &project, &sprint, &open).await?
    };
    Ok(private_json(json!({
        "sprint_id": sprint.id,
        "total": issues.len(),
        "done": issues.len() - open.len(),
        "remaining": open.len(),
        "risks": risks,
    })))
}

async fn sprint_risks(
    user: &User,
    project: &Project,
    sprint: &Sprint,
    open: &[&Issue],
) -> laravel::Result<Vec<SprintRisk>> {
    if open.is_empty() {
        return Ok(Vec::new());
    }
    let target_ids: Vec<_> = open.iter().map(|issue| issue.id).collect();
    let links = IssueLink::query()
        .filter(IssueLink::target_issue_id.is_in(target_ids) & IssueLink::link_type.eq(IssueLinkType::Blocks))
        .get()
        .await?;
    let source_ids: HashSet<_> = links.iter().map(|link| link.source_issue_id).collect();
    let sources = Issue::query()
        .filter(
            Issue::id.is_in(source_ids)
                & Issue::project_id.eq(project.id)
                & Issue::archived_at.is_null()
                & Issue::deleted_at.is_null(),
        )
        .with(Issue::status)
        .get()
        .await?;
    let visible = IssueSecurityService::filter_visible_issues(user, project.organization_id, sources).await?;
    let active_keys: HashMap<_, _> = visible
        .into_iter()
        .filter(|issue| issue.status.category != StatusCategory::Done)
        .map(|issue| (issue.id, issue.key))
        .collect();
    let mut blockers: HashMap<u64, Vec<(u64, String)>> = HashMap::new();
    for link in links {
        if let Some(key) = active_keys.get(&link.source_issue_id) {
            blockers
                .entry(link.target_issue_id)
                .or_default()
                .push((link.source_issue_id, key.clone()));
        }
    }

    let today = laravel::now().date();
    let sprint_end = sprint
        .end_date
        .and_then(|time| time.in_tz("UTC").ok())
        .map(|time| time.date());
    let mut risks = Vec::new();
    for issue in open {
        let mut reasons = Vec::new();
        let mut issue_blockers = blockers.remove(&issue.id).unwrap_or_default();
        issue_blockers.sort();
        issue_blockers.dedup();
        if !issue_blockers.is_empty() {
            reasons.push("blocked");
        }
        if issue.is_flagged {
            reasons.push("flagged");
        }
        if issue.assignee_id.is_none() {
            reasons.push("unassigned");
        }
        if issue.due_date.is_some_and(|date| date < today) {
            reasons.push("overdue");
        }
        if issue.due_date.zip(sprint_end).is_some_and(|(due, end)| due > end) {
            reasons.push("after_sprint");
        }
        if !reasons.is_empty() {
            risks.push(SprintRisk {
                id: issue.id,
                key: issue.key.clone(),
                summary: issue.summary.clone(),
                reasons,
                blockers: issue_blockers,
            });
        }
    }
    Ok(risks)
}

fn private_json(value: impl Serialize) -> Response {
    Json(value)
        .into_response()
        .with_header("cache-control", "private, no-store")
}
