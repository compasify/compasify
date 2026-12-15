//! Decisions over trusted, current host facts. No authority is deserialized from the guest.
//! Rebuild both Policy and Actor under the effect's transaction before rechecking.
use crate::app_manifest::{Capability, HostSupport, Release};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub type Grants = BTreeSet<Capability>;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Denied {
    MissingContext,
    WrongScope,
    Unavailable,
    Blocked,
    Disabled,
    Forbidden,
    Stale,
    Expired,
    InvalidResult,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    Session,
    Api,
    Cli,
    Worker,
    Schedule,
    Automation,
    Mcp,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SystemPolicy {
    Normal,
    Blocked,
    Required { policy_id: u64 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Scope {
    pub organization_id: u64,
    pub project_id: Option<u64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Resource {
    Organization,
    Project(u64),
    Issue { project_id: u64, issue_id: u64 },
}

impl Resource {
    pub fn project_id(self) -> Option<u64> {
        match self {
            Self::Organization => None,
            Self::Project(id) | Self::Issue { project_id: id, .. } => Some(id),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Installation {
    pub scope: Scope,
    pub id: u64,
    pub generation: u64,
    pub data_region_id: u64,
    pub app_id: String,
    pub publisher_id: String,
    pub release_digest: String,
    pub policy_id: Option<u64>,
    pub enabled: bool,
    pub approved: Grants,
}

#[derive(Clone, Copy, Debug)]
pub enum ProjectOverride<'a> {
    Inherit,
    Blocked,
    Installed(&'a Installation),
}

/// Complete org/project state; never pre-filter disabled rows.
pub struct Policy<'a> {
    pub release: &'a Release,
    pub support: &'a HostSupport,
    pub scope: Scope,
    pub system: SystemPolicy,
    pub org_blocked: bool,
    pub system_grants: &'a Grants,
    pub org_grants: &'a Grants,
    pub organization: Option<&'a Installation>,
    pub project: ProjectOverride<'a>,
}

impl Policy<'_> {
    pub fn effective(&self) -> Result<&Installation, Denied> {
        use Denied::*;
        if self.system == SystemPolicy::Blocked {
            return Err(Blocked);
        }
        if self.scope.organization_id == 0 || self.scope.project_id == Some(0) {
            return Err(MissingContext);
        }
        if self.scope.project_id.is_none() && !matches!(self.project, ProjectOverride::Inherit) {
            return Err(WrongScope);
        }
        let org = self.organization;
        if org.is_some_and(|o| {
            o.scope.organization_id != self.scope.organization_id
                || o.scope.project_id.is_some()
                || o.app_id != self.release.manifest.id
                || o.publisher_id != self.release.publisher_id
        }) {
            return Err(WrongScope);
        }
        if let ProjectOverride::Installed(p) = self.project
            && (p.scope != self.scope
                || p.app_id != self.release.manifest.id
                || p.publisher_id != self.release.publisher_id)
        {
            return Err(WrongScope);
        }
        let selected = match self.system {
            SystemPolicy::Required { policy_id } => {
                let row = org.ok_or(Unavailable)?;
                if policy_id == 0 || row.policy_id != Some(policy_id) {
                    return Err(Blocked);
                }
                // Project configuration cannot select another release or disable the mandatory install.
                row
            }
            SystemPolicy::Normal => {
                if self.org_blocked {
                    return Err(Blocked);
                }
                match self.project {
                    ProjectOverride::Blocked => return Err(Blocked),
                    ProjectOverride::Installed(p) => p,
                    ProjectOverride::Inherit => org.ok_or(Unavailable)?,
                }
            }
            SystemPolicy::Blocked => return Err(Blocked),
        };
        if selected.id == 0 || selected.generation == 0 || selected.data_region_id == 0 {
            return Err(MissingContext);
        }
        if selected.release_digest != self.release.digest {
            return Err(Stale);
        }
        if !selected.enabled {
            return Err(Disabled);
        }
        self.release.validate(self.support).map_err(|_| Unavailable)?;
        Ok(selected)
    }
}

/// Current membership, user, resource and token facts, never guest input.
pub struct Actor<'a> {
    pub id: u64,
    pub scope: Scope,
    pub source: Source,
    pub token_id: Option<u64>,
    pub token_grants: Option<&'a Grants>,
    pub actor_grants: &'a Grants,
    pub resource: Resource,
    pub resource_grants: &'a Grants,
}

/// Host-minted context. Preserve credential identity on delegation or retry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invocation {
    pub actor_id: u64,
    pub token_id: Option<u64>,
    pub scope: Scope,
    pub resource: Resource,
    pub source: Source,
    pub app_id: String,
    pub installation_id: u64,
    pub generation: u64,
    pub digest: String,
    pub operation_id: String,
    pub deadline_ms: u64,
    pub required: Grants,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Permit {
    request: Invocation,
    installation_scope: Scope,
    publisher_id: String,
    data_region_id: u64,
    database_version: Option<u32>,
    output_schema: String,
}

impl Permit {
    pub fn request(&self) -> &Invocation {
        &self.request
    }
    pub fn installation_scope(&self) -> Scope {
        self.installation_scope
    }
    pub fn publisher_id(&self) -> &str {
        &self.publisher_id
    }
    pub fn data_region_id(&self) -> u64 {
        self.data_region_id
    }

    pub fn recheck(&self, policy: &Policy<'_>, actor: &Actor<'_>, now_ms: u64) -> Result<(), Denied> {
        if &decide(policy, actor, &self.request, now_ms)? != self {
            return Err(Denied::Stale);
        }
        Ok(())
    }

    /// Both adapters submit the same bounded wire envelope. Only the host
    /// resolves the approved schema; unknown schemas must fail validation.
    /// This validates output, not permission to commit a side effect.
    pub fn check_result(
        &self,
        encoded: &[u8],
        validate: impl FnOnce(&str, &serde_json::Value) -> bool,
    ) -> Result<AppResult, Denied> {
        if encoded.len() > MAX_RESULT_BYTES {
            return Err(Denied::InvalidResult);
        }
        let result: AppResult = serde_json::from_slice(encoded).map_err(|_| Denied::InvalidResult)?;
        if result.operation_id != self.request.operation_id
            || result.schema != self.output_schema
            || !validate(&self.output_schema, &result.payload)
        {
            return Err(Denied::InvalidResult);
        }
        Ok(result)
    }
}

pub const MAX_RESULT_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppResult {
    pub operation_id: String,
    pub schema: String,
    pub payload: serde_json::Value,
}

pub fn decide(policy: &Policy<'_>, actor: &Actor<'_>, request: &Invocation, now_ms: u64) -> Result<Permit, Denied> {
    use Denied::*;
    let installation = policy.effective()?;
    if actor.id == 0
        || actor.token_id == Some(0)
        || request.operation_id.is_empty()
        || request.operation_id.len() > 128
        || !request
            .operation_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_:.".contains(&b))
        || request.required.is_empty()
        || now_ms == 0
        || matches!(actor.resource, Resource::Issue { issue_id: 0, .. })
    {
        return Err(MissingContext);
    }
    if actor.id != request.actor_id
        || actor.source != request.source
        || actor.token_id != request.token_id
        || actor.scope != request.scope
        || actor.scope != policy.scope
        || actor.resource != request.resource
        || actor.resource.project_id() != policy.scope.project_id
    {
        return Err(WrongScope);
    }
    if matches!(actor.source, Source::Api | Source::Mcp) && actor.token_id.is_none()
        || actor.token_id.is_some() != actor.token_grants.is_some()
    {
        return Err(MissingContext);
    }
    if request.deadline_ms <= now_ms {
        return Err(Expired);
    }
    if request.installation_id != installation.id
        || request.generation != installation.generation
        || request.app_id != installation.app_id
        || request.digest != installation.release_digest
    {
        return Err(Stale);
    }
    for cap in &request.required {
        if !policy.release.manifest.capabilities.contains(cap)
            || !installation.approved.contains(cap)
            || !policy.system_grants.contains(cap)
            || !policy.org_grants.contains(cap)
            || !actor.actor_grants.contains(cap)
            || !actor.resource_grants.contains(cap)
            || actor.token_grants.is_some_and(|g| !g.contains(cap))
        {
            return Err(Forbidden);
        }
        if matches!(cap, Capability::IssueRead | Capability::IssueWrite)
            && !matches!(actor.resource, Resource::Issue { .. })
        {
            return Err(Forbidden);
        }
    }
    Ok(Permit {
        request: request.clone(),
        installation_scope: installation.scope,
        publisher_id: installation.publisher_id.clone(),
        data_region_id: installation.data_region_id,
        database_version: policy.release.manifest.database.as_ref().map(|db| db.version),
        output_schema: policy.release.manifest.contract.output.clone(),
    })
}
