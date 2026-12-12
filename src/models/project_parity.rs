use laravel::auth::{Access, policy};
use laravel::db;
use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Organization, Project, ProjectPolicy, Team, User};

#[model]
pub struct ProjectTeam {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub team_id: u64,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to]
    pub team: BelongsTo<Team>,
    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<Option<User>>,
}

pub struct ProjectTeamPolicy;

#[policy]
impl ProjectTeamPolicy {
    pub async fn view(user: &User, link: &ProjectTeam) -> laravel::Result<Access> {
        let Some(project) =
            Project::first_where(Project::id.eq(link.project_id) & Project::organization_id.eq(link.organization_id))
                .await?
        else {
            return Ok(Access::deny_as_not_found());
        };
        ProjectPolicy::browse(user, &project).await
    }

    pub async fn manage(user: &User, link: &ProjectTeam) -> laravel::Result<Access> {
        let Some(project) =
            Project::first_where(Project::id.eq(link.project_id) & Project::organization_id.eq(link.organization_id))
                .await?
        else {
            return Ok(Access::deny_as_not_found());
        };
        ProjectPolicy::administer(user, &project).await
    }

    pub async fn delete(user: &User, link: &ProjectTeam) -> laravel::Result<Access> {
        Self::manage(user, link).await
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, db::FromRow)]
pub struct ProjectFavorite {
    pub project_id: u64,
    pub user_id: u64,
    pub created_at: Timestamp,
}

impl ProjectFavorite {
    pub async fn star(project_id: u64, user_id: u64) -> laravel::Result<()> {
        let pid = project_id as i64;
        let uid = user_id as i64;
        let now = laravel::now();
        db::query!(
            "INSERT INTO project_favorites (project_id, user_id, created_at)
             VALUES ({pid}, {uid}, {now})
             ON CONFLICT (project_id, user_id) DO NOTHING"
        )
        .insert()
        .await?;
        Ok(())
    }

    pub async fn unstar(project_id: u64, user_id: u64) -> laravel::Result<()> {
        let pid = project_id as i64;
        let uid = user_id as i64;
        db::query!("DELETE FROM project_favorites WHERE project_id = {pid} AND user_id = {uid}")
            .delete()
            .await?;
        Ok(())
    }

    pub async fn user_starred_project_ids(user_id: u64) -> laravel::Result<Vec<u64>> {
        let uid = user_id as i64;
        let rows =
            db::query!("SELECT project_id FROM project_favorites WHERE user_id = {uid} ORDER BY created_at DESC")
                .select()
                .await?;
        let mut ids = Vec::with_capacity(rows.len());
        for row in rows {
            let pid: i64 = row.try_get("project_id")?;
            ids.push(pid as u64);
        }
        Ok(ids)
    }
}

#[model(table = "project_feedback")]
pub struct ProjectFeedback {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub user_id: u64,
    #[default]
    pub category: String,
    pub rating: Option<i32>,
    pub message: String,
    pub page_url: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[model]
pub struct ProjectShortcut {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub name: String,
    pub url: String,
    pub description: Option<String>,
    #[default]
    pub icon: String,
    #[default]
    pub position: i32,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<Option<User>>,
}

pub struct ProjectShortcutPolicy;

#[policy]
impl ProjectShortcutPolicy {
    pub async fn view(user: &User, shortcut: &ProjectShortcut) -> laravel::Result<Access> {
        let Some(project) = Project::first_where(
            Project::id.eq(shortcut.project_id) & Project::organization_id.eq(shortcut.organization_id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };
        ProjectPolicy::browse(user, &project).await
    }

    pub async fn manage(user: &User, shortcut: &ProjectShortcut) -> laravel::Result<Access> {
        let Some(project) = Project::first_where(
            Project::id.eq(shortcut.project_id) & Project::organization_id.eq(shortcut.organization_id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };
        ProjectPolicy::administer(user, &project).await
    }

    pub async fn update(user: &User, shortcut: &ProjectShortcut) -> laravel::Result<Access> {
        Self::manage(user, shortcut).await
    }

    pub async fn delete(user: &User, shortcut: &ProjectShortcut) -> laravel::Result<Access> {
        Self::manage(user, shortcut).await
    }
}
