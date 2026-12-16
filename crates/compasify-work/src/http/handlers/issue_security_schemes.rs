use laravel::db;
use laravel::http::Created;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde::Serialize;
use serde_json::json;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{
    Group, IssueSecurityLevel, IssueSecurityLevelMember, IssueSecurityScheme, OrganizationMember, OrganizationPolicy,
    ProjectRole, SecurityMemberType, User, UserSummary,
};
use crate::services::audit_logger::AuditLogger;

// Writers take the parent first. Never let ON DELETE SET NULL acquire
// project/issue locks in reverse order or silently declassify an issue.
async fn lock_scheme(id: u64) -> laravel::Result<()> {
    let sid = id as i64;
    db::query!("SELECT id FROM issue_security_schemes WHERE id = {sid} FOR UPDATE")
        .scalar::<i64>()
        .await?
        .or_abort(404)?;
    Ok(())
}

async fn require_unused_level(id: u64) -> laravel::Result<()> {
    let lid = id as i64;
    db::query!("SELECT id FROM issue_security_levels WHERE id = {lid} FOR UPDATE")
        .scalar::<i64>()
        .await?
        .or_abort(404)?;
    if db::query!("SELECT EXISTS(SELECT 1 FROM issues WHERE security_level_id = {lid})")
        .scalar::<bool>()
        .await?
        .unwrap_or(true)
    {
        invalid!(levels => "This security level still protects issues. Reassign them before removing the level.");
    }
    Ok(())
}

#[derive(Serialize)]
pub struct SecurityLevelDto {
    pub id: u64,
    pub issue_security_scheme_id: u64,
    pub name: String,
    pub description: Option<String>,
    pub is_default: bool,
    pub members: Vec<IssueSecurityLevelMember>,
}

#[derive(Serialize)]
pub struct SecuritySchemeDto {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub description: Option<String>,
    pub levels: Vec<SecurityLevelDto>,
}

#[laravel::input]
#[derive(Clone, Debug)]
pub struct SecurityMemberInput {
    pub member_type: SecurityMemberType,
    pub member_id: Option<u64>,
}

#[laravel::input]
#[derive(Clone, Debug)]
pub struct SecurityLevelInput {
    pub id: Option<u64>,
    pub name: String,
    pub description: Option<String>,
    #[serde(default)]
    pub is_default: bool,
    #[serde(default)]
    pub members: Vec<SecurityMemberInput>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreSecuritySchemeInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(500))]
    pub description: Option<String>,
    #[serde(default)]
    pub levels: Vec<SecurityLevelInput>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateSecuritySchemeInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(500))]
    pub description: Sometimes<Option<String>>,
    pub levels: Option<Vec<SecurityLevelInput>>,
}

pub async fn index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Page> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::view, &org).await?;
    let can_manage = user.can(OrganizationPolicy::manage_schemes, &org).await?;

    let schemes = IssueSecurityScheme::query()
        .filter(IssueSecurityScheme::organization_id.eq(org.id))
        .order_by(IssueSecurityScheme::id)
        .get()
        .await?;

    let mut scheme_dtos = Vec::with_capacity(schemes.len());
    for s in schemes {
        let levels = IssueSecurityLevel::query()
            .filter(IssueSecurityLevel::issue_security_scheme_id.eq(s.id))
            .with(IssueSecurityLevel::members)
            .order_by(IssueSecurityLevel::id)
            .get()
            .await?;
        let level_dtos = levels
            .into_iter()
            .map(|l| SecurityLevelDto {
                id: l.id,
                issue_security_scheme_id: l.issue_security_scheme_id,
                name: l.name,
                description: l.description,
                is_default: l.is_default,
                members: l.members.to_vec(),
            })
            .collect();
        scheme_dtos.push(SecuritySchemeDto {
            id: s.id,
            organization_id: s.organization_id,
            name: s.name,
            description: s.description,
            levels: level_dtos,
        });
    }

    let users: Vec<UserSummary> = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id))
        .with(OrganizationMember::user)
        .get()
        .await?
        .into_iter()
        .map(|m| m.user.to_summary())
        .collect();
    let groups = Group::query()
        .filter(Group::organization_id.eq(org.id))
        .order_by(Group::name)
        .get()
        .await?;
    let roles = ProjectRole::query()
        .filter(ProjectRole::organization_id.eq(org.id))
        .order_by(ProjectRole::id)
        .get()
        .await?;

    Ok(inertia::render(
        "Admin/SecuritySchemes",
        props! {
            "organization" => org,
            "schemes" => scheme_dtos,
            "users" => users,
            "groups" => groups,
            "roles" => roles,
            "canManage" => can_manage,
        },
    ))
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreSecuritySchemeInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    let scheme = db::transaction(async |_| {
        let s = create!(IssueSecurityScheme {
            organization_id: org.id,
            name: form.name.trim(),
            description: form.description.as_deref().map(str::trim).filter(|v| !v.is_empty()),
        })
        .await?;

        for lvl in &form.levels {
            let level = create!(IssueSecurityLevel {
                issue_security_scheme_id: s.id,
                name: lvl.name.trim(),
                description: lvl.description.as_deref().map(str::trim).filter(|v| !v.is_empty()),
                is_default: lvl.is_default,
            })
            .await?;
            for m in &lvl.members {
                create!(IssueSecurityLevelMember {
                    issue_security_level_id: level.id,
                    member_type: m.member_type,
                    member_id: m.member_id,
                })
                .await?;
            }
        }

        Ok(s)
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org.id,
        user.id,
        "security_schemes",
        "security_scheme.created",
        Some("IssueSecurityScheme"),
        Some(scheme.id),
        format!("Created security scheme '{}'", scheme.name),
        json!({}),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        let levels = IssueSecurityLevel::query()
            .filter(IssueSecurityLevel::issue_security_scheme_id.eq(scheme.id))
            .with(IssueSecurityLevel::members)
            .order_by(IssueSecurityLevel::id)
            .get()
            .await?;
        let level_dtos: Vec<SecurityLevelDto> = levels
            .into_iter()
            .map(|l| SecurityLevelDto {
                id: l.id,
                issue_security_scheme_id: l.issue_security_scheme_id,
                name: l.name,
                description: l.description,
                is_default: l.is_default,
                members: l.members.to_vec(),
            })
            .collect();
        return Ok(Created(SecuritySchemeDto {
            id: scheme.id,
            organization_id: scheme.organization_id,
            name: scheme.name,
            description: scheme.description,
            levels: level_dtos,
        })
        .into_response());
    }

    inertia::flash("toast", format!("Security scheme '{}' created.", scheme.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    mut scheme: IssueSecurityScheme,
    input: ValidRequest<UpdateSecuritySchemeInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    if scheme.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    db::transaction(async |_| {
        lock_scheme(scheme.id).await?;
        if let Sometimes::Present(ref name) = form.name {
            update!(scheme { name: name.trim() }).await?;
        }
        if let Sometimes::Present(ref desc) = form.description {
            update!(scheme {
                description: desc.as_deref().map(str::trim).filter(|v| !v.is_empty()),
            })
            .await?;
        }

        if let Some(ref levels) = form.levels {
            let existing = IssueSecurityLevel::query()
                .filter(IssueSecurityLevel::issue_security_scheme_id.eq(scheme.id))
                .get()
                .await?;
            let existing_ids: std::collections::HashSet<u64> = existing.iter().map(|l| l.id).collect();
            let incoming_ids: std::collections::HashSet<u64> = levels.iter().filter_map(|l| l.id).collect();

            for old in existing {
                if !incoming_ids.contains(&old.id) {
                    require_unused_level(old.id).await?;
                    old.delete().await?;
                }
            }

            for lvl in levels {
                let level = if let Some(lid) = lvl.id
                    && existing_ids.contains(&lid)
                {
                    let mut existing_lvl = IssueSecurityLevel::find_or_fail(lid).await?;
                    update!(existing_lvl {
                        name: lvl.name.trim(),
                        description: lvl.description.as_deref().map(str::trim).filter(|v| !v.is_empty()),
                        is_default: lvl.is_default,
                    })
                    .await?;
                    let lid_i64 = lid as i64;
                    db::query!("DELETE FROM issue_security_level_members WHERE issue_security_level_id = {lid_i64}")
                        .delete()
                        .await?;
                    existing_lvl
                } else {
                    create!(IssueSecurityLevel {
                        issue_security_scheme_id: scheme.id,
                        name: lvl.name.trim(),
                        description: lvl.description.as_deref().map(str::trim).filter(|v| !v.is_empty()),
                        is_default: lvl.is_default,
                    })
                    .await?
                };

                for m in &lvl.members {
                    create!(IssueSecurityLevelMember {
                        issue_security_level_id: level.id,
                        member_type: m.member_type,
                        member_id: m.member_id,
                    })
                    .await?;
                }
            }
        }

        Ok(())
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org.id,
        user.id,
        "security_schemes",
        "security_scheme.updated",
        Some("IssueSecurityScheme"),
        Some(scheme.id),
        format!("Updated security scheme '{}'", scheme.name),
        json!({}),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "id": scheme.id, "updated": true })).into_response());
    }

    inertia::flash("toast", "Security scheme updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(mut user): Authenticated<User>,
    scheme: IssueSecurityScheme,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    if scheme.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let scheme_id = scheme.id;
    let scheme_name = scheme.name.clone();
    db::transaction(async |_| {
        lock_scheme(scheme_id).await?;
        let sid = scheme_id as i64;
        if db::query!("SELECT EXISTS(SELECT 1 FROM projects WHERE issue_security_scheme_id = {sid})")
            .scalar::<bool>()
            .await?
            .unwrap_or(true)
        {
            invalid!(scheme => "Reassign projects before deleting this security scheme.");
        }
        let levels = IssueSecurityLevel::query()
            .filter(IssueSecurityLevel::issue_security_scheme_id.eq(scheme_id))
            .order_by(IssueSecurityLevel::id)
            .get()
            .await?;
        for level in levels {
            require_unused_level(level.id).await?;
        }
        scheme.delete().await?;
        Ok(())
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org.id,
        user.id,
        "security_schemes",
        "security_scheme.deleted",
        Some("IssueSecurityScheme"),
        Some(scheme_id),
        format!("Deleted security scheme '{scheme_name}'"),
        json!({}),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", "Security scheme deleted.")?;
    Ok(Redirect::back().into_response())
}
