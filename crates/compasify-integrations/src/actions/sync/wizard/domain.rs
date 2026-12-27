use async_trait::async_trait;
use integration_sync::{Field, Key, Node, Visibility};
use laravel::{abort_unless, db, prelude::*};

use super::super::{Domain, Inspection, Record, Request, Target};
use super::{Mapping, SCOPE};
use crate::actions::issues::create::{CreateIssueParams, create_historical_issue};
use crate::models::{Issue, IssuePolicy, Project, User};

pub(super) struct Sample {
    pub rules: Mapping,
    pub project: Project,
    pub guard: String,
}

const AUTHOR: &str = "Sample contributor";
const ISSUES: [(i64, &str); 2] = [(71, "[Sample] Sort requests"), (72, "[Sample] Review replies")];

impl Sample {
    /// The manifest is generated independently from the immutable sample source,
    /// never from the destination ledger or the set of successful operations.
    pub fn nodes(&self) -> Vec<Node> {
        let version = "sample:1";
        let mut nodes = vec![Node {
            key: Key::global("author", 7),
            version: version.into(),
            updated_at: None,
            fields: [
                ("name".into(), Field::Text(AUTHOR.into())),
                ("user".into(), self.rules.user_id.map_or(Field::Null, Field::Integer)),
                ("role".into(), self.rules.role_id.map_or(Field::Null, Field::Integer)),
            ]
            .into(),
            visibility: Visibility::Public,
        }];
        for (id, summary) in ISSUES {
            nodes.push(Node {
                key: Key::global("issue", id),
                version: version.into(),
                updated_at: None,
                fields: [
                    ("summary".into(), Field::Text(summary.into())),
                    ("author".into(), Field::Integer(7)),
                    ("project".into(), Field::Integer(self.rules.project_id)),
                    ("tracker".into(), Field::Integer(self.rules.tracker_id)),
                    ("status".into(), Field::Integer(self.rules.status_id)),
                    ("priority".into(), Field::Integer(self.rules.priority_id)),
                    (
                        "field".into(),
                        self.rules.custom_field_id.map_or(Field::Null, Field::Integer),
                    ),
                    ("team".into(), Field::Text("Sample team".into())),
                ]
                .into(),
                visibility: Visibility::Public,
            });
        }
        nodes
    }

    async fn create_issue(&self, request: &Request, node: &Node) -> laravel::Result<i64> {
        let connection = request.connection_id;
        let org = request.organization_id;
        let source = node.key.source_id();
        let author = db::query!(
            "SELECT id FROM sync_historical_authors WHERE connection_id = {connection}
                AND organization_id = {org} AND source_id = '7' FOR SHARE"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        let actor = User::find_or_fail(request.actor_id as u64).await?;
        // The historical identity, not a fabricated local account, owns attribution.
        // A technical reporter satisfies the local non-null FK for unmatched authors.
        let reporter = User::find_or_fail(self.rules.user_id.unwrap_or(request.actor_id) as u64).await?;
        let Some(Field::Text(summary)) = node.fields.get("summary") else {
            return Err(laravel::abort(422));
        };
        let issue = create_historical_issue(
            CreateIssueParams {
                project: self.project.clone(),
                reporter,
                issue_type_id: self.rules.tracker_id as u64,
                status_id: Some(self.rules.status_id as u64),
                priority_id: Some(self.rules.priority_id as u64),
                summary: summary.clone(),
                description_json: None,
                assignee_id: None,
                team_id: None,
                parent_id: None,
                epic_id: None,
                story_points: None,
                original_estimate_minutes: None,
                start_date: None,
                due_date: None,
                labels: vec![],
                component_ids: vec![],
                fix_version_ids: vec![],
                affects_version_ids: vec![],
                automation_depth: 0,
            },
            &actor,
            self.rules.fields(),
        )
        .await?;
        actor.authorize(IssuePolicy::view, &issue).await?;
        let id = issue.id as i64;
        db::query!(
            "INSERT INTO sync_issue_origins (issue_id, connection_id, source_id, author_id)
             VALUES ({id}, {connection}, {source}, {author})"
        )
        .statement()
        .await?;
        Ok(id)
    }
}

#[derive(db::FromRow)]
struct Row {
    id: i64,
    organization_id: i64,
    version: String,
}

#[async_trait]
impl Domain for Sample {
    async fn inspect(&self, request: &Request, node: &Node, mapped: Option<&Target>) -> laravel::Result<Inspection> {
        let org = request.organization_id;
        let connection = request.connection_id;
        let source = node.key.source_id();
        let pid = self.rules.project_id;
        abort_unless(
            request.scope == SCOPE && org == self.project.organization_id as i64 && self.nodes().contains(node),
            422,
        )?;
        let (kind, row) = if node.key.kind == "author" {
            ("historical_author", db::query!(
                "SELECT a.id, a.organization_id, md5(to_jsonb(a)::text) AS version FROM sync_historical_authors a
                 WHERE a.connection_id = {connection} AND a.organization_id = {org} AND a.source_id = {source} FOR UPDATE"
            ).select_one_as::<Row>().await?)
        } else {
            let row = db::query!(
                "SELECT i.id, i.organization_id, md5(to_jsonb(i)::text || to_jsonb(o)::text) AS version
                 FROM sync_issue_origins o JOIN issues i ON i.id = o.issue_id
                 WHERE o.connection_id = {connection} AND o.source_id = {source}
                   AND i.organization_id = {org} AND i.project_id = {pid} AND i.deleted_at IS NULL
                   AND i.archived_at IS NULL FOR UPDATE OF i, o"
            )
            .select_one_as::<Row>()
            .await?;
            if let Some(existing) = &row {
                let user = User::find_or_fail(request.actor_id as u64).await?;
                let issue = Issue::find_or_fail(existing.id as u64).await?;
                user.authorize(IssuePolicy::view, &issue).await?;
            }
            ("issue", row)
        };
        let record = row.map(|row| Record {
            organization_id: row.organization_id,
            target: Target {
                kind: kind.into(),
                id: row.id,
            },
            version: row.version,
        });
        let permitted = mapped.is_none_or(|target| target.kind == kind);
        Ok(Inspection { permitted, record })
    }

    async fn write(&self, request: &Request, node: &Node, mapped: Option<&Target>) -> laravel::Result<Target> {
        // Sample data is immutable. A changed mapping may not silently re-parent or
        // rewrite an imported record; a new preview must surface the conflict.
        abort_unless(mapped.is_none(), 409)?;
        if node.key.kind == "author" {
            let org = request.organization_id;
            let connection = request.connection_id;
            let user = self.rules.user_id;
            let role = self.rules.role_id;
            let name = AUTHOR;
            let id = db::query!(
                "INSERT INTO sync_historical_authors (organization_id, connection_id, source_id, display_name, user_id, role_id)
                 VALUES ({org}, {connection}, '7', {name}, {user}, {role}) RETURNING id"
            ).scalar::<i64>().await?.or_abort(500)?;
            return Ok(Target {
                kind: "historical_author".into(),
                id,
            });
        }
        Ok(Target {
            kind: "issue".into(),
            id: Box::pin(self.create_issue(request, node)).await?,
        })
    }
}
