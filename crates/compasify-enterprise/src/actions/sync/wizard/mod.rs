//! The built-in source is a deterministic, read-only sample. Only server-side code
//! produces nodes. Callers choose mappings, never raw rows, URLs or permission grants.
mod domain;
mod report;
mod run;

pub use report::report;
pub use run::{confirm, control, preview, step};

use integration_sync::{Capabilities, Mode};
use laravel::{abort_unless, db, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::Request;
use crate::actions::projects::create::{CreateProjectParams, create_sync_project};
use crate::models::{DefaultAssignee, Organization, Project, ProjectPolicy, ProjectTemplate, SyncPolicy, User};
use crate::services::custom_fields::CustomFieldService;
use crate::services::workflow_engine::WorkflowEngine;

const SCOPE: &str = "sample-project:7";
const PROVIDER: &str = "sample";

#[derive(Clone, Copy)]
pub struct Actor {
    pub user: i64,
    pub org: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mapping {
    pub project_id: i64,
    pub mode: Mode,
    pub user_id: Option<i64>,
    pub role_id: Option<i64>,
    pub status_id: i64,
    pub tracker_id: i64,
    pub priority_id: i64,
    pub custom_field_id: Option<i64>,
}

#[derive(db::FromRow, Serialize)]
struct OptionRow {
    id: i64,
    name: String,
}

pub async fn connection(actor: Actor, provider: &str) -> laravel::Result<Value> {
    abort_unless(provider == PROVIDER, 422)?;
    let Actor { user, org } = actor;
    db::transaction(async |_| {
        SyncPolicy::authorize(user, org).await?;
        let connection = match db::query!(
            "SELECT id FROM sync_connections WHERE organization_id = {org} AND provider = 'sample' AND can_read"
        ).scalar::<i64>().await? {
            Some(id) => id,
            None => super::connect(user, org, PROVIDER, "local-sample", Capabilities { read: true, write: false }).await?,
        };
        let projects = db::query!(
            "SELECT id, name FROM projects WHERE organization_id = {org} AND archived_at IS NULL ORDER BY name, id"
        ).select_as::<OptionRow>().await?;
        let users = db::query!(
            "SELECT u.id, u.name FROM users u JOIN organization_members m ON m.user_id = u.id
             WHERE m.organization_id = {org} AND u.suspended_at IS NULL AND u.auth_source <> 'agent' ORDER BY u.name, u.id"
        ).select_as::<OptionRow>().await?;
        let roles = db::query!(
            "SELECT id, name FROM project_roles WHERE organization_id = {org} AND is_system
             AND name IN ('Viewers', 'Developers') ORDER BY id"
        ).select_as::<OptionRow>().await?;
        let statuses = db::query!("SELECT id, name FROM statuses WHERE organization_id = {org} ORDER BY id")
            .select_as::<OptionRow>().await?;
        let trackers = db::query!(
            "SELECT id, name FROM issue_types WHERE organization_id = {org} AND NOT is_subtask
             AND hierarchy_level > 0 ORDER BY (slug = 'task') DESC, id"
        ).select_as::<OptionRow>().await?;
        let priorities = db::query!("SELECT id, name FROM priorities WHERE organization_id = {org} ORDER BY is_default DESC, id")
            .select_as::<OptionRow>().await?;
        let fields = db::query!(
            "SELECT id, name FROM custom_fields WHERE organization_id = {org} AND field_type = 'short_text' ORDER BY id"
        ).select_as::<OptionRow>().await?;
        let last = db::query!(
            "SELECT w.id FROM sync_wizard_runs w JOIN sync_runs r ON r.id = w.id
             JOIN projects p ON p.id = w.project_id AND p.organization_id = {org} AND p.archived_at IS NULL
             WHERE r.connection_id = {connection} AND r.actor_id = {user} ORDER BY w.id DESC LIMIT 1"
        ).scalar::<i64>().await?;
        Ok(json!({"connection_id":connection,"source":SCOPE,"read":true,"write":false,"projects":projects,
            "users":users,"roles":roles,"statuses":statuses,"trackers":trackers,"priorities":priorities,
            "fields":fields,"last_run_id":last}))
    }).await
}

/// Deliberately separate, explicit provisioning action. Neither preview nor apply
/// can auto-create a project, organization, member or project role assignment.
pub async fn provision(actor: Actor, connection: i64, key: &str, name: &str) -> laravel::Result<Value> {
    let name = name.trim();
    abort_unless(
        (2..=10).contains(&key.len())
            && key.bytes().all(|b| b.is_ascii_alphanumeric())
            && !name.is_empty()
            && name.chars().count() <= 120,
        422,
    )?;
    db::transaction(async |_| {
        let org = actor.org;
        SyncPolicy::authorize(actor.user, org).await?;
        db::query!(
            "SELECT id FROM sync_connections WHERE id = {connection} AND organization_id = {org}
                    AND provider = 'sample' AND can_read FOR SHARE"
        )
        .scalar::<i64>()
        .await?
        .or_abort(404)?;
        let user = User::find_or_fail(actor.user as u64).await?;
        let organization = Organization::find_or_fail(actor.org as u64).await?;
        let project = create_sync_project(CreateProjectParams {
            organization: &organization,
            creator: &user,
            key,
            name,
            description: None,
            template: ProjectTemplate::Kanban,
            lead_id: None,
            default_assignee: DefaultAssignee::Unassigned,
            avatar_color: None,
            permission_scheme_id: None,
            category_id: None,
            notification_scheme_id: None,
        })
        .await?;
        Ok(json!({"id":project.id,"name":project.name}))
    })
    .await
}

pub async fn save(actor: Actor, connection: i64, rules: Mapping) -> laravel::Result<i64> {
    db::transaction(async |_| {
        let org = actor.org;
        SyncPolicy::authorize(actor.user, org).await?;
        db::query!("SELECT id FROM sync_connections WHERE organization_id = {org} AND id = {connection}
                    AND provider = 'sample' AND can_read FOR UPDATE").scalar::<i64>().await?.or_abort(404)?;
        let blocked = db::query!("SELECT generation FROM sync_checkpoints
            WHERE connection_id = {connection} AND (blocked_id IS NOT NULL OR lease_until > clock_timestamp()) FOR UPDATE")
            .scalar::<i64>().await?;
        abort_unless(blocked.is_none(), 409)?;
        rules.validate(actor).await?;
        super::revise(actor.user, org, connection, &json!(rules)).await
    }).await
}

impl Mapping {
    fn fields(&self) -> serde_json::Map<String, Value> {
        let mut values = serde_json::Map::new();
        if let Some(id) = self.custom_field_id {
            values.insert(format!("cf_{id}"), json!("Sample team"));
        }
        values
    }

    async fn validate(&self, actor: Actor) -> laravel::Result<(Project, String)> {
        abort_unless(
            self.mode.allowed(Capabilities {
                read: true,
                write: false,
            }),
            422,
        )?;
        let Actor { user, org } = actor;
        let pid = self.project_id;
        let tracker = self.tracker_id;
        let status = self.status_id;
        let priority = self.priority_id;
        let guard = db::query!(
            "SELECT md5((to_jsonb(p) - 'issue_counter')::text || to_jsonb(t)::text || to_jsonb(s)::text || to_jsonb(q)::text)
             FROM projects p JOIN issue_types t ON t.organization_id = p.organization_id AND t.id = {tracker}
             JOIN statuses s ON s.organization_id = p.organization_id AND s.id = {status}
             JOIN priorities q ON q.organization_id = p.organization_id AND q.id = {priority}
             WHERE p.id = {pid} AND p.organization_id = {org} AND p.archived_at IS NULL
               AND NOT t.is_subtask AND t.hierarchy_level > 0 FOR UPDATE OF p FOR SHARE OF t, s, q"
        ).scalar::<String>().await?.or_abort(422)?;
        let actor = User::find_or_fail(user as u64).await?;
        let project = Project::find_or_fail(pid as u64).await?;
        actor.authorize(ProjectPolicy::administer, &project).await?;
        actor.authorize(ProjectPolicy::browse, &project).await?;
        actor.authorize(ProjectPolicy::create_issues, &project).await?;
        abort_unless(project.allows_issue_type(tracker as u64), 422)?;
        let (initial, allowed) = WorkflowEngine::creation_statuses(&project, tracker as u64, true).await?;
        if status as u64 != initial {
            actor.authorize(ProjectPolicy::transition_issues, &project).await?;
            abort_unless(allowed.contains(&(status as u64)), 422)?;
        }
        if let Some(member) = self.user_id {
            db::query!(
                "SELECT u.id FROM users u JOIN organization_members m ON m.user_id = u.id
                 WHERE m.organization_id = {org} AND u.id = {member} AND u.suspended_at IS NULL
                   AND u.auth_source <> 'agent' FOR SHARE OF u, m"
            )
            .scalar::<i64>()
            .await?
            .or_abort(422)?;
            User::find_or_fail(member as u64)
                .await?
                .authorize(ProjectPolicy::browse, &project)
                .await?;
        }
        if let Some(role) = self.role_id {
            db::query!(
                "SELECT r.id FROM project_roles r WHERE r.organization_id = {org} AND r.id = {role} AND r.is_system
                 AND r.name IN ('Viewers', 'Developers') AND NOT EXISTS (
                    SELECT 1 FROM permission_scheme_grants g WHERE g.grantee_type = 'project_role'
                    AND g.grantee_id = r.id AND g.permission = 'administer_projects') FOR SHARE OF r"
            )
            .scalar::<i64>()
            .await?
            .or_abort(403)?;
        }
        if let Some(field) = self.custom_field_id {
            db::query!(
                "SELECT id FROM custom_fields WHERE id = {field} AND organization_id = {org}
                   AND field_type = 'short_text' FOR SHARE"
            )
            .scalar::<i64>()
            .await?
            .or_abort(422)?;
        }
        let prepared =
            CustomFieldService::prepare_create_values(org as u64, &project, tracker as u64, &self.fields(), false)
                .await?;
        abort_unless(
            self.custom_field_id
                .is_none_or(|id| prepared.contains_key(&(id as u64))),
            422,
        )?;
        let security = if let Some(scheme_id) = project.issue_security_scheme_id {
            let scheme = scheme_id as i64;
            db::query!("SELECT id FROM issue_security_schemes WHERE id = {scheme} FOR SHARE")
                .scalar::<i64>()
                .await?
                .or_abort(422)?;
            db::query!(
                "SELECT id FROM issue_security_levels WHERE issue_security_scheme_id = {scheme}
                       AND is_default FOR SHARE"
            )
            .scalar::<i64>()
            .await?
        } else {
            None
        };
        let applicable = CustomFieldService::issue_fields(&project, tracker as u64, "create").await?;
        let effective = prepared
            .into_iter()
            .map(|(k, v)| (k, v.value_json))
            .collect::<std::collections::BTreeMap<_, _>>();
        let evidence = json!([guard, applicable, effective, security]);
        Ok((project, hex::encode(Sha256::digest(evidence.to_string()))))
    }
}

async fn context(actor: Actor, revision: i64) -> laravel::Result<(Request, domain::Sample)> {
    let org = actor.org;
    SyncPolicy::authorize(actor.user, org).await?;
    #[derive(db::FromRow)]
    struct Revision {
        connection_id: i64,
        rules: String,
    }
    let row = db::query!(
        "SELECT m.connection_id, m.rules::text AS rules FROM sync_mapping_revisions m
         JOIN sync_connections c ON c.id = m.connection_id
         WHERE m.id = {revision} AND c.organization_id = {org} AND c.provider = 'sample' FOR UPDATE OF c"
    )
    .select_one_as::<Revision>()
    .await?
    .or_abort(404)?;
    let rules: Mapping = serde_json::from_str(&row.rules).map_err(|_| laravel::abort(422))?;
    let request = Request {
        organization_id: org,
        actor_id: actor.user,
        connection_id: row.connection_id,
        scope: SCOPE.into(),
        mode: rules.mode,
        revision_id: revision,
    };
    super::authorize(&request).await?;
    let (project, guard) = rules.validate(actor).await?;
    Ok((request, domain::Sample { rules, project, guard }))
}
