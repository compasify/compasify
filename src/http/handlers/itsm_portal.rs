use compasify_core::services::organization_lifecycle;
use compasify_docs::models::{Page, PagePublicLink};
use compasify_docs::services::docs_publishing;
use laravel::http::{Created, Response};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::actions::issues::create::{CreateIssueParams, create_issue};
use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{
    CmdbAsset, CustomerAccount, Issue, IssueCmdbAsset, IssueSlaTimer, IssueType, Project, ProjectPolicy, ServicePortal,
    ServiceQueue, ServiceRequestType, SlaPolicy, User, compute_business_minutes,
};
use crate::services::tiptap;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreServicePortalInput {
    #[validate(required, max_length(80))]
    pub slug: String,
    #[validate(required, max_length(160))]
    pub name: String,
    #[validate(max_length(2000))]
    pub description: Option<String>,
    pub kb_space_id: Option<u64>,
    #[serde(default)]
    pub branding_config: Value,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreRequestTypeInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(1000))]
    pub description: Option<String>,
    pub issue_type_id: u64,
    pub default_priority_id: Option<u64>,
    #[validate(max_length(32))]
    pub itsm_kind: Option<String>, // incident | problem | change | service_request
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreSlaPolicyInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(32))]
    pub metric_kind: Option<String>, // first_response | resolution | triage
    #[serde(default = "default_target")]
    pub target_minutes: i32,
    #[serde(default = "default_true")]
    pub business_hours_only: bool,
    #[serde(default = "default_start_hr")]
    pub work_start_hour: i32,
    #[serde(default = "default_end_hr")]
    pub work_end_hour: i32,
    #[serde(default = "default_work_days")]
    pub working_days: Vec<i64>,
    #[serde(default)]
    pub pause_status_ids: Vec<u64>,
    #[serde(default)]
    pub stop_status_ids: Vec<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreCmdbAssetInput {
    #[validate(max_length(32))]
    pub asset_type: Option<String>, // server | application | device | service | contract
    #[validate(required, max_length(160))]
    pub name: String,
    #[validate(max_length(80))]
    pub identifier: Option<String>,
    #[serde(default)]
    pub attributes: Value,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LinkCmdbAssetInput {
    pub asset_id: u64,
    #[validate(max_length(24))]
    pub relation_kind: Option<String>, // affected | caused_by | changed_by
}

#[laravel::input]
#[validate(anyone)]
pub struct PortalDeflectInput {
    #[validate(required, max_length(500))]
    pub query: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct SubmitPortalTicketInput {
    pub request_type_id: Option<u64>,
    #[validate(required, max_length(255))]
    pub summary: String,
    #[validate(max_length(4000))]
    pub description: Option<String>,
    #[validate(required, max_length(255))]
    pub requester_email: String,
    #[validate(max_length(120))]
    pub requester_name: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct EvaluateSlaInput {
    /// Optional explicit evaluation timestamp (seconds) for deterministic testing of business-hour pause/breach.
    pub as_of_epoch_secs: Option<i64>,
}

fn default_target() -> i32 {
    240
}
fn default_true() -> bool {
    true
}
fn default_start_hr() -> i32 {
    9
}
fn default_end_hr() -> i32 {
    17
}
fn default_work_days() -> Vec<i64> {
    vec![1, 2, 3, 4, 5]
}

pub async fn store_portal(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<StoreServicePortalInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let slug = input.slug.trim().to_lowercase().replace(' ', "-");
    let portal = create!(ServicePortal {
        organization_id: project.organization_id,
        project_id: project.id,
        slug: &slug,
        name: input.name.trim(),
        description: input.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        branding_config: if input.branding_config.is_object() {
            input.branding_config
        } else {
            json!({})
        },
        kb_space_id: input.kb_space_id,
        allow_public_signup: true,
        is_active: true,
    })
    .await?;

    // Seed default Service Queue
    let _ = create!(ServiceQueue {
        project_id: project.id,
        name: "All Open Tickets",
        cql_filter: "statusCategory != Done",
        position: 1,
    })
    .await;

    Ok(Created(json!({ "portal": portal })))
}

pub async fn store_request_type(
    Authenticated(user): Authenticated<User>,
    project: Project,
    portal: ServicePortal,
    Valid(input): Valid<StoreRequestTypeInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    laravel::abort_unless(portal.project_id == project.id, 404)?;
    let kind = match input.itsm_kind.as_deref() {
        Some("incident") => "incident",
        Some("problem") => "problem",
        Some("change") => "change",
        _ => "service_request",
    };
    let rt = create!(ServiceRequestType {
        portal_id: portal.id,
        name: input.name.trim(),
        description: input.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        issue_type_id: input.issue_type_id,
        default_priority_id: input.default_priority_id,
        itsm_kind: kind,
        portal_fields: json!([]),
        position: 0,
    })
    .await?;
    Ok(Created(json!({ "request_type": rt })))
}

pub async fn store_sla_policy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<StoreSlaPolicyInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let metric = match input.metric_kind.as_deref() {
        Some("resolution") => "resolution",
        Some("triage") => "triage",
        _ => "first_response",
    };
    let policy = create!(SlaPolicy {
        organization_id: project.organization_id,
        project_id: project.id,
        name: input.name.trim(),
        metric_kind: metric,
        target_minutes: input.target_minutes.max(1),
        business_hours_only: input.business_hours_only,
        work_start_hour: input.work_start_hour.clamp(0, 23),
        work_end_hour: input.work_end_hour.clamp(1, 24),
        working_days: json!(input.working_days),
        pause_status_ids: json!(input.pause_status_ids),
        stop_status_ids: json!(input.stop_status_ids),
        is_active: true,
    })
    .await?;
    Ok(Created(json!({ "sla_policy": policy })))
}

/// Evaluates all SLA timers for an Issue using Calendar-Aware Business Hours + Start / Pause / Stop rules.
pub async fn evaluate_issue_sla(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    Valid(input): Valid<EvaluateSlaInput>,
) -> laravel::Result<Json<Value>> {
    let project = Project::find_or_fail(issue.project_id).await?;
    user.authorize(ProjectPolicy::browse, &project).await?;

    let as_of = input
        .as_of_epoch_secs
        .and_then(|s| Timestamp::from_second(s).ok())
        .unwrap_or_else(|| laravel::now().into());

    let policies = SlaPolicy::query()
        .filter(SlaPolicy::project_id.eq(project.id) & SlaPolicy::is_active.eq(true))
        .get()
        .await?;

    let mut evaluated = Vec::new();
    for pol in policies {
        let pause_ids: Vec<u64> = pol
            .pause_status_ids
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_u64()).collect())
            .unwrap_or_default();
        let stop_ids: Vec<u64> = pol
            .stop_status_ids
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_u64()).collect())
            .unwrap_or_default();
        let work_days: Vec<i64> = pol
            .working_days
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_i64()).collect())
            .unwrap_or_else(default_work_days);

        let mut timer = match IssueSlaTimer::first_where(
            IssueSlaTimer::issue_id.eq(issue.id) & IssueSlaTimer::sla_policy_id.eq(pol.id),
        )
        .await?
        {
            Some(t) => t,
            None => {
                create!(IssueSlaTimer {
                    issue_id: issue.id,
                    sla_policy_id: pol.id,
                    state: "running",
                    started_at: issue.created_at,
                    elapsed_business_minutes: 0,
                    target_minutes: pol.target_minutes,
                    breached: false,
                })
                .await?
            }
        };

        if stop_ids.contains(&issue.status_id) {
            let delta = if timer.state == "paused" || timer.state == "met" || timer.state == "breached" {
                0
            } else {
                compute_business_minutes(
                    timer.started_at,
                    as_of,
                    pol.business_hours_only,
                    pol.work_start_hour,
                    pol.work_end_hour,
                    &work_days,
                )
            };
            let elapsed = timer.elapsed_business_minutes.saturating_add(delta);
            let breached = elapsed > pol.target_minutes;
            update!(timer {
                state: if breached { "breached" } else { "met" },
                completed_at: Some(as_of),
                paused_at: None,
                elapsed_business_minutes: elapsed,
                breached,
            })
            .await?;
        } else if pause_ids.contains(&issue.status_id) {
            // Pause clock! Freeze accumulated business minutes up to now and stop advancing while paused.
            let delta = if timer.state == "running" {
                compute_business_minutes(
                    timer.started_at,
                    as_of,
                    pol.business_hours_only,
                    pol.work_start_hour,
                    pol.work_end_hour,
                    &work_days,
                )
            } else {
                0
            };
            let elapsed = timer.elapsed_business_minutes.saturating_add(delta);
            update!(timer {
                state: "paused",
                paused_at: Some(as_of),
                started_at: as_of,
                elapsed_business_minutes: elapsed,
            })
            .await?;
        } else {
            // Running or resuming from pause: if previously paused, anchor new interval at `as_of` so paused time is NEVER counted.
            let (delta, next_anchor) = if timer.state == "paused" {
                (0, as_of)
            } else {
                (
                    compute_business_minutes(
                        timer.started_at,
                        as_of,
                        pol.business_hours_only,
                        pol.work_start_hour,
                        pol.work_end_hour,
                        &work_days,
                    ),
                    as_of,
                )
            };
            let elapsed = timer.elapsed_business_minutes.saturating_add(delta);
            let breached = elapsed > pol.target_minutes;
            update!(timer {
                state: if breached { "breached" } else { "running" },
                paused_at: None,
                started_at: next_anchor,
                elapsed_business_minutes: elapsed,
                breached,
            })
            .await?;
        }

        evaluated.push(timer);
    }

    Ok(Json(json!({ "sla_timers": evaluated })))
}

pub async fn list_cmdb_assets(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let assets = CmdbAsset::query()
        .filter(CmdbAsset::organization_id.eq(org.id))
        .order_by(CmdbAsset::name.asc())
        .get()
        .await?;
    Ok(Json(json!({ "assets": assets })))
}

pub async fn store_cmdb_asset(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreCmdbAssetInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let atype = match input.asset_type.as_deref() {
        Some("server") => "server",
        Some("application") => "application",
        Some("device") => "device",
        Some("contract") => "contract",
        _ => "service",
    };
    let asset = create!(CmdbAsset {
        organization_id: org.id,
        asset_type: atype,
        name: input.name.trim(),
        identifier: input.identifier.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        status: "active",
        owner_id: Some(user.id),
        attributes: if input.attributes.is_object() {
            input.attributes
        } else {
            json!({})
        },
    })
    .await?;
    Ok(Created(json!({ "asset": asset })))
}

pub async fn link_cmdb_asset(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    Valid(input): Valid<LinkCmdbAssetInput>,
) -> laravel::Result<Created<Value>> {
    let project = Project::find_or_fail(issue.project_id).await?;
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    let asset = CmdbAsset::find_or_fail(input.asset_id).await?;
    laravel::abort_unless(asset.organization_id == project.organization_id, 404)?;

    let rel = match input.relation_kind.as_deref() {
        Some("caused_by") => "caused_by",
        Some("changed_by") => "changed_by",
        _ => "affected",
    };
    let link = create!(IssueCmdbAsset {
        issue_id: issue.id,
        asset_id: asset.id,
        relation_kind: rel,
        created_at: laravel::now(),
    })
    .await?;
    Ok(Created(json!({ "link": link, "asset": asset })))
}

/// Public Branded Help Center Portal view (unauthenticated / unlimited free Portal Requesters).
pub async fn show_public_portal(Params(slug): Params<String>, request: Request) -> laravel::Result<Response> {
    let portal = ServicePortal::first_where(ServicePortal::slug.eq(&slug) & ServicePortal::is_active.eq(true))
        .await?
        .or_abort(404)?;
    organization_lifecycle::abort_unless_active(portal.organization_id).await?;

    let request_types = ServiceRequestType::query()
        .filter(ServiceRequestType::portal_id.eq(portal.id))
        .order_by(ServiceRequestType::position.asc())
        .get()
        .await?;

    let payload = json!({
        "portal": {
            "id": portal.id,
            "slug": portal.slug,
            "name": portal.name,
            "description": portal.description,
            "branding_config": portal.branding_config,
        },
        "request_types": request_types,
    });

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(payload).into_response());
    }

    Ok(inertia::render(
        "Public/ServicePortal",
        props! {
            "portal" => payload["portal"].clone(),
            "request_types" => payload["request_types"].clone(),
        },
    )
    .into_response())
}

/// Live KB Deflection on Public Help Center Portal: matches public M8 Native Docs articles as requester types!
pub async fn deflect_public_portal(Params(slug): Params<String>, request: Request) -> laravel::Result<Json<Value>> {
    let portal = ServicePortal::first_where(ServicePortal::slug.eq(&slug) & ServicePortal::is_active.eq(true))
        .await?
        .or_abort(404)?;
    organization_lifecycle::abort_unless_active(portal.organization_id).await?;
    let input = request.validate::<PortalDeflectInput>().await?;
    let terms: Vec<String> = input
        .query
        .to_lowercase()
        .split_whitespace()
        .filter(|w| w.len() >= 3)
        .map(str::to_owned)
        .collect();

    // STRICT SECURITY ISOLATION: Only deflect against pages explicitly published via an active,
    // unrevoked, non-password-protected PagePublicLink (and within `portal.kb_space_id` if configured).
    // Internal workspace/project docs (`PageAccess::Public`) are NEVER exposed to unauthenticated callers!
    let now_sec = laravel::now().timestamp().as_second();
    let public_links = PagePublicLink::query()
        .filter(
            PagePublicLink::organization_id.eq(portal.organization_id)
                & PagePublicLink::revoked_at.is_null()
                & PagePublicLink::password_hash.is_null(),
        )
        .get()
        .await?;
    let published_page_ids: Vec<u64> = public_links
        .into_iter()
        .filter(|l| l.expires_at.is_none_or(|exp| exp.as_second() > now_sec))
        .map(|l| l.page_id)
        .collect();

    let pages = if published_page_ids.is_empty() {
        Vec::new()
    } else {
        Page::query()
            .filter(
                Page::organization_id.eq(portal.organization_id)
                    & Page::id.is_in(published_page_ids)
                    & Page::deleted_at.is_null(),
            )
            .get()
            .await?
            .into_iter()
            .filter(|p| portal.kb_space_id.is_none_or(|sid| p.space_id == Some(sid)))
            .collect()
    };
    let pages = docs_publishing::public_pages(pages).await?;

    let mut suggestions: Vec<(usize, Value)> = pages
        .into_iter()
        .filter_map(|p| {
            let hay = format!(
                "{} {}",
                p.title.to_lowercase(),
                p.content_stripped.as_deref().unwrap_or("").to_lowercase()
            );
            let hits = terms.iter().filter(|t| hay.contains(t.as_str())).count();
            if hits == 0 {
                return None;
            }
            Some((
                hits,
                json!({
                    "id": p.id,
                    "title": p.title,
                    "slug": p.slug,
                    "snippet": p.content_stripped.as_deref().unwrap_or("").chars().take(180).collect::<String>(),
                    "score": hits,
                }),
            ))
        })
        .collect();
    suggestions.sort_by_key(|a| std::cmp::Reverse(a.0));
    let articles: Vec<Value> = suggestions.into_iter().take(5).map(|(_, v)| v).collect();

    Ok(Json(json!({ "articles": articles })))
}

/// Public Helpdesk Portal Ticket Submission (free Portal Requester + B2B domain matching + auto-started SLA timers).
pub async fn submit_public_ticket(Params(slug): Params<String>, request: Request) -> laravel::Result<Created<Value>> {
    let portal = ServicePortal::first_where(ServicePortal::slug.eq(&slug) & ServicePortal::is_active.eq(true))
        .await?
        .or_abort(404)?;
    organization_lifecycle::abort_unless_active(portal.organization_id).await?;
    let input = request.validate::<SubmitPortalTicketInput>().await?;
    let project = Project::find_or_fail(portal.project_id).await?;

    let reporter = match project.lead_id {
        Some(uid) => User::find(uid).await?,
        None => None,
    };
    let reporter = match reporter {
        Some(u) => u,
        None => User::query().order_by(User::id.asc()).first().await?.or_abort(404)?,
    };

    let (issue_type_id, priority_id, itsm_kind) = if let Some(rt_id) = input.request_type_id
        && let Some(rt) = ServiceRequestType::first_where(
            ServiceRequestType::id.eq(rt_id) & ServiceRequestType::portal_id.eq(portal.id),
        )
        .await?
    {
        (rt.issue_type_id, rt.default_priority_id, rt.itsm_kind)
    } else {
        let default_it = IssueType::query()
            .filter(IssueType::organization_id.eq(project.organization_id) & IssueType::is_subtask.eq(false))
            .order_by(IssueType::id.asc())
            .first()
            .await?
            .or_abort(404)?;
        (default_it.id, None, "service_request".to_owned())
    };

    let mut issue = create_issue(CreateIssueParams {
        project: project.clone(),
        reporter,
        issue_type_id,
        status_id: None,
        priority_id,
        summary: input.summary.trim().to_owned(),
        description_json: input.description.as_deref().map(tiptap::plain_text_to_doc),
        assignee_id: None,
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

    let req_email = input.requester_email.trim().to_lowercase();
    update!(issue {
        client_visible: true,
        portal_requester_email: Some(req_email.as_str()),
        itsm_kind: Some(itsm_kind.as_str()),
    })
    .await?;

    // Match B2B Customer Group automatically by email domain!
    let domain = req_email.split_once('@').map(|(_, d)| d.to_owned());
    let matched_account = match domain.as_deref() {
        Some(d) => {
            CustomerAccount::first_where(
                CustomerAccount::organization_id.eq(project.organization_id) & CustomerAccount::domain.eq(d),
            )
            .await?
        }
        None => None,
    };

    // Auto-start all active SLA policies for this project!
    let policies = SlaPolicy::query()
        .filter(SlaPolicy::project_id.eq(project.id) & SlaPolicy::is_active.eq(true))
        .get()
        .await?;
    let mut timers = Vec::new();
    for pol in policies {
        let timer = create!(IssueSlaTimer {
            issue_id: issue.id,
            sla_policy_id: pol.id,
            state: "running",
            started_at: laravel::now(),
            elapsed_business_minutes: 0,
            target_minutes: pol.target_minutes,
            breached: false,
        })
        .await?;
        timers.push(timer);
    }

    Ok(Created(json!({
        "ticket": {
            "id": issue.id,
            "key": issue.key,
            "summary": issue.summary,
            "itsm_kind": issue.itsm_kind,
            "portal_requester_email": issue.portal_requester_email,
            "client_visible": issue.client_visible,
        },
        "customer_group_matched": matched_account.is_some(),
        "sla_timers": timers,
    })))
}
