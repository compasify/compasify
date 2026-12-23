//! Who can see and manage an existing PMO approval request. Access follows what the request is
//! about: the issue (also for its attachments), or the project for a phase gate or a budget. A
//! request whose issue is gone, or that never belonged to a project, stays visible to the people
//! who sent or review it.

use std::collections::{HashMap, HashSet};

use compasify_approvals::engine;
use compasify_approvals::views::{self, Timelines};
use laravel::auth::Access;
use laravel::db;
use serde_json::{Value, json};

use crate::models::{
    ApprovalDecision, ApprovalRequest, ApprovalStage, Attachment, Issue, OrganizationMember, Project,
    ProjectPermission, ProjectPolicy, User,
};
use crate::services::issue_security::IssueSecurityService;
use crate::services::permissions::{PermissionContext, PermissionService};
use crate::support::approval_adapter;

/// The `entity_type`s of PMO approval requests.
pub const ENTITY_TYPES: [&str; 5] = ["issue", "attachment", "change_request", "phase_gate", "budget"];

/// Only project administrators review these.
pub const PHASE_GATE: &str = "phase_gate";

const SCAN_BATCH: usize = 200;

/// What access to a request is judged on.
enum Scope {
    Issue(Box<Issue>),
    Project(u64),
}

async fn scopes(requests: &[&ApprovalRequest]) -> laravel::Result<HashMap<u64, Scope>> {
    let ids_of = |types: &[&str]| -> Vec<u64> {
        requests
            .iter()
            .filter(|request| types.contains(&request.entity_type.as_str()))
            .map(|request| request.entity_id)
            .collect()
    };

    let attachment_ids = ids_of(&["attachment"]);
    let attachment_issues: HashMap<u64, u64> = if attachment_ids.is_empty() {
        HashMap::new()
    } else {
        Attachment::find_many(attachment_ids)
            .await?
            .into_iter()
            .filter(|attachment| !attachment.is_deleted())
            .map(|attachment| (attachment.id, attachment.issue_id))
            .collect()
    };

    let mut issue_ids = ids_of(&["issue", "change_request"]);
    issue_ids.extend(attachment_issues.values().copied());
    let issues: HashMap<u64, Issue> = if issue_ids.is_empty() {
        HashMap::new()
    } else {
        Issue::find_many(issue_ids)
            .await?
            .into_iter()
            .filter(|issue| !issue.is_deleted())
            .map(|issue| (issue.id, issue))
            .collect()
    };

    let mut scopes = HashMap::new();
    for request in requests {
        let issue_id = match request.entity_type.as_str() {
            "issue" | "change_request" => Some(request.entity_id),
            "attachment" => attachment_issues.get(&request.entity_id).copied(),
            "phase_gate" | "budget" => {
                if let Some(project_id) = request.project_id {
                    scopes.insert(request.id, Scope::Project(project_id));
                }
                continue;
            }
            _ => continue,
        };
        if let Some(issue) = issue_id
            .and_then(|id| issues.get(&id))
            .filter(|issue| issue.organization_id == request.organization_id)
        {
            scopes.insert(request.id, Scope::Issue(Box::new(issue.clone())));
        }
    }
    Ok(scopes)
}

/// Project access answers for one person. Grants to a reporter or assignee make the answer depend
/// on how the person relates to the issue, so that is part of the key.
#[derive(Default)]
struct BrowseCache {
    projects: HashMap<u64, Option<Project>>,
    answers: HashMap<(u64, bool, bool), bool>,
}

impl BrowseCache {
    async fn allows(
        &mut self,
        user: &User,
        organization_id: u64,
        project_id: u64,
        issue: Option<&Issue>,
    ) -> laravel::Result<bool> {
        let is_reporter = issue.is_some_and(|issue| issue.reporter_id == user.id);
        let is_assignee = issue.is_some_and(|issue| issue.assignee_id == Some(user.id));
        let key = (project_id, is_reporter, is_assignee);
        if let Some(answer) = self.answers.get(&key) {
            return Ok(*answer);
        }

        let project = match self.projects.get(&project_id) {
            Some(project) => project.clone(),
            None => {
                let project = Project::find(project_id).await?;
                self.projects.insert(project_id, project.clone());
                project
            }
        };
        let answer = match project.filter(|project| project.organization_id == organization_id) {
            Some(project) => {
                let context = PermissionContext {
                    reporter_id: is_reporter.then_some(user.id),
                    assignee_id: is_assignee.then_some(user.id),
                };
                PermissionService::authorize_project_with_context(
                    user,
                    &project,
                    ProjectPermission::BrowseProjects,
                    context,
                )
                .await?
                    == Access::allow()
            }
            None => false,
        };
        self.answers.insert(key, answer);
        Ok(answer)
    }
}

/// The ids of the requests, all of one organization, whose item this person can view.
async fn viewable(
    user: &User,
    organization_id: u64,
    requests: &[&ApprovalRequest],
    cache: &mut BrowseCache,
) -> laravel::Result<HashSet<u64>> {
    let mut visible = HashSet::new();
    let mut issue_requests = Vec::new();
    let mut issues = Vec::new();

    for (request_id, scope) in scopes(requests).await? {
        match scope {
            Scope::Project(project_id) => {
                if cache.allows(user, organization_id, project_id, None).await? {
                    visible.insert(request_id);
                }
            }
            Scope::Issue(issue) => {
                if cache
                    .allows(user, organization_id, issue.project_id, Some(&issue))
                    .await?
                {
                    issue_requests.push((request_id, issue.id));
                    issues.push(*issue);
                }
            }
        }
    }

    if !issues.is_empty() {
        let unrestricted: HashSet<u64> = IssueSecurityService::filter_visible_issues(user, organization_id, issues)
            .await?
            .into_iter()
            .map(|issue| issue.id)
            .collect();
        visible.extend(
            issue_requests
                .into_iter()
                .filter(|(_, issue_id)| unrestricted.contains(issue_id))
                .map(|(request_id, _)| request_id),
        );
    }
    Ok(visible)
}

/// The ids of the requests, all of one organization, whose item this person can view.
pub async fn viewable_requests(user: &User, requests: &[&ApprovalRequest]) -> laravel::Result<HashSet<u64>> {
    match requests.first() {
        Some(request) => viewable(user, request.organization_id, requests, &mut BrowseCache::default()).await,
        None => Ok(HashSet::new()),
    }
}

pub async fn can_view_request(user: &User, request: &ApprovalRequest) -> laravel::Result<bool> {
    let visible = viewable(user, request.organization_id, &[request], &mut BrowseCache::default()).await?;
    Ok(visible.contains(&request.id))
}

/// Whether the person administers the project a request belongs to. The item's project wins over
/// the recorded one.
pub async fn administers_request(user: &User, request: &ApprovalRequest) -> laravel::Result<bool> {
    Ok(administered(user, &[request]).await?.contains(&request.id))
}

/// The ids of the requests whose project the person administers.
pub async fn administered(user: &User, requests: &[&ApprovalRequest]) -> laravel::Result<HashSet<u64>> {
    let scopes = scopes(requests).await?;
    let mut projects: HashMap<(u64, u64), bool> = HashMap::new();
    let mut administered = HashSet::new();
    for request in requests {
        let project_id = match scopes.get(&request.id) {
            Some(Scope::Issue(issue)) => Some(issue.project_id),
            Some(Scope::Project(project_id)) => Some(*project_id),
            None => request.project_id,
        };
        let Some(project_id) = project_id else {
            continue;
        };
        let key = (request.organization_id, project_id);
        let allowed = match projects.get(&key) {
            Some(allowed) => *allowed,
            None => {
                let project = Project::find(project_id)
                    .await?
                    .filter(|project| project.organization_id == request.organization_id);
                let allowed = match project {
                    Some(project) => ProjectPolicy::administer(user, &project).await? == Access::allow(),
                    None => false,
                };
                projects.insert(key, allowed);
                allowed
            }
        };
        if allowed {
            administered.insert(request.id);
        }
    }
    Ok(administered)
}

pub type Stages = Vec<(ApprovalStage, Vec<ApprovalDecision>)>;

/// The steps and reviewer rows of several requests, in two queries.
async fn stages_of(request_ids: &[u64]) -> laravel::Result<HashMap<u64, Stages>> {
    if request_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let stages = ApprovalStage::query()
        .filter(ApprovalStage::approval_request_id.is_in(request_ids))
        .order_by(ApprovalStage::stage_order.asc())
        .get()
        .await?;
    let stage_ids: Vec<u64> = stages.iter().map(|stage| stage.id).collect();
    let mut decisions: HashMap<u64, Vec<ApprovalDecision>> = HashMap::new();
    if !stage_ids.is_empty() {
        for decision in ApprovalDecision::query()
            .filter(ApprovalDecision::approval_stage_id.is_in(stage_ids))
            .order_by(ApprovalDecision::id.asc())
            .get()
            .await?
        {
            decisions.entry(decision.approval_stage_id).or_default().push(decision);
        }
    }

    let mut by_request: HashMap<u64, Stages> = HashMap::new();
    for stage in stages {
        let rows = decisions.remove(&stage.id).unwrap_or_default();
        by_request
            .entry(stage.approval_request_id)
            .or_default()
            .push((stage, rows));
    }
    Ok(by_request)
}

/// Requests with their steps as the API returns them.
pub async fn list_items(requests: &[ApprovalRequest]) -> laravel::Result<Vec<Value>> {
    let ids: Vec<u64> = requests.iter().map(|request| request.id).collect();
    let mut stages = stages_of(&ids).await?;
    Ok(requests
        .iter()
        .map(|request| {
            let stages = stages.remove(&request.id).unwrap_or_default();
            json!({ "request": request, "stages": stage_values(&stages) })
        })
        .collect())
}

fn stage_values(stages: &Stages) -> Vec<Value> {
    stages
        .iter()
        .map(|(stage, decisions)| json!({ "stage": stage, "decisions": decisions }))
        .collect()
}

/// One request's steps as the API returns them.
pub async fn stages_json(request_id: u64) -> laravel::Result<Vec<Value>> {
    let stages = stages_of(&[request_id]).await?.remove(&request_id).unwrap_or_default();
    Ok(stage_values(&stages))
}

#[derive(db::FromRow)]
struct ReviewedRequest {
    approval_request_id: i64,
}

/// The organization's requests the person is a reviewer of, at any step.
async fn reviewed_by(user_id: u64, organization_id: u64) -> laravel::Result<HashSet<u64>> {
    let (user_id, organization_id) = (user_id as i64, organization_id as i64);
    let rows = db::query!(
        "SELECT DISTINCT s.approval_request_id
         FROM approval_decisions d
         JOIN approval_stages s ON s.id = d.approval_stage_id
         JOIN approval_requests r ON r.id = s.approval_request_id
         WHERE d.reviewer_id = {user_id} AND d.decision <> 'removed' AND r.organization_id = {organization_id}"
    )
    .select_as::<ReviewedRequest>()
    .await?;
    Ok(rows.into_iter().map(|row| row.approval_request_id as u64).collect())
}

/// What the project's review screen lists: every open request, however old, and the newest
/// `recent` of all.
pub async fn project_requests(user: &User, project: &Project, recent: usize) -> laravel::Result<Vec<ApprovalRequest>> {
    let (organization_id, project_id) = (project.organization_id, Some(project.id));
    let mut listed = visible_requests(user, organization_id, project_id, false, recent).await?;
    // Fewer than asked for means that the list is already complete.
    if listed.len() == recent {
        let shown: HashSet<u64> = listed.iter().map(|request| request.id).collect();
        let open = visible_requests(user, organization_id, project_id, true, usize::MAX).await?;
        listed.extend(open.into_iter().filter(|request| !shown.contains(&request.id)));
    }
    Ok(listed)
}

/// The newest requests the person may see: those whose item they can view, and those they sent or
/// review. `limit` counts what is returned, not what is scanned.
pub async fn visible_requests(
    user: &User,
    organization_id: u64,
    project_id: Option<u64>,
    only_open: bool,
    limit: usize,
) -> laravel::Result<Vec<ApprovalRequest>> {
    let is_member = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(organization_id) & OrganizationMember::user_id.eq(user.id))
        .exists()
        .await?;
    if !is_member {
        return Ok(Vec::new());
    }

    let reviewing = reviewed_by(user.id, organization_id).await?;
    let involved = |request: &ApprovalRequest| request.requester_id == Some(user.id) || reviewing.contains(&request.id);
    let mut cache = BrowseCache::default();
    let mut found = Vec::new();
    let mut before = i64::MAX as u64;
    loop {
        let mut query = ApprovalRequest::query().filter(
            ApprovalRequest::organization_id.eq(organization_id)
                & ApprovalRequest::entity_type.is_in(ENTITY_TYPES)
                & ApprovalRequest::id.lt(before),
        );
        if let Some(project_id) = project_id {
            query = query.filter(ApprovalRequest::project_id.eq(project_id));
        }
        if only_open {
            query = query.filter(ApprovalRequest::status.eq("pending"));
        }
        let batch = query
            .order_by(ApprovalRequest::id.desc())
            .limit(SCAN_BATCH as u64)
            .get()
            .await?;
        let Some(oldest) = batch.last() else {
            break;
        };
        before = oldest.id;
        let scanned = batch.len();

        let others: Vec<&ApprovalRequest> = batch.iter().filter(|request| !involved(request)).collect();
        let visible = viewable(user, organization_id, &others, &mut cache).await?;

        for request in batch {
            if !involved(&request) && !visible.contains(&request.id) {
                continue;
            }
            found.push(request);
            if found.len() == limit {
                return Ok(found);
            }
        }
        if scanned < SCAN_BATCH {
            break;
        }
    }
    Ok(found)
}

/// What a review screen shows for listed requests: the steps with their reviewers, the history,
/// whether the item changed since it was sent, and what this person may do, so that no action is
/// offered that would be refused.
pub async fn review_items(user: &User, requests: Vec<ApprovalRequest>) -> laravel::Result<Vec<Value>> {
    let Timelines { mut by_request, people } = views::timelines(&requests).await?;
    let open: Vec<&ApprovalRequest> = requests.iter().filter(|request| request.status == "pending").collect();
    let may_decide = match open.first() {
        Some(request) => engine::account_may_review(user, request.organization_id).await?,
        None => false,
    };
    let admin_of = administered(user, &open).await?;
    // Someone asked to review may since have lost access to the item.
    let can_view = match open.first() {
        Some(request) => viewable(user, request.organization_id, &open, &mut BrowseCache::default()).await?,
        None => HashSet::new(),
    };

    let mut items = Vec::with_capacity(requests.len());
    for request in &requests {
        let mut timeline = by_request.remove(&request.id).unwrap_or_default();
        let pending = request.status == "pending";
        let admin = admin_of.contains(&request.id);
        let manages = pending && (admin || request.requester_id == Some(user.id));
        if manages {
            timeline.allow_changes(admin);
        }
        let mine = timeline.current_reviewer(user.id);
        let assigned = mine.is_some();
        let awaited = mine.is_some_and(|row| row.decision == "pending");
        let can_answer = pending && may_decide && (awaited || admin) && can_view.contains(&request.id);
        let answers_kind = admin || request.entity_type != PHASE_GATE;
        let hand_over_steps = if may_decide && answers_kind && can_view.contains(&request.id) {
            timeline.steps_to_hand_over(user.id)
        } else {
            Vec::new()
        };
        let has_newer_changes = pending && approval_adapter::changed_since_sent(request).await?;

        items.push(json!({
            "requested_by": request.requester_id.and_then(|id| people.get(&id)),
            "steps": timeline.steps,
            "events": timeline.events,
            "can_decide": can_answer && awaited && answers_kind,
            "can_override": can_answer && admin && !assigned,
            "can_cancel": manages,
            "can_change_approvers": manages,
            "hand_over_steps": hand_over_steps,
            "has_newer_changes": has_newer_changes,
            "request": request,
        }));
    }
    Ok(items)
}
