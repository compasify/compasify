use std::collections::HashMap;

use laravel::http::Created;
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::Sometimes;
use serde_json::{Value, json};

use crate::actions::issues::create::{CreateIssueParams, create_issue};
use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{
    CustomerAccount, CustomerRequest, CustomerTier, DiscoveryIdea, DiscoveryIdeaStatus, Issue, IssueType, Project,
    ProjectPolicy, ScoringModel, Status, StatusCategory, User,
};
use crate::services::tiptap;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreCustomerAccountInput {
    #[validate(required, max_length(160))]
    pub name: String,
    #[validate(max_length(160))]
    pub domain: Option<String>,
    #[serde(default)]
    pub tier: CustomerTier,
    #[serde(default)]
    pub arr_cents: i64,
    #[validate(max_length(8))]
    pub currency_code: Option<String>,
    pub owner_id: Option<u64>,
    #[serde(default)]
    pub metadata: Value,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreIdeaInput {
    #[validate(required, max_length(255))]
    pub title: String,
    pub description: Option<String>,
    #[serde(default)]
    pub status: DiscoveryIdeaStatus,
    #[serde(default)]
    pub scoring_model: ScoringModel,
    #[serde(default = "one_f64")]
    pub reach: f64,
    #[serde(default = "one_f64")]
    pub impact: f64,
    #[serde(default = "one_f64")]
    pub confidence: f64,
    #[serde(default = "one_f64")]
    pub effort: f64,
    #[serde(default)]
    pub custom_scores: Value,
}

fn one_f64() -> f64 {
    1.0
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateIdeaInput {
    #[validate(required, max_length(255))]
    pub title: Sometimes<String>,
    pub description: Sometimes<Option<String>>,
    pub status: Sometimes<DiscoveryIdeaStatus>,
    pub scoring_model: Sometimes<ScoringModel>,
    pub reach: Sometimes<f64>,
    pub impact: Sometimes<f64>,
    pub confidence: Sometimes<f64>,
    pub effort: Sometimes<f64>,
    pub linked_issue_ids: Sometimes<Value>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PromoteIdeaInput {
    pub issue_type_id: Option<u64>,
    pub assignee_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreCustomerRequestInput {
    pub customer_account_id: Option<u64>,
    pub discovery_idea_id: Option<u64>,
    pub issue_id: Option<u64>,
    #[validate(max_length(160))]
    pub requester_name: Option<String>,
    #[validate(max_length(255))]
    pub requester_email: Option<String>,
    #[validate(max_length(32))]
    pub source: Option<String>,
    #[validate(required, max_length(1000))]
    pub summary: String,
    #[serde(default = "one_i32")]
    pub impact_weight: i32,
}

fn one_i32() -> i32 {
    1
}

pub async fn list_accounts(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let accounts = CustomerAccount::query()
        .filter(CustomerAccount::organization_id.eq(org.id))
        .order_by(CustomerAccount::arr_cents.desc())
        .get()
        .await?;
    Ok(Json(json!({ "accounts": accounts })))
}

pub async fn store_account(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreCustomerAccountInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let currency = input
        .currency_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("USD");
    let account = create!(CustomerAccount {
        organization_id: org.id,
        name: input.name.trim(),
        domain: input.domain.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        tier: input.tier,
        arr_cents: input.arr_cents.max(0),
        currency_code: currency,
        owner_id: input.owner_id.or(Some(user.id)),
        metadata: if input.metadata.is_object() {
            input.metadata
        } else {
            json!({})
        },
    })
    .await?;
    Ok(Created(json!({ "account": account })))
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let can_edit = user.can(ProjectPolicy::create_issues, &project).await?;

    let ideas = DiscoveryIdea::query()
        .filter(DiscoveryIdea::project_id.eq(project.id))
        .order_by(DiscoveryIdea::computed_score.desc())
        .get()
        .await?;
    let requests = CustomerRequest::query()
        .filter(CustomerRequest::project_id.eq(project.id))
        .order_by(CustomerRequest::created_at.desc())
        .get()
        .await?;
    let accounts = CustomerAccount::query()
        .filter(CustomerAccount::organization_id.eq(project.organization_id))
        .order_by(CustomerAccount::arr_cents.desc())
        .get()
        .await?;
    let account_map: HashMap<u64, &CustomerAccount> = accounts.iter().map(|a| (a.id, a)).collect();

    // Load promoted/linked issues for bi-directional delivery progress rollup
    let done_status_ids: std::collections::HashSet<u64> = Status::query()
        .filter(Status::organization_id.eq(project.organization_id) & Status::category.eq(StatusCategory::Done))
        .pluck(Status::id)
        .await?
        .into_iter()
        .collect();
    let project_issues = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::deleted_at.is_null())
        .get()
        .await?;
    let issue_map: HashMap<u64, &Issue> = project_issues.iter().map(|i| (i.id, i)).collect();

    let idea_dtos: Vec<Value> = ideas
        .iter()
        .map(|idea| {
            let linked_reqs: Vec<&CustomerRequest> = requests
                .iter()
                .filter(|r| {
                    r.discovery_idea_id == Some(idea.id)
                        || (idea.promoted_issue_id.is_some() && r.issue_id == idea.promoted_issue_id)
                })
                .collect();
            let impact_count = linked_reqs.len();
            let mut seen_accounts = std::collections::HashSet::new();
            let total_linked_arr_cents: i64 = linked_reqs
                .iter()
                .filter_map(|r| r.customer_account_id)
                .filter(|aid| seen_accounts.insert(*aid))
                .filter_map(|aid| account_map.get(&aid))
                .map(|a| a.arr_cents)
                .sum();

            let mut delivery_ids: Vec<u64> = idea
                .linked_issue_ids
                .as_array()
                .map(|arr| arr.iter().filter_map(Value::as_u64).collect())
                .unwrap_or_default();
            if let Some(pid) = idea.promoted_issue_id
                && !delivery_ids.contains(&pid)
            {
                delivery_ids.push(pid);
            }
            let delivery_total = delivery_ids.len();
            let delivery_done = delivery_ids
                .iter()
                .filter(|id| {
                    issue_map
                        .get(id)
                        .is_some_and(|iss| done_status_ids.contains(&iss.status_id))
                })
                .count();
            let delivery_percent = if delivery_total > 0 {
                ((delivery_done as f64 / delivery_total as f64) * 100.0).round() as i32
            } else {
                0
            };
            let promoted_key = idea
                .promoted_issue_id
                .and_then(|id| issue_map.get(&id).map(|i| i.key.clone()));

            json!({
                "id": idea.id,
                "title": idea.title,
                "description": idea.description,
                "status": idea.status,
                "scoring_model": idea.scoring_model,
                "reach": idea.reach,
                "impact": idea.impact,
                "confidence": idea.confidence,
                "effort": idea.effort,
                "computed_score": idea.computed_score,
                "votes_count": idea.votes_count,
                "promoted_issue_id": idea.promoted_issue_id,
                "promoted_issue_key": promoted_key,
                "impact_count": impact_count,
                "total_linked_arr_cents": total_linked_arr_cents,
                "delivery_total": delivery_total,
                "delivery_done": delivery_done,
                "delivery_percent": delivery_percent,
                "created_at": idea.created_at,
            })
        })
        .collect();

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "ideas": idea_dtos,
            "requests": requests,
            "accounts": accounts,
        }))
        .into_response());
    }

    Ok(inertia::render(
        "Projects/Discovery",
        props! {
            "project" => project,
            "ideas" => idea_dtos,
            "requests" => requests,
            "accounts" => accounts,
            "canEdit" => can_edit,
        },
    )
    .into_response())
}

pub async fn store_idea(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<StoreIdeaInput>,
) -> laravel::Result<Created<Value>> {
    // Lightweight Discovery Contributors have BrowseProjects + AddComments and can submit ideas!
    user.authorize(ProjectPolicy::add_comments, &project).await?;
    let score = DiscoveryIdea::compute_score(
        input.scoring_model,
        input.reach,
        input.impact,
        input.confidence,
        input.effort,
    );
    let idea = create!(DiscoveryIdea {
        organization_id: project.organization_id,
        project_id: project.id,
        title: input.title.trim(),
        description: input.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        status: input.status,
        scoring_model: input.scoring_model,
        reach: input.reach,
        impact: input.impact,
        confidence: input.confidence,
        effort: input.effort.max(0.1),
        computed_score: score,
        custom_scores: if input.custom_scores.is_object() {
            input.custom_scores
        } else {
            json!({})
        },
        linked_issue_ids: json!([]),
        votes_count: 0,
        created_by: Some(user.id),
    })
    .await?;
    Ok(Created(json!({ "idea": idea })))
}

pub async fn update_idea(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut idea: DiscoveryIdea,
    Valid(input): Valid<UpdateIdeaInput>,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    laravel::abort_unless(idea.project_id == project.id, 404)?;

    if let Sometimes::Present(title) = input.title {
        update!(idea { title: title.trim() }).await?;
    }
    if let Sometimes::Present(description) = input.description {
        update!(idea { description }).await?;
    }
    if let Sometimes::Present(status) = input.status {
        update!(idea { status }).await?;
    }
    if let Sometimes::Present(scoring_model) = input.scoring_model {
        update!(idea { scoring_model }).await?;
    }
    if let Sometimes::Present(reach) = input.reach {
        update!(idea { reach }).await?;
    }
    if let Sometimes::Present(impact) = input.impact {
        update!(idea { impact }).await?;
    }
    if let Sometimes::Present(confidence) = input.confidence {
        update!(idea { confidence }).await?;
    }
    if let Sometimes::Present(effort) = input.effort {
        update!(idea {
            effort: effort.max(0.1)
        })
        .await?;
    }
    if let Sometimes::Present(linked_issue_ids) = input.linked_issue_ids {
        update!(idea { linked_issue_ids }).await?;
    }
    let next_score = DiscoveryIdea::compute_score(
        idea.scoring_model,
        idea.reach,
        idea.impact,
        idea.confidence,
        idea.effort,
    );
    update!(idea {
        computed_score: next_score,
    })
    .await?;

    Ok(Json(json!({ "idea": idea })))
}

pub async fn vote_idea(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut idea: DiscoveryIdea,
) -> laravel::Result<Json<Value>> {
    // Lightweight Discovery Contributors can upvote ideas
    user.authorize(ProjectPolicy::browse, &project).await?;
    laravel::abort_unless(idea.project_id == project.id, 404)?;
    update!(idea {
        votes_count: idea.votes_count + 1,
    })
    .await?;
    Ok(Json(json!({ "idea": idea })))
}

/// 1-click Promote: converts a `DiscoveryIdea` into a live Epic (or chosen IssueType)
/// and links it back bi-directionally.
pub async fn promote_idea(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut idea: DiscoveryIdea,
    Valid(input): Valid<PromoteIdeaInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::create_issues, &project).await?;
    laravel::abort_unless(idea.project_id == project.id, 404)?;

    let issue_types = IssueType::query()
        .filter(IssueType::organization_id.eq(project.organization_id))
        .order_by(IssueType::hierarchy_level.desc())
        .get()
        .await?;
    let issue_type_id = input
        .issue_type_id
        .or_else(|| issue_types.iter().find(|t| t.slug == "epic").map(|t| t.id))
        .or_else(|| issue_types.iter().find(|t| !t.is_subtask).map(|t| t.id))
        .or_abort(404)?;

    let description_json = idea.description.as_deref().map(tiptap::plain_text_to_doc);
    let created = create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: user,
        issue_type_id,
        status_id: None,
        priority_id: None,
        summary: idea.title.clone(),
        description_json,
        assignee_id: input.assignee_id,
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: None,
        original_estimate_minutes: None,
        start_date: None,
        due_date: None,
        labels: vec!["discovery".to_owned()],
        component_ids: Vec::new(),
        fix_version_ids: Vec::new(),
        affects_version_ids: Vec::new(),
        automation_depth: 0,
    })
    .await?;

    let mut linked: Vec<u64> = idea
        .linked_issue_ids
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default();
    if !linked.contains(&created.id) {
        linked.push(created.id);
    }

    update!(idea {
        promoted_issue_id: Some(created.id),
        linked_issue_ids: json!(linked),
        status: DiscoveryIdeaStatus::InDelivery,
    })
    .await?;

    Ok(Created(json!({
        "idea": idea,
        "issue": created,
    })))
}

pub async fn store_request(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<StoreCustomerRequestInput>,
) -> laravel::Result<Created<Value>> {
    // Discovery Contributors can add customer requests without full issue-edit rights
    user.authorize(ProjectPolicy::add_comments, &project).await?;
    let src = input
        .source
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("manual");
    let req = create!(CustomerRequest {
        organization_id: project.organization_id,
        project_id: project.id,
        customer_account_id: input.customer_account_id,
        discovery_idea_id: input.discovery_idea_id,
        issue_id: input.issue_id,
        requester_name: input.requester_name.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        requester_email: input
            .requester_email
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        source: src,
        summary: input.summary.trim(),
        impact_weight: input.impact_weight.max(1),
        created_by: Some(user.id),
        created_at: laravel::now(),
    })
    .await?;
    Ok(Created(json!({ "request": req })))
}

pub async fn close_loop_log(
    Authenticated(user): Authenticated<User>,
    project: Project,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let reqs = CustomerRequest::query()
        .filter(CustomerRequest::project_id.eq(project.id))
        .order_by(CustomerRequest::created_at.desc())
        .get()
        .await?;
    let notified: Vec<&CustomerRequest> = reqs.iter().filter(|r| r.notified_at.is_some()).collect();
    let pending: Vec<&CustomerRequest> = reqs.iter().filter(|r| r.notified_at.is_none()).collect();
    Ok(Json(json!({
        "notified_count": notified.len(),
        "pending_count": pending.len(),
        "notified": notified,
        "pending": pending,
    })))
}
