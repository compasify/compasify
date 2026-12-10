use laravel::auth::social::Provider;
use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use serde::Serialize;

use crate::actions::organizations::bootstrap::find_user_active_organization;
use crate::config::services::OAuthConfig;
use crate::models::{Notification, OrgRole, OrganizationMember, ProjectTemplate, User};
use crate::services::oauth::{self, OAuthMode};
use crate::services::permissions::PermissionService;

pub struct HandleInertiaRequests;

#[derive(Serialize)]
struct OrgSummaryProp {
    id: u64,
    name: String,
    slug: String,
    role: OrgRole,
}

#[derive(Serialize)]
struct NavProjectProp {
    id: u64,
    key: String,
    name: String,
    template: ProjectTemplate,
    avatar_color: String,
}

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let config = laravel::config();
        let oauth_cfg = config.section::<OAuthConfig>();
        let status = request
            .session()
            .ok()
            .and_then(|session| session.get::<String>("status"));

        let user: Option<User> = request.user().await?;

        let cookie_locale = request.cookie("locale");
        let cookie_theme = request.cookie("theme");

        let locale = user
            .as_ref()
            .map(|u| u.locale.as_str())
            .or(cookie_locale.as_deref())
            .filter(|l| *l == "en" || *l == "vi")
            .unwrap_or("en")
            .to_owned();

        let theme = user
            .as_ref()
            .map(|u| u.theme.as_str())
            .or(cookie_theme.as_deref())
            .filter(|t| *t == "light" || *t == "dark" || *t == "system")
            .unwrap_or("system")
            .to_owned();

        let stub_mode = oauth::resolve_mode(&Provider::GOOGLE, oauth_cfg) == OAuthMode::Stub
            || oauth::resolve_mode(&Provider::GITHUB, oauth_cfg) == OAuthMode::Stub
            || oauth::resolve_mode(&Provider::MICROSOFT, oauth_cfg) == OAuthMode::Stub;

        let oauth_providers = serde_json::json!({
            "google": true,
            "github": true,
            "microsoft": true,
            "stubMode": stub_mode,
        });

        let (auth_prop, nav_projects) = if let Some(ref u) = user {
            let active_org = find_user_active_organization(u).await?;
            let memberships = OrganizationMember::query()
                .filter(OrganizationMember::user_id.eq(u.id))
                .with(OrganizationMember::organization)
                .get()
                .await?;

            let orgs: Vec<OrgSummaryProp> = memberships
                .into_iter()
                .map(|m| OrgSummaryProp {
                    id: m.organization.id,
                    name: m.organization.name.clone(),
                    slug: m.organization.slug.clone(),
                    role: m.role,
                })
                .collect();

            let active_org_prop = active_org.as_ref().and_then(|ao| {
                orgs.iter().find(|o| o.id == ao.id).map(|o| OrgSummaryProp {
                    id: o.id,
                    name: o.name.clone(),
                    slug: o.slug.clone(),
                    role: o.role,
                })
            });

            let projects = if let Some(ref ao) = active_org {
                PermissionService::browsable_projects(u, ao.id).await?
            } else {
                Vec::new()
            };
            let nav_projects: Vec<NavProjectProp> = projects
                .into_iter()
                .map(|p| NavProjectProp {
                    id: p.id,
                    key: p.key,
                    name: p.name,
                    template: p.template,
                    avatar_color: p.avatar_color,
                })
                .collect();

            let unread_notifications_count = Notification::query()
                .filter(Notification::user_id.eq(u.id) & Notification::read_at.is_null())
                .count()
                .await?;

            (
                serde_json::json!({
                    "user": u.to_summary(),
                    "activeOrganization": active_org_prop,
                    "organizations": orgs,
                    "unreadNotificationsCount": unread_notifications_count,
                }),
                nav_projects,
            )
        } else {
            (
                serde_json::json!({
                    "user": serde_json::Value::Null,
                    "activeOrganization": serde_json::Value::Null,
                    "organizations": [],
                    "unreadNotificationsCount": 0,
                }),
                Vec::new(),
            )
        };

        Ok(props! {
            "appName" => config.app.name.clone(),
            "locale" => locale,
            "theme" => theme,
            "status" => status,
            "oauthProviders" => oauth_providers,
            "auth" => auth_prop,
            "navProjects" => nav_projects,
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }

    fn configure(&self, config: inertia::Config) -> inertia::Config {
        config.encrypt_history(true)
    }
}
