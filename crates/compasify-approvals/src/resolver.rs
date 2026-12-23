//! Works out who approves an item: the people its flow names, and what is left for the sender to
//! choose. A preview and a submission use the same answer.

use std::collections::{BTreeMap, HashSet};

use compasify_core::models::{Team, TeamMember, TeamRole, User};
use compasify_core::services::permission_holders::group_member_ids;
use laravel::db;
use laravel::errors::Status;
use laravel::http::Response;
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::engine::{
    self, Approver, MAX_REVIEWERS, PickedBy, StageSpec, Submission, Target, authorize_submission, ineligibility,
    require_adapter, reviewer_accounts, target_refusal,
};
use crate::flows::{self, Flow, FlowStep, RuleMode, Source};
use crate::models::ApprovalRequest;
use crate::subjects::{ApprovalAdapter, SubjectRef};

const NOT_THE_SENDER: &str = "Someone other than the sender must approve this step.";

/// The reviewers a sender picked, by the number of the step in the flow, from 1.
pub type Choices = BTreeMap<String, Vec<u64>>;

/// What the sender decided about reviewers.
#[derive(Clone, Debug, Default)]
pub struct Selection {
    /// Reviewers picked without naming a step. They review the steps that leave the choice to the
    /// sender, or a step of their own before the flow when it has none.
    pub reviewer_ids: Vec<u64>,
    pub choices: Choices,
    /// Refuse to send when the flow no longer resolves to what the preview showed.
    pub preview_token: Option<String>,
}

/// A request that was sent, with the people asked first.
#[derive(Clone, Debug)]
pub struct Sent {
    pub request: ApprovalRequest,
    pub reviewer_ids: Vec<u64>,
}

/// The flow finds other people, or asks for other choices, than the sender was shown.
#[derive(Debug, thiserror::Error, Status)]
#[error("The approvers have changed since you last saw them. Check them and send again.")]
#[status(409)]
pub struct PreviewChanged {
    preview: Value,
}

/// Answers [`PreviewChanged`] with the new preview; passes any other error on.
pub fn preview_conflict(error: laravel::Error) -> laravel::Result<Response> {
    match error.downcast_ref::<PreviewChanged>() {
        Some(changed) => {
            let body = json!({ "message": changed.to_string(), "preview": changed.preview });
            Ok((StatusCode::CONFLICT, Json(body)).into_response())
        }
        None => Err(error),
    }
}

#[derive(Debug)]
struct ResolvedStep {
    step: FlowStep,
    /// Found by the flow, in name order.
    found: Vec<User>,
    /// Picked by the sender.
    chosen: Vec<User>,
    accepts_choice: bool,
    choice_reason: Option<&'static str>,
}

impl ResolvedStep {
    /// How many more people the step needs before the request can be sent.
    fn missing(&self) -> usize {
        self.step
            .rule
            .needed()
            .saturating_sub(self.found.len() + self.chosen.len())
    }

    fn required_by_flow(&self) -> bool {
        self.step.names_approvers()
    }

    fn missing_message(&self, number: usize) -> String {
        match self.choice_reason {
            Some("no_team_lead") => {
                format!("The requester has no team lead. Choose who approves step {number}.")
            }
            Some("submitter_is_team_lead") => {
                format!("The requester is the team lead. Choose who else approves step {number}.")
            }
            Some("no_eligible_approver") => {
                format!("Nobody the flow names can approve step {number}. Choose who approves it.")
            }
            Some("not_enough_approvers") => format!(
                "Step {number} needs {} more reviewer(s) to reach the required approvals.",
                self.missing()
            ),
            _ => format!("Choose who approves step {number}."),
        }
    }

    fn into_stage(self) -> StageSpec {
        let required_by_flow = self.required_by_flow();
        let found = self.found.iter().map(|user| Approver::required(user.id));
        let chosen = self.chosen.iter().map(|user| Approver::chosen(user.id));
        StageSpec {
            approvers: found.chain(chosen).collect(),
            rule: self.step.rule.into(),
            name: self.step.name,
            required_by_flow,
        }
    }
}

/// Who would be asked if the actor sent the item now. Needs permission to send it; writes nothing.
pub async fn preview(actor: &User, subject: &SubjectRef, choices: &Choices) -> laravel::Result<Value> {
    if crate::subjects::adapter_for(&subject.entity_type).is_none() {
        return Err(laravel::abort_with(422, "This item does not support approvals."));
    }
    let adapter = require_adapter(&subject.entity_type)?;
    let info = authorize_submission(adapter.as_ref(), subject, actor).await?;
    let configured = configured_flow(adapter.as_ref(), subject).await?;
    let is_configured = configured.is_some();
    let flow = configured.unwrap_or_default();
    let mut steps = find_reviewers(adapter.as_ref(), subject, info.organization_id, actor, &flow).await?;
    let token = token_of(&steps);

    let mut errors = InvalidInput::new();
    add_choices(
        adapter.as_ref(),
        subject,
        info.organization_id,
        actor,
        &mut steps,
        choices,
        &mut errors,
    )
    .await?;
    if !errors.is_empty() {
        return Err(errors.into());
    }
    Ok(preview_json(&flow, is_configured, &steps, &token))
}

/// Send an item for approval. `submission.stages` are steps the sender adds; the flow's steps
/// follow them. The reviewers are settled now and do not follow later changes of the flow, of
/// groups or of teams.
pub async fn submit(actor: &User, submission: Submission, selection: Selection) -> laravel::Result<Sent> {
    let subject = submission.subject.clone();
    if crate::subjects::adapter_for(&subject.entity_type).is_none() {
        return Err(laravel::abort_with(422, "This item does not support approvals."));
    }
    let adapter = require_adapter(&subject.entity_type)?;

    Box::pin(db::transaction(async |_| {
        adapter.lock(&subject).await?;
        let info = authorize_submission(adapter.as_ref(), &subject, actor).await?;
        let stages = Box::pin(settle_stages(
            adapter.as_ref(),
            &subject,
            info.organization_id,
            actor,
            submission.stages.clone(),
            &selection,
        ))
        .await?;

        let mut seen = HashSet::new();
        let reviewer_ids = stages
            .first()
            .into_iter()
            .flat_map(|stage| &stage.approvers)
            .map(|approver| approver.user_id)
            .filter(|id| seen.insert(*id))
            .collect();
        let request = engine::submit(
            actor,
            Submission {
                stages,
                ..submission.clone()
            },
        )
        .await?;
        Ok(Sent { request, reviewer_ids })
    }))
    .await
}

async fn settle_stages(
    adapter: &dyn ApprovalAdapter,
    subject: &SubjectRef,
    organization_id: u64,
    actor: &User,
    mut stages: Vec<StageSpec>,
    selection: &Selection,
) -> laravel::Result<Vec<StageSpec>> {
    let configured = configured_flow(adapter, subject).await?;
    let picked = StageSpec {
        name: "Review".to_owned(),
        rule: engine::Rule::All,
        approvers: selection.reviewer_ids.iter().copied().map(Approver::chosen).collect(),
        required_by_flow: false,
    };
    if configured.is_none() && selection.choices.is_empty() && selection.preview_token.is_none() {
        if stages.is_empty() {
            stages.push(picked);
        }
        return Ok(stages);
    }

    let is_configured = configured.is_some();
    let flow = configured.unwrap_or_default();
    let mut steps = find_reviewers(adapter, subject, organization_id, actor, &flow).await?;
    if let Some(shown) = &selection.preview_token {
        let token = token_of(&steps);
        if *shown != token {
            let preview = preview_json(&flow, is_configured, &steps, &token);
            return Err(PreviewChanged { preview }.into());
        }
    }
    if !is_configured && !stages.is_empty() {
        // The sender's own steps stand in for the default flow, so there is nothing to choose for.
        steps.clear();
    }

    let mut errors = InvalidInput::new();
    add_choices(
        adapter,
        subject,
        organization_id,
        actor,
        &mut steps,
        &selection.choices,
        &mut errors,
    )
    .await?;
    if steps.iter().any(|step| step.step.leaves_choice_to_submitter()) {
        let target = Target::Item(subject, actor);
        for &id in &selection.reviewer_ids {
            if let Some(reason) = ineligibility(adapter, target, organization_id, id).await? {
                errors.add("reviewer_ids", reason);
                break;
            }
            let user = User::find_or_fail(id).await?;
            for step in steps.iter_mut().filter(|step| step.step.leaves_choice_to_submitter()) {
                if step.required_by_flow() && id == actor.id {
                    errors.add("reviewer_ids", NOT_THE_SENDER);
                    break;
                }
                if !step.found.iter().chain(&step.chosen).any(|known| known.id == id) {
                    step.chosen.push(user.clone());
                }
            }
        }
    } else if !selection.reviewer_ids.is_empty() {
        stages.push(picked);
    }

    for (index, step) in steps.iter().enumerate() {
        let field = format!("approver_choices.{}", index + 1);
        if step.missing() > 0 {
            errors.add(field, step.missing_message(index + 1));
        } else if step.found.len() + step.chosen.len() > MAX_REVIEWERS {
            errors.add(field, "Select at most 25 reviewers.");
        }
    }
    if !errors.is_empty() {
        return Err(errors.into());
    }
    stages.extend(steps.into_iter().map(ResolvedStep::into_stage));
    Ok(stages)
}

async fn configured_flow(adapter: &dyn ApprovalAdapter, subject: &SubjectRef) -> laravel::Result<Option<Flow>> {
    match adapter.flow_scope(subject).await? {
        Some(scope) => flows::configured(&scope).await,
        None => Ok(None),
    }
}

/// The people each step finds by itself. The sender is never one of them.
async fn find_reviewers(
    adapter: &dyn ApprovalAdapter,
    subject: &SubjectRef,
    organization_id: u64,
    submitter: &User,
    flow: &Flow,
) -> laravel::Result<Vec<ResolvedStep>> {
    let mut steps = Vec::with_capacity(flow.steps.len());
    for (index, step) in flow.steps.iter().enumerate() {
        let mut named = HashSet::new();
        let mut admins = HashSet::new();
        for source in &step.sources {
            match source {
                Source::Users { ids } => named.extend(ids.iter().copied()),
                Source::Groups { ids: groups } => named.extend(group_member_ids(organization_id, groups).await?),
                Source::SubmitterTeamLead => named.extend(team_lead_ids(organization_id, submitter.id).await?),
                Source::SubjectAdmins => admins.extend(adapter.admin_ids(subject).await?),
                Source::SubmitterChoice => {}
            }
        }
        let sender_was_found = named.remove(&submitter.id);
        admins.remove(&submitter.id);
        admins.retain(|id| !named.contains(id));

        let named: Vec<u64> = named.into_iter().collect();
        let mut found = Vec::new();
        for user in reviewer_accounts(organization_id, Some(&named)).await? {
            if target_refusal(adapter, Target::Item(subject, submitter), &user)
                .await?
                .is_none()
            {
                if found.len() == MAX_REVIEWERS {
                    return Err(too_many(
                        index,
                        "finds more than 25 people who can approve it. Ask an administrator to use a smaller group.",
                    ));
                }
                found.push(user);
            }
        }
        // Administrators stand in for each other, so when not all of them have to agree it is enough
        // to ask as many as a step can hold. Everyone else can still decide as an administrator.
        let admins: Vec<u64> = admins.into_iter().collect();
        for user in reviewer_accounts(organization_id, Some(&admins)).await? {
            if found.len() == MAX_REVIEWERS && step.rule.mode != RuleMode::All {
                break;
            }
            if target_refusal(adapter, Target::Item(subject, submitter), &user)
                .await?
                .is_none()
            {
                if found.len() == MAX_REVIEWERS {
                    return Err(too_many(
                        index,
                        "needs every administrator to approve, and there are more than 25. Ask an administrator to require fewer approvals.",
                    ));
                }
                found.push(user);
            }
        }
        found.sort_by_cached_key(|user| (user.name.to_lowercase(), user.id));

        let short = found.len() < step.rule.needed();
        let choice_reason = if step.leaves_choice_to_submitter() {
            Some("submitter_choice")
        } else if !short {
            None
        } else if !found.is_empty() {
            Some("not_enough_approvers")
        } else if named.is_empty() && matches!(step.sources.as_slice(), [Source::SubmitterTeamLead]) {
            Some(if sender_was_found {
                "submitter_is_team_lead"
            } else {
                "no_team_lead"
            })
        } else {
            Some("no_eligible_approver")
        };
        steps.push(ResolvedStep {
            step: step.clone(),
            found,
            chosen: Vec::new(),
            accepts_choice: choice_reason.is_some(),
            choice_reason,
        });
    }
    Ok(steps)
}

fn too_many(step: usize, problem: &str) -> laravel::Error {
    InvalidInput::new()
        .with(
            format!("approver_choices.{}", step + 1),
            format!("Step {} {problem}", step + 1),
        )
        .into()
}

/// Leads of the organization's teams the person belongs to.
async fn team_lead_ids(organization_id: u64, user_id: u64) -> laravel::Result<Vec<u64>> {
    let joined: Vec<u64> = TeamMember::query()
        .filter(TeamMember::user_id.eq(user_id))
        .pluck(TeamMember::team_id)
        .await?;
    if joined.is_empty() {
        return Ok(Vec::new());
    }
    let teams: Vec<u64> = Team::query()
        .filter(Team::organization_id.eq(organization_id) & Team::id.is_in(joined))
        .pluck(Team::id)
        .await?;
    if teams.is_empty() {
        return Ok(Vec::new());
    }
    TeamMember::query()
        .filter(TeamMember::team_id.is_in(teams) & TeamMember::role.eq(TeamRole::Lead))
        .pluck(TeamMember::user_id)
        .await
}

async fn add_choices(
    adapter: &dyn ApprovalAdapter,
    subject: &SubjectRef,
    organization_id: u64,
    submitter: &User,
    steps: &mut [ResolvedStep],
    choices: &Choices,
    errors: &mut InvalidInput,
) -> laravel::Result<()> {
    for (key, ids) in choices {
        let field = format!("approver_choices.{key}");
        let step = key
            .parse::<usize>()
            .ok()
            .and_then(|number| number.checked_sub(1))
            .and_then(|index| steps.get_mut(index));
        let Some(step) = step else {
            errors.add(field, "The approval flow has no such step.");
            continue;
        };
        if ids.is_empty() {
            continue;
        }
        if !step.accepts_choice {
            errors.add(field, "The approval flow already names who approves this step.");
            continue;
        }
        for &id in ids {
            if step.found.iter().chain(&step.chosen).any(|user| user.id == id) {
                continue;
            }
            if step.found.len() + step.chosen.len() == MAX_REVIEWERS {
                errors.add(field.as_str(), "Select at most 25 reviewers.");
                break;
            }
            // Standing in for someone the flow requires must not let the sender approve alone.
            if step.required_by_flow() && id == submitter.id {
                errors.add(field.as_str(), NOT_THE_SENDER);
                break;
            }
            if let Some(reason) = ineligibility(adapter, Target::Item(subject, submitter), organization_id, id).await? {
                errors.add(field.as_str(), reason);
                break;
            }
            step.chosen.push(User::find_or_fail(id).await?);
        }
    }
    Ok(())
}

/// Fingerprint of what the flow decides by itself. The sender's own choices are left out, so
/// choosing after a preview does not need a new one.
fn token_of(steps: &[ResolvedStep]) -> String {
    let decided: Vec<Value> = steps
        .iter()
        .map(|step| {
            let found: Vec<u64> = step.found.iter().map(|user| user.id).collect();
            json!([step.step.name, step.step.rule, found, step.choice_reason])
        })
        .collect();
    hex::encode(Sha256::digest(Value::Array(decided).to_string().as_bytes()))
}

fn preview_json(flow: &Flow, configured: bool, steps: &[ResolvedStep], token: &str) -> Value {
    let approver =
        |user: &User, picked_by: PickedBy| json!({ "user": user.to_summary(), "picked_by": picked_by.as_str() });
    let views: Vec<Value> = steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            let found = step.found.iter().map(|user| approver(user, PickedBy::Flow));
            let chosen = step.chosen.iter().map(|user| approver(user, PickedBy::Submitter));
            json!({
                "step": index + 1,
                "name": step.step.name,
                "rule": step.step.rule,
                "sources": step.step.sources.iter().map(Source::kind).collect::<Vec<_>>(),
                "approvers": found.chain(chosen).collect::<Vec<_>>(),
                "required_by_flow": step.required_by_flow(),
                "accepts_choice": step.accepts_choice,
                "choice_reason": step.choice_reason,
                "needs_choice": step.missing() > 0,
                "missing": step.missing(),
            })
        })
        .collect();
    let needs_choice: Vec<usize> = steps
        .iter()
        .enumerate()
        .filter(|(_, step)| step.missing() > 0)
        .map(|(index, _)| index + 1)
        .collect();
    json!({
        "configured": configured,
        "preset": flow.preset,
        "steps": views,
        "needs_choice": needs_choice,
        "preview_token": token,
    })
}
