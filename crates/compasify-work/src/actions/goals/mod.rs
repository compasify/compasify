pub mod rollup;

use std::collections::{HashMap, HashSet, hash_map::Entry};

use laravel::auth::Access;
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::{
    Goal, GoalEntityType, GoalLevel, GoalLink, GoalPolicy, GoalStatus, Issue, KeyResult, KeyResultMetricType,
    OrganizationMember, Project, ProjectPolicy, User, UserSummary,
};
use crate::services::issue_security::IssueSecurityService;
use crate::services::permissions::PermissionService;

#[derive(Clone, Debug, Serialize)]
pub struct GoalProjectSummaryDto {
    pub id: u64,
    pub key: String,
    pub name: String,
    pub avatar_color: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct GoalLinkEntitySummary {
    pub id: u64,
    pub entity_type: GoalEntityType,
    pub entity_id: u64,
    pub key_or_code: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub progress_percent: f64,
    pub status_label: Option<String>,
    pub archived: bool,
    pub url: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct GoalLinkDto {
    pub id: u64,
    pub organization_id: u64,
    pub goal_id: u64,
    pub key_result_id: Option<u64>,
    pub entity_type: GoalEntityType,
    pub entity_id: u64,
    pub created_by: u64,
    pub created_at: Timestamp,
    pub entity: Option<GoalLinkEntitySummary>,
}

#[derive(Clone, Debug, Serialize)]
pub struct KeyResultDto {
    pub id: u64,
    pub organization_id: u64,
    pub goal_id: u64,
    pub owner_id: u64,
    pub owner: UserSummary,
    pub title: String,
    pub metric_type: KeyResultMetricType,
    pub start_value: f64,
    pub target_value: f64,
    pub current_value: f64,
    pub weight: f64,
    pub progress_percent: f64,
    pub auto_calculate: bool,
    pub position: i32,
    pub links: Vec<GoalLinkDto>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Debug, Serialize)]
pub struct GoalDto {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: Option<u64>,
    pub project: Option<GoalProjectSummaryDto>,
    pub parent_goal_id: Option<u64>,
    pub owner_id: u64,
    pub owner: UserSummary,
    pub title: String,
    pub description: Option<String>,
    pub timeframe: String,
    pub level: GoalLevel,
    pub status: GoalStatus,
    pub target_value: f64,
    pub current_value: f64,
    pub progress_percent: f64,
    pub auto_calculate: bool,
    pub due_date: Option<Date>,
    pub key_results: Vec<KeyResultDto>,
    pub links: Vec<GoalLinkDto>,
    pub can_edit: bool,
    pub can_delete: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Debug, Serialize)]
pub struct LinkableProjectDto {
    pub id: u64,
    pub key: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct LinkableIssueDto {
    pub id: u64,
    pub project_id: u64,
    pub key: String,
    pub summary: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct GoalLinkableTargetsDto {
    pub projects: Vec<LinkableProjectDto>,
    pub epics: Vec<LinkableIssueDto>,
    pub issues: Vec<LinkableIssueDto>,
}

#[derive(Clone, Debug, Serialize)]
pub struct GoalAncestorDto {
    pub id: u64,
    pub title: String,
    pub level: GoalLevel,
}

#[derive(Clone, Debug, Serialize)]
pub struct AvailableParentGoalDto {
    pub id: u64,
    pub title: String,
    pub level: GoalLevel,
    pub timeframe: String,
}

pub async fn validate_parent_goal(
    user: &User,
    organization_id: u64,
    self_goal_id: Option<u64>,
    parent_goal_id: Option<u64>,
) -> laravel::Result<Option<u64>> {
    let Some(pid) = parent_goal_id else {
        return Ok(None);
    };

    if let Some(self_id) = self_goal_id
        && pid == self_id
    {
        invalid!(parent_goal_id => "A goal cannot be its own parent.");
    }

    let Some(parent) = Goal::find(pid).await? else {
        invalid!(parent_goal_id => "Parent goal not found.");
    };

    user.authorize(GoalPolicy::view, &parent).await?;

    if parent.organization_id != organization_id {
        invalid!(parent_goal_id => "Parent goal must belong to the same organization.");
    }

    if let Some(self_id) = self_goal_id {
        let mut visited = HashSet::new();
        visited.insert(self_id);
        let mut cursor = parent.parent_goal_id;
        while let Some(curr_id) = cursor {
            if curr_id == self_id {
                invalid!(parent_goal_id => "A goal cannot be parented to one of its descendants.");
            }
            if !visited.insert(curr_id) {
                break;
            }
            cursor = Goal::find(curr_id).await?.and_then(|g| g.parent_goal_id);
        }
    }

    Ok(Some(pid))
}

pub async fn validate_org_owner(organization_id: u64, owner_id: u64) -> laravel::Result<u64> {
    let is_member = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(organization_id) & OrganizationMember::user_id.eq(owner_id))
        .exists()
        .await?;
    if !is_member {
        invalid!(owner_id => "Owner must be a member of this organization.");
    }
    Ok(owner_id)
}

pub async fn org_member_summaries(organization_id: u64) -> laravel::Result<Vec<UserSummary>> {
    let members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(organization_id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let mut users: Vec<UserSummary> = members.into_iter().map(|m| m.user.to_summary()).collect();
    users.sort_by_key(|user| user.name.to_lowercase());
    Ok(users)
}

pub async fn build_linkable_targets(user: &User, organization_id: u64) -> laravel::Result<GoalLinkableTargetsDto> {
    let projects = PermissionService::browsable_projects(user, organization_id).await?;
    let project_ids: Vec<u64> = projects.iter().map(|p| p.id).collect();

    let project_dtos: Vec<LinkableProjectDto> = projects
        .into_iter()
        .map(|p| LinkableProjectDto {
            id: p.id,
            key: p.key,
            name: p.name,
        })
        .collect();

    if project_ids.is_empty() {
        return Ok(GoalLinkableTargetsDto {
            projects: project_dtos,
            epics: Vec::new(),
            issues: Vec::new(),
        });
    }

    let raw_issues = Issue::query()
        .filter(
            Issue::organization_id.eq(organization_id)
                & Issue::project_id.is_in(project_ids)
                & Issue::archived_at.is_null(),
        )
        .with(Issue::issue_type)
        .order_by(Issue::id.desc())
        .limit(500)
        .get()
        .await?;

    let visible_issues = IssueSecurityService::filter_visible_issues(user, organization_id, raw_issues).await?;

    let mut epics = Vec::new();
    let mut issues = Vec::new();
    for issue in visible_issues {
        let dto = LinkableIssueDto {
            id: issue.id,
            project_id: issue.project_id,
            key: issue.key,
            summary: issue.summary,
        };
        if issue.issue_type.hierarchy_level >= 2 {
            epics.push(dto);
        } else {
            issues.push(dto);
        }
    }

    Ok(GoalLinkableTargetsDto {
        projects: project_dtos,
        epics,
        issues,
    })
}

pub async fn hydrate_goal_dtos(user: &User, organization_id: u64, goals: Vec<Goal>) -> laravel::Result<Vec<GoalDto>> {
    if goals.is_empty() {
        return Ok(Vec::new());
    }

    let goal_ids: Vec<u64> = goals.iter().map(|g| g.id).collect();
    let key_results = KeyResult::query()
        .filter(KeyResult::goal_id.is_in(&goal_ids))
        .order_by(KeyResult::position.asc())
        .order_by(KeyResult::id.asc())
        .get()
        .await?;

    let mut links = GoalLink::query()
        .filter(GoalLink::goal_id.is_in(&goal_ids))
        .order_by(GoalLink::id.asc())
        .get()
        .await?;

    let mut user_ids: HashSet<u64> = HashSet::new();
    let mut project_ids: HashSet<u64> = HashSet::new();
    let mut issue_ids: HashSet<u64> = HashSet::new();

    for g in &goals {
        user_ids.insert(g.owner_id);
        if let Some(pid) = g.project_id {
            project_ids.insert(pid);
        }
    }
    for kr in &key_results {
        user_ids.insert(kr.owner_id);
    }
    for l in &links {
        match l.entity_type {
            GoalEntityType::Project => {
                project_ids.insert(l.entity_id);
            }
            GoalEntityType::Epic | GoalEntityType::Issue => {
                issue_ids.insert(l.entity_id);
            }
        }
    }

    let users_map: HashMap<u64, UserSummary> = if user_ids.is_empty() {
        HashMap::new()
    } else {
        User::find_many(user_ids.into_iter().collect::<Vec<_>>())
            .await?
            .into_iter()
            .map(|u| (u.id, u.to_summary()))
            .collect()
    };

    let projects_map: HashMap<u64, Project> = if project_ids.is_empty() {
        HashMap::new()
    } else {
        Project::find_many(project_ids.into_iter().collect::<Vec<_>>())
            .await?
            .into_iter()
            .filter(|p| p.organization_id == organization_id)
            .map(|p| (p.id, p))
            .collect()
    };

    let mut browsable_project_ids: HashSet<u64> = HashSet::new();
    for (pid, proj) in &projects_map {
        if ProjectPolicy::browse(user, proj).await? == Access::allow() {
            browsable_project_ids.insert(*pid);
        }
    }

    let raw_issues = if issue_ids.is_empty() {
        Vec::new()
    } else {
        Issue::query()
            .filter(
                Issue::id.is_in(issue_ids.into_iter().collect::<Vec<_>>()) & Issue::organization_id.eq(organization_id),
            )
            .with((Issue::issue_type, Issue::status))
            .get()
            .await?
    };

    for issue in &raw_issues {
        if !browsable_project_ids.contains(&issue.project_id)
            && let Some(proj) = Project::find(issue.project_id).await?
            && proj.organization_id == organization_id
            && ProjectPolicy::browse(user, &proj).await? == Access::allow()
        {
            browsable_project_ids.insert(proj.id);
        }
    }

    let visible_issues = IssueSecurityService::filter_visible_issues(
        user,
        organization_id,
        raw_issues
            .into_iter()
            .filter(|i| browsable_project_ids.contains(&i.project_id))
            .collect(),
    )
    .await?;
    let visible_issue_map: HashMap<u64, Issue> = visible_issues.into_iter().map(|i| (i.id, i)).collect();

    links.retain(|link| match link.entity_type {
        GoalEntityType::Project => browsable_project_ids.contains(&link.entity_id),
        GoalEntityType::Issue | GoalEntityType::Epic => visible_issue_map.contains_key(&link.entity_id),
    });
    let mut entity_progress_cache: HashMap<(u8, u64), f64> = HashMap::new();
    for l in &links {
        let key = entity_cache_key(l.entity_type, l.entity_id);
        if let Entry::Vacant(entry) = entity_progress_cache.entry(key) {
            let progress = rollup::compute_entity_progress(l.entity_type, l.entity_id).await?;
            entry.insert(progress);
        }
    }

    let mut kr_links_map: HashMap<u64, Vec<GoalLinkDto>> = HashMap::new();
    let mut direct_links_map: HashMap<u64, Vec<GoalLinkDto>> = HashMap::new();

    for l in links {
        let progress = entity_progress_cache
            .get(&entity_cache_key(l.entity_type, l.entity_id))
            .copied()
            .unwrap_or(0.0);

        let entity = match l.entity_type {
            GoalEntityType::Project => projects_map.get(&l.entity_id).map(|p| GoalLinkEntitySummary {
                id: p.id,
                entity_type: GoalEntityType::Project,
                entity_id: p.id,
                key_or_code: p.key.clone(),
                title: p.name.clone(),
                subtitle: None,
                progress_percent: progress,
                status_label: None,
                archived: p.archived_at.is_some(),
                url: Some(format!("/projects/{}/summary", p.id)),
            }),
            GoalEntityType::Epic | GoalEntityType::Issue => {
                visible_issue_map.get(&l.entity_id).map(|i| GoalLinkEntitySummary {
                    id: i.id,
                    entity_type: l.entity_type,
                    entity_id: i.id,
                    key_or_code: i.key.clone(),
                    title: i.summary.clone(),
                    subtitle: Some(i.issue_type.name.clone()),
                    progress_percent: progress,
                    status_label: Some(i.status.name.clone()),
                    archived: i.archived_at.is_some(),
                    url: Some(format!("/browse/{}", i.key)),
                })
            }
        };

        let link_dto = GoalLinkDto {
            id: l.id,
            organization_id: l.organization_id,
            goal_id: l.goal_id,
            key_result_id: l.key_result_id,
            entity_type: l.entity_type,
            entity_id: l.entity_id,
            created_by: l.created_by,
            created_at: l.created_at,
            entity,
        };

        if let Some(kr_id) = l.key_result_id {
            kr_links_map.entry(kr_id).or_default().push(link_dto);
        } else {
            direct_links_map.entry(l.goal_id).or_default().push(link_dto);
        }
    }

    let mut krs_by_goal: HashMap<u64, Vec<KeyResultDto>> = HashMap::new();
    for kr in key_results {
        let owner = users_map
            .get(&kr.owner_id)
            .cloned()
            .unwrap_or_else(|| fallback_user_summary(kr.owner_id));
        let kr_links = kr_links_map.remove(&kr.id).unwrap_or_default();
        krs_by_goal.entry(kr.goal_id).or_default().push(KeyResultDto {
            id: kr.id,
            organization_id: kr.organization_id,
            goal_id: kr.goal_id,
            owner_id: kr.owner_id,
            owner,
            title: kr.title,
            metric_type: kr.metric_type,
            start_value: kr.start_value,
            target_value: kr.target_value,
            current_value: kr.current_value,
            weight: kr.weight,
            progress_percent: kr.progress_percent,
            auto_calculate: kr.auto_calculate,
            position: kr.position,
            links: kr_links,
            created_at: kr.created_at,
            updated_at: kr.updated_at,
        });
    }

    let member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(organization_id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?;
    let is_org_admin = member.is_some_and(|m| m.role.is_admin());

    let mut project_edit_cache: HashMap<u64, bool> = HashMap::new();
    for pid in goals.iter().filter_map(|g| g.project_id).collect::<HashSet<_>>() {
        if let Some(proj) = projects_map.get(&pid) {
            let allowed = is_org_admin
                || ProjectPolicy::administer(user, proj).await? == Access::allow()
                || ProjectPolicy::edit_issues(user, proj).await? == Access::allow();
            project_edit_cache.insert(pid, allowed);
        }
    }

    let mut out = Vec::with_capacity(goals.len());
    for g in goals {
        let can_edit = if let Some(pid) = g.project_id {
            browsable_project_ids.contains(&pid)
                && (g.owner_id == user.id || project_edit_cache.get(&pid).copied().unwrap_or(false))
        } else {
            g.owner_id == user.id || is_org_admin
        };

        let project = g.project_id.and_then(|pid| {
            projects_map.get(&pid).map(|p| GoalProjectSummaryDto {
                id: p.id,
                key: p.key.clone(),
                name: p.name.clone(),
                avatar_color: p.avatar_color.clone(),
            })
        });

        let owner = users_map
            .get(&g.owner_id)
            .cloned()
            .unwrap_or_else(|| fallback_user_summary(g.owner_id));

        out.push(GoalDto {
            id: g.id,
            organization_id: g.organization_id,
            project_id: g.project_id,
            project,
            parent_goal_id: g.parent_goal_id,
            owner_id: g.owner_id,
            owner,
            title: g.title,
            description: g.description,
            timeframe: g.timeframe,
            level: g.level,
            status: g.status,
            target_value: g.target_value,
            current_value: g.current_value,
            progress_percent: g.progress_percent,
            auto_calculate: g.auto_calculate,
            due_date: g.due_date,
            key_results: krs_by_goal.remove(&g.id).unwrap_or_default(),
            links: direct_links_map.remove(&g.id).unwrap_or_default(),
            can_edit,
            can_delete: can_edit,
            created_at: g.created_at,
            updated_at: g.updated_at,
        });
    }

    Ok(out)
}

fn entity_cache_key(entity_type: GoalEntityType, entity_id: u64) -> (u8, u64) {
    let kind = match entity_type {
        GoalEntityType::Project => 0,
        GoalEntityType::Epic => 1,
        GoalEntityType::Issue => 2,
    };
    (kind, entity_id)
}

fn fallback_user_summary(user_id: u64) -> UserSummary {
    UserSummary {
        id: user_id,
        name: "Unknown".to_owned(),
        email: String::new(),
        avatar_url: None,
        job_title: None,
        department: None,
        timezone: "UTC".to_owned(),
        locale: "en".to_owned(),
        theme: "system".to_owned(),
        ui_density: "comfortable".to_owned(),
        email_verified_at: None,
        active_organization_id: None,
        has_password: false,
        provider: None,
        auth_source: "local".to_owned(),
        is_super_admin: false,
        is_suspended: false,
        two_factor_enabled: false,
        two_factor_confirmed_at: None,
        ooo_until: None,
        ooo_message: None,
    }
}
