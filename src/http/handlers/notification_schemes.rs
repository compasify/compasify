use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, invalid};
use serde::Serialize;

use crate::actions::organizations::bootstrap::{ensure_organization_metadata_defaults, ensure_user_has_organization};
use crate::models::{
    Group, NotificationChannel, NotificationEventType, NotificationRecipientType, NotificationScheme,
    NotificationSchemeRule, OrganizationPolicy, ProjectRole, User,
};

#[derive(Serialize)]
pub struct NotificationSchemeDto {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub description: Option<String>,
    pub is_default: bool,
    pub rules: Vec<NotificationSchemeRule>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreNotificationSchemeInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(500))]
    pub description: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateNotificationSchemeInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(500))]
    pub description: Sometimes<Option<String>>,
    pub add_rule: Option<AddNotificationRuleInput>,
    pub remove_rule_id: Option<u64>,
}

#[laravel::input]
pub struct AddNotificationRuleInput {
    pub event_type: NotificationEventType,
    pub recipient_type: NotificationRecipientType,
    pub recipient_id: Option<u64>,
    #[serde(default = "default_channel")]
    pub channel: NotificationChannel,
}

fn default_channel() -> NotificationChannel {
    NotificationChannel::Both
}

pub async fn index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Page> {
    let org = ensure_user_has_organization(&mut user).await?;
    ensure_organization_metadata_defaults(org.id).await?;
    let can_administer = user.can(OrganizationPolicy::manage_schemes, &org).await?;

    let schemes = NotificationScheme::query()
        .filter(NotificationScheme::organization_id.eq(org.id))
        .with(NotificationScheme::rules)
        .order_by(NotificationScheme::id)
        .get()
        .await?;

    let scheme_dtos: Vec<NotificationSchemeDto> = schemes
        .into_iter()
        .map(|s| NotificationSchemeDto {
            id: s.id,
            organization_id: s.organization_id,
            name: s.name,
            description: s.description,
            is_default: s.is_default,
            rules: s.rules.to_vec(),
        })
        .collect();

    let roles = ProjectRole::query()
        .filter(ProjectRole::organization_id.eq(org.id))
        .order_by(ProjectRole::name)
        .get()
        .await?;

    let groups = Group::query()
        .filter(Group::organization_id.eq(org.id))
        .order_by(Group::name)
        .get()
        .await?;

    Ok(inertia::render(
        "Organizations/NotificationSchemes",
        props! {
            "organization" => org,
            "schemes" => scheme_dtos,
            "roles" => roles,
            "groups" => groups,
            "canAdminister" => can_administer,
        },
    ))
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreNotificationSchemeInput>,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let scheme = create!(NotificationScheme {
        organization_id: org.id,
        name: input.name.trim(),
        description: input.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        is_default: false,
    })
    .await?;

    inertia::flash("toast", format!("Notification scheme '{}' created.", scheme.name))?;
    Ok(Redirect::back())
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    mut scheme: NotificationScheme,
    Valid(input): Valid<UpdateNotificationSchemeInput>,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    if scheme.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    db::transaction(async |_| {
        if let Sometimes::Present(name) = &input.name {
            update!(scheme { name: name.trim() }).await?;
        }
        if let Sometimes::Present(desc) = &input.description {
            update!(scheme {
                description: desc.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            })
            .await?;
        }
        if let Some(rule) = &input.add_rule {
            let exists = NotificationSchemeRule::query()
                .filter(
                    NotificationSchemeRule::notification_scheme_id.eq(scheme.id)
                        & NotificationSchemeRule::event_type.eq(rule.event_type)
                        & NotificationSchemeRule::recipient_type.eq(rule.recipient_type)
                        & match rule.recipient_id {
                            Some(rid) => NotificationSchemeRule::recipient_id.eq(rid),
                            None => NotificationSchemeRule::recipient_id.is_null(),
                        },
                )
                .exists()
                .await?;
            if !exists {
                create!(NotificationSchemeRule {
                    notification_scheme_id: scheme.id,
                    event_type: rule.event_type,
                    recipient_type: rule.recipient_type,
                    recipient_id: rule.recipient_id,
                    channel: rule.channel,
                })
                .await?;
            }
        }
        if let Some(remove_id) = input.remove_rule_id
            && let Some(rule) = NotificationSchemeRule::first_where(
                NotificationSchemeRule::id.eq(remove_id) & NotificationSchemeRule::notification_scheme_id.eq(scheme.id),
            )
            .await?
        {
            rule.delete().await?;
        }
        Ok(())
    })
    .await?;

    inertia::flash("toast", "Notification scheme updated.")?;
    Ok(Redirect::back())
}

pub async fn destroy(
    Authenticated(mut user): Authenticated<User>,
    scheme: NotificationScheme,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    if scheme.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    if scheme.is_default {
        invalid!(scheme => "The default notification scheme cannot be deleted.");
    }

    scheme.delete().await?;
    inertia::flash("toast", "Notification scheme deleted.")?;
    Ok(Redirect::back())
}
