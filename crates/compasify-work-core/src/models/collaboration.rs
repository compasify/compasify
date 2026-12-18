use laravel::auth::{Access, policy};
use laravel::db;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{Issue, Project, ProjectPermission, User};
use crate::services::issue_security::IssueSecurityService;
use crate::services::permissions::{PermissionContext, PermissionService};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ActivityAction {
    Created,
    Updated,
    Commented,
    Worklog,
    Linked,
    Attached,
    Moved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum IssueLinkType {
    Blocks,
    Precedes,
    CopiedTo,
    Clones,
    Duplicates,
    RelatesTo,
    Causes,
    ConnectsTo,
    Implements,
    Reviews,
    MergedInto,
}

impl IssueLinkType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Blocks => "blocks",
            Self::Precedes => "precedes",
            Self::CopiedTo => "copied_to",
            Self::Clones => "clones",
            Self::Duplicates => "duplicates",
            Self::RelatesTo => "relates_to",
            Self::Causes => "causes",
            Self::ConnectsTo => "connects_to",
            Self::Implements => "implements",
            Self::Reviews => "reviews",
            Self::MergedInto => "merged_into",
        }
    }

    pub const fn outward_label(self) -> &'static str {
        match self {
            Self::Blocks => "blocks",
            Self::Precedes => "precedes",
            Self::CopiedTo => "copied to",
            Self::Clones => "clones",
            Self::Duplicates => "duplicates",
            Self::RelatesTo => "relates to",
            Self::Causes => "causes",
            Self::ConnectsTo => "connects to",
            Self::Implements => "implements",
            Self::Reviews => "reviews",
            Self::MergedInto => "merged into",
        }
    }

    pub const fn inward_label(self) -> &'static str {
        match self {
            Self::Blocks => "is blocked by",
            Self::Precedes => "follows",
            Self::CopiedTo => "copied from",
            Self::Clones => "is cloned by",
            Self::Duplicates => "is duplicated by",
            Self::RelatesTo => "relates to",
            Self::Causes => "is caused by",
            Self::ConnectsTo => "is connected to",
            Self::Implements => "is implemented by",
            Self::Reviews => "is reviewed by",
            Self::MergedInto => "merged from",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DependencyKind {
    #[default]
    Fs,
    Ss,
    Ff,
    Sf,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum LagUnit {
    Minute,
    Hour,
    #[default]
    Day,
    Week,
    Percent,
}

#[model]
pub struct Comment {
    pub id: u64,
    pub issue_id: u64,
    pub author_id: u64,
    pub parent_comment_id: Option<u64>,
    #[default]
    pub is_internal: bool,
    pub resolved_at: Option<Timestamp>,
    pub resolved_by: Option<u64>,
    pub body_json: Value,
    pub body_text: String,
    pub edited_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub issue: BelongsTo<Issue>,
    #[belongs_to(foreign_key = "author_id")]
    pub author: BelongsTo<User>,
    #[has_many]
    pub reactions: HasMany<CommentReaction>,
}

#[model]
pub struct CommentReaction {
    pub id: u64,
    pub comment_id: u64,
    pub user_id: u64,
    pub emoji: String,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub comment: BelongsTo<Comment>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[derive(Clone, Debug, Serialize, Deserialize, db::FromRow)]
pub struct IssueWatcher {
    pub issue_id: u64,
    pub user_id: u64,
    pub created_at: Timestamp,
}

impl IssueWatcher {
    pub async fn watch(issue_id: u64, user_id: u64) -> laravel::Result<()> {
        let iid = issue_id as i64;
        let uid = user_id as i64;
        let now = laravel::now();
        db::query!(
            "INSERT INTO issue_watchers (issue_id, user_id, created_at)
             VALUES ({iid}, {uid}, {now})
             ON CONFLICT (issue_id, user_id) DO NOTHING"
        )
        .insert()
        .await?;
        Ok(())
    }

    pub async fn unwatch(issue_id: u64, user_id: u64) -> laravel::Result<()> {
        let iid = issue_id as i64;
        let uid = user_id as i64;
        db::query!("DELETE FROM issue_watchers WHERE issue_id = {iid} AND user_id = {uid}")
            .delete()
            .await?;
        Ok(())
    }

    pub async fn watcher_ids(issue_id: u64) -> laravel::Result<Vec<u64>> {
        let iid = issue_id as i64;
        let rows = db::query!("SELECT user_id FROM issue_watchers WHERE issue_id = {iid} ORDER BY created_at ASC")
            .select()
            .await?;
        let mut ids = Vec::with_capacity(rows.len());
        for row in rows {
            let uid: i64 = row.try_get("user_id")?;
            ids.push(uid as u64);
        }
        Ok(ids)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, db::FromRow)]
pub struct IssueVote {
    pub issue_id: u64,
    pub user_id: u64,
    pub created_at: Timestamp,
}

impl IssueVote {
    pub async fn vote(issue_id: u64, user_id: u64) -> laravel::Result<()> {
        let iid = issue_id as i64;
        let uid = user_id as i64;
        let now = laravel::now();
        db::query!(
            "INSERT INTO issue_votes (issue_id, user_id, created_at)
             VALUES ({iid}, {uid}, {now})
             ON CONFLICT (issue_id, user_id) DO NOTHING"
        )
        .insert()
        .await?;
        Ok(())
    }

    pub async fn unvote(issue_id: u64, user_id: u64) -> laravel::Result<()> {
        let iid = issue_id as i64;
        let uid = user_id as i64;
        db::query!("DELETE FROM issue_votes WHERE issue_id = {iid} AND user_id = {uid}")
            .delete()
            .await?;
        Ok(())
    }

    pub async fn voter_ids(issue_id: u64) -> laravel::Result<Vec<u64>> {
        let iid = issue_id as i64;
        let rows = db::query!("SELECT user_id FROM issue_votes WHERE issue_id = {iid} ORDER BY created_at ASC")
            .select()
            .await?;
        let mut ids = Vec::with_capacity(rows.len());
        for row in rows {
            let uid: i64 = row.try_get("user_id")?;
            ids.push(uid as u64);
        }
        Ok(ids)
    }
}

#[model]
pub struct IssueActivity {
    pub id: u64,
    pub issue_id: u64,
    pub actor_id: Option<u64>,
    pub action: ActivityAction,
    pub field_name: Option<String>,
    pub old_value: Option<Value>,
    pub new_value: Option<Value>,
    pub old_display: Option<String>,
    pub new_display: Option<String>,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub issue: BelongsTo<Issue>,
    #[belongs_to(foreign_key = "actor_id")]
    pub actor: BelongsTo<Option<User>>,
}

#[model]
pub struct Attachment {
    pub id: u64,
    pub issue_id: u64,
    pub uploader_id: u64,
    pub filename: String,
    #[default]
    pub storage_disk: String,
    pub storage_path: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub deleted_at: Option<Timestamp>,
    pub deleted_by: Option<u64>,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub issue: BelongsTo<Issue>,
    #[belongs_to(foreign_key = "uploader_id")]
    pub uploader: BelongsTo<User>,
}

impl Attachment {
    pub fn is_deleted(&self) -> bool {
        self.deleted_at.is_some()
    }
}

#[model]
pub struct IssueLink {
    pub id: u64,
    pub source_issue_id: u64,
    pub target_issue_id: u64,
    pub link_type: IssueLinkType,
    #[default]
    pub delay_days: i32,
    #[default]
    pub dependency_type: DependencyKind,
    #[default]
    pub lag_value: f64,
    #[default]
    pub lag_unit: LagUnit,
    #[default]
    pub lag_basis: crate::models::TimeBasis,
    pub created_by: u64,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to(foreign_key = "source_issue_id")]
    pub source_issue: BelongsTo<Issue>,
    #[belongs_to(foreign_key = "target_issue_id")]
    pub target_issue: BelongsTo<Issue>,
    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<User>,
}

#[model]
pub struct Worklog {
    pub id: u64,
    pub issue_id: u64,
    pub author_id: u64,
    pub time_spent_minutes: i32,
    pub started_at: Timestamp,
    pub description: Option<String>,
    pub activity_type_id: Option<u64>,
    #[default]
    pub is_billable: bool,
    pub timesheet_period_id: Option<u64>,
    #[default]
    pub approval_status: String,
    pub cost_rate_cents: Option<i32>,
    pub bill_rate_cents: Option<i32>,
    #[default]
    pub currency_code: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub issue: BelongsTo<Issue>,
    #[belongs_to(foreign_key = "author_id")]
    pub author: BelongsTo<User>,
}

pub struct CommentPolicy;

#[policy]
impl CommentPolicy {
    pub async fn update(user: &User, comment: &Comment) -> laravel::Result<Access> {
        let Some(issue) = Issue::find(comment.issue_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        let Some(project) = Project::find(issue.project_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        if !IssueSecurityService::can_view(user, &issue).await? {
            return Ok(Access::deny_as_not_found());
        }
        let ctx = PermissionContext {
            reporter_id: Some(issue.reporter_id),
            assignee_id: issue.assignee_id,
        };

        let all_access =
            PermissionService::authorize_project_with_context(user, &project, ProjectPermission::EditAllComments, ctx)
                .await?;
        if all_access == Access::allow() {
            return Ok(Access::allow());
        }
        if all_access == Access::deny_as_not_found() {
            return Ok(Access::deny_as_not_found());
        }

        if comment.author_id == user.id {
            return PermissionService::authorize_project_with_context(
                user,
                &project,
                ProjectPermission::EditOwnComments,
                ctx,
            )
            .await;
        }

        Ok(Access::deny("You do not have permission to edit this comment."))
    }

    pub async fn delete(user: &User, comment: &Comment) -> laravel::Result<Access> {
        let Some(issue) = Issue::find(comment.issue_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        let Some(project) = Project::find(issue.project_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        if !IssueSecurityService::can_view(user, &issue).await? {
            return Ok(Access::deny_as_not_found());
        }
        let ctx = PermissionContext {
            reporter_id: Some(issue.reporter_id),
            assignee_id: issue.assignee_id,
        };

        let all_access = PermissionService::authorize_project_with_context(
            user,
            &project,
            ProjectPermission::DeleteAllComments,
            ctx,
        )
        .await?;
        if all_access == Access::allow() {
            return Ok(Access::allow());
        }
        if all_access == Access::deny_as_not_found() {
            return Ok(Access::deny_as_not_found());
        }

        if comment.author_id == user.id {
            return PermissionService::authorize_project_with_context(
                user,
                &project,
                ProjectPermission::DeleteOwnComments,
                ctx,
            )
            .await;
        }

        Ok(Access::deny("You do not have permission to delete this comment."))
    }
}

pub struct WorklogPolicy;

#[policy]
impl WorklogPolicy {
    pub async fn delete(user: &User, worklog: &Worklog) -> laravel::Result<Access> {
        let Some(issue) = Issue::find(worklog.issue_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        let Some(project) = Project::find(issue.project_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        if !IssueSecurityService::can_view(user, &issue).await? {
            return Ok(Access::deny_as_not_found());
        }
        let ctx = PermissionContext {
            reporter_id: Some(issue.reporter_id),
            assignee_id: issue.assignee_id,
        };

        let admin_access = PermissionService::authorize_project_with_context(
            user,
            &project,
            ProjectPermission::AdministerProjects,
            ctx,
        )
        .await?;
        if admin_access == Access::allow() {
            return Ok(Access::allow());
        }
        if admin_access == Access::deny_as_not_found() {
            return Ok(Access::deny_as_not_found());
        }

        if worklog.author_id == user.id {
            return PermissionService::authorize_project_with_context(
                user,
                &project,
                ProjectPermission::WorkOnIssues,
                ctx,
            )
            .await;
        }

        Ok(Access::deny("You do not have permission to delete this worklog."))
    }
}

#[factory(Comment)]
pub struct CommentFactory;

impl CommentFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Comment> {
        let text = fake.sentence();
        let body_json = serde_json::json!({
            "type": "doc",
            "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": text }] }]
        });
        create!(Comment {
            issue: Issue::factory(),
            author: User::factory(),
            body_json,
            body_text: text,
        })
    }
}

#[factory(Worklog)]
pub struct WorklogFactory;

impl WorklogFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Worklog> {
        create!(Worklog {
            issue: Issue::factory(),
            author: User::factory(),
            time_spent_minutes: 60,
            started_at: laravel::now(),
            description: Some(fake.sentence()),
        })
    }
}
