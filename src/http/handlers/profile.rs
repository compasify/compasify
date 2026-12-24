use laravel::auth::{Auth, EmailVerification};
use laravel::db::{self, col};
use laravel::hash::Password;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};
use laravel::validation::{Sometimes, ValidatesRequest, invalid};
use serde::Serialize;

use crate::http::handlers::api_tokens::AVAILABLE_TOKEN_SCOPES;
use crate::http::handlers::auth::{sessions, two_factor as two_factor_handler};
use crate::models::{OrganizationMember, PersonalApiToken, User, UserSocialAccount};
use crate::services::dev_mailbox;
use crate::services::permissions::PermissionService;

#[derive(Debug, Serialize)]
pub struct ConnectedSocialAccountDto {
    pub provider: String,
    pub email: Option<String>,
    pub nickname: Option<String>,
    pub tenant_id: Option<String>,
    pub account_type: Option<String>,
    pub last_login_at: Option<laravel::time::Timestamp>,
    pub created_at: laravel::time::Timestamp,
}

#[derive(Debug, Serialize)]
pub struct TokenScopeProjectOption {
    pub id: u64,
    pub key: String,
    pub name: String,
    pub organization_id: u64,
}

#[laravel::input(fills = User)]
#[validate(authenticated)]
pub struct UpdateProfileInput {
    #[validate(required, max_length(255))]
    pub name: Sometimes<String>,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    pub email: Sometimes<String>,
    #[validate(max_length(120))]
    pub job_title: Sometimes<Option<String>>,
    #[validate(max_length(120))]
    pub department: Sometimes<Option<String>>,
    #[validate(required, max_length(64))]
    pub timezone: Sometimes<String>,
}

#[laravel::input]
pub struct UpdatePasswordInput {
    pub current_password: Option<Password>,
    #[validate(required, password, confirmed)]
    pub password: Password,
}

impl ValidatesRequest for UpdatePasswordInput {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        request.authenticated().await
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct UploadAvatarInput {
    #[validate(required, image, max_kilobytes(2048))]
    pub avatar: UploadedFile,
}

pub async fn show(Authenticated(user): Authenticated<User>, session: Session) -> laravel::Result<Page> {
    let current_session_id = session.id();
    let active_sessions = sessions::list_active_sessions(user.id, Some(&current_session_id)).await?;

    let api_tokens = PersonalApiToken::query()
        .filter(PersonalApiToken::user_id.eq(user.id))
        .order_by(PersonalApiToken::created_at.desc())
        .get()
        .await?;

    let two_factor_status = two_factor_handler::status_for_user(&user).await?;
    let agent_runtime = crate::services::agent_runtime_settings::user_preference(user.id).await?;

    let org_ids: Vec<u64> = OrganizationMember::query()
        .filter(OrganizationMember::user_id.eq(user.id))
        .pluck(OrganizationMember::organization_id)
        .await?;

    let mut available_projects = Vec::new();
    for org_id in org_ids {
        let projects = PermissionService::browsable_projects(&user, org_id).await?;
        for project in projects {
            available_projects.push(TokenScopeProjectOption {
                id: project.id,
                key: project.key,
                name: project.name,
                organization_id: project.organization_id,
            });
        }
    }
    let mut scopes = AVAILABLE_TOKEN_SCOPES.to_vec();
    if user.is_super_admin && !user.is_agent() && user.suspended_at.is_none() {
        scopes.push("system:apps");
    }
    available_projects.sort_by(|a, b| a.key.cmp(&b.key).then_with(|| a.id.cmp(&b.id)));

    let social_rows = UserSocialAccount::query()
        .filter(UserSocialAccount::user_id.eq(user.id))
        .order_by(UserSocialAccount::created_at.asc())
        .get()
        .await?;
    let connected_social_accounts: Vec<ConnectedSocialAccountDto> = social_rows
        .into_iter()
        .map(|row| ConnectedSocialAccountDto {
            provider: row.provider,
            email: row.email,
            nickname: row.nickname,
            tenant_id: row.tenant_id,
            account_type: row.account_type,
            last_login_at: row.last_login_at,
            created_at: row.created_at,
        })
        .collect();
    let can_disconnect_social = user.password.is_some() || connected_social_accounts.len() > 1;
    #[cfg(feature = "agent-runtime")]
    let mcp_url = crate::http::handlers::mcp::is_enabled()
        .then(|| format!("{}/mcp", laravel::config().app.url.trim_end_matches('/')));
    #[cfg(not(feature = "agent-runtime"))]
    let mcp_url: Option<String> = None;
    #[cfg(feature = "agent-runtime")]
    let assistant_tools: Vec<_> = crate::http::handlers::mcp::personal_catalog().collect();
    #[cfg(not(feature = "agent-runtime"))]
    let assistant_tools: Vec<serde_json::Value> = Vec::new();

    Ok(inertia::render(
        "Profile/Settings",
        props! {
            "profile" => user.to_summary(),
            "workHoursConfig" => &user.work_hours_config,
            "agentRuntime" => agent_runtime,
            "sessions" => active_sessions,
            "apiTokens" => api_tokens,
            "twoFactor" => two_factor_status,
            "availableProjects" => available_projects,
            "availableTokenScopes" => scopes,
            "connectedSocialAccounts" => connected_social_accounts,
            "canDisconnectSocial" => can_disconnect_social,
            "mcpUrl" => mcp_url,
            "assistantTools" => assistant_tools,
        },
    ))
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    verification: EmailVerification<User>,
    Valid(input): Valid<UpdateProfileInput>,
) -> laravel::Result<Redirect> {
    let mut email_changed = false;

    if let Sometimes::Present(new_email) = &input.email
        && new_email != &user.email
    {
        let taken = User::query()
            .filter(User::email.eq(new_email) & User::id.ne(user.id))
            .exists()
            .await?;
        if taken {
            invalid!(email => "This email address is already taken.");
        }
        email_changed = true;
    }

    update!(user { ..input }).await?;

    if email_changed {
        update!(user {
            email_verified_at: None,
        })
        .await?;
        verification.send_link(&user).await?;
        if let Ok(verify_url) = verification.url(&user) {
            dev_mailbox::record(
                &user.email,
                "Verify your email address",
                "verification",
                Some(verify_url.clone()),
                None,
                format!("Verify your email for Compasify: {verify_url}"),
            );
        }
    }

    inertia::flash("toast", "Profile updated.")?;
    Ok(Redirect::back())
}

pub async fn update_password(
    auth: Auth<User>,
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<UpdatePasswordInput>,
) -> laravel::Result<Redirect> {
    if let Some(existing_hash) = &user.password {
        let Some(current) = &input.current_password else {
            invalid!(current_password => "The current password field is required.");
        };
        if !laravel::hash::check(current, existing_hash).await {
            invalid!(current_password => "The provided password does not match your current password.");
        }
    }

    auth.update_password(&input.password).await?;
    inertia::flash("toast", "Password updated.")?;

    Ok(Redirect::back())
}

pub async fn upload_avatar(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<UploadAvatarInput>,
) -> laravel::Result<Redirect> {
    let ext = input.avatar.extension().unwrap_or("png");
    let filename = format!("{}-{}.{ext}", user.id, laravel::str::random(8));
    let new_path = input.avatar.store_as("avatars", &filename).disk("local").await?;

    if let Some(old_path) = user.avatar_path.clone()
        && old_path != new_path
    {
        let _ = storage::disk("local")?.delete(&old_path).await;
    }

    update!(user {
        avatar_path: Some(new_path),
    })
    .await?;

    inertia::flash("toast", "Avatar updated.")?;
    Ok(Redirect::back())
}

pub async fn avatar(Authenticated(viewer): Authenticated<User>, target: User) -> laravel::Result<FileResponse> {
    if viewer.id != target.id {
        let viewer_orgs = db::table("organization_members")
            .select(["organization_id"])
            .filter(col("user_id").eq(viewer.id as i64));
        let shares_org = db::table("organization_members")
            .filter(col("user_id").eq(target.id as i64) & col("organization_id").is_in(viewer_orgs))
            .exists()
            .await?;
        laravel::abort_unless(shares_org, 404)?;
    }

    let path = target.avatar_path.or_abort(404)?;
    storage::disk("local")?.response(&path)
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateAvailabilityInput {
    pub work_hours_config: Sometimes<serde_json::Value>,
    pub ooo_until: Sometimes<Option<laravel::time::Timestamp>>,
    #[validate(max_length(300))]
    pub ooo_message: Sometimes<Option<String>>,
}

pub async fn update_availability(
    Authenticated(mut user): Authenticated<User>,
    input: laravel::validation::ValidRequest<UpdateAvailabilityInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    if let Sometimes::Present(cfg) = form.work_hours_config {
        update!(user { work_hours_config: cfg }).await?;
    }
    if let Sometimes::Present(ooo_until) = form.ooo_until {
        update!(user { ooo_until }).await?;
    }
    if let Sometimes::Present(ooo_msg) = form.ooo_message {
        let cleaned = ooo_msg
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        update!(user { ooo_message: cleaned }).await?;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(serde_json::json!({
            "work_hours_config": user.work_hours_config,
            "ooo_until": user.ooo_until,
            "ooo_message": user.ooo_message,
        }))
        .into_response());
    }
    inertia::flash("toast", "Availability settings updated.")?;
    Ok(Redirect::back().into_response())
}
