use laravel::auth::Auth;
use laravel::cookie::Cookie;
use laravel::db;
use laravel::hash::Password;
use laravel::http::UploadedFile;
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::storage;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::{create_organization_with_defaults, find_user_active_organization};
use crate::actions::organizations::invite::{CreateInvitationParams, create_invitation};
use crate::actions::projects::from_template::{CreateProjectFromTemplateParams, create_project_from_template};
use crate::models::{
    DefaultAssignee, OrgRole, Organization, OrganizationMember, OrganizationPolicy, ProjectAccessLevel,
    ProjectTemplate, User,
};
use crate::support::project_blueprints;

#[laravel::query]
pub struct SetupShowQuery {
    pub step: Option<i64>,
}

#[laravel::input]
#[validate(anyone)]
pub struct SetupAdminInput {
    #[validate(required, max_length(255))]
    pub name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    pub email: String,
    #[validate(required, password, confirmed)]
    pub password: Password,
    #[serde(default = "default_locale")]
    #[validate(one_of("en", "vi"))]
    pub locale: String,
    #[serde(default = "default_theme")]
    #[validate(one_of("light", "dark", "system"))]
    pub theme: String,
}

fn default_locale() -> String {
    "en".to_owned()
}

fn default_theme() -> String {
    "system".to_owned()
}

#[laravel::input]
#[validate(authenticated)]
pub struct SetupOrgInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(80), alpha_dash)]
    pub slug: Option<String>,
    #[validate(image, max_kilobytes(2048))]
    pub logo: Option<UploadedFile>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SetupDirectoryInput {
    #[validate(required, one_of("local", "ldap_oidc_later"))]
    pub user_source: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SetupProjectInput {
    #[serde(default)]
    pub skip: bool,
    #[validate(max_length(120))]
    pub name: Option<String>,
    #[transform(uppercase)]
    #[validate(max_length(10))]
    pub key: Option<String>,
    #[validate(max_length(1000))]
    pub description: Option<String>,
    pub blueprint_key: Option<String>,
    pub access_level: Option<ProjectAccessLevel>,
    pub seed_sample_data: Option<bool>,
    #[validate(max_length(24))]
    pub avatar_color: Option<String>,
    pub base_template: Option<ProjectTemplate>,
    pub template: Option<ProjectTemplate>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SetupInviteInput {
    #[serde(default)]
    pub emails: Vec<String>,
    #[serde(default)]
    pub create_invite_link: bool,
    #[serde(default)]
    pub finish: bool,
}

pub async fn show(auth: Auth<User>, Query(query): Query<SetupShowQuery>) -> laravel::Result<Response> {
    let has_users = User::query().exists().await?;
    if !has_users {
        return Ok(inertia::render(
            "Setup/Wizard",
            props! {
                "step" => 1,
                "organization" => Value::Null,
                "iconUrl" => Value::Null,
                "blueprints" => project_blueprints::all_builtin_blueprint_dtos(),
                "setupState" => json!({
                    "user_source": "local",
                    "created_project_id": Value::Null,
                }),
            },
        )
        .into_response());
    }

    let Some(user) = auth.user().await? else {
        return Ok(Redirect::to("/login").into_response());
    };

    let Some(org) = find_user_active_organization(&user).await? else {
        return Ok(Redirect::to("/your-work").into_response());
    };

    let in_progress = org
        .settings
        .get("setup_in_progress")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !in_progress {
        return Ok(Redirect::to("/your-work").into_response());
    }

    let member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?;
    if !member.is_some_and(|m| m.role == OrgRole::Owner) {
        return Ok(Redirect::to("/your-work").into_response());
    }

    let max_step = org
        .settings
        .get("setup_step")
        .and_then(Value::as_i64)
        .unwrap_or(2)
        .clamp(2, 5);
    let step = query.step.unwrap_or(max_step).clamp(2, 5).min(max_step);

    let icon_url = org
        .icon_path
        .as_ref()
        .map(|_| format!("/organizations/{}/logo", org.id));
    let blueprints = project_blueprints::merged_blueprints_dto(org.id).await?;
    let setup_state = org.settings.clone();

    Ok(inertia::render(
        "Setup/Wizard",
        props! {
            "step" => step,
            "organization" => org,
            "iconUrl" => icon_url,
            "blueprints" => blueprints,
            "setupState" => setup_state,
        },
    )
    .into_response())
}

pub async fn store_admin(auth: Auth<User>, Valid(input): Valid<SetupAdminInput>) -> laravel::Result<Redirect> {
    let locale = input.locale.clone();
    let theme = input.theme.clone();

    let user = db::transaction(async |tx| {
        tx.query("SELECT pg_advisory_xact_lock(74690001)").statement().await?;

        if User::query().exists().await? {
            return Err(laravel::abort(403));
        }

        let mut user = create!(User {
            name: input.name.trim(),
            email: &input.email,
            email_verified_at: Some(laravel::now()),
            password: &input.password,
            timezone: "UTC",
            locale: &locale,
            theme: &theme,
            auth_source: "local",
            is_super_admin: true,
        })
        .await?;

        let first_name = user.name.split_whitespace().next().unwrap_or("Compasify");
        let org_name = format!("{first_name}'s Workspace");
        let mut org = create_organization_with_defaults(&user, &org_name, None).await?;

        let initial_settings = json!({
            "setup_in_progress": true,
            "setup_step": 2,
            "user_source": "local",
            "created_project_id": Value::Null,
        });
        update!(org {
            settings: initial_settings,
        })
        .await?;

        update!(user {
            active_organization_id: Some(org.id),
        })
        .await?;

        Ok(user)
    })
    .await?;

    auth.login(&user).await?;

    let locale_cookie = Cookie::new("locale", &locale).http_only(false).forever();
    let theme_cookie = Cookie::new("theme", &theme).http_only(false).forever();

    Ok(Redirect::to("/setup?step=2")
        .with_cookie(locale_cookie)
        .with_cookie(theme_cookie))
}

pub async fn store_organization(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<SetupOrgInput>,
) -> laravel::Result<Redirect> {
    let mut org = require_setup_org(&mut user).await?;

    let trimmed_name = input.name.trim().to_owned();
    let next_slug = if let Some(raw_slug) = input.slug.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let normalized = raw_slug.to_lowercase();
        let taken = Organization::query()
            .filter(Organization::slug.eq(&normalized) & Organization::id.ne(org.id))
            .exists()
            .await?;
        if taken {
            invalid!(slug => "This organization slug is already taken.");
        }
        Some(normalized)
    } else {
        None
    };

    if let Some(logo_file) = input.logo {
        let ext = logo_file.extension().unwrap_or("png");
        let filename = format!("{}-{}.{ext}", org.id, laravel::str::random(8));
        let new_path = logo_file.store_as("org-logos", &filename).disk("local").await?;

        if let Some(old_path) = org.icon_path.clone()
            && old_path != new_path
        {
            let _ = storage::disk("local")?.delete(&old_path).await;
        }

        update!(org {
            icon_path: Some(new_path),
        })
        .await?;
    }

    let mut settings = org.settings.as_object().cloned().unwrap_or_default();
    let next_step = settings.get("setup_step").and_then(Value::as_i64).unwrap_or(2).max(3);
    settings.insert("setup_step".to_owned(), json!(next_step));

    update!(org {
        name: &trimmed_name,
        settings: Value::Object(settings),
    })
    .await?;

    if let Some(slug) = next_slug {
        update!(org { slug: &slug }).await?;
    }

    Ok(Redirect::to("/setup?step=3"))
}

pub async fn store_directory(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<SetupDirectoryInput>,
) -> laravel::Result<Redirect> {
    let mut org = require_setup_org(&mut user).await?;

    let mut settings = org.settings.as_object().cloned().unwrap_or_default();
    let next_step = settings.get("setup_step").and_then(Value::as_i64).unwrap_or(3).max(4);
    settings.insert("user_source".to_owned(), json!(input.user_source));
    settings.insert("setup_step".to_owned(), json!(next_step));

    update!(org {
        settings: Value::Object(settings),
    })
    .await?;

    Ok(Redirect::to("/setup?step=4"))
}

pub async fn store_project(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<SetupProjectInput>,
) -> laravel::Result<Redirect> {
    let mut org = require_setup_org(&mut user).await?;
    user.authorize(OrganizationPolicy::create_project, &org).await?;

    let mut settings = org.settings.as_object().cloned().unwrap_or_default();

    if !input.skip {
        let name = input
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let Some(name) = name else {
            invalid!(name => "The project name field is required.");
        };

        let key = input
            .key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_uppercase());
        let Some(key) = key else {
            invalid!(key => "The project key field is required.");
        };
        if key.len() < 2 || key.len() > 10 || !key.chars().all(|c| c.is_ascii_alphanumeric()) {
            invalid!(key => "Project key must be 2–10 alphanumeric characters.");
        }

        let bp_key = input
            .blueprint_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("software_scrum");

        let project = create_project_from_template(CreateProjectFromTemplateParams {
            organization: &org,
            creator: &user,
            key: &key,
            name: &name,
            description: input.description.as_deref(),
            blueprint_key: bp_key,
            template_override: input.base_template.or(input.template),
            access_level: input.access_level.unwrap_or(ProjectAccessLevel::Open),
            lead_id: Some(user.id),
            default_assignee: DefaultAssignee::Unassigned,
            avatar_color: input.avatar_color.as_deref(),
            permission_scheme_id: None,
            category_id: None,
            notification_scheme_id: None,
            seed_sample_data: input.seed_sample_data.unwrap_or(false),
        })
        .await?;

        settings.insert("created_project_id".to_owned(), json!(project.id));
    }

    let next_step = settings.get("setup_step").and_then(Value::as_i64).unwrap_or(4).max(5);
    settings.insert("setup_step".to_owned(), json!(next_step));

    update!(org {
        settings: Value::Object(settings),
    })
    .await?;

    Ok(Redirect::to("/setup?step=5"))
}

pub async fn store_invite(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<SetupInviteInput>,
) -> laravel::Result<Redirect> {
    let mut org = require_setup_org(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_members, &org).await?;

    let clean_emails: Vec<String> = input
        .emails
        .iter()
        .map(|e| e.trim().to_lowercase())
        .filter(|e| !e.is_empty())
        .collect();

    for email in &clean_emails {
        if !is_plausible_email(email) {
            invalid!(emails => format!("'{email}' is not a valid email address."));
        }
    }

    let mut sent_count = 0_usize;
    for email in &clean_emails {
        create_invitation(CreateInvitationParams {
            organization: &org,
            inviter: &user,
            email: Some(email.as_str()),
            role: OrgRole::Member,
            is_link_invite: false,
            max_uses: None,
            expires_in_days: Some(7),
        })
        .await?;
        sent_count += 1;
    }

    let mut generated_url: Option<String> = None;
    if input.create_invite_link {
        let res = create_invitation(CreateInvitationParams {
            organization: &org,
            inviter: &user,
            email: None,
            role: OrgRole::Member,
            is_link_invite: true,
            max_uses: None,
            expires_in_days: Some(7),
        })
        .await?;
        generated_url = Some(res.accept_url);
    }

    if !input.finish {
        if let Some(url) = generated_url {
            inertia::flash("invite_url", url)?;
            inertia::flash("toast", "Shareable invite link generated.")?;
        } else if sent_count > 0 {
            inertia::flash("toast", format!("Sent {sent_count} invitation(s)."))?;
        } else {
            inertia::flash("toast", "No invitations specified.")?;
        }

        return Ok(Redirect::to("/setup?step=5"));
    }

    let mut settings = org.settings.as_object().cloned().unwrap_or_default();
    settings.insert("setup_in_progress".to_owned(), json!(false));
    settings.insert("setup_completed".to_owned(), json!(true));
    let created_project_id = settings.get("created_project_id").and_then(Value::as_u64);

    update!(org {
        settings: Value::Object(settings),
    })
    .await?;

    inertia::flash("toast", "Workspace setup complete!")?;

    if let Some(pid) = created_project_id {
        Ok(Redirect::to(format!("/projects/{pid}/board")))
    } else {
        Ok(Redirect::to("/your-work"))
    }
}

async fn require_setup_org(user: &mut User) -> laravel::Result<Organization> {
    let org = find_user_active_organization(user).await?.or_abort(403)?;
    let in_progress = org
        .settings
        .get("setup_in_progress")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    laravel::abort_unless(in_progress, 403)?;
    user.authorize(OrganizationPolicy::update, &org).await?;
    Ok(org)
}

fn is_plausible_email(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !email.chars().any(char::is_whitespace)
}
