use std::collections::{BTreeSet, HashMap};

use laravel::db;
use laravel::http::{Created, NoContent};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Valid, invalid};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::models::{
    AgentAccount, GranteeType, OrgRole, Organization, OrganizationMember, OrganizationPolicy, PermissionSchemeGrant,
    PersonalApiToken, Project, ProjectPermission, ProjectPolicy, ProjectRole, ProjectRoleAssignment, SubjectType, User,
};
use crate::services::audit_logger::AuditLogger;

#[laravel::input]
#[validate(authenticated)]
pub struct ProvisionAgent {
    #[validate(required, max_length(80))]
    pub name: String,
    pub project_role_id: u64,
    #[serde(default)]
    pub skills: Vec<String>,
    pub scopes: Vec<String>,
    #[validate(min_value(1), max_value(90))]
    pub expires_in_days: i64,
}

async fn authorize(user: &User, project: &Project) -> laravel::Result<OrganizationMember> {
    let org = Organization::find_or_fail(project.organization_id).await?;
    user.authorize(OrganizationPolicy::manage_members, &org).await?;
    user.authorize(ProjectPolicy::administer, project).await?;
    laravel::abort_unless(!user.is_agent() && user.suspended_at.is_none(), 403)?;
    OrganizationPolicy::membership(user, &org).await?.or_abort(404)
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    authorize(&user, &project).await?;
    let accounts = AgentAccount::query()
        .filter(AgentAccount::project_id.eq(project.id))
        .order_by(AgentAccount::id.desc())
        .get()
        .await?;
    let admin_roles = PermissionSchemeGrant::query()
        .filter(
            PermissionSchemeGrant::permission_scheme_id.eq(project.permission_scheme_id)
                & PermissionSchemeGrant::permission.eq(ProjectPermission::AdministerProjects)
                & PermissionSchemeGrant::grantee_type.eq(GranteeType::ProjectRole),
        )
        .get()
        .await?
        .into_iter()
        .filter_map(|grant| grant.grantee_id)
        .collect::<BTreeSet<_>>();
    let mut roles = ProjectRole::query()
        .filter(ProjectRole::organization_id.eq(project.organization_id))
        .order_by(ProjectRole::name)
        .get()
        .await?;
    roles.retain(|role| !admin_roles.contains(&role.id));
    let user_ids: Vec<_> = accounts
        .iter()
        .flat_map(|a| [Some(a.user_id), a.sponsor_id])
        .flatten()
        .collect();
    let token_ids: Vec<_> = accounts.iter().filter_map(|a| a.token_id).collect();
    let mut names = HashMap::new();
    if !user_ids.is_empty() {
        for actor in User::query().filter(User::id.is_in(user_ids)).get().await? {
            names.insert(actor.id, actor.name);
        }
    }
    let mut tokens = HashMap::new();
    if !token_ids.is_empty() {
        for token in PersonalApiToken::query()
            .filter(PersonalApiToken::id.is_in(token_ids))
            .get()
            .await?
        {
            tokens.insert(token.id, token);
        }
    }
    let mut agents = Vec::new();
    for account in accounts {
        let token = account.token_id.and_then(|id| tokens.get(&id));
        agents.push(json!({
            "account":account, "name":names.get(&account.user_id),
            "sponsor":account.sponsor_id.and_then(|id| names.get(&id)),
            "scopes":token.map(|t| &t.scopes.0), "expires_at":token.and_then(|t| t.expires_at),
        }));
    }
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(
            Json(json!({"agents":agents,"roles":roles,"scopes":AgentAccount::SCOPES}))
                .into_response()
                .with_header("cache-control", "private, no-store"),
        );
    }
    Ok(inertia::render(
        "Projects/Agents",
        props! {
            "project" => project, "agents" => agents, "roles" => roles, "scopes" => AgentAccount::SCOPES,
            "agentRunConsole" => cfg!(feature = "agent-runtime"),
        },
    )
    .into_response()
    .with_header("cache-control", "private, no-store"))
}

pub async fn store(
    Authenticated(sponsor): Authenticated<User>,
    project: Project,
    Valid(form): Valid<ProvisionAgent>,
) -> laravel::Result<Response> {
    let owner = authorize(&sponsor, &project).await?;
    laravel::abort_unless(project.archived_at.is_none(), 409)?;
    if form.name.trim().is_empty() {
        invalid!(name => "Provide an agent name.");
    }
    if form.scopes.is_empty() || form.scopes.iter().any(|s| !AgentAccount::SCOPES.contains(&s.as_str())) {
        invalid!(scopes => "Select explicit supported agent scopes.");
    }
    if form.skills.len() > 20
        || form
            .skills
            .iter()
            .any(|s| s.trim().is_empty() || s.chars().count() > 48)
    {
        invalid!(skills => "Use at most 20 non-empty skill tags of up to 48 characters.");
    }
    let role = ProjectRole::first_where(
        ProjectRole::organization_id.eq(project.organization_id) & ProjectRole::id.eq(form.project_role_id),
    )
    .await?
    .or_abort(404)?;
    let scopes: Vec<_> = form.scopes.into_iter().collect::<BTreeSet<_>>().into_iter().collect();
    let skills: Vec<_> = form
        .skills
        .into_iter()
        .map(|s| s.trim().to_owned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let plaintext = format!("jca_{}", laravel::str::random(48));
    let hash = hex::encode(Sha256::digest(plaintext.as_bytes()));
    let expires_at = laravel::now().plus(form.expires_in_days.days()).timestamp();
    let account = db::transaction(async |_| {
        let actor = create!(User {
            name: format!("{} [Agent]", form.name.trim()),
            email: format!("agent-{}@agents.invalid", laravel::str::random(32).to_lowercase()),
            auth_source: "agent",
            active_organization_id: Some(project.organization_id),
        }).await?;
        let membership = create!(OrganizationMember {
            organization_id: project.organization_id, user_id: actor.id, role: OrgRole::Member, joined_at: laravel::now(),
        }).await?;
        let assignment = create!(ProjectRoleAssignment {
            project_id: project.id, project_role_id: role.id, subject_type: SubjectType::User, subject_id: actor.id,
        }).await?;
        let token = create!(PersonalApiToken {
            user_id: actor.id, name: &actor.name, token_prefix: &plaintext[..12], token_hash: hash,
            project_ids: Some(db::Json(vec![project.id])), scopes: db::Json(scopes), expires_at: Some(expires_at),
        }).await?;
        let account = create!(AgentAccount {
            organization_id: project.organization_id, project_id: project.id, user_id: actor.id,
            sponsor_id: Some(sponsor.id), sponsor_membership_id: Some(owner.id), membership_id: Some(membership.id),
            assignment_id: Some(assignment.id), token_id: Some(token.id), skills: db::Json(skills),
        }).await?;
        if actor.can(ProjectPolicy::administer, &project).await? {
            invalid!(project_role_id => "Agents cannot administer projects.");
        }
        if !actor.can(ProjectPolicy::browse, &project).await? {
            invalid!(project_role_id => "The agent needs permission to browse this project.");
        }
        AuditLogger::record(project.organization_id, Some(sponsor.id), "agents", "agent.created", Some("agent_account"), Some(account.id),
            "Provisioned a project agent", json!({"project_id":project.id,"user_id":actor.id,"role_id":role.id,"scopes":token.scopes.0,"expires_at":expires_at}), None).await?;
        Ok(account)
    }).await?;
    Ok(
        Created(json!({"agent":account,"plaintext_token":plaintext,"expires_at":expires_at}))
            .into_response()
            .with_header("cache-control", "private, no-store"),
    )
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut agent_account: AgentAccount,
) -> laravel::Result<Response> {
    authorize(&user, &project).await?;
    laravel::abort_unless(
        agent_account.project_id == project.id && agent_account.organization_id == project.organization_id,
        404,
    )?;
    db::transaction(async |_| {
        let mut actor = User::find_or_fail(agent_account.user_id).await?;
        laravel::abort_unless(actor.is_agent(), 409)?;
        update!(agent_account {
            revoked_at: Some(laravel::now())
        })
        .await?;
        update!(actor {
            suspended_at: Some(laravel::now())
        })
        .await?;
        #[cfg(feature = "agent-runtime")]
        crate::actions::agent_continuations::invalidate(agent_account.id, None, user.id).await?;

        if let Some(id) = agent_account.token_id
            && let Some(token) = PersonalApiToken::find(id).await?
            && token.user_id == actor.id
        {
            token.delete().await?;
        }
        if let Some(id) = agent_account.assignment_id
            && let Some(role) = ProjectRoleAssignment::find(id).await?
            && role.subject_type == SubjectType::User
            && role.subject_id == actor.id
            && role.project_id == project.id
        {
            role.delete().await?;
        }
        AuditLogger::record(
            project.organization_id,
            Some(user.id),
            "agents",
            "agent.revoked",
            Some("agent_account"),
            Some(agent_account.id),
            "Revoked project agent",
            json!({"project_id":project.id,"user_id":actor.id}),
            None,
        )
        .await?;
        Ok(())
    })
    .await?;
    Ok(NoContent.into_response())
}
