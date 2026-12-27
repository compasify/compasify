//! Read-only inventory. Unlike file imports, no request body is ever queued,
//! and the application does not trust a remotely supplied list as approval.
mod apply;
mod extras;
mod history;
mod import;
mod markup;
mod prepare;
mod report;
mod runs;
mod scan;
pub use import::{
    ImportMapping, create_target_issue_type, create_target_project, create_target_status, import_apply, import_extras,
    import_options, import_preview, import_reformat,
};
pub use markup::TextFormatting;
pub use runs::{import_resume, import_status};
pub use scan::execute_pinned;
pub use scan::{dispatch_due, execute, request_scan};

use std::collections::{BTreeMap, BTreeSet};

use integration_sdk::SecretCipher;
use integration_sync::Capabilities;
use laravel::{abort_unless, db, prelude::*};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sync_redmine::{Client, Discovery, Failure, Operator, Settings};

use super::wizard::Actor;
use crate::config::services::{RedmineOrigins, app_secret_cipher};
use crate::models::{Project, ProjectPolicy, SyncPolicy, User};
use crate::services::audit_logger::AuditLogger;

fn operator() -> Operator {
    let config = laravel::config();
    let origins = config.section::<RedmineOrigins>();
    let entries = |value: &Option<String>| {
        value
            .as_deref()
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|origin| !origin.is_empty())
            .map(str::to_owned)
            .collect()
    };
    Operator {
        http_origins: entries(&origins.http),
        private_origins: entries(&origins.private),
    }
}

fn vault() -> laravel::Result<SecretCipher> {
    app_secret_cipher().map_err(|_| laravel::abort(503))
}

#[derive(db::FromRow)]
struct Connection {
    connection_id: i64,
    instance_fingerprint: String,
    organization_id: i64,
    settings_cipher: String,
    discovery_cipher: Option<String>,
    generation: i64,
    state: String,
    scheduled: bool,
    reauth_required: bool,
    live: bool,
    deferred: bool,
    error_code: Option<String>,
}

struct SafeSettings {
    base_url: String,
    auth_type: &'static str,
    username: Option<String>,
    has_custom_ca: bool,
    acknowledge_http: bool,
}

impl SafeSettings {
    fn from_settings(s: Settings) -> Self {
        let (auth_type, username) = match s.auth_type {
            sync_redmine::Auth::ApiKey => ("api_key", None),
            sync_redmine::Auth::Basic => ("basic", s.username),
        };
        Self {
            base_url: s.base_url.trim_end_matches('/').to_owned(),
            auth_type,
            username,
            has_custom_ca: s.custom_ca_pem.as_deref().is_some_and(|p| !p.trim().is_empty()),
            acknowledge_http: s.acknowledge_http,
        }
    }
}

pub struct UpdateConnection {
    pub auth_type: sync_redmine::Auth,
    pub username: Option<String>,
    pub password: Option<String>,
    pub custom_ca_pem: Option<String>,
    pub clear_custom_ca: bool,
    pub acknowledge_http: bool,
}

impl Connection {
    fn aad(&self, kind: &str) -> String {
        binding(
            self.organization_id,
            self.connection_id,
            &self.instance_fingerprint,
            kind,
        )
    }

    fn discovery(&self) -> laravel::Result<Discovery> {
        vault()?
            .decrypt_json(
                self.discovery_cipher.as_deref().or_abort(409)?,
                self.aad("discovery").as_bytes(),
            )
            .map_err(|_| laravel::abort(503))
    }

    fn stored_settings(&self) -> laravel::Result<Settings> {
        vault()?
            .decrypt_json(&self.settings_cipher, self.aad("settings").as_bytes())
            .map_err(|_| laravel::abort(503))
    }

    fn safe_settings(&self) -> Option<SafeSettings> {
        self.stored_settings().ok().map(SafeSettings::from_settings)
    }

    fn client(&self) -> laravel::Result<Client> {
        let settings = self.stored_settings()?;
        let client = Client::new(settings, &operator()).map_err(|_| laravel::abort(403))?;
        abort_unless(fingerprint(&client) == self.instance_fingerprint, 403)?;
        Ok(client)
    }

    fn fence(&self, generation: i64) -> laravel::Result<()> {
        abort_unless(
            self.live && self.generation == generation && self.state == "running",
            409,
        )
    }
}

fn binding(org: i64, id: i64, fingerprint: &str, kind: &str) -> String {
    format!("sync:redmine:v1:{org}:{id}:{fingerprint}:{kind}")
}

fn fingerprint(client: &Client) -> String {
    hex::encode(Sha256::digest(client.settings().base_url.as_bytes()))
}

async fn lock(actor: Actor, id: i64) -> laravel::Result<Connection> {
    let conn = owned(actor, id).await?;
    super::apps::current(actor, id, "redmine").await?;
    Ok(conn)
}

async fn owned(actor: Actor, id: i64) -> laravel::Result<Connection> {
    let Actor { user, org } = actor;
    SyncPolicy::authorize(user, org).await?;
    db::query!(
        "SELECT d.connection_id,c.instance_fingerprint,c.organization_id,d.settings_cipher,d.discovery_cipher,
            d.generation,d.state,d.scheduled,d.reauth_required,d.error_code,COALESCE(d.lease_until > clock_timestamp(),false) AS live,
            COALESCE(d.retry_at > clock_timestamp(),false) AS deferred
         FROM sync_redmine_connections d JOIN sync_connections c ON c.id=d.connection_id
         WHERE c.organization_id={org} AND c.created_by={user} AND c.id={id}
           AND c.provider='redmine' AND c.can_read AND NOT c.can_write FOR UPDATE OF d FOR SHARE OF c"
    ).select_one_as::<Connection>().await?.or_abort(404)
}

struct Permit {
    actor: Actor,
    id: i64,
    generation: i64,
}

#[async_trait::async_trait]
impl sync_redmine::Gate for Permit {
    async fn allowed(&self) -> bool {
        db::transaction(async |_| lock(self.actor, self.id).await?.fence(self.generation))
            .await
            .is_ok()
    }
}

async fn ids(id: i64) -> laravel::Result<Vec<i64>> {
    #[derive(db::FromRow)]
    struct Key {
        project_id: i64,
    }
    Ok(
        db::query!("SELECT project_id FROM sync_redmine_projects WHERE connection_id={id} ORDER BY project_id")
            .select_as::<Key>()
            .await?
            .into_iter()
            .map(|r| r.project_id)
            .collect(),
    )
}

async fn active_ids(id: i64) -> laravel::Result<Vec<i64>> {
    #[derive(db::FromRow)]
    struct Key {
        project_id: i64,
    }
    Ok(db::query!(
        "SELECT project_id FROM sync_redmine_projects
         WHERE connection_id={id} AND enabled ORDER BY project_id"
    )
    .select_as::<Key>()
    .await?
    .into_iter()
    .map(|r| r.project_id)
    .collect())
}

async fn disabled_ids(id: i64) -> laravel::Result<Vec<i64>> {
    #[derive(db::FromRow)]
    struct Key {
        project_id: i64,
    }
    Ok(db::query!(
        "SELECT project_id FROM sync_redmine_projects
         WHERE connection_id={id} AND NOT enabled ORDER BY project_id"
    )
    .select_as::<Key>()
    .await?
    .into_iter()
    .map(|r| r.project_id)
    .collect())
}

pub async fn list(actor: Actor) -> laravel::Result<Value> {
    #[derive(db::FromRow)]
    struct Row {
        id: i64,
        instance_fingerprint: String,
        settings_cipher: String,
        state: String,
        scheduled: bool,
        approved_projects: i64,
        staged_issues: i64,
        last_full_at: Option<laravel::time::Timestamp>,
        created_at: laravel::time::Timestamp,
    }
    #[derive(Serialize)]
    struct Item {
        id: i64,
        base_url: Option<String>,
        auth_type: Option<&'static str>,
        username: Option<String>,
        has_custom_ca: bool,
        acknowledge_http: bool,
        state: String,
        scheduled: bool,
        approved_projects: i64,
        staged_issues: i64,
        last_full_at: Option<laravel::time::Timestamp>,
        created_at: laravel::time::Timestamp,
    }
    let Actor { user, org } = actor;
    db::transaction(async |_| {
        SyncPolicy::authorize(user, org).await?;
        let rows = db::query!(
            "SELECT c.id,
                    c.instance_fingerprint,
                    d.settings_cipher,
                    CASE
                        WHEN d.reauth_required AND (d.lease_until IS NULL OR d.lease_until <= clock_timestamp()) THEN 'denied'
                        WHEN d.state IN ('running', 'queued') AND (d.lease_until IS NULL OR d.lease_until <= clock_timestamp()) THEN 'failed'
                        ELSE d.state
                    END AS state,
                    d.scheduled,
                    (SELECT count(*) FROM sync_redmine_projects p WHERE p.connection_id = c.id) AS approved_projects,
                    (SELECT count(*) FROM sync_redmine_inventory i WHERE i.connection_id = c.id AND i.verified) AS staged_issues,
                    d.last_full_at,
                    c.created_at
             FROM sync_redmine_connections d
             JOIN sync_connections c ON c.id = d.connection_id
             WHERE c.created_by = {user} AND c.organization_id = {org} AND c.can_read AND NOT c.can_write
               AND d.discovery_cipher IS NOT NULL AND sync_app_eligible(c.id)
             ORDER BY c.id DESC"
        )
        .select_as::<Row>()
        .await?;
        let cipher = vault().ok();
        let mut visible = Vec::with_capacity(rows.len());
        for row in rows {
            match db::transaction(async |_| super::apps::current(actor, row.id, "redmine").await).await {
                Ok(_) => {
                    let safe = cipher.as_ref().and_then(|c| {
                        let aad = binding(org, row.id, &row.instance_fingerprint, "settings");
                        c.decrypt_json::<Settings>(&row.settings_cipher, aad.as_bytes())
                            .ok()
                            .map(SafeSettings::from_settings)
                    });
                    visible.push(Item {
                        id: row.id,
                        base_url: safe.as_ref().map(|s| s.base_url.clone()),
                        auth_type: safe.as_ref().map(|s| s.auth_type),
                        username: safe.as_ref().and_then(|s| s.username.clone()),
                        has_custom_ca: safe.as_ref().is_some_and(|s| s.has_custom_ca),
                        acknowledge_http: safe.as_ref().is_some_and(|s| s.acknowledge_http),
                        state: row.state,
                        scheduled: row.scheduled,
                        approved_projects: row.approved_projects,
                        staged_issues: row.staged_issues,
                        last_full_at: row.last_full_at,
                        created_at: row.created_at,
                    });
                }
                Err(e) if matches!(e.status().as_u16(), 403 | 404) => continue,
                Err(e) => return Err(e),
            }
        }
        Ok(json!({ "connections": visible }))
    })
    .await
}

pub async fn discovery(actor: Actor, id: i64) -> laravel::Result<Value> {
    db::transaction(async |_| {
        let conn = lock(actor, id).await?;
        let mut info = conn.discovery()?;
        if conn.reauth_required {
            // Never expose the former key's project list or capabilities after revocation.
            info.projects.clear();
            info.version = None;
            for access in info.capabilities.values_mut() {
                *access = "unknown".into();
            }
        } else if conn.state == "complete" {
            info.capabilities.insert("issues".into(), "read".into());
            let proof = db::query!(
                "SELECT EXISTS(SELECT 1 FROM sync_redmine_inventory WHERE connection_id={id}
                 AND verified AND NOT pending_detail AND detail_cipher IS NOT NULL)"
            )
            .scalar::<bool>()
            .await?
            .unwrap_or(false);
            if proof {
                info.capabilities.insert("issue_details".into(), "read".into());
            }
        }
        let safe = conn.safe_settings();
        let mut result = json!(info);
        result["connection_id"] = json!(id);
        result["base_url"] = json!(safe.as_ref().map(|s| &s.base_url));
        result["auth_type"] = json!(safe.as_ref().map(|s| s.auth_type));
        result["username"] = json!(safe.as_ref().and_then(|s| s.username.as_deref()));
        result["has_custom_ca"] = json!(safe.as_ref().is_some_and(|s| s.has_custom_ca));
        result["acknowledge_http"] = json!(safe.as_ref().is_some_and(|s| s.acknowledge_http));
        Ok(result)
    })
    .await
}

mod relink;
pub async fn connect(
    actor: Actor,
    settings: Settings,
    reauthenticate_id: Option<i64>,
    installation: i64,
) -> laravel::Result<Value> {
    let approved = db::transaction(async |_| super::apps::selected(actor, installation).await).await?;
    let client = Client::new(settings, &operator()).map_err(|_| laravel::abort(422))?;
    if let Some(id) = reauthenticate_id
        && !super::apps::live(id).await?
    {
        return Box::pin(relink::replace(actor, id, approved, client)).await;
    }
    let hash = fingerprint(&client);
    let Actor { user, org } = actor;
    let (id, generation, encrypted_settings) = db::transaction(async |_| {
        SyncPolicy::authorize(user, org).await?;
        abort_unless(super::apps::selected(actor, installation).await? == approved, 409)?;
        let existing = db::query!(
            "SELECT id FROM sync_connections WHERE organization_id={org}
            AND provider='redmine' AND instance_fingerprint={hash}"
        )
        .scalar::<i64>()
        .await?;
        let id = if let Some(id) = existing {
            let conn = lock(actor, id).await?;
            db::query!(
                "SELECT connection_id FROM sync_app_links WHERE connection_id={id} AND installation={installation}"
            )
            .scalar::<i64>()
            .await?
            .or_abort(403)?;
            super::snapshot::available(id).await?;
            super::exchange::inactive(id).await?;
            let allowed = match reauthenticate_id {
                Some(expected) => expected == id && conn.reauth_required && conn.discovery_cipher.is_some(),
                None => conn.discovery_cipher.is_none(),
            };
            abort_unless(!conn.live && !conn.deferred && allowed, 409)?;
            id
        } else {
            abort_unless(reauthenticate_id.is_none(), 409)?;
            let id = super::insert(
                user,
                org,
                "redmine",
                &client.settings().base_url,
                Capabilities {
                    read: true,
                    write: false,
                },
            )
            .await?;
            super::apps::attach(actor, id, "redmine", approved, None, false).await?;
            id
        };
        let sealed = vault()?
            .encrypt_json(client.settings(), binding(org, id, &hash, "settings").as_bytes())
            .map_err(|_| laravel::abort(503))?;
        let generation = db::query!(
            "INSERT INTO sync_redmine_connections (connection_id,settings_cipher,state,lease_until)
             VALUES ({id},{sealed},'running',clock_timestamp()+interval '2 minutes')
             ON CONFLICT (connection_id) DO UPDATE SET
               generation=sync_redmine_connections.generation+1, state='running',lease_until=EXCLUDED.lease_until
             RETURNING generation"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        Ok((id, generation, sealed))
    })
    .await?;
    // Credentials are sealed before any I/O. No transaction spans DNS or HTTP.
    let client = client.guarded(Permit { actor, id, generation });
    let discovered = tokio::time::timeout(std::time::Duration::from_secs(90), client.discover())
        .await
        .unwrap_or(Err(Failure::Timeout));
    match discovered {
        Ok(result) => {
            // The replacement may not silently drop a previously approved project.
            let approved = ids(id).await?;
            if !approved.is_empty() && result.approve(&approved).is_err() {
                fail(actor, id, generation, Failure::Denied).await?;
                return Err(laravel::abort(403));
            }
            let sealed = vault()?
                .encrypt_json(&result, binding(org, id, &hash, "discovery").as_bytes())
                .map_err(|_| laravel::abort(503))?;
            db::transaction(async |_| {
                lock(actor,id).await?.fence(generation)?;
                db::query!("UPDATE sync_redmine_connections SET discovery_cipher={sealed},settings_cipher={encrypted_settings},
                    reauth_required=false,scheduled=false,upper_bound=NULL,last_full_at=NULL,lease_until=NULL,
                    state='ready', error_code=NULL,retry_at=NULL WHERE connection_id={id}").update().await?;
                Ok(())
            }).await?;
            discovery(actor, id).await
        }
        Err(error) => {
            fail(actor, id, generation, error).await?;
            Err(laravel::abort(if error == Failure::Denied { 403 } else { 502 }))
        }
    }
}

// A schedule restart is a separate consent, not a side effect of renewing
// credentials. Only the owner can preview the frozen scope after a fresh
// complete scan, and only the same verified generation can consume it.
async fn schedule_preview(actor: Actor, conn: &Connection, projects: &[i64]) -> laravel::Result<Option<String>> {
    if conn.scheduled || conn.state != "complete" || conn.live || conn.reauth_required || projects.is_empty() {
        return Ok(None);
    }
    let id = conn.connection_id;
    let verified = db::query!("SELECT connection_id FROM sync_redmine_connections WHERE connection_id={id}
        AND last_full_at IS NOT NULL AND graph_generation=generation AND graph_checked_at>clock_timestamp()-interval '10 minutes'")
        .scalar::<i64>().await?;
    let Some(_) = verified else { return Ok(None) };
    let epoch = super::apps::current(actor, id, "redmine").await?;
    Ok(Some(super::graph::digest(&(
        "redmine-schedule-v1",
        actor.org,
        actor.user,
        id,
        epoch,
        conn.generation,
        projects,
    ))))
}

pub async fn approve(
    actor: Actor,
    id: i64,
    project_ids: &[i64],
    scheduled: bool,
    schedule_seal: Option<&str>,
) -> laravel::Result<Value> {
    let user = actor.user;
    db::transaction(async |_| {
        let conn = lock(actor, id).await?;
        super::snapshot::available(id).await?;
        super::exchange::inactive(id).await?;
        abort_unless(!conn.live && !conn.reauth_required, 409)?;
        let approved = ids(id).await?;
        if !approved.is_empty() {
            abort_unless(scheduled && project_ids == approved.as_slice(), 409)?;
            let expected = schedule_preview(actor, &conn, &approved).await?.or_abort(409)?;
            abort_unless(schedule_seal == Some(expected.as_str()), 409)?;
            db::query!("UPDATE sync_redmine_connections SET scheduled=true WHERE connection_id={id}")
                .update()
                .await?;
            return Ok(());
        }
        abort_unless(schedule_seal.is_none(), 409)?;
        let selected = conn
            .discovery()?
            .approve(project_ids)
            .map_err(|_| laravel::abort(422))?;
        for project in selected {
            db::query!(
                "INSERT INTO sync_redmine_projects (connection_id,project_id,approved_by)
                VALUES ({id},{project},{user})"
            )
            .statement()
            .await?;
            db::query!(
                "INSERT INTO sync_redmine_streams (connection_id,project_id,resource)
                VALUES ({id},{project},'issues'),({id},{project},'issue_details')"
            )
            .statement()
            .await?;
        }
        db::query!(
            "UPDATE sync_redmine_connections SET scheduled={scheduled},state='ready'
              WHERE connection_id={id}"
        )
        .update()
        .await?;
        Ok(())
    })
    .await?;
    status(actor, id).await
}

pub async fn update(actor: Actor, id: i64, input: UpdateConnection) -> laravel::Result<Value> {
    let Actor { org, .. } = actor;
    let (client, hash, generation, prev_state, prev_reauth, encrypted_settings, creds_changed) =
        db::transaction(async |_| {
            let conn = lock(actor, id).await?;
            super::snapshot::available(id).await?;
            super::exchange::inactive(id).await?;
            abort_unless(!conn.live && !conn.deferred && conn.discovery_cipher.is_some(), 409)?;
            let existing = conn.stored_settings()?;
            let auth_changed = matches!(
                (&existing.auth_type, &input.auth_type),
                (sync_redmine::Auth::ApiKey, sync_redmine::Auth::Basic)
                    | (sync_redmine::Auth::Basic, sync_redmine::Auth::ApiKey)
            );
            let provided_password = input.password.filter(|p| !p.is_empty());
            let password_changed = provided_password.is_some();
            if auth_changed && !password_changed {
                return Err(laravel::abort(422));
            }
            let password = provided_password.unwrap_or(existing.password);
            let username = match input.auth_type {
                sync_redmine::Auth::ApiKey => None,
                sync_redmine::Auth::Basic => input
                    .username
                    .filter(|u| !u.trim().is_empty())
                    .or_else(|| existing.username.clone()),
            };
            let username_changed = username != existing.username;
            let custom_ca_pem = if input.clear_custom_ca {
                None
            } else if let Some(pem) = input.custom_ca_pem.filter(|p| !p.trim().is_empty()) {
                Some(pem)
            } else {
                existing.custom_ca_pem
            };
            let next_settings = Settings {
                base_url: existing.base_url,
                auth_type: input.auth_type,
                username,
                password,
                custom_ca_pem,
                acknowledge_http: input.acknowledge_http,
            };
            let client = Client::new(next_settings, &operator()).map_err(|_| laravel::abort(422))?;
            let hash = fingerprint(&client);
            abort_unless(hash == conn.instance_fingerprint, 403)?;
            let sealed = vault()?
                .encrypt_json(client.settings(), binding(org, id, &hash, "settings").as_bytes())
                .map_err(|_| laravel::abort(503))?;
            let prev_state = if matches!(conn.state.as_str(), "running" | "queued") {
                "failed".to_owned()
            } else {
                conn.state.clone()
            };
            let prev_reauth = conn.reauth_required;
            let generation = db::query!(
                "UPDATE sync_redmine_connections
                 SET generation = generation + 1,
                     state = 'running',
                     lease_until = clock_timestamp() + interval '2 minutes'
                 WHERE connection_id = {id}
                 RETURNING generation"
            )
            .scalar::<i64>()
            .await?
            .or_abort(409)?;
            Ok((
                client,
                hash,
                generation,
                prev_state,
                prev_reauth,
                sealed,
                auth_changed || password_changed || username_changed,
            ))
        })
        .await?;

    let restore_on_error = |status_code: u16, prev_state: String| async move {
        let _ = db::transaction(async |_| {
            let conn = lock(actor, id).await?;
            conn.fence(generation)?;
            db::query!(
                "UPDATE sync_redmine_connections
                 SET state = {prev_state}, lease_until = NULL
                 WHERE connection_id = {id}"
            )
            .update()
            .await?;
            Ok(())
        })
        .await;
        Err(laravel::abort(status_code))
    };

    let client = client.guarded(Permit { actor, id, generation });
    let discovered = tokio::time::timeout(std::time::Duration::from_secs(90), client.discover())
        .await
        .unwrap_or(Err(Failure::Timeout));

    match discovered {
        Ok(result) => {
            let approved = ids(id).await?;
            if !approved.is_empty() && result.approve(&approved).is_err() {
                return restore_on_error(403, prev_state).await;
            }
            let sealed_discovery = vault()?
                .encrypt_json(&result, binding(org, id, &hash, "discovery").as_bytes())
                .map_err(|_| laravel::abort(503))?;
            let next_state = if prev_state == "paused" {
                "paused"
            } else if prev_state == "complete" && !creds_changed && !prev_reauth {
                "complete"
            } else {
                "ready"
            };
            let reset_scan_bounds = creds_changed || prev_reauth;
            db::transaction(async |_| {
                lock(actor, id).await?.fence(generation)?;
                db::query!(
                    "UPDATE sync_redmine_connections
                     SET discovery_cipher = {sealed_discovery},
                         settings_cipher = {encrypted_settings},
                         reauth_required = false,
                         scheduled = CASE WHEN {prev_reauth} THEN false ELSE scheduled END,
                         upper_bound = CASE WHEN {reset_scan_bounds} THEN NULL ELSE upper_bound END,
                         last_full_at = CASE WHEN {reset_scan_bounds} THEN NULL ELSE last_full_at END,
                         lease_until = NULL,
                         state = {next_state},
                         error_code = NULL,
                         retry_at = NULL
                     WHERE connection_id = {id}"
                )
                .update()
                .await?;
                Ok(())
            })
            .await?;
            discovery(actor, id).await
        }
        Err(error) => {
            let status_code = if error == Failure::Denied { 403 } else { 502 };
            restore_on_error(status_code, prev_state).await
        }
    }
}

pub async fn update_projects(actor: Actor, id: i64, project_ids: &[i64], scheduled: bool) -> laravel::Result<Value> {
    let user = actor.user;
    db::transaction(async |_| {
        let conn = lock(actor, id).await?;
        super::snapshot::available(id).await?;
        super::exchange::inactive(id).await?;
        abort_unless(
            !conn.live && !conn.reauth_required && conn.discovery_cipher.is_some(),
            409,
        )?;
        let selected = conn
            .discovery()?
            .approve(project_ids)
            .map_err(|_| laravel::abort(422))?;
        let current = ids(id).await?;
        let to_add: Vec<i64> = selected.iter().copied().filter(|p| !current.contains(p)).collect();
        let to_remove: Vec<i64> = current.iter().copied().filter(|p| !selected.contains(p)).collect();
        for project in &to_add {
            db::query!(
                "INSERT INTO sync_redmine_projects (connection_id, project_id, approved_by)
                 VALUES ({id}, {project}, {user})"
            )
            .statement()
            .await?;
            db::query!(
                "INSERT INTO sync_redmine_streams (connection_id, project_id, resource)
                 VALUES ({id}, {project}, 'issues'), ({id}, {project}, 'issue_details')"
            )
            .statement()
            .await?;
        }
        for project in &to_remove {
            db::query!(
                "DELETE FROM sync_redmine_projects
                 WHERE connection_id = {id} AND project_id = {project}"
            )
            .statement()
            .await?;
        }
        let next_scheduled = scheduled && !active_ids(id).await?.is_empty();
        if !to_add.is_empty() || !to_remove.is_empty() {
            db::query!(
                "UPDATE sync_redmine_connections
                 SET scheduled = {next_scheduled},
                     state = 'ready',
                     generation = generation + 1,
                     upper_bound = NULL,
                     last_full_at = NULL,
                     graph_generation = NULL,
                     graph_checked_at = NULL,
                     error_code = NULL
                 WHERE connection_id = {id}"
            )
            .update()
            .await?;
        } else {
            db::query!(
                "UPDATE sync_redmine_connections
                 SET scheduled = {next_scheduled}
                 WHERE connection_id = {id}"
            )
            .update()
            .await?;
        }
        Ok(())
    })
    .await?;
    status(actor, id).await
}

pub async fn set_project_enabled(actor: Actor, id: i64, project_id: i64, enabled: bool) -> laravel::Result<Value> {
    abort_unless(project_id > 0, 422)?;
    db::transaction(async |_| {
        let conn = lock(actor, id).await?;
        super::snapshot::available(id).await?;
        super::exchange::inactive(id).await?;
        abort_unless(
            !conn.live && !conn.reauth_required && conn.discovery_cipher.is_some(),
            409,
        )?;
        let prev = db::query!(
            "SELECT enabled FROM sync_redmine_projects
             WHERE connection_id = {id} AND project_id = {project_id}"
        )
        .scalar::<bool>()
        .await?
        .or_abort(404)?;
        if prev != enabled {
            db::query!(
                "UPDATE sync_redmine_projects
                 SET enabled = {enabled}
                 WHERE connection_id = {id} AND project_id = {project_id}"
            )
            .update()
            .await?;
            let has_active = !active_ids(id).await?.is_empty();
            let keep_scheduled = conn.scheduled && has_active;
            if enabled {
                let next_state = if matches!(conn.state.as_str(), "complete" | "failed") {
                    "ready"
                } else {
                    conn.state.as_str()
                };
                db::query!(
                    "UPDATE sync_redmine_connections
                     SET scheduled = {keep_scheduled},
                         state = {next_state},
                         generation = generation + 1,
                         upper_bound = NULL,
                         last_full_at = NULL,
                         graph_generation = NULL,
                         graph_checked_at = NULL,
                         error_code = NULL
                     WHERE connection_id = {id}"
                )
                .update()
                .await?;
            } else {
                db::query!(
                    "UPDATE sync_redmine_connections
                     SET scheduled = {keep_scheduled},
                         generation = generation + 1,
                         upper_bound = NULL,
                         graph_generation = NULL,
                         graph_checked_at = NULL
                     WHERE connection_id = {id}"
                )
                .update()
                .await?;
            }
        }
        Ok(())
    })
    .await?;
    status(actor, id).await
}

pub async fn remove_project(actor: Actor, id: i64, project_id: i64, purge_imported: bool) -> laravel::Result<Value> {
    abort_unless(project_id > 0, 422)?;
    let org = actor.org;
    let starter = if purge_imported {
        Some(User::find_or_fail(actor.user as u64).await?)
    } else {
        None
    };

    let (purged_issues, affected_goal_ids, touched_project_ids) = db::transaction(async |_| {
        let conn = lock(actor, id).await?;
        super::snapshot::available(id).await?;
        super::exchange::inactive(id).await?;
        abort_unless(
            !conn.live && !conn.reauth_required && conn.discovery_cipher.is_some(),
            409,
        )?;
        db::query!(
            "SELECT project_id FROM sync_redmine_projects
             WHERE connection_id = {id} AND project_id = {project_id}"
        )
        .scalar::<i64>()
        .await?
        .or_abort(404)?;

        let mut purged: u64 = 0;
        let mut goal_ids: Vec<u64> = Vec::new();
        let mut touched_projects: Vec<u64> = Vec::new();

        if purge_imported {
            #[derive(db::FromRow)]
            struct ImportedIssueRow {
                issue_id: i64,
                project_id: i64,
            }
            let imported_rows = db::query!(
                "SELECT DISTINCT o.issue_id, i.project_id
                 FROM sync_issue_origins o
                 JOIN sync_redmine_inventory inv
                   ON inv.connection_id = o.connection_id
                  AND inv.source_id::text = o.source_id
                 JOIN issues i ON i.id = o.issue_id
                 WHERE o.connection_id = {id}
                   AND inv.project_id = {project_id}"
            )
            .select_as::<ImportedIssueRow>()
            .await?;

            if !imported_rows.is_empty() {
                let user = starter.as_ref().or_abort(403)?;
                let target_pids: BTreeSet<i64> = imported_rows.iter().map(|r| r.project_id).collect();
                for &pid in &target_pids {
                    let project = Project::find_or_fail(pid as u64).await?;
                    abort_unless(project.organization_id == org as u64, 403)?;
                    user.authorize(ProjectPolicy::delete_issues, &project).await?;
                    touched_projects.push(project.id);
                }
                let issue_ids_u64: Vec<u64> = imported_rows.iter().map(|r| r.issue_id as u64).collect();
                goal_ids = compasify_work_core::host::current()
                    .cleanup_goal_links_for_issues(&issue_ids_u64)
                    .await?;
                db::query!(
                    "DELETE FROM sync_relation_effects
                     WHERE connection_id = {id}
                       AND (issue_id IN (
                               SELECT source_id FROM sync_redmine_inventory
                               WHERE connection_id = {id} AND project_id = {project_id}
                           )
                         OR issue_to_id IN (
                               SELECT source_id FROM sync_redmine_inventory
                               WHERE connection_id = {id} AND project_id = {project_id}
                           ))"
                )
                .statement()
                .await?;
                db::query!(
                    "DELETE FROM sync_relation_reports
                     WHERE connection_id = {id}
                       AND (issue_id IN (
                               SELECT source_id FROM sync_redmine_inventory
                               WHERE connection_id = {id} AND project_id = {project_id}
                           )
                         OR issue_to_id IN (
                               SELECT source_id FROM sync_redmine_inventory
                               WHERE connection_id = {id} AND project_id = {project_id}
                           ))"
                )
                .statement()
                .await?;
                // Deleting issues cascades sync_issue_origins, sync_redmine_issue_redirects, comments, and links.
                purged = db::query!(
                    "DELETE FROM issues
                     WHERE organization_id = {org}
                       AND id IN (
                           SELECT o.issue_id
                           FROM sync_issue_origins o
                           JOIN sync_redmine_inventory inv
                             ON inv.connection_id = o.connection_id
                            AND inv.source_id::text = o.source_id
                           WHERE o.connection_id = {id}
                             AND inv.project_id = {project_id}
                       )"
                )
                .update()
                .await?;
            }
        }

        // Cascades sync_redmine_streams and sync_redmine_inventory for this project.
        db::query!(
            "DELETE FROM sync_redmine_projects
             WHERE connection_id = {id} AND project_id = {project_id}"
        )
        .statement()
        .await?;

        let remaining_all = ids(id).await?;
        let remaining_active = active_ids(id).await?;
        let keep_scheduled = conn.scheduled && !remaining_active.is_empty();
        let next_state = if remaining_all.is_empty() || conn.state == "failed" {
            "ready"
        } else {
            conn.state.as_str()
        };
        db::query!(
            "UPDATE sync_redmine_connections
             SET scheduled = {keep_scheduled},
                 state = {next_state},
                 generation = generation + 1,
                 upper_bound = NULL,
                 last_full_at = NULL,
                 graph_generation = NULL,
                 graph_checked_at = NULL,
                 error_code = NULL
             WHERE connection_id = {id}"
        )
        .update()
        .await?;

        Ok((purged, goal_ids, touched_projects))
    })
    .await?;

    if !affected_goal_ids.is_empty()
        && let Err(error) = compasify_work_core::host::current()
            .recalculate_goal_ids(&affected_goal_ids)
            .await
    {
        tracing::warn!(connection_id = id, project_id, %error, "Could not recalculate deleted goal links");
    }
    if !touched_project_ids.is_empty()
        && let Err(error) = compasify_work_core::host::current()
            .recalculate_goal_rollups(&[], &touched_project_ids)
            .await
    {
        tracing::warn!(connection_id = id, project_id, %error, "Could not recalculate project goals after purge");
    }
    if purged_issues > 0 {
        let _ = AuditLogger::record(
            org as u64,
            Some(actor.user as u64),
            "sync",
            "redmine_project.purged",
            Some("SyncConnection"),
            Some(id as u64),
            format!("Removed Redmine project #{project_id} and purged {purged_issues} imported issues"),
            json!({
                "connection_id": id,
                "redmine_project_id": project_id,
                "purged_issues": purged_issues,
            }),
            None,
        )
        .await;
    }

    let mut payload = status(actor, id).await?;
    if let Some(obj) = payload.as_object_mut() {
        obj.insert("removed_project_id".to_owned(), json!(project_id));
        obj.insert("purged_issues".to_owned(), json!(purged_issues));
    }
    Ok(payload)
}

pub async fn destroy(actor: Actor, id: i64) -> laravel::Result<Value> {
    db::transaction(async |_| {
        let conn = lock(actor, id).await?;
        super::snapshot::available(id).await?;
        super::exchange::inactive(id).await?;
        abort_unless(!conn.live, 409)?;
        let has_snapshot_history =
            db::query!("SELECT EXISTS(SELECT 1 FROM sync_snapshot_runs WHERE connection_id = {id})")
                .scalar::<bool>()
                .await?
                .unwrap_or(false);
        let has_absence_reviews = db::query!(
            "SELECT EXISTS(
                SELECT 1
                FROM sync_absence_reviews r
                JOIN sync_exchange_intents i ON i.id = r.operation
                WHERE i.connection_id = {id}
            )"
        )
        .scalar::<bool>()
        .await?
        .unwrap_or(false);
        abort_unless(!has_snapshot_history && !has_absence_reviews, 409)?;
        db::query!("DELETE FROM sync_app_links WHERE connection_id = {id}")
            .statement()
            .await?;
        db::query!("DELETE FROM sync_connections WHERE id = {id}")
            .statement()
            .await?;
        Ok(json!({ "deleted": true, "id": id }))
    })
    .await
}

pub async fn pause(actor: Actor, id: i64) -> laravel::Result<Value> {
    db::transaction(async |_| {
        let conn = lock(actor, id).await?;
        super::snapshot::available(id).await?;
        super::exchange::inactive(id).await?;
        abort_unless(conn.discovery_cipher.is_some() && !conn.reauth_required, 409)?;
        db::query!(
            "UPDATE sync_redmine_connections SET scheduled=false,state='paused',generation=generation+1,
            lease_until=NULL WHERE connection_id={id}"
        )
        .update()
        .await?;
        Ok(())
    })
    .await?;
    status(actor, id).await
}

async fn fail(actor: Actor, id: i64, generation: i64, error: Failure) -> laravel::Result<()> {
    let code = error.code();
    let denied = error == Failure::Denied;
    let refresh = denied || matches!(error, Failure::Inconsistent | Failure::Missing);
    let delay = if let Failure::RetryAfter(secs) = error {
        secs.max(1)
    } else {
        0
    };
    // An excessive delay fails closed; never truncate to a shorter cooldown.
    let indefinite = delay > i32::MAX as u64;
    let seconds = delay.min(i32::MAX as u64) as i64;
    db::transaction(async |_| {
        let conn=lock(actor,id).await?;
        conn.fence(generation)?;
        let reauth=conn.reauth_required || denied;
        let state=if reauth {"denied"} else {"failed"};
        if reauth {
            db::query!("UPDATE sync_redmine_inventory SET verified=false,pending_detail=false
                 WHERE connection_id={id}").update().await?;
        }
        db::query!(
            "UPDATE sync_redmine_connections SET state={state}, reauth_required={reauth}, error_code={code}, lease_until=NULL,
             scheduled=scheduled AND NOT {denied},due_at=clock_timestamp()+interval '5 minutes',
             upper_bound=CASE WHEN {refresh} THEN NULL ELSE upper_bound END,
             last_full_at=CASE WHEN {refresh} THEN NULL ELSE last_full_at END,
             retry_at=CASE WHEN {indefinite} THEN 'infinity'::timestamptz
                ELSE clock_timestamp()+{seconds}::bigint*interval '1 second' END WHERE connection_id={id}"
        ).update().await?;
        Ok(())
    }).await
}

pub async fn status(actor: Actor, id: i64) -> laravel::Result<Value> {
    #[derive(db::FromRow, Serialize)]
    struct Stream {
        project_id: i64,
        resource: String,
        entities: i64,
        watermark: Option<laravel::time::Timestamp>,
    }
    db::transaction(async |_| {
        let conn = lock(actor,id).await?;
        let streams = db::query!(
            "SELECT s.project_id,s.resource,s.watermark,
                count(i.source_id) FILTER (WHERE i.verified AND (s.resource='issues' OR (i.detail_cipher IS NOT NULL AND NOT i.pending_detail))) AS entities
             FROM sync_redmine_streams s LEFT JOIN sync_redmine_inventory i
                ON i.connection_id=s.connection_id AND i.project_id=s.project_id
             WHERE s.connection_id={id} GROUP BY s.project_id,s.resource,s.watermark ORDER BY s.project_id,s.resource"
        ).select_as::<Stream>().await?;
        let expired = !conn.live && matches!(conn.state.as_str(),"running"|"queued");
        let state = if expired && conn.reauth_required { "denied" } else if expired { "failed" } else { &conn.state };
        let projects=ids(id).await?;
        let disabled_project_ids=disabled_ids(id).await?;
        #[derive(db::FromRow)]
        struct ImportedCount {
            project_id: i64,
            count: i64,
        }
        let imported_by_project: BTreeMap<String, i64> = db::query!(
            "SELECT inv.project_id, count(DISTINCT o.issue_id) AS count
             FROM sync_redmine_inventory inv
             JOIN sync_issue_origins o
               ON o.connection_id = inv.connection_id
              AND o.source_id = inv.source_id::text
             JOIN issues i
               ON i.id = o.issue_id
              AND i.deleted_at IS NULL
             WHERE inv.connection_id = {id}
             GROUP BY inv.project_id"
        )
        .select_as::<ImportedCount>()
        .await?
        .into_iter()
        .map(|r| (r.project_id.to_string(), r.count))
        .collect();
        let schedule_seal=schedule_preview(actor,&conn,&projects).await?;
        Ok(json!({"connection_id":id,"project_ids":projects,"disabled_project_ids":disabled_project_ids,
            "imported_by_project":imported_by_project,"scheduled":conn.scheduled,"schedule_seal":schedule_seal,
            "state":state,"error":if expired {Some("lease_expired")} else {conn.error_code.as_deref()},
            "streams":streams}))
    }).await
}

/// Read only the current generation of a successfully verified, approved scope.
/// Caller holds the graph transaction. No HTTP or untrusted endpoint here.
pub(super) async fn graph_rows(
    actor: Actor,
    id: i64,
    manifest: &sync_redmine::graph::Manifest,
    projects: &[i64],
    rest: bool,
) -> laravel::Result<Vec<Value>> {
    let has = db::query!("SELECT connection_id FROM sync_redmine_connections WHERE connection_id={id}")
        .scalar::<i64>()
        .await?
        .is_some();
    super::exchange::inactive(id).await?;
    if !has {
        // An offline-only snapshot connection has no REST credential.
        abort_unless(!rest, 409)?;
        return Ok(vec![]);
    }
    let conn = lock(actor, id).await?;
    super::exchange::inactive(id).await?;
    abort_unless(!conn.reauth_required && !conn.live && ids(id).await? == projects, 409)?;
    db::query!(
        "SELECT connection_id FROM sync_redmine_connections WHERE connection_id={id}
        AND graph_generation=generation AND graph_checked_at>clock_timestamp()-interval '10 minutes'
        AND state='complete'"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)?;
    let discovery = conn.discovery()?;
    abort_unless(discovery.version.as_deref().is_none_or(|v| v == manifest.version), 409)?;
    manifest
        .verify_scope(&discovery.projects)
        .map_err(|_| laravel::abort(403))?;
    if !rest {
        return Ok(vec![]);
    }
    abort_unless(conn.state == "complete" && discovery.version.is_some(), 409)?;
    #[derive(db::FromRow)]
    struct Row {
        project_id: i64,
        source_id: i64,
        detail_cipher: String,
    }
    let bounded = db::query!(
        "SELECT count(*)<=10000 AND COALESCE(sum(octet_length(detail_cipher)),0)<=67108864
        FROM sync_redmine_inventory WHERE connection_id={id} AND verified"
    )
    .scalar::<bool>()
    .await?
    .unwrap_or(false);
    abort_unless(bounded, 413)?;
    let rows = db::query!(
        "SELECT i.project_id,i.source_id,i.detail_cipher FROM sync_redmine_inventory i
         JOIN sync_redmine_projects p USING(connection_id,project_id)
         WHERE i.connection_id={id} AND i.verified AND NOT i.pending_detail
           AND i.detail_updated_at=i.source_updated_at ORDER BY i.source_id FOR SHARE OF i,p"
    )
    .select_as::<Row>()
    .await?;
    let count = db::query!("SELECT count(DISTINCT source_id) FROM sync_redmine_inventory WHERE connection_id={id}")
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
    abort_unless(count as usize == rows.len(), 409)?;
    let cipher = vault()?;
    let mut bodies = Vec::with_capacity(rows.len());
    for row in rows {
        let aad = conn.aad(&format!("issue_details:{}:{}", row.project_id, row.source_id));
        let body: Value = cipher
            .decrypt_json(&row.detail_cipher, aad.as_bytes())
            .map_err(|_| laravel::abort(409))?;
        abort_unless(
            body["id"] == row.source_id && body["project"]["id"] == row.project_id,
            409,
        )?;
        bodies.push(body);
    }
    Ok(bodies)
}

/// Never infer conditional write support from an administrator's API key.
/// The rehearsal bridge is process-local; the Client is only an identity proof.
pub(super) async fn sandbox(
    actor: Actor,
    id: i64,
    receipt_only: bool,
) -> laravel::Result<sync_redmine::bridge::Sandbox> {
    let conn = lock(actor, id).await?;
    super::snapshot::available(id).await?;
    let config = laravel::config();
    let opt = config.section::<RedmineOrigins>();
    abort_unless(
        opt.environment.as_deref() == Some("testing")
            && (conn.state == "complete" || receipt_only && matches!(conn.state.as_str(), "ready" | "paused"))
            && !conn.live
            && !conn.deferred
            && !conn.reauth_required
            && conn.discovery()?.version.as_deref() == Some("6.1.7"),
        403,
    )?;
    let token = opt.sandbox.as_deref().or_abort(403)?;
    sync_redmine::bridge::Sandbox::open(&conn.client()?, token).map_err(|_| laravel::abort(403))
}

struct LivePermit {
    actor: Actor,
    id: i64,
    generation: i64,
}

#[async_trait::async_trait]
impl sync_redmine::Gate for LivePermit {
    async fn allowed(&self) -> bool {
        db::transaction(async |_| {
            let conn = lock(self.actor, self.id).await?;
            abort_unless(!conn.reauth_required && conn.generation == self.generation, 403)?;
            Ok(())
        })
        .await
        .is_ok()
    }
}

/// Builds an SSRF-safe, app-gated live Redmine HTTP client for real instances.
pub(super) async fn live_client(actor: Actor, id: i64) -> laravel::Result<Client> {
    let conn = lock(actor, id).await?;
    super::snapshot::available(id).await?;
    abort_unless(!conn.reauth_required && conn.discovery_cipher.is_some(), 409)?;
    let generation = conn.generation;
    Ok(conn.client()?.guarded(LivePermit { actor, id, generation }))
}
