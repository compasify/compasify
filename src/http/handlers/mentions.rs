use std::collections::HashMap;

use laravel::prelude::*;
use serde::Serialize;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{AgentAccount, OrganizationMember, Team, User};

#[laravel::query]
pub struct MentionSearchQuery {
    #[default]
    pub q: String,
    pub project_id: Option<u64>,
}

#[derive(Serialize)]
pub struct MentionUserItem {
    pub id: u64,
    pub mention_id: String,
    pub name: String,
    pub email: String,
    pub avatar_url: Option<String>,
    pub job_title: Option<String>,
    pub is_agent: bool,
    pub skills: Vec<String>,
}

#[derive(Serialize)]
pub struct MentionTeamItem {
    pub id: u64,
    pub mention_id: String,
    pub name: String,
    pub handle: String,
    pub avatar_color: String,
}

#[derive(Serialize)]
pub struct MentionSearchResponse {
    pub users: Vec<MentionUserItem>,
    pub teams: Vec<MentionTeamItem>,
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    Query(MentionSearchQuery { q, project_id }): Query<MentionSearchQuery>,
) -> laravel::Result<Json<MentionSearchResponse>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let caller_member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?;
    if caller_member.is_some_and(|m| m.role.is_guest()) {
        return Err(laravel::abort(403));
    }

    let term = q.trim().trim_start_matches('@').to_lowercase();

    let org_members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id))
        .with(OrganizationMember::user)
        .get()
        .await?;

    let active_agents: HashMap<u64, AgentAccount> = AgentAccount::query()
        .filter(AgentAccount::organization_id.eq(org.id) & AgentAccount::revoked_at.is_null())
        .get()
        .await?
        .into_iter()
        .map(|account| (account.user_id, account))
        .collect();

    let users: Vec<MentionUserItem> = org_members
        .into_iter()
        .map(|m| m.user)
        .filter(|u| u.suspended_at.is_none())
        .filter(|u| {
            if !u.is_agent() {
                return true;
            }
            match active_agents.get(&u.id) {
                Some(agent) => project_id.is_none_or(|pid| agent.project_id == pid),
                None => false,
            }
        })
        .filter(|u| {
            if term.is_empty() {
                return true;
            }
            let skill_match = active_agents
                .get(&u.id)
                .is_some_and(|a| a.skills.0.iter().any(|s| s.to_lowercase().contains(&term)));
            u.name.to_lowercase().contains(&term) || u.email.to_lowercase().contains(&term) || skill_match
        })
        .take(10)
        .map(|u| {
            let skills = active_agents.get(&u.id).map(|a| a.skills.0.clone()).unwrap_or_default();
            MentionUserItem {
                avatar_url: u.avatar_url(),
                mention_id: format!("user:{}", u.id),
                id: u.id,
                name: u.name.clone(),
                email: u.email.clone(),
                job_title: u.job_title.clone(),
                is_agent: u.is_agent(),
                skills,
            }
        })
        .collect();

    let teams_raw = Team::query()
        .filter(Team::organization_id.eq(org.id))
        .order_by(Team::name)
        .get()
        .await?;

    let teams: Vec<MentionTeamItem> = teams_raw
        .into_iter()
        .filter(|t| term.is_empty() || t.name.to_lowercase().contains(&term) || t.handle.to_lowercase().contains(&term))
        .take(8)
        .map(|t| MentionTeamItem {
            mention_id: format!("team:{}", t.id),
            id: t.id,
            name: t.name,
            handle: t.handle,
            avatar_color: t.avatar_color,
        })
        .collect();

    Ok(Json(MentionSearchResponse { users, teams }))
}
