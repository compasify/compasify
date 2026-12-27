//! Who may read, write and run a conversation. Every way in goes through here.

use std::collections::HashSet;

use compasify_core::models::{OrganizationMember, Project, ProjectPermission, User};
use compasify_core::services::permissions::PermissionService;
use laravel::db;
use laravel::prelude::*;

use crate::models::{ChatConversation, ChatMember, ConversationKind};

pub struct Access {
    pub member: Option<ChatMember>,
    pub can_post: bool,
    pub can_manage: bool,
}

impl Access {
    /// What this person may do here, or 404 so that nobody learns a conversation exists.
    pub async fn of(user: &User, conversation: &ChatConversation) -> laravel::Result<Self> {
        Self::find(user, conversation).await?.or_abort(404)
    }

    pub async fn posting(user: &User, conversation: &ChatConversation) -> laravel::Result<ChatMember> {
        let access = Self::of(user, conversation).await?;
        match access.member {
            Some(member) if access.can_post => Ok(member),
            _ => Err(laravel::abort_with(403, "Join this conversation to write in it.")),
        }
    }

    pub async fn managing(user: &User, conversation: &ChatConversation) -> laravel::Result<Self> {
        let access = Self::of(user, conversation).await?;
        if !access.can_manage {
            return Err(laravel::abort_with(403, "Only a channel owner can do this."));
        }
        Ok(access)
    }

    pub async fn find(user: &User, conversation: &ChatConversation) -> laravel::Result<Option<Self>> {
        if user.is_agent() || user.suspended_at.is_some() {
            return Ok(None);
        }
        let Some(role) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(conversation.organization_id)
                & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        .map(|member| member.role)
        .filter(|role| !role.is_guest()) else {
            return Ok(None);
        };
        let member =
            ChatMember::first_where(ChatMember::conversation_id.eq(conversation.id) & ChatMember::user_id.eq(user.id))
                .await?;

        let can_manage = match conversation.kind {
            ConversationKind::Project => {
                let project = Project::find_or_fail(conversation.project_id.or_abort(404)?).await?;
                if !PermissionService::can_project(user, &project, ProjectPermission::BrowseProjects).await? {
                    return Ok(None);
                }
                PermissionService::can_project(user, &project, ProjectPermission::AdministerProjects).await?
            }
            ConversationKind::Public => role.is_admin() || is_owner(user.id, conversation).await?,
            ConversationKind::Private if member.is_some() => is_owner(user.id, conversation).await?,
            ConversationKind::Direct | ConversationKind::Group if member.is_some() => false,
            _ => return Ok(None),
        };

        Ok(Some(Self {
            can_post: member.is_some() && conversation.archived_at.is_none(),
            member,
            can_manage,
        }))
    }
}

/// Once every owner has left the organization, the member who has been there longest takes over.
async fn is_owner(user_id: u64, conversation: &ChatConversation) -> laravel::Result<bool> {
    let id = conversation.id as i64;
    let organization = conversation.organization_id as i64;
    let owners = db::query!(
        "SELECT m.user_id FROM (
            SELECT cm.user_id, cm.role, cm.id, bool_or(cm.role = 'owner') OVER () AS has_owner,
                   min(cm.id) OVER () AS first_id
            FROM chat_members cm
            JOIN organization_members om ON om.user_id = cm.user_id AND om.organization_id = {organization}
            JOIN users u ON u.id = cm.user_id
            WHERE cm.conversation_id = {id} AND om.role <> 'guest' AND u.suspended_at IS NULL
         ) m
         WHERE m.role = 'owner' OR (NOT m.has_owner AND m.id = m.first_id)"
    )
    .select_as::<i64>()
    .await?;
    Ok(owners.contains(&(user_id as i64)))
}

/// Members of the organization who can use chat at all: no guests, agents or suspended accounts.
pub async fn active_people(organization_id: u64) -> laravel::Result<Vec<u64>> {
    let organization = organization_id as i64;
    let ids = db::query!(
        "SELECT u.id FROM organization_members om
         JOIN users u ON u.id = om.user_id
         WHERE om.organization_id = {organization} AND om.role <> 'guest'
           AND u.suspended_at IS NULL AND u.auth_source <> 'agent'"
    )
    .select_as::<i64>()
    .await?;
    Ok(ids.into_iter().map(|id| id as u64).collect())
}

/// Who receives what happens here: members who can still read it at this moment.
pub async fn audience(conversation: &ChatConversation) -> laravel::Result<HashSet<u64>> {
    let members: HashSet<u64> = ChatMember::query()
        .filter(ChatMember::conversation_id.eq(conversation.id))
        .pluck(ChatMember::user_id)
        .await?
        .into_iter()
        .collect();
    let active: Vec<u64> = active_people(conversation.organization_id)
        .await?
        .into_iter()
        .filter(|id| members.contains(id))
        .collect();
    allowed_by_project(conversation, active).await
}

/// Everyone who could open the conversation, member or not.
pub async fn readers(conversation: &ChatConversation) -> laravel::Result<HashSet<u64>> {
    if matches!(conversation.kind, ConversationKind::Public | ConversationKind::Project) {
        let active = active_people(conversation.organization_id).await?;
        return allowed_by_project(conversation, active).await;
    }
    audience(conversation).await
}

async fn allowed_by_project(conversation: &ChatConversation, people: Vec<u64>) -> laravel::Result<HashSet<u64>> {
    let Some(project_id) = conversation.project_id else {
        return Ok(people.into_iter().collect());
    };
    let project = Project::find_or_fail(project_id).await?;
    PermissionService::people_who_can(&project, ProjectPermission::BrowseProjects, &people).await
}
