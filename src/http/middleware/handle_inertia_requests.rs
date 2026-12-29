use std::collections::{HashMap, HashSet};

use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use serde::Serialize;
use serde_json::Value;

use crate::actions::organizations::bootstrap::find_user_active_organization;
use crate::config::modules::ModulesConfig;
use crate::config::services::{OAuthConfig, SocialPolicyConfig};
use crate::models::{
    Board, BoardColumn, Issue, Notification, OrgRole, Organization, OrganizationInvitation, OrganizationMember,
    OrganizationPolicy, Project, ProjectFavorite, ProjectPolicy, ProjectTeam, ProjectTemplate, SystemSetting,
    TeamMember, User, WorkflowScheme,
};
use crate::services::oauth;
use crate::services::permissions::PermissionService;
use crate::services::plugin_registry::PluginService;

pub struct HandleInertiaRequests;

#[derive(Serialize)]
struct OrgSummaryProp {
    id: u64,
    name: String,
    slug: String,
    role: OrgRole,
    icon_url: Option<String>,
}

#[derive(Serialize)]
struct NavProjectProp {
    id: u64,
    key: String,
    name: String,
    template: ProjectTemplate,
    avatar_color: String,
    avatar_url: Option<String>,
    blueprint_key: Option<String>,
    enabled_views: Value,
    is_starred: bool,
}

#[derive(Serialize)]
pub struct ProjectTeamMiniDto {
    pub id: u64,
    pub name: String,
    pub handle: String,
    pub avatar_color: String,
    pub member_count: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectContextProp {
    pub preferences: serde_json::Value,
    pub project_id: u64,
    pub is_starred: bool,
    pub can_administer: bool,
    pub contributing_teams: Vec<ProjectTeamMiniDto>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OnboardingProp {
    dismissed: bool,
    completed_count: usize,
    total_count: usize,
    items: Vec<OnboardingItemProp>,
}

#[derive(Serialize)]
struct OnboardingItemProp {
    key: &'static str,
    completed: bool,
    href: String,
}

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let config = laravel::config();
        let oauth_cfg = config.section::<OAuthConfig>();
        let policy_cfg = config.section::<SocialPolicyConfig>();
        let status = request
            .session()
            .ok()
            .and_then(|session| session.get::<String>("status"));

        let has_users = User::query().exists().await?;
        let needs_setup = !has_users;

        let user: Option<User> = request.user().await?;

        let system_setting = SystemSetting::find(1).await?;
        let default_locale = system_setting
            .as_ref()
            .map(SystemSetting::normalized_default_locale)
            .unwrap_or("en");
        let default_theme = system_setting
            .as_ref()
            .map(SystemSetting::normalized_default_theme)
            .unwrap_or("system");
        let default_ui_density = system_setting
            .as_ref()
            .map(SystemSetting::normalized_default_ui_density)
            .unwrap_or("comfortable");

        let cookie_locale = request.cookie("locale");
        let cookie_theme = request.cookie("theme");
        let cookie_density = request.cookie("density");

        let locale = user
            .as_ref()
            .map(|u| u.locale.as_str())
            .or(cookie_locale.as_deref())
            .filter(|l| *l == "en" || *l == "vi")
            .unwrap_or(default_locale)
            .to_owned();

        let theme = user
            .as_ref()
            .map(|u| u.theme.as_str())
            .or(cookie_theme.as_deref())
            .filter(|t| *t == "light" || *t == "dark" || *t == "system")
            .unwrap_or(default_theme)
            .to_owned();

        let ui_density = user
            .as_ref()
            .map(|u| u.ui_density.as_str())
            .or(cookie_density.as_deref())
            .filter(|d| *d == "comfortable" || *d == "compact")
            .unwrap_or(default_ui_density)
            .to_owned();

        let effective_providers = oauth::load_all_effective_providers(oauth_cfg, policy_cfg).await?;
        let find_provider = |slug: &str| effective_providers.iter().find(|p| p.slug == slug);
        let google_p = find_provider("google");
        let github_p = find_provider("github");
        let microsoft_p = find_provider("microsoft");

        let google_visible = google_p.is_some_and(|p| p.runtime_mode.is_visible());
        let github_visible = github_p.is_some_and(|p| p.runtime_mode.is_visible());
        let microsoft_visible = microsoft_p.is_some_and(|p| p.runtime_mode.is_visible());

        let microsoft_tenant_kind = microsoft_p
            .map(|p| match p.microsoft_tenant.trim().to_ascii_lowercase().as_str() {
                "common" | "" => "common",
                "organizations" => "organizations",
                "consumers" => "consumers",
                _ => "single_tenant",
            })
            .unwrap_or("common");

        let oauth_providers = serde_json::json!({
            "google": google_visible,
            "github": github_visible,
            "microsoft": microsoft_visible,
            "providers": {
                "google": {
                    "enabled": google_visible,
                    "mode": google_p.map(|p| p.runtime_mode.as_str()).unwrap_or("disabled"),
                },
                "github": {
                    "enabled": github_visible,
                    "mode": github_p.map(|p| p.runtime_mode.as_str()).unwrap_or("disabled"),
                },
                "microsoft": {
                    "enabled": microsoft_visible,
                    "mode": microsoft_p.map(|p| p.runtime_mode.as_str()).unwrap_or("disabled"),
                    "tenant": microsoft_tenant_kind,
                },
            },
        });

        let can_create_project;
        let (
            auth_prop,
            nav_projects,
            starred_project_ids,
            project_context,
            can_access_admin,
            onboarding,
            plugin_sidebar_tabs,
        ) = if let Some(ref u) = user {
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
                    icon_url: m
                        .organization
                        .icon_path
                        .as_ref()
                        .map(|_| format!("/organizations/{}/logo", m.organization.id)),
                })
                .collect();

            let active_org_prop = active_org.as_ref().and_then(|ao| {
                orgs.iter().find(|o| o.id == ao.id).map(|o| OrgSummaryProp {
                    id: o.id,
                    name: o.name.clone(),
                    slug: o.slug.clone(),
                    role: o.role,
                    icon_url: o.icon_url.clone(),
                })
            });

            let is_guest = active_org_prop.as_ref().is_some_and(|o| o.role.is_guest());

            let (nav_projects, starred_project_ids, project_context, can_access_admin, onboarding, plugin_sidebar_tabs) =
                if is_guest {
                    can_create_project = false;
                    (Vec::new(), Vec::new(), None, false, None, Vec::new())
                } else {
                    let can_access_admin = active_org_prop.as_ref().is_some_and(|o| o.role.is_admin());
                    can_create_project = if let Some(ref org) = active_org {
                        u.can(OrganizationPolicy::create_project, org).await?
                    } else {
                        false
                    };

                    let projects = if let Some(ref ao) = active_org {
                        PermissionService::browsable_projects(u, ao.id).await?
                    } else {
                        Vec::new()
                    };

                    let starred_project_ids = ProjectFavorite::user_starred_project_ids(u.id).await?;
                    let starred_set: HashSet<u64> = starred_project_ids.iter().copied().collect();

                    let request_project = resolve_project_for_request(request, active_org.as_ref()).await?;
                    let plugin_sidebar_tabs = if let Some(ref proj) = request_project {
                        PluginService::resolve_project_sidebar_tabs(u, proj).await?
                    } else {
                        Vec::new()
                    };
                    let project_context = if let Some(ref proj) = request_project {
                        build_project_context(u, proj, &starred_set).await?
                    } else {
                        None
                    };

                    let onboarding = if let Some(ref ao) = active_org {
                        Some(build_onboarding_prop(u, ao, &projects, can_create_project).await?)
                    } else {
                        None
                    };

                    let nav_projects: Vec<NavProjectProp> = projects
                        .into_iter()
                        .map(|p| {
                            let avatar_url = p.avatar_url();
                            NavProjectProp {
                                is_starred: starred_set.contains(&p.id),
                                id: p.id,
                                key: p.key,
                                name: p.name,
                                template: p.template,
                                avatar_url,
                                avatar_color: p.avatar_color,
                                blueprint_key: p.blueprint_key,
                                enabled_views: p.enabled_views,
                            }
                        })
                        .collect();

                    (
                        nav_projects,
                        starred_project_ids,
                        project_context,
                        can_access_admin,
                        onboarding,
                        plugin_sidebar_tabs,
                    )
                };

            let unread_notifications_count = Notification::unread_count(u.id).await?;

            (
                serde_json::json!({
                    "user": u.to_summary(),
                    "activeOrganization": active_org_prop,
                    "organizations": orgs,
                    "unreadNotificationsCount": unread_notifications_count,
                    "disabledOrganizationsCount": compasify_core::services::organization_lifecycle::disabled_owned_count(u.id).await?,
                    "isGuest": is_guest,
                }),
                nav_projects,
                starred_project_ids,
                project_context,
                can_access_admin,
                onboarding,
                plugin_sidebar_tabs,
            )
        } else {
            can_create_project = false;
            (
                serde_json::json!({
                    "user": serde_json::Value::Null,
                    "activeOrganization": serde_json::Value::Null,
                    "organizations": [],
                    "unreadNotificationsCount": 0,
                    "disabledOrganizationsCount": 0,
                    "isGuest": false,
                }),
                Vec::new(),
                Vec::new(),
                None,
                false,
                None,
                Vec::new(),
            )
        };

        let app_name = system_setting
            .as_ref()
            .map(SystemSetting::effective_app_name)
            .unwrap_or_else(|| config.app.name.clone());

        let guides_url = system_setting
            .as_ref()
            .map(SystemSetting::effective_guides_url)
            .unwrap_or_else(|| {
                std::env::var("GUIDES_URL")
                    .ok()
                    .map(|value| value.trim().trim_end_matches('/').to_owned())
                    .filter(|value| !value.is_empty())
                    .unwrap_or_else(|| "https://docs.compasify.com".to_owned())
            });

        let system_branding = match system_setting.as_ref() {
            Some(s) => serde_json::json!({
                "appName": app_name,
                "tagline": s.app_tagline,
                "logoLightUrl": s.logo_light_url(),
                "logoDarkUrl": s.logo_dark_url(),
                "logoMarkUrl": s.logo_mark_url(),
                "faviconUrl": s.favicon_url(),
                "brandAccentColor": s.brand_accent_color,
                "loginWelcomeMessage": s.login_welcome_message,
                "showPoweredBy": s.show_powered_by,
                "supportUrl": s.support_url,
                "supportEmail": s.support_email,
                "termsUrl": s.terms_url,
                "privacyUrl": s.privacy_url,
                "defaultTimezone": s.normalized_default_timezone(),
                "defaultWeekStart": s.normalized_default_week_start(),
                "allowPublicRegistration": s.allow_public_registration,
                "allowPasswordLogin": s.allow_password_login,
                "maintenanceMode": s.maintenance_mode,
                "maintenanceMessage": s.maintenance_message,
            }),
            None => serde_json::json!({
                "appName": app_name,
                "tagline": Value::Null,
                "logoLightUrl": Value::Null,
                "logoDarkUrl": Value::Null,
                "logoMarkUrl": Value::Null,
                "faviconUrl": Value::Null,
                "brandAccentColor": Value::Null,
                "loginWelcomeMessage": Value::Null,
                "showPoweredBy": true,
                "supportUrl": Value::Null,
                "supportEmail": Value::Null,
                "termsUrl": Value::Null,
                "privacyUrl": Value::Null,
                "defaultTimezone": "UTC",
                "defaultWeekStart": "monday",
                "allowPublicRegistration": true,
                "allowPasswordLogin": true,
                "maintenanceMode": false,
                "maintenanceMessage": Value::Null,
            }),
        };

        let system_announcement = match system_setting.as_ref() {
            Some(s) => serde_json::json!({
                "enabled": s.announcement_enabled && s.announcement_message.as_deref().is_some_and(|m| !m.trim().is_empty()),
                "level": s.announcement_level,
                "message": s.announcement_message,
                "linkUrl": s.announcement_link_url,
                "linkLabel": s.announcement_link_label,
                "dismissible": s.announcement_dismissible,
            }),
            None => serde_json::json!({
                "enabled": false,
                "level": "info",
                "message": Value::Null,
                "linkUrl": Value::Null,
                "linkLabel": Value::Null,
                "dismissible": true,
            }),
        };

        Ok(props! {
            "appName" => app_name,
            "enabledModules" => &config.section::<ModulesConfig>().enabled,
            "guidesUrl" => guides_url,
            "systemBranding" => system_branding,
            "systemAnnouncement" => system_announcement,
            "locale" => locale,
            "theme" => theme,
            "uiDensity" => ui_density,
            "canAccessAdmin" => can_access_admin,
            "canCreateProject" => can_create_project,
            "needsSetup" => needs_setup,
            "onboarding" => onboarding,
            "status" => status,
            "oauthProviders" => oauth_providers,
            "auth" => auth_prop,
            "navProjects" => nav_projects,
            "starredProjectIds" => starred_project_ids,
            "projectContext" => project_context,
            "pluginSidebarTabs" => plugin_sidebar_tabs,
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }

    fn configure(&self, config: inertia::Config) -> inertia::Config {
        config.encrypt_history(true)
    }
}

async fn resolve_project_for_request(
    request: &Request,
    active_org: Option<&Organization>,
) -> laravel::Result<Option<Project>> {
    let Some(org) = active_org else {
        return Ok(None);
    };
    let path = request.path();
    let Some(rest) = path.strip_prefix("/projects/") else {
        return Ok(None);
    };
    let Some(id_segment) = rest.split('/').next() else {
        return Ok(None);
    };
    let Ok(project_id) = id_segment.parse::<u64>() else {
        return Ok(None);
    };
    Project::first_where(Project::id.eq(project_id) & Project::organization_id.eq(org.id)).await
}

async fn build_project_context(
    user: &User,
    project: &Project,
    starred_set: &HashSet<u64>,
) -> laravel::Result<Option<ProjectContextProp>> {
    if !user.can(ProjectPolicy::browse, project).await? {
        return Ok(None);
    }

    let can_administer = user.can(ProjectPolicy::administer, project).await?;
    let links = ProjectTeam::query()
        .filter(ProjectTeam::project_id.eq(project.id) & ProjectTeam::organization_id.eq(project.organization_id))
        .with(ProjectTeam::team)
        .get()
        .await?;

    let team_ids: Vec<u64> = links.iter().map(|l| l.team_id).collect();
    let mut member_counts: HashMap<u64, usize> = HashMap::new();
    if !team_ids.is_empty() {
        let member_team_ids: Vec<u64> = TeamMember::query()
            .filter(TeamMember::team_id.is_in(&team_ids))
            .pluck(TeamMember::team_id)
            .await?;
        for tid in member_team_ids {
            *member_counts.entry(tid).or_insert(0) += 1;
        }
    }

    let mut contributing_teams: Vec<ProjectTeamMiniDto> = links
        .into_iter()
        .map(|l| ProjectTeamMiniDto {
            id: l.team.id,
            name: l.team.name.clone(),
            handle: l.team.handle.clone(),
            avatar_color: l.team.avatar_color.clone(),
            member_count: member_counts.get(&l.team.id).copied().unwrap_or(0),
        })
        .collect();
    contributing_teams.sort_by(|a, b| a.name.cmp(&b.name));

    Ok(Some(ProjectContextProp {
        preferences: crate::http::handlers::project_preferences::load(user, project).await?,
        project_id: project.id,
        is_starred: starred_set.contains(&project.id),
        can_administer,
        contributing_teams,
    }))
}

async fn build_onboarding_prop(
    user: &User,
    org: &Organization,
    projects: &[Project],
    can_create_project: bool,
) -> laravel::Result<OnboardingProp> {
    let dismissed = user
        .onboarding_state
        .get("dismissed")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let manual_steps: HashSet<&str> = user
        .onboarding_state
        .get("completed_steps")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();

    let first_project_id = projects.first().map(|p| p.id);
    let project_ids: Vec<u64> = projects.iter().map(|p| p.id).collect();

    let has_project = !projects.is_empty();
    let has_issue = if project_ids.is_empty() {
        false
    } else {
        Issue::query()
            .filter(Issue::project_id.is_in(&project_ids))
            .exists()
            .await?
    };

    let member_count = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id))
        .count()
        .await?;
    let has_invitation = if member_count > 1 {
        true
    } else {
        OrganizationInvitation::query()
            .filter(OrganizationInvitation::organization_id.eq(org.id))
            .exists()
            .await?
    };

    let customized_board = if project_ids.is_empty() {
        false
    } else {
        let default_wf_scheme_id = WorkflowScheme::first_where(
            WorkflowScheme::organization_id.eq(org.id) & WorkflowScheme::is_default.eq(true),
        )
        .await?
        .map(|s| s.id);

        let non_default_wf = projects
            .iter()
            .any(|p| p.workflow_scheme_id.is_some() && p.workflow_scheme_id != default_wf_scheme_id);

        if non_default_wf {
            true
        } else {
            let boards = Board::query()
                .filter(Board::project_id.is_in(&project_ids))
                .with(Board::columns)
                .get()
                .await?;
            boards.iter().any(|b| {
                b.columns.len() != 3
                    || b.columns
                        .iter()
                        .any(|c: &BoardColumn| c.min_wip.is_some() || c.max_wip.is_some())
            })
        }
    };

    let fallback_href = if can_create_project {
        "/projects/create"
    } else {
        "/projects"
    };
    let board_href = first_project_id
        .map(|pid| format!("/projects/{pid}/board"))
        .unwrap_or_else(|| fallback_href.to_owned());
    let board_settings_href = first_project_id
        .map(|pid| format!("/projects/{pid}/board/settings"))
        .unwrap_or_else(|| fallback_href.to_owned());

    let mut items = vec![
        OnboardingItemProp {
            key: "create_org",
            completed: true,
            href: "/organizations/settings".to_owned(),
        },
        OnboardingItemProp {
            key: "create_issue",
            completed: has_issue || manual_steps.contains("create_issue"),
            href: board_href,
        },
        OnboardingItemProp {
            key: "invite_teammate",
            completed: member_count > 1 || has_invitation || manual_steps.contains("invite_teammate"),
            href: "/organizations/members".to_owned(),
        },
        OnboardingItemProp {
            key: "customize_board",
            completed: customized_board || manual_steps.contains("customize_board"),
            href: board_settings_href,
        },
    ];
    if can_create_project {
        items.insert(
            1,
            OnboardingItemProp {
                key: "create_project",
                completed: has_project || manual_steps.contains("create_project"),
                href: "/projects/create".to_owned(),
            },
        );
    }

    let completed_count = items.iter().filter(|item| item.completed).count();
    let total_count = items.len();

    Ok(OnboardingProp {
        dismissed,
        completed_count,
        total_count,
        items,
    })
}
