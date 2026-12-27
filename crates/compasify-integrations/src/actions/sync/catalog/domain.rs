use super::{Catalog, Node, Request, digest};
use crate::{
    actions::{
        issues::{
            create::{CreateIssueParams, create_historical_issue},
            update::update_summary_in_tx,
        },
        sync::{Domain, Inspection, Record, Target},
    },
    models::{Issue, IssuePolicy},
    services::workflow_engine::{TransitionInput, WorkflowEngine},
};
use async_trait::async_trait;
use integration_sync::{Decision, Field, Key, Visibility};
use laravel::{abort_unless, db, prelude::*};

#[derive(db::FromRow)]
struct Saved {
    id: i64,
    issue_id: Option<i64>,
    payload_cipher: String,
}

struct Projection<'a> {
    summary: &'a str,
    tracker: u64,
    status: u64,
}

impl Projection<'_> {
    fn verify(&self, issue: &Issue) -> laravel::Result<()> {
        abort_unless(
            issue.issue_type_id == self.tracker && issue.status_id == self.status && issue.summary == self.summary,
            409,
        )
    }
}

impl Catalog<'_> {
    fn projection<'a>(&self, node: &'a Node) -> laravel::Result<Projection<'a>> {
        let Some(Field::Text(summary)) = node.fields.get("summary") else {
            return Err(laravel::abort(422));
        };
        let summary = summary.trim();
        abort_unless(
            !summary.is_empty() && summary.chars().count() <= 255 && !summary.contains('\0'),
            422,
        )?;
        let mapping = &self.source.mapping;
        let tracker = match node.fields.get("epic") {
            Some(Field::Bool(true)) => mapping.epic_tracker_id,
            Some(Field::Bool(false)) => mapping.tracker_id,
            _ => return Err(laravel::abort(422)),
        };
        let status = match node.fields.get("status") {
            Some(Field::Integer(id)) => id.to_string(),
            Some(Field::Text(id)) => id.clone(),
            _ => return Err(laravel::abort(422)),
        };
        Ok(Projection {
            summary,
            tracker: tracker as u64,
            status: *mapping.statuses.get(&status).or_abort(422)? as u64,
        })
    }

    pub(super) async fn validate(&self, node: &Node) -> laravel::Result<()> {
        if node.key.kind != "issue" {
            return Ok(());
        }
        let projection = self.projection(node)?;
        let status = projection.status as i64;
        let org = self.request.organization_id;
        db::query!("SELECT id FROM statuses WHERE id={status} AND organization_id={org} FOR SHARE")
            .scalar::<i64>()
            .await?
            .or_abort(422)?;
        if let Some(old) = self.adoptions.get(&node.key.source_id()) {
            let (issue, version) = self.issue(old.issue_id).await?;
            projection.verify(&issue)?;
            abort_unless(version == old.version, 409)?;
        }
        Ok(())
    }

    pub(super) async fn issue(&self, id: i64) -> laravel::Result<(Issue, String)> {
        let org = self.request.organization_id;
        let project = self.source.mapping.project_id;
        let version = db::query!(
            "SELECT md5(to_jsonb(i)::text) FROM issues i
            WHERE i.id={id} AND i.organization_id={org} AND i.project_id={project}
              AND i.archived_at IS NULL AND i.deleted_at IS NULL FOR UPDATE"
        )
        .scalar::<String>()
        .await?
        .or_abort(409)?;
        let issue = Issue::find_or_fail(id as u64).await?;
        self.user.authorize(IssuePolicy::view, &issue).await?;
        self.user.authorize(IssuePolicy::update, &issue).await?;
        Ok((issue, version))
    }

    async fn project_issue(&self, node: &Node, mapped: Option<&Target>) -> laravel::Result<i64> {
        let p = self.projection(node)?;
        if let Some(target) = mapped {
            let (mut issue, _) = self.issue(target.id).await?;
            abort_unless(target.kind == "issue" && issue.issue_type_id == p.tracker, 409)?;
            update_summary_in_tx(&mut issue, self.user.id, p.summary).await?;
            if issue.status_id != p.status {
                self.user.authorize(IssuePolicy::transition, &issue).await?;
                let transition = TransitionInput {
                    to_status_id: Some(p.status),
                    ..Default::default()
                };
                let result = Box::pin(WorkflowEngine::execute_transition_in_tx(issue, &self.user, transition))
                    .await
                    .map_err(|_| laravel::abort(409))?;
                abort_unless(
                    result.created_comment_id.is_none()
                        && !result.assignee_changed
                        && result.updated_fields.iter().all(|f| f == "status_id"),
                    409,
                )?;
                issue = result.issue;
            }
            p.verify(&issue)?;
            return Ok(target.id);
        }
        if let Some(old) = self.adoptions.get(&node.key.source_id()) {
            let (issue, version) = self.issue(old.issue_id).await?;
            abort_unless(version == old.version, 409)?;
            p.verify(&issue)?;
            return Ok(old.issue_id);
        }
        let description_json = match node.fields.get("description") {
            Some(Field::Text(desc)) if !desc.trim().is_empty() => {
                Some(crate::services::tiptap::plain_text_to_doc(desc))
            }
            _ => None,
        };
        let labels = match node.fields.get("labels") {
            Some(Field::Set(items)) => items
                .iter()
                .filter_map(|v| match v {
                    Field::Text(s) if !s.trim().is_empty() => Some(s.trim().to_owned()),
                    _ => None,
                })
                .take(50)
                .collect(),
            _ => vec![],
        };
        let issue = Box::pin(create_historical_issue(
            CreateIssueParams {
                project: self.project.clone(),
                reporter: self.user.clone(),
                issue_type_id: p.tracker,
                status_id: Some(p.status),
                priority_id: Some(self.source.mapping.priority_id as u64),
                summary: p.summary.to_owned(),
                description_json,
                assignee_id: None,
                team_id: None,
                parent_id: None,
                epic_id: None,
                story_points: None,
                original_estimate_minutes: None,
                start_date: None,
                due_date: None,
                labels,
                component_ids: vec![],
                fix_version_ids: vec![],
                affects_version_ids: vec![],
                automation_depth: 0,
            },
            &self.user,
            Default::default(),
        ))
        .await?;
        // Historical creation can fall back to the initial workflow status.
        // Treat fallback as a conflict, never a successful import.
        p.verify(&issue)?;
        Ok(issue.id as i64)
    }

    fn aad(&self, key: &Key, issue_id: Option<i64>) -> String {
        digest(&(
            "catalog-v1",
            self.request.organization_id,
            self.state.connection,
            self.source.mapping.project_id,
            key,
            issue_id,
        ))
    }

    async fn read(&self, key: &Key) -> laravel::Result<Option<(Node, Record)>> {
        let connection = self.state.connection;
        let kind = &key.kind;
        let source = key.source_id();
        let project = self.source.mapping.project_id;
        let Some(saved) = db::query!(
            "SELECT id, issue_id, payload_cipher FROM sync_catalog_entries
                WHERE connection_id={connection} AND source_kind={kind} AND source_id={source}
                  AND project_id={project} FOR UPDATE"
        )
        .select_one_as::<Saved>()
        .await?
        else {
            return Ok(None);
        };
        let actual: Node = self
            .vault
            .decrypt_json(&saved.payload_cipher, self.aad(key, saved.issue_id).as_bytes())
            .map_err(|_| laravel::abort(409))?;
        abort_unless(actual.key == *key && actual.visibility == Visibility::Public, 409)?;
        let (target, native) = if let Some(id) = saved.issue_id {
            let (_, version) = self.issue(id).await?;
            (
                Target {
                    kind: "issue".into(),
                    id,
                },
                version,
            )
        } else if kind == "project" {
            (
                Target {
                    kind: "project".into(),
                    id: project,
                },
                project.to_string(),
            )
        } else {
            (
                Target {
                    kind: "catalog_item".into(),
                    id: saved.id,
                },
                saved.id.to_string(),
            )
        };
        let version = digest(&(&actual, native, saved.id));
        Ok(Some((
            actual,
            Record {
                organization_id: self.request.organization_id,
                target,
                version,
            },
        )))
    }

    /// Revalidate even excluded rows before accepting references into an older
    /// batch. An unchanged-content replay can advance the ledger timestamp
    /// without rewriting the encrypted payload.
    pub async fn prior(&self, key: &Key) -> laravel::Result<Node> {
        let (mut node, _) = self.read(key).await?.or_abort(409)?;
        let plan = crate::actions::sync::item::plan(self, &self.request, &node).await?;
        abort_unless(plan.decision == Decision::Unchanged, 409)?;
        if key.kind == "issue" {
            let connection = self.state.connection;
            let source = key.source_id();
            let time = db::query!(
                "SELECT source_updated_at FROM external_entity_mappings
                WHERE connection_id={connection} AND source_entity_type='issue' AND source_id={source}
                  AND source_updated_at IS NOT NULL"
            )
            .scalar::<integration_sync::Timestamp>()
            .await?
            .or_abort(409)?;
            node.updated_at = Some(time);
        }
        Ok(node)
    }

    pub(super) async fn verify(&self, node: &Node) -> laravel::Result<Node> {
        let (actual, record) = self.read(&node.key).await?.or_abort(409)?;
        if record.target.kind == "issue" {
            let (issue, _) = self.issue(record.target.id).await?;
            self.projection(&actual)?.verify(&issue)?;
        }
        Ok(actual)
    }
}

#[async_trait]
impl Domain for Catalog<'_> {
    async fn inspect(&self, request: &Request, node: &Node, _mapped: Option<&Target>) -> laravel::Result<Inspection> {
        abort_unless(
            request.organization_id == self.request.organization_id
                && request.connection_id == self.state.connection
                && request.scope == self.request.scope
                && request.actor_id == self.request.actor_id
                && self.source.kinds.contains(&node.key.kind.as_str())
                && node.visibility == Visibility::Public,
            403,
        )?;
        Ok(Inspection {
            permitted: true,
            record: self.read(&node.key).await?.map(|(_, r)| r),
        })
    }

    async fn write(&self, _request: &Request, node: &Node, mapped: Option<&Target>) -> laravel::Result<Target> {
        let connection = self.state.connection;
        let project = self.source.mapping.project_id;
        let source = node.key.source_id();
        let kind = &node.key.kind;
        let issue = if kind == "issue" {
            Some(Box::pin(self.project_issue(node, mapped)).await?)
        } else {
            None
        };
        let cipher = self
            .vault
            .encrypt_json(node, self.aad(&node.key, issue).as_bytes())
            .map_err(|_| laravel::abort(503))?;
        let id = if mapped.is_some() {
            db::query!(
                "UPDATE sync_catalog_entries SET payload_cipher={cipher}
                  WHERE connection_id={connection} AND source_kind={kind} AND source_id={source}
                  AND project_id={project} AND issue_id IS NOT DISTINCT FROM {issue}::bigint RETURNING id"
            )
            .scalar::<i64>()
            .await?
            .or_abort(409)?
        } else {
            db::query!(
                "INSERT INTO sync_catalog_entries
                (connection_id,source_kind,source_id,project_id,issue_id,payload_cipher)
                VALUES({connection},{kind},{source},{project},{issue},{cipher})
                ON CONFLICT DO NOTHING RETURNING id"
            )
            .scalar::<i64>()
            .await?
            .or_abort(409)?
        };
        Ok(if let Some(id) = issue {
            Target {
                kind: "issue".into(),
                id,
            }
        } else if kind == "project" {
            Target {
                kind: "project".into(),
                id: project,
            }
        } else {
            Target {
                kind: "catalog_item".into(),
                id,
            }
        })
    }
}
