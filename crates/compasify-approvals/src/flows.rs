//! Approval flows: which steps a scope requires, and how that is configured.
//!
//! A flow is a short list of steps; each says who approves and how many must agree. Presets cover
//! the common cases, so most scopes store nothing but the preset's name and its steps.

use std::collections::HashSet;

use compasify_core::models::{Group, User};
use compasify_core::services::audit_logger::AuditLogger;
use laravel::db;
use laravel::prelude::*;
use laravel::validation::{InvalidInput, invalid};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::engine::{MAX_REVIEWERS, Rule, reviewer_accounts};
use crate::models::ApprovalFlow;
use crate::subjects::FlowScope;

pub const MAX_STEPS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    /// The sender picks the reviewers and all of them must agree. Used when nothing is configured.
    SubmitterChoice,
    TeamLead,
    TeamLeadThenAdmins,
    FixedApprovers,
    Custom,
}

impl Preset {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SubmitterChoice => "submitter_choice",
            Self::TeamLead => "team_lead",
            Self::TeamLeadThenAdmins => "team_lead_then_admins",
            Self::FixedApprovers => "fixed_approvers",
            Self::Custom => "custom",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        [
            Self::SubmitterChoice,
            Self::TeamLead,
            Self::TeamLeadThenAdmins,
            Self::FixedApprovers,
            Self::Custom,
        ]
        .into_iter()
        .find(|preset| preset.as_str() == name)
    }
}

/// Where a step's reviewers come from. Every source but `SubmitterChoice` is looked up when a
/// request is sent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Source {
    Users { ids: Vec<u64> },
    Groups { ids: Vec<u64> },
    SubmitterTeamLead,
    SubjectAdmins,
    SubmitterChoice,
}

impl Source {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Users { .. } => "users",
            Self::Groups { .. } => "groups",
            Self::SubmitterTeamLead => "submitter_team_lead",
            Self::SubjectAdmins => "subject_admins",
            Self::SubmitterChoice => "submitter_choice",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleMode {
    All,
    Any,
    Quorum,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowRule {
    pub mode: RuleMode,
    /// How many must agree; only `quorum` uses it.
    pub count: u32,
}

impl FlowRule {
    pub const ALL: Self = Self {
        mode: RuleMode::All,
        count: 1,
    };
    pub const ANY: Self = Self {
        mode: RuleMode::Any,
        count: 1,
    };

    /// How many reviewers a step with this rule needs to be able to finish.
    pub const fn needed(self) -> usize {
        match self.mode {
            RuleMode::Quorum => self.count as usize,
            RuleMode::All | RuleMode::Any => 1,
        }
    }
}

impl From<FlowRule> for Rule {
    fn from(rule: FlowRule) -> Self {
        match rule.mode {
            RuleMode::All => Self::All,
            RuleMode::Any => Self::Any,
            RuleMode::Quorum => Self::Quorum(rule.count as i32),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowStep {
    pub name: String,
    /// Always `approve`; other kinds of step are not supported yet.
    pub action: String,
    pub rule: FlowRule,
    pub sources: Vec<Source>,
}

impl FlowStep {
    fn new(name: &str, rule: FlowRule, source: Source) -> Self {
        Self {
            name: name.to_owned(),
            action: "approve".to_owned(),
            rule,
            sources: vec![source],
        }
    }

    pub fn leaves_choice_to_submitter(&self) -> bool {
        self.sources.contains(&Source::SubmitterChoice)
    }

    /// Whether the flow itself asks someone here, also when the sender may add others. Such a step
    /// is never settled by the sender alone.
    pub fn names_approvers(&self) -> bool {
        self.sources.iter().any(|source| *source != Source::SubmitterChoice)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flow {
    pub preset: Preset,
    pub steps: Vec<FlowStep>,
}

impl Default for Flow {
    fn default() -> Self {
        Self {
            preset: Preset::SubmitterChoice,
            steps: vec![FlowStep::new("Review", FlowRule::ALL, Source::SubmitterChoice)],
        }
    }
}

impl TryFrom<&ApprovalFlow> for Flow {
    type Error = laravel::Error;

    fn try_from(row: &ApprovalFlow) -> laravel::Result<Self> {
        Ok(Self {
            preset: serde_json::from_value(Value::String(row.preset.clone()))?,
            steps: serde_json::from_value(row.steps.clone())?,
        })
    }
}

/// The flow someone chose for a scope, or `None` while it uses the default.
pub async fn configured(scope: &FlowScope) -> laravel::Result<Option<Flow>> {
    find(scope).await?.as_ref().map(Flow::try_from).transpose()
}

async fn find(scope: &FlowScope) -> laravel::Result<Option<ApprovalFlow>> {
    ApprovalFlow::first_where(ApprovalFlow::scope_type.eq(scope.scope_type) & ApprovalFlow::scope_id.eq(scope.scope_id))
        .await
}

#[laravel::input]
#[validate(authenticated)]
pub struct FlowInput {
    #[validate(required, max_length(32))]
    pub preset: String,
    /// Only `fixed_approvers` (one step) and `custom` read them; other presets bring their own.
    #[serde(default)]
    pub steps: Vec<FlowStepInput>,
}

#[laravel::input]
pub struct FlowStepInput {
    #[serde(default)]
    #[validate(max_length(120))]
    pub name: Option<String>,
    #[serde(default)]
    pub action: Option<String>,
    pub rule: FlowRuleInput,
    pub sources: Vec<FlowSourceInput>,
}

#[laravel::input]
pub struct FlowRuleInput {
    pub mode: String, // all | any | quorum
    pub count: Option<u32>,
}

#[laravel::input]
pub struct FlowSourceInput {
    #[serde(rename = "type")]
    pub kind: String, // users | groups | submitter_team_lead | subject_admins | submitter_choice
    #[serde(default)]
    pub ids: Vec<u64>,
}

/// The part of the product whose flow is being configured. Callers authorize access to it.
pub struct FlowOwner<'a> {
    pub organization_id: u64,
    pub scope: FlowScope,
    pub name: &'a str,
    /// The audit log category its changes belong to.
    pub audit_category: &'a str,
}

impl FlowOwner<'_> {
    /// What a settings screen needs: the flow in use, and who can be named in one.
    pub async fn settings(&self) -> laravel::Result<Value> {
        let row = find(&self.scope).await?;
        let flow = row.as_ref().map(Flow::try_from).transpose()?;
        let updated_by = match row.as_ref().and_then(|row| row.updated_by_id) {
            Some(id) => User::find(id).await?.map(|user| person(&user)),
            None => None,
        };
        let configured = flow.is_some();
        let flow = flow.unwrap_or_default();

        let users: Vec<Value> = reviewer_accounts(self.organization_id, None)
            .await?
            .iter()
            .map(person)
            .collect();
        let groups: Vec<Value> = Group::query()
            .filter(Group::organization_id.eq(self.organization_id))
            .order_by(Group::name.asc())
            .get()
            .await?
            .iter()
            .map(|group| json!({ "id": group.id, "name": group.name }))
            .collect();

        Ok(json!({
            "configured": configured,
            "flow": {
                "preset": flow.preset,
                "steps": flow.steps,
                "updated_at": row.as_ref().map(|row| row.updated_at),
                "updated_by": updated_by,
            },
            "options": { "users": users, "groups": groups },
        }))
    }

    /// Store a flow. Choosing the default removes the stored one.
    pub async fn save(&self, actor: &User, input: FlowInput, request: &Request) -> laravel::Result<()> {
        let Some(preset) = Preset::parse(&input.preset) else {
            invalid!(preset => "Choose one of the available approval flows.");
        };
        let steps = match preset {
            Preset::SubmitterChoice => return self.reset(actor, request).await,
            Preset::TeamLead => vec![team_lead_step()],
            Preset::TeamLeadThenAdmins => vec![
                team_lead_step(),
                FlowStep::new("Administrator", FlowRule::ANY, Source::SubjectAdmins),
            ],
            Preset::FixedApprovers | Preset::Custom => checked_steps(self.organization_id, preset, input.steps).await?,
        };

        let steps_json = serde_json::to_value(&steps)?;
        let (organization_id, actor_id) = (self.organization_id as i64, actor.id as i64);
        let (scope_type, scope_id) = (self.scope.scope_type, self.scope.scope_id as i64);
        let preset_name = preset.as_str();
        db::transaction(async |_| {
            db::query!(
                "INSERT INTO approval_flows (organization_id, scope_type, scope_id, preset, steps, updated_by_id)
                 VALUES ({organization_id}, {scope_type}, {scope_id}, {preset_name}, {steps_json}, {actor_id})
                 ON CONFLICT (scope_type, scope_id) DO UPDATE
                 SET preset = EXCLUDED.preset, steps = EXCLUDED.steps,
                     updated_by_id = EXCLUDED.updated_by_id, updated_at = now()"
            )
            .statement()
            .await?;
            self.audit(
                actor,
                request,
                "approval_flow.updated",
                format!("Changed the approval flow of '{}'", self.name),
                json!({ "preset": preset, "steps": steps }),
            )
            .await
        })
        .await
    }

    /// Go back to the default: the sender picks the reviewers.
    pub async fn reset(&self, actor: &User, request: &Request) -> laravel::Result<()> {
        db::transaction(async |_| {
            let Some(row) = find(&self.scope).await? else {
                return Ok(());
            };
            let previous = row.preset.clone();
            row.delete().await?;
            self.audit(
                actor,
                request,
                "approval_flow.reset",
                format!("Removed the approval flow of '{}'", self.name),
                json!({ "preset": { "from": previous, "to": Preset::SubmitterChoice } }),
            )
            .await
        })
        .await
    }

    async fn audit(
        &self,
        actor: &User,
        request: &Request,
        action: &str,
        summary: String,
        diff: Value,
    ) -> laravel::Result<()> {
        AuditLogger::record_from_request(
            request,
            self.organization_id,
            actor.id,
            self.audit_category,
            action,
            Some(self.scope.scope_type),
            Some(self.scope.scope_id),
            summary,
            diff,
        )
        .await?;
        Ok(())
    }
}

fn person(user: &User) -> Value {
    json!({ "id": user.id, "name": user.name, "email": user.email, "avatar_url": user.avatar_url() })
}

fn team_lead_step() -> FlowStep {
    FlowStep::new("Team lead", FlowRule::ANY, Source::SubmitterTeamLead)
}

/// The steps as they are stored, once everyone they name can be found. People and groups that
/// disappear later are dealt with when a request is sent.
async fn checked_steps(
    organization_id: u64,
    preset: Preset,
    steps: Vec<FlowStepInput>,
) -> laravel::Result<Vec<FlowStep>> {
    if preset == Preset::FixedApprovers && steps.len() != 1 {
        invalid!(steps => "This flow has exactly one step.");
    }
    if !(1..=MAX_STEPS).contains(&steps.len()) {
        invalid!(steps => "An approval flow has 1 to 5 steps.");
    }

    let mut errors = InvalidInput::new();
    let mut checked = Vec::with_capacity(steps.len());
    for (index, input) in steps.into_iter().enumerate() {
        let field = |name: &str| format!("steps.{index}.{name}");
        if input.action.as_deref().is_some_and(|action| action != "approve") {
            errors.add(field("action"), "Only approval steps are supported.");
        }

        let count = input.rule.count.unwrap_or(1);
        let rule = match input.rule.mode.as_str() {
            "all" => FlowRule::ALL,
            "any" => FlowRule::ANY,
            "quorum" => FlowRule {
                mode: RuleMode::Quorum,
                count,
            },
            _ => {
                errors.add(field("rule.mode"), "The rule must be all, any or quorum.");
                FlowRule::ALL
            }
        };
        if !(1..=MAX_REVIEWERS).contains(&(count as usize)) {
            errors.add(field("rule.count"), "Required approvals must be between 1 and 25.");
        }

        let mut sources: Vec<Source> = Vec::with_capacity(input.sources.len());
        for (position, source) in input.sources.into_iter().enumerate() {
            let field = |name: &str| field(&format!("sources.{position}.{name}"));
            let mut seen = HashSet::new();
            let ids: Vec<u64> = source.ids.into_iter().filter(|id| seen.insert(*id)).collect();
            let source = match source.kind.as_str() {
                "users" => {
                    let found = reviewer_accounts(organization_id, Some(&ids)).await?;
                    if found.is_empty() || found.len() != ids.len() {
                        errors.add(
                            field("ids"),
                            "Choose active members of this organization; guests and agents cannot approve.",
                        );
                    }
                    // How many of a group may approve depends on the item, so groups are counted
                    // when one is sent.
                    if ids.len() > MAX_REVIEWERS {
                        errors.add(field("ids"), "A step has at most 25 reviewers. Choose fewer people.");
                    }
                    Source::Users { ids }
                }
                "groups" => {
                    let known = Group::query()
                        .filter(Group::organization_id.eq(organization_id) & Group::id.is_in(&ids))
                        .count()
                        .await?;
                    if ids.is_empty() || known as usize != ids.len() {
                        errors.add(field("ids"), "Choose groups of this organization.");
                    }
                    Source::Groups { ids }
                }
                "submitter_team_lead" => Source::SubmitterTeamLead,
                "subject_admins" => Source::SubjectAdmins,
                "submitter_choice" => Source::SubmitterChoice,
                _ => {
                    errors.add(field("type"), "This is not a known source of reviewers.");
                    continue;
                }
            };
            if sources.iter().any(|other| other.kind() == source.kind()) {
                errors.add(field("type"), "Each source can be used once per step.");
            }
            sources.push(source);
        }

        let named_only = sources
            .iter()
            .all(|source| matches!(source, Source::Users { .. } | Source::Groups { .. }));
        if sources.is_empty() {
            errors.add(field("sources"), "Choose who approves this step.");
        } else if preset == Preset::FixedApprovers && !named_only {
            errors.add(field("sources"), "This flow names people or groups only.");
        }

        let users_only = matches!(sources.as_slice(), [Source::Users { ids }] if ids.len() < rule.needed());
        if users_only {
            errors.add(
                field("rule.count"),
                "More approvals are required than people are named.",
            );
        }

        let name = input.name.as_deref().map(str::trim).filter(|name| !name.is_empty());
        checked.push(FlowStep {
            name: name.map_or_else(|| format!("Step {}", index + 1), str::to_owned),
            action: "approve".to_owned(),
            rule,
            sources,
        });
    }
    if errors.is_empty() {
        Ok(checked)
    } else {
        Err(errors.into())
    }
}
