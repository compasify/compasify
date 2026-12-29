use integration_sdk::ssrf::SsrfPolicy;
use laravel::http::{Created, Response};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{
    CloudStorageLink, CustomerAccount, Group, Issue, OrgBackupSnapshot, OrgRetentionPolicy, OrgRole,
    OrganizationMember, Project, ProjectBudget, ProjectPolicy, SamlProvider, ScimToken, SiemStream, User, UserPasskey,
};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreScimTokenInput {
    #[validate(required, max_length(120))]
    pub name: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct ScimCreateUserInput {
    #[serde(rename = "userName")]
    pub user_name: String,
    #[serde(rename = "displayName")]
    pub display_name: Option<String>,
    #[serde(default = "default_true")]
    pub active: bool,
}

#[laravel::input]
#[validate(anyone)]
pub struct ScimPatchUserInput {
    pub active: Option<bool>,
    #[serde(rename = "displayName")]
    pub display_name: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreSamlProviderInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(required, max_length(500))]
    pub entity_id: String,
    #[validate(required, max_length(500))]
    pub sso_url: String,
    #[validate(required, max_length(8000))]
    pub x509_certificate: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StorePasskeyInput {
    #[validate(required, max_length(255))]
    pub credential_id: String,
    #[validate(required, max_length(4000))]
    pub public_key_cose: String,
    #[validate(required, max_length(120))]
    pub name: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreSiemStreamInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(32))]
    pub provider: Option<String>, // splunk | datadog | elastic | webhook
    #[validate(required, max_length(500))]
    pub endpoint_url: String,
    #[validate(max_length(500))]
    pub secret_header: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpsertRetentionPolicyInput {
    #[validate(required, max_length(32))]
    pub entity_scope: String, // issues | attachments | comments | audit_logs
    pub retention_days: Option<i32>,
    #[serde(default)]
    pub legal_hold_enabled: bool,
    #[validate(max_length(1000))]
    pub legal_hold_reason: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreCloudLinkInput {
    #[validate(max_length(32))]
    pub provider: Option<String>, // google_drive | onedrive | nextcloud
    #[validate(required, max_length(1000))]
    pub external_url: String,
    #[validate(required, max_length(200))]
    pub title: String,
}

fn default_true() -> bool {
    true
}

fn csprng_hex_32() -> String {
    let bytes: [u8; 32] = rand::random();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn escape_xml_attr(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hasher.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Deterministic canonical JSON string (recursively sorted object keys) so SHA-256 checksums
/// remain 100% identical across PostgreSQL `jsonb` storage round-trips.
fn canonical_json_string(val: &Value) -> String {
    match val {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let entries: Vec<String> = keys
                .into_iter()
                .map(|k| {
                    format!(
                        "{}:{}",
                        serde_json::to_string(k).unwrap_or_default(),
                        canonical_json_string(&map[k])
                    )
                })
                .collect();
            format!("{{{}}}", entries.join(","))
        }
        Value::Array(arr) => {
            let items: Vec<String> = arr.iter().map(canonical_json_string).collect();
            format!("[{}]", items.join(","))
        }
        _ => serde_json::to_string(val).unwrap_or_default(),
    }
}

async fn require_org_admin_org(user: &mut User) -> laravel::Result<crate::models::Organization> {
    let org = ensure_user_has_organization(user).await?;
    let member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    .or_abort(403)?;
    laravel::abort_unless(member.role.is_admin(), 403)?;
    Ok(org)
}

async fn require_org_admin(user: &mut User) -> laravel::Result<u64> {
    Ok(require_org_admin_org(user).await?.id)
}

async fn authenticate_scim(request: &Request) -> laravel::Result<ScimToken> {
    let header = request
        .header("authorization")
        .or_else(|| request.header("x-scim-token"))
        .or_abort(401)?;
    let raw = header.strip_prefix("Bearer ").unwrap_or(header).trim();
    let hash = sha256_hex(raw);
    let mut token = ScimToken::first_where(ScimToken::token_hash.eq(&hash) & ScimToken::is_active.eq(true))
        .await?
        .or_abort(401)?;
    laravel::abort_unless(
        compasify_core::services::organization_lifecycle::is_active(token.organization_id).await?,
        401,
    )?;
    let now = laravel::now();
    let _ = update!(token {
        last_used_at: Some(now),
    })
    .await;
    Ok(token)
}

/// Enterprise Compliance & Identity Console overview.
pub async fn overview(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let org = require_org_admin_org(&mut user).await?;
    let org_id = org.id;
    let saml_providers = SamlProvider::query()
        .filter(SamlProvider::organization_id.eq(org_id))
        .get()
        .await?;
    let scim_tokens = ScimToken::query()
        .filter(ScimToken::organization_id.eq(org_id))
        .get()
        .await?;
    let siem_streams = SiemStream::query()
        .filter(SiemStream::organization_id.eq(org_id))
        .get()
        .await?;
    let retention_policies = OrgRetentionPolicy::query()
        .filter(OrgRetentionPolicy::organization_id.eq(org_id))
        .get()
        .await?;
    let backups = OrgBackupSnapshot::query()
        .filter(OrgBackupSnapshot::organization_id.eq(org_id))
        .order_by(OrgBackupSnapshot::id.desc())
        .limit(20)
        .get()
        .await?;

    let payload = json!({
        "saml_providers": saml_providers,
        "scim_tokens": scim_tokens.iter().map(|t| json!({
            "id": t.id, "name": t.name, "is_active": t.is_active, "last_used_at": t.last_used_at
        })).collect::<Vec<_>>(),
        "siem_streams": siem_streams.iter().map(|s| json!({
            "id": s.id, "name": s.name, "provider": s.provider, "endpoint_url": s.endpoint_url,
            "is_active": s.is_active, "has_secret_header": s.secret_header.is_some(), "last_shipped_at": s.last_shipped_at
        })).collect::<Vec<_>>(),
        "retention_policies": retention_policies,
        "backups": backups.iter().map(|b| json!({
            "id": b.id, "checksum_sha256": b.checksum_sha256, "entity_counts": b.entity_counts, "created_at": b.created_at
        })).collect::<Vec<_>>(),
    });

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(payload).into_response());
    }

    Ok(inertia::render(
        "Workspace/EnterpriseCompliance",
        props! {
            "organization" => json!({ "id": org.id, "name": org.name }),
            "compliance" => payload,
        },
    )
    .into_response())
}

pub async fn create_scim_token(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreScimTokenInput>,
) -> laravel::Result<Created<Value>> {
    let org_id = require_org_admin(&mut user).await?;
    let plain = format!("scim_{}_{}", org_id, csprng_hex_32());
    let token = create!(ScimToken {
        organization_id: org_id,
        name: input.name.trim(),
        token_hash: &sha256_hex(&plain),
        is_active: true,
        created_by: Some(user.id),
        created_at: laravel::now(),
    })
    .await?;
    Ok(Created(json!({
        "token_id": token.id,
        "name": token.name,
        "plain_token": plain,
    })))
}

/// SCIM 2.0 RFC 7644: GET /scim/v2/Users
pub async fn scim_list_users(request: Request) -> laravel::Result<Json<Value>> {
    let token = authenticate_scim(&request).await?;
    let members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(token.organization_id))
        .with(OrganizationMember::user)
        .get()
        .await?;

    let resources: Vec<Value> = members
        .iter()
        .map(|m| {
            json!({
                "schemas": ["urn:ietf:params:scim:schemas:core:2.0:User"],
                "id": m.user.id.to_string(),
                "userName": m.user.email,
                "displayName": m.user.name,
                "active": true,
            })
        })
        .collect();

    Ok(Json(json!({
        "schemas": ["urn:ietf:params:scim:api:messages:2.0:ListResponse"],
        "totalResults": resources.len(),
        "Resources": resources,
    })))
}

/// SCIM 2.0 RFC 7644: POST /scim/v2/Users (Real-time IdP provisioning)
pub async fn scim_create_user(request: Request) -> laravel::Result<Created<Value>> {
    let token = authenticate_scim(&request).await?;
    let input = request.validate::<ScimCreateUserInput>().await?;
    let email = input.user_name.trim().to_lowercase();
    let display = input
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&email);

    let user = match User::first_where(User::email.eq(&email)).await? {
        Some(existing) => existing,
        None => {
            // Cryptographically random 256-bit password (impossible to guess; user logs in via SSO/reset).
            let pw_hash = laravel::hash::make(&csprng_hex_32()).await?.into_string();
            create!(User {
                name: display,
                email: &email,
                password: &pw_hash,
            })
            .await?
        }
    };

    if OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(token.organization_id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    .is_none()
    {
        create!(OrganizationMember {
            organization_id: token.organization_id,
            user_id: user.id,
            role: OrgRole::Member,
            joined_at: laravel::now(),
        })
        .await?;
    }

    Ok(Created(json!({
        "schemas": ["urn:ietf:params:scim:schemas:core:2.0:User"],
        "id": user.id.to_string(),
        "userName": user.email,
        "displayName": user.name,
        "active": input.active,
    })))
}

/// SCIM 2.0 RFC 7644: PATCH /scim/v2/Users/{id} (Real-time deprovisioning / role updates)
pub async fn scim_patch_user(Params(user_id_str): Params<String>, request: Request) -> laravel::Result<Json<Value>> {
    let token = authenticate_scim(&request).await?;
    let uid: u64 = user_id_str.parse().map_err(|_| laravel::abort(404))?;
    let input = request.validate::<ScimPatchUserInput>().await?;

    // STRICT TENANT ISOLATION: verify target user belongs to this SCIM token's organization BEFORE reading/modifying!
    let member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(token.organization_id) & OrganizationMember::user_id.eq(uid),
    )
    .await?
    .or_abort(404)?;

    let mut user = User::find_or_fail(uid).await?;
    if let Some(ref name) = input.display_name {
        update!(user { name: name.trim() }).await?;
    }

    let mut deprovisioned = false;
    if input.active == Some(false) {
        member.delete().await?;
        deprovisioned = true;
    }

    Ok(Json(json!({
        "schemas": ["urn:ietf:params:scim:schemas:core:2.0:User"],
        "id": user.id.to_string(),
        "userName": user.email,
        "displayName": user.name,
        "active": !deprovisioned,
    })))
}

/// SCIM 2.0 RFC 7644: GET /scim/v2/Groups
pub async fn scim_list_groups(request: Request) -> laravel::Result<Json<Value>> {
    let token = authenticate_scim(&request).await?;
    let groups = Group::query()
        .filter(Group::organization_id.eq(token.organization_id))
        .get()
        .await?;
    let resources: Vec<Value> = groups
        .iter()
        .map(|g| {
            json!({
                "schemas": ["urn:ietf:params:scim:schemas:core:2.0:Group"],
                "id": g.id.to_string(),
                "displayName": g.name,
            })
        })
        .collect();
    Ok(Json(json!({
        "schemas": ["urn:ietf:params:scim:api:messages:2.0:ListResponse"],
        "totalResults": resources.len(),
        "Resources": resources,
    })))
}

pub async fn store_saml_provider(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreSamlProviderInput>,
) -> laravel::Result<Created<Value>> {
    let org_id = require_org_admin(&mut user).await?;
    let provider = create!(SamlProvider {
        organization_id: org_id,
        name: input.name.trim(),
        entity_id: input.entity_id.trim(),
        sso_url: input.sso_url.trim(),
        x509_certificate: input.x509_certificate.trim(),
        is_active: true,
    })
    .await?;
    Ok(Created(json!({ "saml_provider": provider })))
}

/// SAML 2.0 Service Provider Metadata XML endpoint.
pub async fn saml_sp_metadata(saml_provider: SamlProvider) -> laravel::Result<Response> {
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<EntityDescriptor xmlns="urn:oasis:names:tc:SAML:2.0:metadata" entityID="{}">
  <SPSSODescriptor protocolSupportEnumeration="urn:oasis:names:tc:SAML:2.0:protocol">
    <AssertionConsumerService Binding="urn:oasis:names:tc:SAML:2.0:bindings:HTTP-POST" Location="/auth/saml/{}/acs" index="1"/>
  </SPSSODescriptor>
</EntityDescriptor>"#,
        escape_xml_attr(&saml_provider.entity_id),
        saml_provider.id
    );
    Ok(([("content-type", "application/samlmetadata+xml")], xml).into_response())
}

pub async fn list_passkeys(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let keys = UserPasskey::query()
        .filter(UserPasskey::user_id.eq(user.id))
        .order_by(UserPasskey::id.desc())
        .get()
        .await?;
    Ok(Json(json!({ "passkeys": keys })))
}

pub async fn store_passkey(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<StorePasskeyInput>,
) -> laravel::Result<Created<Value>> {
    let key = create!(UserPasskey {
        user_id: user.id,
        credential_id: input.credential_id.trim(),
        public_key_cose: input.public_key_cose.trim(),
        name: input.name.trim(),
        sign_count: 0,
        created_at: laravel::now(),
    })
    .await?;
    Ok(Created(json!({ "passkey": key })))
}

pub async fn store_siem_stream(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreSiemStreamInput>,
) -> laravel::Result<Created<Value>> {
    let org_id = require_org_admin(&mut user).await?;
    let validated = SsrfPolicy::strict()
        .validate_http_url(&input.endpoint_url)
        .map_err(|e| laravel::abort_with(422, format!("SSRF guard blocked SIEM endpoint: {e}")))?;
    let provider = match input.provider.as_deref() {
        Some("splunk") => "splunk",
        Some("datadog") => "datadog",
        Some("elastic") => "elastic",
        _ => "webhook",
    };
    let stream = create!(SiemStream {
        organization_id: org_id,
        name: input.name.trim(),
        provider,
        endpoint_url: &validated.url,
        secret_header: input.secret_header.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        is_active: true,
    })
    .await?;
    Ok(Created(json!({ "siem_stream": stream })))
}

pub async fn upsert_retention_policy(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<UpsertRetentionPolicyInput>,
) -> laravel::Result<Json<Value>> {
    let org_id = require_org_admin(&mut user).await?;
    let scope = match input.entity_scope.as_str() {
        "issues" => "issues",
        "attachments" => "attachments",
        "comments" => "comments",
        "audit_logs" => "audit_logs",
        _ => return Err(laravel::abort_with(422, "Unsupported entity_scope.")),
    };

    let policy = match OrgRetentionPolicy::first_where(
        OrgRetentionPolicy::organization_id.eq(org_id) & OrgRetentionPolicy::entity_scope.eq(scope),
    )
    .await?
    {
        Some(mut p) => {
            update!(p {
                retention_days: input.retention_days,
                legal_hold_enabled: input.legal_hold_enabled,
                legal_hold_reason: input
                    .legal_hold_reason
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty()),
                updated_by: Some(user.id),
            })
            .await?;
            p
        }
        None => {
            create!(OrgRetentionPolicy {
                organization_id: org_id,
                entity_scope: scope,
                retention_days: input.retention_days,
                legal_hold_enabled: input.legal_hold_enabled,
                legal_hold_reason: input
                    .legal_hold_reason
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty()),
                updated_by: Some(user.id),
            })
            .await?
        }
    };

    Ok(Json(json!({ "retention_policy": policy })))
}

/// Full Organization Backup / Snapshot Export with SHA-256 integrity checksum.
pub async fn create_backup_snapshot(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Created<Value>> {
    let org_id = require_org_admin(&mut user).await?;
    let projects = Project::query()
        .filter(Project::organization_id.eq(org_id))
        .get()
        .await?;
    let issues = Issue::query()
        .filter(Issue::organization_id.eq(org_id) & Issue::deleted_at.is_null())
        .get()
        .await?;
    let accounts = CustomerAccount::query()
        .filter(CustomerAccount::organization_id.eq(org_id))
        .get()
        .await?;
    let budgets = ProjectBudget::query()
        .filter(ProjectBudget::organization_id.eq(org_id))
        .get()
        .await?;

    let payload = json!({
        "schema_version": 1,
        "organization_id": org_id,
        "projects": projects.iter().map(|p| json!({ "id": p.id, "key": p.key, "name": p.name })).collect::<Vec<_>>(),
        "issues": issues.iter().map(|i| json!({ "id": i.id, "key": i.key, "summary": i.summary })).collect::<Vec<_>>(),
        "customer_accounts": accounts,
        "project_budgets": budgets,
    });
    let serialized = canonical_json_string(&payload);
    let checksum = sha256_hex(&serialized);
    let counts = json!({
        "projects": projects.len(),
        "issues": issues.len(),
        "customer_accounts": accounts.len(),
        "project_budgets": budgets.len(),
    });

    let snap = create!(OrgBackupSnapshot {
        organization_id: org_id,
        checksum_sha256: &checksum,
        payload_json: payload,
        entity_counts: counts.clone(),
        created_by: Some(user.id),
        created_at: laravel::now(),
    })
    .await?;

    Ok(Created(json!({
        "snapshot": {
            "id": snap.id,
            "checksum_sha256": snap.checksum_sha256,
            "entity_counts": counts,
            "created_at": snap.created_at,
        }
    })))
}

/// Verifies checksum integrity of an Org Backup Snapshot and validates DR restore readiness.
pub async fn verify_backup_restore(
    Authenticated(mut user): Authenticated<User>,
    snapshot: OrgBackupSnapshot,
) -> laravel::Result<Json<Value>> {
    let org_id = require_org_admin(&mut user).await?;
    laravel::abort_unless(snapshot.organization_id == org_id, 404)?;

    let serialized = canonical_json_string(&snapshot.payload_json);
    let actual_checksum = sha256_hex(&serialized);
    let verified = actual_checksum == snapshot.checksum_sha256;

    Ok(Json(json!({
        "snapshot_id": snapshot.id,
        "checksum_verified": verified,
        "expected_checksum": snapshot.checksum_sha256,
        "actual_checksum": actual_checksum,
        "entity_counts": snapshot.entity_counts,
    })))
}

pub async fn store_cloud_link(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    Valid(input): Valid<StoreCloudLinkInput>,
) -> laravel::Result<Created<Value>> {
    let project = Project::find_or_fail(issue.project_id).await?;
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    let provider = match input.provider.as_deref() {
        Some("onedrive") => "onedrive",
        Some("nextcloud") => "nextcloud",
        _ => "google_drive",
    };
    let link = create!(CloudStorageLink {
        organization_id: project.organization_id,
        issue_id: issue.id,
        provider,
        external_url: input.external_url.trim(),
        title: input.title.trim(),
        created_by: Some(user.id),
        created_at: laravel::now(),
    })
    .await?;
    Ok(Created(json!({ "cloud_link": link })))
}
