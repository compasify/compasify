//! PMO approvals on the shared approval module: issues, their attachments, change requests,
//! project phase gates and budgets.

use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;
use compasify_approvals::{
    ApprovalAdapter, ApprovalEvent, Change, FlowScope, Notice, Revision, SubjectInfo, SubjectRef, Target, Verdict,
};
use compasify_core::services::permission_holders::project_permission_holders;
use futures_util::StreamExt;
use laravel::auth::Access;
use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::models::{
    ApprovalRequest, Attachment, AttachmentVersion, Issue, IssuePolicy, Project, ProjectBudget, ProjectLifecycleStage,
    ProjectPermission, ProjectPolicy, Status, User,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::file_storage;
use crate::services::workflow_engine::{TransitionError, TransitionInput, WorkflowEngine};
use crate::support::approval_access::{self, ENTITY_TYPES, PHASE_GATE};
use crate::support::approval_notifications;

const AUTO_TRANSITION_FAILED: &str = "auto_transition_failed";
/// Set on a request's record when its outcome may move the gate it names.
const CONTROLS_GATE: &str = "controls_gate";

pub fn register() {
    compasify_approvals::register(&ENTITY_TYPES, Arc::new(PmoApprovalAdapter));
}

/// PMO items follow the approval flow of their project.
pub fn flow_scope(project_id: u64) -> FlowScope {
    FlowScope {
        scope_type: "project",
        scope_id: project_id,
    }
}

/// The item behind a PMO approval. Its organization and project come from the item itself.
pub enum Item {
    Issue(Box<Issue>),
    Attachment(Box<Attachment>, Box<Issue>),
    Gate(Box<ProjectLifecycleStage>, Box<Project>),
    Budget(Box<ProjectBudget>, Box<Project>),
}

impl Item {
    pub async fn find(subject: &SubjectRef) -> laravel::Result<Option<Self>> {
        let id = subject.entity_id;
        Ok(match subject.entity_type.as_str() {
            "issue" | "change_request" => live_issue(id).await?.map(|issue| Self::Issue(Box::new(issue))),
            "attachment" => match Attachment::find(id).await?.filter(|found| !found.is_deleted()) {
                Some(attachment) => live_issue(attachment.issue_id)
                    .await?
                    .map(|issue| Self::Attachment(Box::new(attachment), Box::new(issue))),
                None => None,
            },
            "phase_gate" => match ProjectLifecycleStage::find(id).await? {
                Some(stage) => Project::find(stage.project_id)
                    .await?
                    .map(|project| Self::Gate(Box::new(stage), Box::new(project))),
                None => None,
            },
            "budget" => match ProjectBudget::find(id).await? {
                Some(budget) => Project::find(budget.project_id)
                    .await?
                    .map(|project| Self::Budget(Box::new(budget), Box::new(project))),
                None => None,
            },
            _ => None,
        })
    }

    pub fn organization_id(&self) -> u64 {
        match self {
            Self::Issue(issue) | Self::Attachment(_, issue) => issue.organization_id,
            Self::Gate(_, project) | Self::Budget(_, project) => project.organization_id,
        }
    }

    pub fn project_id(&self) -> u64 {
        match self {
            Self::Issue(issue) | Self::Attachment(_, issue) => issue.project_id,
            Self::Gate(_, project) | Self::Budget(_, project) => project.id,
        }
    }

    fn info(&self) -> SubjectInfo {
        let (title, url) = match self {
            Self::Issue(issue) => (issue.summary.clone(), format!("/browse/{}", issue.key)),
            Self::Attachment(attachment, issue) => (attachment.filename.clone(), format!("/browse/{}", issue.key)),
            Self::Gate(stage, project) => (stage.name.clone(), governance_url(project.id)),
            Self::Budget(budget, project) => (budget.name.clone(), governance_url(project.id)),
        };
        SubjectInfo {
            organization_id: self.organization_id(),
            project_id: Some(self.project_id()),
            title,
            url,
        }
    }

    pub async fn can_view(&self, user: &User) -> laravel::Result<bool> {
        let access = match self {
            Self::Issue(issue) | Self::Attachment(_, issue) => IssuePolicy::view(user, issue).await?,
            Self::Gate(_, project) | Self::Budget(_, project) => ProjectPolicy::browse(user, project).await?,
        };
        Ok(access == Access::allow())
    }

    pub async fn can_submit(&self, user: &User) -> laravel::Result<bool> {
        let access = match self {
            Self::Issue(issue) | Self::Attachment(_, issue) => IssuePolicy::update(user, issue).await?,
            Self::Gate(_, project) | Self::Budget(_, project) => ProjectPolicy::edit_issues(user, project).await?,
        };
        Ok(access == Access::allow())
    }

    async fn is_admin(&self, user: &User) -> laravel::Result<bool> {
        let access = match self {
            Self::Issue(issue) | Self::Attachment(_, issue) => {
                let Some(project) = Project::find(issue.project_id).await? else {
                    return Ok(false);
                };
                ProjectPolicy::administer(user, &project).await?
            }
            Self::Gate(_, project) | Self::Budget(_, project) => ProjectPolicy::administer(user, project).await?,
        };
        Ok(access == Access::allow())
    }

    /// The compact record of what reviewers were asked about, with its version and fingerprint.
    async fn revision(&self) -> laravel::Result<Revision> {
        Ok(match self {
            Self::Issue(issue) => {
                let meta = json!({
                    "summary": issue.summary,
                    "description_version": issue.description_version,
                });
                Revision {
                    revision: Some(issue.description_version.to_string()),
                    hash: Some(fingerprint(&json!([issue.summary, issue.description_json]))),
                    meta,
                }
            }
            Self::Attachment(attachment, _) => {
                let file = latest_file(attachment).await?;
                Revision {
                    revision: Some(file.version.to_string()),
                    hash: file_hash(&file.disk, &file.path).await?,
                    meta: json!({ "filename": file.name, "version_number": file.version }),
                }
            }
            Self::Gate(stage, _) => snapshot(json!({
                "name": stage.name,
                "stage_order": stage.stage_order,
                "start_date": stage.start_date,
                "end_date": stage.end_date,
            })),
            Self::Budget(budget, _) => snapshot(json!({
                "name": budget.name,
                "currency_code": budget.currency_code,
                "budget_type": budget.budget_type,
                "fiscal_year": budget.fiscal_year,
                "planned_labor_cents": budget.planned_labor_cents,
                "planned_non_labor_cents": budget.planned_non_labor_cents,
            })),
        })
    }
}

struct StoredFile {
    version: i32,
    disk: String,
    path: String,
    name: String,
}

/// The attachment's newest version, or the attachment itself when it was never replaced.
async fn latest_file(attachment: &Attachment) -> laravel::Result<StoredFile> {
    let latest = AttachmentVersion::query()
        .filter(AttachmentVersion::attachment_id.eq(attachment.id))
        .order_by(AttachmentVersion::version_number.desc())
        .first()
        .await?;
    Ok(match latest {
        Some(found) => StoredFile {
            version: found.version_number,
            disk: found.storage_disk,
            path: found.storage_path,
            name: found.filename,
        },
        None => StoredFile {
            version: 1,
            disk: attachment.storage_disk.clone(),
            path: attachment.storage_path.clone(),
            name: attachment.filename.clone(),
        },
    })
}

/// Whether the item is no longer what reviewers were sent. A request stored without that record
/// can't say, and a file is compared by its version number instead of being read again.
pub async fn changed_since_sent(request: &ApprovalRequest) -> laravel::Result<bool> {
    let subject = SubjectRef::new(request.entity_type.clone(), request.entity_id);
    let Some(item) = Item::find(&subject).await? else {
        return Ok(false);
    };
    Ok(match &item {
        Item::Attachment(attachment, _) => match &request.subject_revision {
            Some(sent) => *sent != latest_file(attachment).await?.version.to_string(),
            None => false,
        },
        _ => request.subject_hash.is_some() && item.revision().await?.hash != request.subject_hash,
    })
}

fn snapshot(meta: Value) -> Revision {
    Revision {
        revision: None,
        hash: Some(fingerprint(&meta)),
        meta,
    }
}

fn fingerprint(value: &Value) -> String {
    hex::encode(Sha256::digest(value.to_string().as_bytes()))
}

/// The SHA-256 of a stored file, or `None` when the file is no longer on its disk.
async fn file_hash(disk_name: &str, path: &str) -> laravel::Result<Option<String>> {
    let disk = file_storage::disk_for_stored(disk_name).await?;
    if !disk.exists(path).await? {
        tracing::warn!(
            disk = disk_name,
            "Submitted attachment has no stored file to fingerprint"
        );
        return Ok(None);
    }
    let mut file = disk.read_stream(path).await?;
    let mut hasher = Sha256::new();
    while let Some(chunk) = file.stream.next().await {
        hasher.update(&chunk?);
    }
    Ok(Some(hex::encode(hasher.finalize())))
}

async fn live_issue(id: u64) -> laravel::Result<Option<Issue>> {
    Ok(Issue::find(id).await?.filter(|issue| !issue.is_deleted()))
}

pub(crate) fn governance_url(project_id: u64) -> String {
    format!("/projects/{project_id}/governance")
}

/// Where a request is shown and answered, whatever it is about.
pub(crate) fn review_url(project_id: u64, request_id: u64) -> String {
    format!("{}#approval-{request_id}", governance_url(project_id))
}

/// Whether the status change that should follow an approval was refused.
pub async fn auto_transition_failed(request_id: u64) -> laravel::Result<bool> {
    ApprovalEvent::query()
        .filter(ApprovalEvent::approval_request_id.eq(request_id) & ApprovalEvent::kind.eq(AUTO_TRANSITION_FAILED))
        .exists()
        .await
}

/// Move the issue through its workflow, as the person who asked for the change. A refusal is
/// recorded on the request and leaves the approval standing.
async fn transition_issue(request: &ApprovalRequest, status_id: u64) -> laravel::Result<()> {
    let refusal = match attempt_transition(request, status_id).await {
        Ok(()) => return Ok(()),
        Err(TransitionError::Internal(error)) if error.status().is_server_error() => return Err(error),
        Err(refusal) => refusal.to_string(),
    };
    compasify_approvals::engine::record(
        request.id,
        None,
        request.requester_id,
        AUTO_TRANSITION_FAILED,
        json!({ "status_id": status_id, "reason": refusal }),
    )
    .await
}

async fn attempt_transition(request: &ApprovalRequest, status_id: u64) -> Result<(), TransitionError> {
    let issue = live_issue(request.entity_id)
        .await?
        .filter(|issue| issue.organization_id == request.organization_id)
        .ok_or(TransitionError::NotFound)?;
    if issue.status_id == status_id {
        return Ok(());
    }
    Status::find(status_id)
        .await?
        .filter(|status| status.organization_id == request.organization_id)
        .ok_or(TransitionError::NotFound)?;
    let requester = match request.requester_id {
        Some(id) => User::find(id).await?.filter(|user| user.suspended_at.is_none()),
        None => None,
    };
    let Some(requester) = requester else {
        return Err(TransitionError::Forbidden(
            "The requester can no longer change this issue.".to_owned(),
        ));
    };
    let input = TransitionInput {
        to_status_id: Some(status_id),
        ..Default::default()
    };
    WorkflowEngine::execute_follow_up_transition(issue, &requester, input).await?;
    Ok(())
}

fn controls_gate(request: &ApprovalRequest) -> bool {
    request.subject_meta[CONTROLS_GATE] == json!(true)
}

/// The gate a request's outcome may move. `None` when the request never pointed at a gate of its
/// own project, or was stored before requests said that they control one: those could name any
/// stage, whatever they were about.
async fn linked_gate(request: &ApprovalRequest) -> laravel::Result<Option<ProjectLifecycleStage>> {
    if !controls_gate(request) {
        return Ok(None);
    }
    Ok(ProjectLifecycleStage::find(request.entity_id).await?.filter(|stage| {
        stage.is_gate
            && stage.organization_id == request.organization_id
            && Some(stage.project_id) == request.project_id
    }))
}

/// Whether the gate was sent again after this request. The latest one that was not withdrawn
/// speaks for the gate.
async fn sent_again(request: &ApprovalRequest) -> laravel::Result<bool> {
    let newer = ApprovalRequest::query()
        .filter(
            ApprovalRequest::organization_id.eq(request.organization_id)
                & ApprovalRequest::entity_type.eq(request.entity_type.as_str())
                & ApprovalRequest::entity_id.eq(request.entity_id)
                & ApprovalRequest::id.gt(request.id)
                & ApprovalRequest::status.ne("cancelled"),
        )
        .get()
        .await?;
    Ok(newer.iter().any(controls_gate))
}

/// `approved` opens the gate, `rejected` closes it, and a request for changes leaves it as it is.
async fn decide_gate(request: &ApprovalRequest, verdict: Verdict) -> laravel::Result<()> {
    let gate_status = match verdict {
        Verdict::Approved => "go",
        Verdict::Rejected => "no_go",
        Verdict::ChangesRequested => return Ok(()),
    };
    let Some(mut stage) = linked_gate(request).await? else {
        return Ok(());
    };
    if sent_again(request).await? {
        return Ok(());
    }
    let previous = stage.gate_status.clone();
    update!(stage {
        gate_status: gate_status,
        approval_request_id: Some(request.id),
    })
    .await?;

    let finished_by = ApprovalEvent::query()
        .filter(ApprovalEvent::approval_request_id.eq(request.id) & ApprovalEvent::kind.eq("finished"))
        .order_by(ApprovalEvent::id.desc())
        .first()
        .await?
        .and_then(|event| event.actor_id);
    AuditLogger::record(
        request.organization_id,
        finished_by,
        "projects",
        "project.gate_decided",
        Some("project_lifecycle_stage"),
        Some(stage.id),
        format!("Phase gate '{}' is now '{gate_status}' after approval", stage.name),
        json!({
            "approval_id": request.id,
            "gate_status": { "from": previous, "to": gate_status },
        }),
        None,
    )
    .await?;
    Ok(())
}

pub struct PmoApprovalAdapter;

#[async_trait]
impl ApprovalAdapter for PmoApprovalAdapter {
    fn exclusive(&self) -> bool {
        false
    }

    async fn lock(&self, subject: &SubjectRef) -> laravel::Result<()> {
        let id = subject.entity_id as i64;
        let query = match subject.entity_type.as_str() {
            "issue" | "change_request" => db::query!("SELECT id FROM issues WHERE id = {id} FOR UPDATE"),
            "attachment" => db::query!("SELECT id FROM attachments WHERE id = {id} FOR UPDATE"),
            "phase_gate" => db::query!("SELECT id FROM project_lifecycle_stages WHERE id = {id} FOR UPDATE"),
            "budget" => db::query!("SELECT id FROM project_budgets WHERE id = {id} FOR UPDATE"),
            _ => return Ok(()),
        };
        query.scalar::<i64>().await?;
        Ok(())
    }

    async fn describe(&self, subject: &SubjectRef) -> laravel::Result<Option<SubjectInfo>> {
        Ok(Item::find(subject).await?.map(|item| item.info()))
    }

    async fn capture(&self, subject: &SubjectRef, _actor: &User) -> laravel::Result<Revision> {
        let item = Item::find(subject).await?.or_abort(404)?;
        if let Item::Gate(stage, _) = &item
            && !stage.is_gate
        {
            invalid!(entity_id => "Only a phase gate can be sent for approval.");
        }
        let mut revision = item.revision().await?;
        if matches!(item, Item::Gate(..)) {
            // Added after hashing, so that the fingerprint covers the gate alone.
            revision.meta[CONTROLS_GATE] = Value::Bool(true);
        }
        Ok(revision)
    }

    async fn can_view(&self, user: &User, subject: &SubjectRef) -> laravel::Result<bool> {
        match Item::find(subject).await? {
            Some(item) => item.can_view(user).await,
            None => Ok(false),
        }
    }

    async fn can_submit(&self, user: &User, subject: &SubjectRef) -> laravel::Result<bool> {
        match Item::find(subject).await? {
            Some(item) => item.can_submit(user).await,
            None => Ok(false),
        }
    }

    async fn is_admin(&self, user: &User, subject: &SubjectRef) -> laravel::Result<bool> {
        match Item::find(subject).await? {
            Some(item) => item.is_admin(user).await,
            None => Ok(false),
        }
    }

    async fn admin_ids(&self, subject: &SubjectRef) -> laravel::Result<Vec<u64>> {
        let Some(item) = Item::find(subject).await? else {
            return Ok(Vec::new());
        };
        match Project::find(item.project_id()).await? {
            Some(project) => project_permission_holders(&project, ProjectPermission::AdministerProjects).await,
            None => Ok(Vec::new()),
        }
    }

    async fn flow_scope(&self, subject: &SubjectRef) -> laravel::Result<Option<FlowScope>> {
        Ok(Item::find(subject).await?.map(|item| flow_scope(item.project_id())))
    }

    /// A decision on a phase gate sets the gate, which by hand needs the same permission.
    async fn reviewer_refusal(&self, user: &User, target: Target<'_>) -> laravel::Result<Option<&'static str>> {
        let administers = match target {
            Target::Item(subject, _) if subject.entity_type == PHASE_GATE => self.is_admin(user, subject).await?,
            Target::Request(request) if request.entity_type == PHASE_GATE => {
                approval_access::administers_request(user, request).await?
            }
            Target::Item(..) | Target::Request(_) => return Ok(None),
        };
        Ok((!administers).then_some("Only project administrators can review a phase gate."))
    }

    async fn reviewable_requests(&self, user: &User, requests: &[&ApprovalRequest]) -> laravel::Result<HashSet<u64>> {
        let (gates, others): (Vec<&ApprovalRequest>, Vec<&ApprovalRequest>) =
            requests.iter().partition(|request| request.entity_type == PHASE_GATE);
        let mut reviewable = approval_access::administered(user, &gates).await?;
        reviewable.extend(others.iter().map(|request| request.id));
        Ok(reviewable)
    }

    async fn can_view_request(&self, user: &User, request: &ApprovalRequest) -> laravel::Result<bool> {
        approval_access::can_view_request(user, request).await
    }

    async fn viewable_requests(&self, user: &User, requests: &[&ApprovalRequest]) -> laravel::Result<HashSet<u64>> {
        approval_access::viewable_requests(user, requests).await
    }

    /// Project approvals are answered on the governance page, whatever they are about.
    fn review_url(&self, request: &ApprovalRequest, item: &SubjectInfo) -> String {
        match item.project_id {
            Some(project_id) => review_url(project_id, request.id),
            None => item.url.clone(),
        }
    }

    async fn administers_request(&self, user: &User, request: &ApprovalRequest) -> laravel::Result<bool> {
        approval_access::administers_request(user, request).await
    }

    async fn apply(&self, request: &ApprovalRequest, change: &Change) -> laravel::Result<()> {
        match (request.entity_type.as_str(), change) {
            ("phase_gate", Change::Submitted) => {
                if let Some(mut stage) = linked_gate(request).await? {
                    update!(stage {
                        approval_request_id: Some(request.id),
                    })
                    .await?;
                }
                Ok(())
            }
            ("phase_gate", Change::Finished(verdict)) => decide_gate(request, *verdict).await,
            ("issue", Change::Finished(Verdict::Approved)) => match request.auto_transition_status_id {
                Some(status_id) => transition_issue(request, status_id).await,
                None => Ok(()),
            },
            _ => Ok(()),
        }
    }

    async fn notify(&self, request: &ApprovalRequest, notice: &Notice) -> laravel::Result<()> {
        approval_notifications::send(request, notice).await
    }
}
