use compasify_core::models::{Project, ProjectPolicy, User};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::events::ChatChange;
use crate::models::{ChatConversation, ChatRole};
use crate::services::conversations;
use crate::services::delivery::{about_conversation, announce};

/// The channel of a project, or whether this person may turn it on.
pub async fn show(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let channel = ChatConversation::first_where(ChatConversation::project_id.eq(project.id)).await?;
    Ok(Json(json!({
        "conversation_id": channel.map(|channel| channel.id),
        "can_create": user.can(ProjectPolicy::update, &project).await?,
    })))
}

pub async fn store(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::update, &project).await?;
    let channel = conversations::of_project(&project, &user).await?;
    conversations::add(&channel, user.id, ChatRole::Owner).await?;
    announce(about_conversation(ChatChange::Conversation, &channel), [user.id]).await;
    Ok(Json(json!({ "conversation_id": channel.id })))
}
