//! Host-side authorization, never influenced by a remote project ID, sample
//! provider, client-supplied URL or by the presence of operator credentials.
//! Call inside the same transaction as the protected query. The shared lock
//! pairs with the exclusive app catalog lock, including block/unblock changes.
use super::wizard::Actor;
use crate::actions::apps::namespace::SYNC_IDS;
use crate::models::{Project, ProjectPolicy, SyncPolicy, User};
use crate::services::audit_logger::AuditLogger;
use laravel::{abort_unless, db, prelude::*};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(db::FromRow, Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) struct Pin {
    pub installation: i64,
    pub generation: i64,
    pub scope: i64,
    pub revision: i64,
}

async fn lock(provider: &str) -> laravel::Result<&'static str> {
    let app = SYNC_IDS
        .iter()
        .copied()
        .find(|id| id.strip_prefix("sync-") == Some(provider))
        .or_abort(403)?;
    db::query!("SELECT pg_advisory_xact_lock_shared(131313,hashtext({app}))")
        .statement()
        .await?;
    Ok(app)
}

async fn project(actor: Actor, target: i64) -> laravel::Result<()> {
    let org = actor.org;
    // Preflight never takes a shared row lock that a later graph/catalog
    // transaction would upgrade after waiting for the connection. Projection
    // still owns the canonical FOR UPDATE + policy recheck on every target.
    db::query!("SELECT id FROM projects WHERE organization_id={org} AND id={target} AND archived_at IS NULL")
        .scalar::<i64>()
        .await?
        .or_abort(403)?;
    let project = Project::find_or_fail(target as u64).await?;
    let user = User::find_or_fail(actor.user as u64).await?;
    user.authorize(ProjectPolicy::administer, &project).await?;
    user.authorize(ProjectPolicy::browse, &project).await?;
    Ok(())
}

pub(super) async fn effective(actor: Actor, provider: &str, target: i64) -> laravel::Result<Pin> {
    let Actor { org, user } = actor;
    SyncPolicy::authorize(user, org).await?;
    let app = lock(provider).await?;
    let pin = db::query!("SELECT installation,generation,scope,revision FROM sync_app_effective({org},{app},{target})")
        .select_one_as::<Pin>()
        .await?
        .or_abort(403)?;
    if target != 0 {
        project(actor, target).await?;
    }
    Ok(pin)
}

pub(super) async fn selected(actor: Actor, installation: i64) -> laravel::Result<Pin> {
    let org = actor.org;
    let scope = db::query!(
        "SELECT scope FROM app_bindings WHERE installation={installation} AND org={org} AND app='sync-redmine'"
    )
    .scalar::<i64>()
    .await?
    .or_abort(403)?;
    let pin = effective(actor, "redmine", scope).await?;
    abort_unless(pin.installation == installation, 403)?;
    Ok(pin)
}

/// Returns true when the organization has at least one active, verified `sync-jira` installation.
pub async fn jira_archive_enabled(org: u64) -> laravel::Result<bool> {
    Ok(jira_archive_revision(org).await?.is_some())
}

/// Include tombstones to reject queued imports after disable and reinstall.
pub async fn jira_archive_revision(org: u64) -> laravel::Result<Option<i64>> {
    let org_id = org as i64;
    lock("jira").await?;
    db::query!(
        "SELECT max(revision) FROM app_scopes WHERE org={org_id} AND app='sync-jira' AND EXISTS(
            SELECT 1 FROM app_bindings b
            WHERE b.org={org_id} AND b.app='sync-jira'
              AND EXISTS(SELECT 1 FROM sync_app_effective({org_id},'sync-jira',b.scope))
        )"
    )
    .scalar::<Option<i64>>()
    .await
    .map(Option::flatten)
}

/// Validate all destinations before creating users. The transaction holds
/// the Jira and membership locks through the archive writes.
pub async fn archive_targets(
    job: &crate::models::ImportJob,
    archive: &sync_jira::archive::JiraArchive,
    revision: i64,
) -> laravel::Result<std::collections::HashMap<String, Project>> {
    use crate::actions::importer::normalize_project_key;
    use crate::models::{Organization, OrganizationPolicy};
    let actor = Actor {
        user: job.started_by as i64,
        org: job.organization_id as i64,
    };
    SyncPolicy::authorize(actor.user, actor.org).await?;
    abort_unless(jira_archive_revision(job.organization_id).await? == Some(revision), 409)?;
    let keys = archive
        .projects
        .iter()
        .map(|p| normalize_project_key(&p.key))
        .chain(archive.issues.iter().map(|i| normalize_project_key(&i.project_key)))
        .collect::<std::collections::BTreeSet<_>>();
    let mut projects = std::collections::HashMap::new();
    let org = actor.org;
    for key in &keys {
        let id = db::query!("SELECT id FROM projects WHERE organization_id={org} AND key={key} FOR UPDATE")
            .scalar::<i64>()
            .await?;
        if let Some(id) = id {
            effective(actor, "jira", id).await?;
            projects.insert(key.clone(), Project::find_or_fail(id as u64).await?);
        }
    }
    if projects.len() < keys.len() || keys.is_empty() {
        effective(actor, "jira", 0).await?;
    }
    if projects.len() < keys.len() {
        let organization = Organization::find_or_fail(job.organization_id).await?;
        User::find_or_fail(job.started_by)
            .await?
            .authorize(OrganizationPolicy::create_project, &organization)
            .await?;
    }
    Ok(projects)
}

/// Wizard bootstrap contains only enabled IDs and selectable local scopes.
/// No adapter construction, secret reads or provider traffic.
pub async fn options(actor: Actor) -> laravel::Result<Value> {
    #[derive(db::FromRow)]
    struct Row {
        provider: String,
        app: String,
        name: Option<String>,
        scope: i64,
        installation: i64,
    }
    db::transaction(async |_| {
        let Actor { org, user } = actor;
        SyncPolicy::authorize(user, org).await?;
        let rows = db::query!(
            "SELECT a.provider,a.app,COALESCE(r.manifest->>'name',p.display_name) AS name,b.scope,b.installation
           FROM app_bindings b
           JOIN sync_app_products a USING(app)
           JOIN app_products p USING(app)
           JOIN app_releases r ON r.id=b.release
           WHERE b.org={org} ORDER BY a.provider,b.scope"
        )
        .select_as::<Row>()
        .await?;
        let mut sources = vec![];
        for r in rows {
            let pin = match db::transaction(async |_| effective(actor, &r.provider, r.scope).await).await {
                Ok(p) => p,
                Err(e) if matches!(e.status().as_u16(), 403 | 404) => continue,
                Err(e) => return Err(e),
            };
            if pin.installation == r.installation {
                let name = r
                    .name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| integration_sdk::app_manifest::default_display_name(&r.app));
                sources.push(json!({"provider":r.provider,"name":name,"installation":r.installation,"project_id":r.scope,"generation":pin.generation.to_string()}));
            }
        }
        Ok(json!({"sources":sources}))
    })
    .await
}

#[derive(db::FromRow)]
struct Link {
    scope: i64,
    targets: Value,
    epoch: i64,
}

fn targets(value: Value) -> laravel::Result<BTreeMap<i64, i64>> {
    serde_json::from_value(value).map_err(|_| laravel::abort(409))
}

pub(super) async fn current(actor: Actor, id: i64, provider: &str) -> laravel::Result<i64> {
    let Actor { user, org } = actor;
    SyncPolicy::authorize(user, org).await?;
    lock(provider).await?;
    let link = db::query!(
        "SELECT l.scope,l.targets,l.epoch FROM sync_app_links l JOIN sync_connections c ON l.connection_id=c.id
        WHERE c.id={id} AND c.created_by={user} AND c.organization_id={org} AND c.provider={provider}
        AND sync_app_eligible(c.id)"
    )
    .select_one_as::<Link>()
    .await?
    .or_abort(403)?;
    for target in targets(link.targets)?.into_keys() {
        project(actor, target).await?;
    }
    Ok(link.epoch)
}

pub(super) async fn ledger(actor: Actor, id: i64) -> laravel::Result<Option<i64>> {
    let org = actor.org;
    let provider = db::query!("SELECT provider FROM sync_connections WHERE id={id} AND organization_id={org}")
        .scalar::<String>()
        .await?
        .or_abort(404)?;
    if provider == "sample" {
        return Ok(None);
    }
    Ok(Some(current(actor, id, &provider).await?))
}

pub(super) async fn live(id: i64) -> laravel::Result<bool> {
    db::query!("SELECT sync_app_eligible({id})")
        .scalar::<bool>()
        .await?
        .or_abort(409)
}

async fn verify(actor: Actor, provider: &str, pin: Pin, ids: &[i64]) -> laravel::Result<BTreeMap<i64, i64>> {
    let mut map = BTreeMap::new();
    for &pid in ids {
        abort_unless(pid > 0, 403)?;
        let checked = effective(actor, provider, pid).await?;
        abort_unless(
            checked.installation == pin.installation && checked.generation == pin.generation,
            403,
        )?;
        map.insert(pid, checked.revision);
    }
    abort_unless(pin.scope == 0 || (map.len() == 1 && map.contains_key(&pin.scope)), 403)?;
    Ok(map)
}

/// Attach only from an explicit profile preview / source registration. Never
/// infer a legacy link or adopt another creator's instance. Replacing an erased
/// installation requires the same local target set, not just the same URL.
pub(super) async fn attach(
    actor: Actor,
    id: i64,
    provider: &str,
    pin: Pin,
    project_id: Option<i64>,
    renew: bool,
) -> laravel::Result<i64> {
    let Actor { org, user } = actor;
    db::query!(
        "SELECT id FROM sync_connections WHERE id={id} AND organization_id={org}
        AND created_by={user} AND provider={provider} AND can_read AND NOT can_write FOR UPDATE"
    )
    .scalar::<i64>()
    .await?
    .or_abort(403)?;
    let prior = db::query!("SELECT scope,targets,epoch FROM sync_app_links WHERE connection_id={id} FOR UPDATE")
        .select_one_as::<Link>()
        .await?;
    abort_unless(renew == prior.is_some(), 409)?;
    let ids = if let Some(prior) = prior {
        abort_unless(prior.scope == pin.scope && !live(id).await?, 409)?;
        let old = targets(prior.targets)?.into_keys().collect::<Vec<_>>();
        if let Some(pid) = project_id {
            abort_unless(old == [pid], 403)?;
        }
        old
    } else {
        project_id
            .or((pin.scope > 0).then_some(pin.scope))
            .into_iter()
            .collect()
    };
    let map = verify(actor, provider, pin, &ids).await?;
    let installation = pin.installation;
    let generation = pin.generation;
    let scope = pin.scope;
    let data = json!(map).to_string();
    let epoch = db::query!(
        "INSERT INTO sync_app_links(connection_id,installation,generation,scope,targets)
       VALUES({id},{installation},{generation},{scope},{data}::text::jsonb)
       ON CONFLICT(connection_id) DO UPDATE SET installation=EXCLUDED.installation,generation=EXCLUDED.generation,
       targets=EXCLUDED.targets,epoch=EXCLUDED.epoch RETURNING epoch"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)?;
    abort_unless(current(actor, id, provider).await? == epoch, 409)?;
    AuditLogger::record(
        org as u64,
        Some(user as u64),
        "sync",
        if renew { "app.relinked" } else { "app.linked" },
        Some("sync_connection"),
        Some(id as u64),
        "Verified connector installation",
        json!({"provider":provider,"installation":installation,"generation":generation,"epoch":epoch,"targets":map}),
        None,
    )
    .await?;
    Ok(epoch)
}

/// Bind the local targets, never Redmine project numbers. An organization
/// installation must be the effective installation at every destination.
pub(super) async fn redmine_targets(
    actor: Actor,
    id: i64,
    ids: &[i64],
    bind: bool,
) -> laravel::Result<(i64, BTreeMap<i64, i64>)> {
    let epoch = current(actor, id, "redmine").await?;
    let prior = db::query!("SELECT scope,targets,epoch FROM sync_app_links WHERE connection_id={id}")
        .select_one_as::<Link>()
        .await?
        .or_abort(409)?;
    let pin = effective(actor, "redmine", prior.scope).await?;
    let requested = verify(actor, "redmine", pin, ids).await?;
    let old = targets(prior.targets)?;
    abort_unless(!requested.is_empty() && (old.is_empty() || old == requested), 403)?;
    if bind && old.is_empty() {
        let data = json!(requested).to_string();
        let n=db::query!("UPDATE sync_app_links SET targets={data}::text::jsonb WHERE connection_id={id} AND epoch={epoch} AND targets=jsonb_build_object()")
            .update().await?;
        abort_unless(n == 1, 409)?;
    }
    Ok((epoch, requested))
}

/// Authorize local target projects for staged Redmine import.
/// Organization-scoped installations retain previously pinned targets and monotonically
/// merge newly verified targets so operators can import Redmine projects incrementally.
/// Project-scoped installations remain locked to their single target project.
pub(super) async fn redmine_import_targets(
    actor: Actor,
    id: i64,
    ids: &[i64],
    bind: bool,
) -> laravel::Result<(i64, BTreeMap<i64, i64>)> {
    let epoch = current(actor, id, "redmine").await?;
    let prior = db::query!("SELECT scope,targets,epoch FROM sync_app_links WHERE connection_id={id} FOR UPDATE")
        .select_one_as::<Link>()
        .await?
        .or_abort(409)?;
    let pin = effective(actor, "redmine", prior.scope).await?;
    let requested = verify(actor, "redmine", pin, ids).await?;
    abort_unless(!requested.is_empty(), 403)?;
    let old = targets(prior.targets)?;
    abort_unless(pin.scope == 0 || old.is_empty() || old == requested, 403)?;
    let mut merged = old.clone();
    for (&pid, &rev) in &requested {
        if let Some(&prev_rev) = merged.get(&pid) {
            abort_unless(prev_rev == rev, 403)?;
        } else {
            merged.insert(pid, rev);
        }
    }
    if bind && merged != old {
        let data = json!(merged).to_string();
        let n = db::query!(
            "UPDATE sync_app_links SET targets={data}::text::jsonb WHERE connection_id={id} AND epoch={epoch}"
        )
        .update()
        .await?;
        abort_unless(n == 1, 409)?;
    }
    Ok((epoch, merged))
}

pub(super) async fn check_target(id: i64, pin: Pin, target: i64) -> laravel::Result<()> {
    let installation = pin.installation;
    let revision = pin.revision;
    db::query!(
        "SELECT connection_id FROM sync_app_links WHERE connection_id={id} AND installation={installation}
        AND targets=jsonb_build_object({target}::bigint::text,{revision}::bigint)"
    )
    .scalar::<i64>()
    .await?
    .or_abort(403)?;
    Ok(())
}

/// Re-authentication itself performs discovery. Check even the first network
/// request against the chosen binding and the complete old destination set;
/// do not make a credential link live until the new credential was verified.
pub(super) async fn renewal(actor: Actor, id: i64, installation: i64) -> laravel::Result<(Pin, String)> {
    let pin = selected(actor, installation).await?;
    let prior = db::query!("SELECT scope,targets,epoch FROM sync_app_links WHERE connection_id={id} FOR SHARE")
        .select_one_as::<Link>()
        .await?
        .or_abort(403)?;
    abort_unless(pin.scope == prior.scope && !live(id).await?, 409)?;
    let ids = targets(prior.targets)?.into_keys().collect::<Vec<_>>();
    let checked = verify(actor, "redmine", pin, &ids).await?;
    Ok((pin, super::graph::digest(&(prior.epoch, pin, checked))))
}

/// Check alias and instance uniqueness before interpreting credentials or
/// constructing a driver. These are collision keys only, never ledger IDs.
fn site_key(provider: &str, settings: &Value) -> Option<String> {
    let key = match provider {
        "jira" => return sync_jira::normalize_site(settings["base_url"].as_str()?).ok(),
        "github" | "gitlab" => return Some(provider.into()),
        "asana" => "workspace_gid",
        "monday" => "account_id",
        "openproject" | "youtrack" => "tenant",
        "linear" | "trello" | "plane" | "clickup" => "workspace_id",
        _ => return None,
    };
    settings[key].as_str().map(|s| s.trim().to_ascii_lowercase())
}

/// Minimal server-owned routing data. Disabled sources and unrelated aliases
/// never initialize clients. Retain collision checks, including direct URLs.
pub(super) async fn profiles(
    actor: Actor,
    provider: &str,
    requested: Option<&str>,
) -> laravel::Result<Vec<(Value, Pin)>> {
    use crate::config::services::{CollaborationSources, JiraSources};
    use std::collections::BTreeSet;
    let config = laravel::config();
    let raw = if provider == "jira" {
        config.section::<JiraSources>().profiles.as_deref()
    } else {
        super::collaboration::Provider::parse(provider)?.profiles(config.section::<CollaborationSources>())
    };
    db::transaction(async |_| SyncPolicy::authorize(actor.user, actor.org).await).await?;
    let mut routes: Vec<Value> = serde_json::from_str(raw.unwrap_or("[]")).map_err(|_| laravel::abort(503))?;
    if let Ok(db_routes) = super::profiles::load_for_actor(actor, provider).await {
        routes.extend(db_routes);
    }
    let mut aliases = BTreeSet::new();
    let mut sites = BTreeSet::new();
    let mut selected = vec![];
    for row in routes {
        if row["organization_id"] != actor.org || row["actor_id"] != actor.user {
            continue;
        }
        let Some(target) = row["mapping"]["project_id"].as_i64().filter(|t| *t > 0) else {
            continue;
        };
        let Some(alias) = row["alias"].as_str().filter(|s| {
            !s.is_empty()
                && s.len() <= 48
                && s.as_bytes()[0].is_ascii_lowercase()
                && s.bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        }) else {
            continue;
        };
        let pin = match db::transaction(async |_| effective(actor, provider, target).await).await {
            Ok(pin) => pin,
            Err(e) if matches!(e.status().as_u16(), 403 | 404) => continue,
            Err(e) => return Err(e),
        };
        abort_unless(aliases.insert(alias.to_owned()), 409)?;
        if let Some(site) = site_key(provider, &row["settings"]) {
            abort_unless(sites.insert(site), 409)?;
        }
        if requested.is_none_or(|s| s == alias) {
            selected.push((row, pin));
        }
    }
    Ok(selected)
}

/// Only expose a profile-backed provider where a server-owned profile
/// matches the actor and an authorized internal project. No network calls.
pub async fn wizard_sources(actor: Actor) -> laravel::Result<Value> {
    let all = options(actor).await?;
    let mut visible = Vec::new();
    for source in all["sources"].as_array().or_abort(409)? {
        let provider = source["provider"].as_str().or_abort(409)?;
        if provider == "redmine" {
            let org = actor.org;
            let user = actor.user;
            let max_revision =
                db::query!("SELECT COALESCE(max(revision),0) FROM app_scopes WHERE org={org} AND app='sync-redmine'")
                    .scalar::<i64>()
                    .await?
                    .or_abort(409)?;
            let links=db::query!("SELECT COALESCE(jsonb_agg(jsonb_build_array(c.id,l.epoch,sync_app_eligible(c.id)) ORDER BY c.id),jsonb_build_array())
                FROM sync_connections c JOIN sync_app_links l ON c.id=l.connection_id
                WHERE c.organization_id={org} AND c.created_by={user} AND c.provider='redmine'").scalar::<Value>().await?.or_abort(409)?;
            let mut row = source.clone();
            row["generation"] = json!(super::graph::digest(&(
                &source["generation"],
                org,
                user,
                max_revision,
                links
            )));
            visible.push(row);
            continue;
        }
        let mut stamps = vec![];
        for (route, pin) in profiles(actor, provider, None).await? {
            if source["installation"] == pin.installation {
                stamps.push((route["alias"].clone(), route["mapping"]["project_id"].clone(), pin));
            }
        }
        if !stamps.is_empty() {
            let mut row = source.clone();
            row["generation"] = json!(super::graph::digest(&stamps));
            visible.push(row);
        }
    }
    Ok(json!({"sources":visible}))
}
