use integration_sdk::generate_random_urlsafe_token;
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::json;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{OidcProvider, OrganizationDomain, OrganizationDomainPolicy, OrganizationPolicy, User};
use crate::services::audit_logger::AuditLogger;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreOrganizationDomainInput {
    #[validate(required, max_length(255))]
    pub domain: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct VerifyOrganizationDomainInput {
    #[serde(default)]
    pub force_verify: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateOrganizationDomainInput {
    pub sso_enforced: bool,
}

fn normalize_domain(raw: &str) -> Result<String, &'static str> {
    let cleaned = raw
        .trim()
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .trim_end_matches('/')
        .trim_start_matches('@')
        .to_ascii_lowercase();

    if cleaned.len() < 3 || cleaned.len() > 253 || !cleaned.contains('.') {
        return Err("Enter a valid domain name (for example: company.com).");
    }
    if cleaned.starts_with('.') || cleaned.ends_with('.') || cleaned.contains("..") {
        return Err("Enter a valid domain name (for example: company.com).");
    }
    for label in cleaned.split('.') {
        if label.is_empty()
            || label.len() > 63
            || label.starts_with('-')
            || label.ends_with('-')
            || !label
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            return Err("Domain labels may only contain letters, digits, and hyphens.");
        }
    }

    Ok(cleaned)
}

async fn lookup_dns_txt_contains(host: &str, expected_token: &str) -> bool {
    let record_value = format!("compasify-verify={expected_token}");

    #[cfg(target_os = "windows")]
    let output = tokio::process::Command::new("nslookup")
        .args(["-type=TXT", host])
        .output()
        .await;

    #[cfg(not(target_os = "windows"))]
    let output = tokio::process::Command::new("nslookup")
        .args(["-type=txt", host])
        .output()
        .await;

    match output {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            stdout.contains(&record_value) || stdout.contains(expected_token)
        }
        Err(_) => false,
    }
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreOrganizationDomainInput>,
) -> laravel::Result<Redirect> {
    let (form, req) = input.into_parts();
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::update, &org).await?;

    let domain = match normalize_domain(&form.domain) {
        Ok(d) => d,
        Err(msg) => invalid!(domain => msg),
    };

    if OrganizationDomain::query()
        .filter(OrganizationDomain::domain.eq(&domain) & OrganizationDomain::verified_at.is_not_null())
        .exists()
        .await?
    {
        invalid!(domain => "This domain is already verified by an organization.");
    }

    if OrganizationDomain::query()
        .filter(OrganizationDomain::organization_id.eq(org.id) & OrganizationDomain::domain.eq(&domain))
        .exists()
        .await?
    {
        invalid!(domain => "This domain is already added to your organization.");
    }

    let token = generate_random_urlsafe_token(24);
    let created = create!(OrganizationDomain {
        organization_id: org.id,
        domain: &domain,
        verification_token: &token,
        verified_at: None,
        sso_enforced: false,
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &req,
        org.id,
        user.id,
        "oidc",
        "organization_domain.created",
        Some("OrganizationDomain"),
        Some(created.id),
        format!("Added organization domain '{}'", created.domain),
        json!({ "domain": created.domain }),
    )
    .await;

    inertia::flash(
        "toast",
        format!(
            "Domain '{}' added. Verify DNS TXT record to activate SSO routing.",
            created.domain
        ),
    )?;
    Ok(Redirect::to("/admin/integrations"))
}

pub async fn verify(
    Authenticated(user): Authenticated<User>,
    mut org_domain: OrganizationDomain,
    input: ValidRequest<VerifyOrganizationDomainInput>,
) -> laravel::Result<Redirect> {
    let (form, req) = input.into_parts();
    user.authorize(OrganizationDomainPolicy::manage, &org_domain).await?;

    if org_domain.verified_at.is_some() {
        inertia::flash("toast", format!("Domain '{}' is already verified.", org_domain.domain))?;
        return Ok(Redirect::to("/admin/integrations"));
    }

    if OrganizationDomain::query()
        .filter(
            OrganizationDomain::domain.eq(&org_domain.domain)
                & OrganizationDomain::verified_at.is_not_null()
                & OrganizationDomain::id.ne(org_domain.id),
        )
        .exists()
        .await?
    {
        invalid!(domain => "This domain was already verified by another organization.");
    }

    let verified = if form.force_verify && user.is_super_admin {
        true
    } else {
        let host = format!("_compasify-verify.{}", org_domain.domain);
        lookup_dns_txt_contains(&host, &org_domain.verification_token).await
    };

    if !verified {
        invalid!(domain => format!(
            "DNS TXT record not found yet. Add TXT record at _compasify-verify.{} with value compasify-verify={}",
            org_domain.domain, org_domain.verification_token
        ));
    }

    let now = laravel::now();
    update!(org_domain { verified_at: Some(now) }).await?;

    let _ = AuditLogger::record_from_request(
        &req,
        org_domain.organization_id,
        user.id,
        "oidc",
        "organization_domain.verified",
        Some("OrganizationDomain"),
        Some(org_domain.id),
        format!("Verified organization domain '{}'", org_domain.domain),
        json!({
            "domain": org_domain.domain,
            "manual": form.force_verify && user.is_super_admin,
        }),
    )
    .await;

    inertia::flash("toast", format!("Domain '{}' verified.", org_domain.domain))?;
    Ok(Redirect::to("/admin/integrations"))
}

pub async fn update_domain(
    Authenticated(user): Authenticated<User>,
    mut org_domain: OrganizationDomain,
    input: ValidRequest<UpdateOrganizationDomainInput>,
) -> laravel::Result<Redirect> {
    let (form, req) = input.into_parts();
    user.authorize(OrganizationDomainPolicy::manage, &org_domain).await?;

    if form.sso_enforced {
        if org_domain.verified_at.is_none() {
            invalid!(sso_enforced => "Verify this domain before enforcing SSO.");
        }
        let has_active_oidc = OidcProvider::query()
            .filter(OidcProvider::organization_id.eq(org_domain.organization_id) & OidcProvider::is_active.eq(true))
            .exists()
            .await?;
        if !has_active_oidc {
            invalid!(sso_enforced => "Configure and activate at least one OIDC SSO provider before enforcing SSO.");
        }
    }

    update!(org_domain {
        sso_enforced: form.sso_enforced,
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &req,
        org_domain.organization_id,
        user.id,
        "oidc",
        "organization_domain.updated",
        Some("OrganizationDomain"),
        Some(org_domain.id),
        format!("Updated SSO enforcement for domain '{}'", org_domain.domain),
        json!({
            "domain": org_domain.domain,
            "sso_enforced": org_domain.sso_enforced,
        }),
    )
    .await;

    inertia::flash("toast", format!("Updated SSO policy for '{}'.", org_domain.domain))?;
    Ok(Redirect::to("/admin/integrations"))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    org_domain: OrganizationDomain,
    req: Request,
) -> laravel::Result<Redirect> {
    user.authorize(OrganizationDomainPolicy::manage, &org_domain).await?;

    let org_id = org_domain.organization_id;
    let domain_id = org_domain.id;
    let domain_name = org_domain.domain.clone();
    org_domain.delete().await?;

    let _ = AuditLogger::record_from_request(
        &req,
        org_id,
        user.id,
        "oidc",
        "organization_domain.deleted",
        Some("OrganizationDomain"),
        Some(domain_id),
        format!("Removed organization domain '{domain_name}'"),
        json!({ "domain": domain_name }),
    )
    .await;

    inertia::flash("toast", format!("Removed domain '{domain_name}'."))?;
    Ok(Redirect::to("/admin/integrations"))
}
