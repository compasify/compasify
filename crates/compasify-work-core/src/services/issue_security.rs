use std::collections::{HashMap, HashSet};

use laravel::db::Value as DbValue;

use crate::models::{
    Group, GroupMember, Issue, IssueSecurityLevel, IssueSecurityLevelMember, OrganizationMember, Project,
    ProjectRoleAssignment, SecurityMemberType, SubjectType, User,
};

pub struct IssueSecurityService;

impl IssueSecurityService {
    pub async fn can_view(user: &User, issue: &Issue) -> laravel::Result<bool> {
        let Some(level_id) = issue.security_level_id else {
            return Ok(true);
        };

        let is_org_member = OrganizationMember::query()
            .filter(
                OrganizationMember::organization_id.eq(issue.organization_id) & OrganizationMember::user_id.eq(user.id),
            )
            .exists()
            .await?;
        if !is_org_member {
            return Ok(false);
        }

        let members = IssueSecurityLevelMember::query()
            .filter(IssueSecurityLevelMember::issue_security_level_id.eq(level_id))
            .get()
            .await?;
        if members.is_empty() {
            return Ok(false);
        }

        let user_groups: HashSet<u64> = Self::user_group_ids(user.id, issue.organization_id).await?;
        let project = Project::find(issue.project_id).await?;
        let user_roles = if members.iter().any(|m| m.member_type == SecurityMemberType::ProjectRole) {
            Self::user_project_role_ids(user.id, issue.project_id, &user_groups).await?
        } else {
            HashSet::new()
        };

        Ok(Self::matches_members(
            user.id,
            issue.reporter_id,
            issue.assignee_id,
            project.and_then(|p| p.lead_id),
            &user_groups,
            &user_roles,
            &members,
        ))
    }

    pub async fn filter_visible_issues(
        user: &User,
        organization_id: u64,
        issues: Vec<Issue>,
    ) -> laravel::Result<Vec<Issue>> {
        let level_ids: Vec<u64> = issues
            .iter()
            .filter_map(|i| i.security_level_id)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();

        if level_ids.is_empty() {
            return Ok(issues);
        }

        let all_members = IssueSecurityLevelMember::query()
            .filter(IssueSecurityLevelMember::issue_security_level_id.is_in(&level_ids))
            .get()
            .await?;

        let mut members_by_level: HashMap<u64, Vec<IssueSecurityLevelMember>> = HashMap::new();
        for m in all_members {
            members_by_level.entry(m.issue_security_level_id).or_default().push(m);
        }

        let user_groups = Self::user_group_ids(user.id, organization_id).await?;
        let project_ids: Vec<u64> = issues
            .iter()
            .filter(|i| i.security_level_id.is_some())
            .map(|i| i.project_id)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();

        let projects_map: HashMap<u64, Option<u64>> = if project_ids.is_empty() {
            HashMap::new()
        } else {
            Project::find_many(project_ids.clone())
                .await?
                .into_iter()
                .map(|p| (p.id, p.lead_id))
                .collect()
        };

        let mut roles_by_project: HashMap<u64, HashSet<u64>> = HashMap::new();
        for pid in project_ids {
            let roles = Self::user_project_role_ids(user.id, pid, &user_groups).await?;
            roles_by_project.insert(pid, roles);
        }

        let empty_members = Vec::new();
        let empty_roles = HashSet::new();

        Ok(issues
            .into_iter()
            .filter(|issue| {
                let Some(lid) = issue.security_level_id else {
                    return true;
                };
                let members = members_by_level.get(&lid).unwrap_or(&empty_members);
                if members.is_empty() {
                    return false;
                }
                let lead_id = projects_map.get(&issue.project_id).copied().flatten();
                let roles = roles_by_project.get(&issue.project_id).unwrap_or(&empty_roles);
                Self::matches_members(
                    user.id,
                    issue.reporter_id,
                    issue.assignee_id,
                    lead_id,
                    &user_groups,
                    roles,
                    members,
                )
            })
            .collect())
    }

    pub async fn sql_filter_for_user(
        user_id: u64,
        organization_id: u64,
        browsable_projects: &[Project],
        next_param_idx: &mut usize,
    ) -> laravel::Result<(String, Vec<DbValue<'static>>)> {
        let scheme_ids: Vec<u64> = browsable_projects
            .iter()
            .filter_map(|p| p.issue_security_scheme_id)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();

        if scheme_ids.is_empty() {
            return Ok(("(i.security_level_id IS NULL)".to_owned(), Vec::new()));
        }

        let levels = IssueSecurityLevel::query()
            .filter(IssueSecurityLevel::issue_security_scheme_id.is_in(&scheme_ids))
            .get()
            .await?;

        if levels.is_empty() {
            return Ok(("(i.security_level_id IS NULL)".to_owned(), Vec::new()));
        }

        let level_ids: Vec<u64> = levels.iter().map(|l| l.id).collect();
        let all_members = IssueSecurityLevelMember::query()
            .filter(IssueSecurityLevelMember::issue_security_level_id.is_in(&level_ids))
            .get()
            .await?;

        if all_members.is_empty() {
            return Ok(("(i.security_level_id IS NULL)".to_owned(), Vec::new()));
        }

        let has_group_or_role = all_members.iter().any(|m| {
            matches!(
                m.member_type,
                SecurityMemberType::Group | SecurityMemberType::ProjectRole
            )
        });
        let user_groups = if has_group_or_role {
            Self::user_group_ids(user_id, organization_id).await?
        } else {
            HashSet::new()
        };

        let needs_roles = all_members
            .iter()
            .any(|m| m.member_type == SecurityMemberType::ProjectRole);
        let mut roles_by_project: HashMap<u64, HashSet<u64>> = HashMap::new();
        if needs_roles {
            for p in browsable_projects {
                if p.issue_security_scheme_id.is_some() {
                    let roles = Self::user_project_role_ids(user_id, p.id, &user_groups).await?;
                    roles_by_project.insert(p.id, roles);
                }
            }
        }

        let mut members_by_level: HashMap<u64, Vec<&IssueSecurityLevelMember>> = HashMap::new();
        for m in &all_members {
            members_by_level.entry(m.issue_security_level_id).or_default().push(m);
        }

        let mut global_levels: Vec<u64> = Vec::new();
        let mut reporter_levels: Vec<u64> = Vec::new();
        let mut assignee_levels: Vec<u64> = Vec::new();
        let mut project_level_pairs: Vec<(u64, u64)> = Vec::new();

        for lvl in &levels {
            let Some(mems) = members_by_level.get(&lvl.id) else {
                continue;
            };
            let matches_global = mems.iter().any(|m| match m.member_type {
                SecurityMemberType::User => m.member_id == Some(user_id),
                SecurityMemberType::Group => m.member_id.is_some_and(|gid| user_groups.contains(&gid)),
                _ => false,
            });
            if matches_global {
                global_levels.push(lvl.id);
                continue;
            }
            if mems.iter().any(|m| m.member_type == SecurityMemberType::Reporter) {
                reporter_levels.push(lvl.id);
            }
            if mems.iter().any(|m| m.member_type == SecurityMemberType::Assignee) {
                assignee_levels.push(lvl.id);
            }
            for p in browsable_projects {
                if p.issue_security_scheme_id != Some(lvl.issue_security_scheme_id) {
                    continue;
                }
                let p_roles = roles_by_project.get(&p.id);
                let matches_proj = mems.iter().any(|m| match m.member_type {
                    SecurityMemberType::ProjectLead => p.lead_id == Some(user_id),
                    SecurityMemberType::ProjectRole => m
                        .member_id
                        .is_some_and(|rid| p_roles.is_some_and(|set| set.contains(&rid))),
                    _ => false,
                });
                if matches_proj {
                    project_level_pairs.push((p.id, lvl.id));
                }
            }
        }

        let mut branches = vec!["i.security_level_id IS NULL".to_owned()];
        let mut binds: Vec<DbValue<'static>> = Vec::new();

        let bind_id_list =
            |col: &str, ids: &[u64], next_idx: &mut usize, binds: &mut Vec<DbValue<'static>>| -> String {
                if ids.len() == 1 {
                    let idx = *next_idx;
                    *next_idx += 1;
                    binds.push(DbValue::UnsignedInteger(Some(ids[0])));
                    format!("{col} = ${idx}")
                } else {
                    let mut ph = Vec::with_capacity(ids.len());
                    for &id in ids {
                        let idx = *next_idx;
                        *next_idx += 1;
                        binds.push(DbValue::UnsignedInteger(Some(id)));
                        ph.push(format!("${idx}"));
                    }
                    format!("{col} IN ({})", ph.join(", "))
                }
            };

        if !global_levels.is_empty() {
            branches.push(bind_id_list(
                "i.security_level_id",
                &global_levels,
                next_param_idx,
                &mut binds,
            ));
        }

        for (pid, lid) in project_level_pairs {
            let p_idx = *next_param_idx;
            let l_idx = p_idx + 1;
            *next_param_idx += 2;
            binds.push(DbValue::UnsignedInteger(Some(pid)));
            binds.push(DbValue::UnsignedInteger(Some(lid)));
            branches.push(format!("(i.project_id = ${p_idx} AND i.security_level_id = ${l_idx})"));
        }

        if !reporter_levels.is_empty() {
            let lvl_pred = bind_id_list("i.security_level_id", &reporter_levels, next_param_idx, &mut binds);
            let u_idx = *next_param_idx;
            *next_param_idx += 1;
            binds.push(DbValue::UnsignedInteger(Some(user_id)));
            branches.push(format!("({lvl_pred} AND i.reporter_id = ${u_idx})"));
        }

        if !assignee_levels.is_empty() {
            let lvl_pred = bind_id_list("i.security_level_id", &assignee_levels, next_param_idx, &mut binds);
            let u_idx = *next_param_idx;
            *next_param_idx += 1;
            binds.push(DbValue::UnsignedInteger(Some(user_id)));
            branches.push(format!("({lvl_pred} AND i.assignee_id = ${u_idx})"));
        }

        Ok((format!("({})", branches.join(" OR ")), binds))
    }

    pub fn sql_filter(user_id: u64, next_param_idx: &mut usize) -> (String, Vec<DbValue<'static>>) {
        let idx = *next_param_idx;
        *next_param_idx += 1;
        let sql = format!(
            "(i.security_level_id IS NULL OR EXISTS (
                SELECT 1 FROM issue_security_level_members islm
                WHERE islm.issue_security_level_id = i.security_level_id
                  AND (
                    (islm.member_type = 'user' AND islm.member_id = ${idx})
                    OR (islm.member_type = 'reporter' AND i.reporter_id = ${idx})
                    OR (islm.member_type = 'assignee' AND i.assignee_id = ${idx})
                    OR (islm.member_type = 'project_lead' AND EXISTS (
                        SELECT 1 FROM projects sp WHERE sp.id = i.project_id AND sp.lead_id = ${idx}
                    ))
                    OR (islm.member_type = 'group' AND EXISTS (
                        SELECT 1 FROM group_members gm WHERE gm.group_id = islm.member_id AND gm.user_id = ${idx}
                    ))
                    OR (islm.member_type = 'project_role' AND EXISTS (
                        SELECT 1 FROM project_role_assignments pra
                        WHERE pra.project_id = i.project_id
                          AND pra.project_role_id = islm.member_id
                          AND (
                            (pra.subject_type = 'user' AND pra.subject_id = ${idx})
                            OR (pra.subject_type = 'group' AND EXISTS (
                                SELECT 1 FROM group_members gm2 WHERE gm2.group_id = pra.subject_id AND gm2.user_id = ${idx}
                            ))
                          )
                    ))
                  )
            ))"
        );
        (sql, vec![DbValue::UnsignedInteger(Some(user_id))])
    }

    async fn user_group_ids(user_id: u64, organization_id: u64) -> laravel::Result<HashSet<u64>> {
        let org_group_ids = Group::query()
            .filter(Group::organization_id.eq(organization_id))
            .pluck(Group::id)
            .await?;
        if org_group_ids.is_empty() {
            return Ok(HashSet::new());
        }
        let ids = GroupMember::query()
            .filter(GroupMember::user_id.eq(user_id) & GroupMember::group_id.is_in(org_group_ids))
            .pluck(GroupMember::group_id)
            .await?;
        Ok(ids.into_iter().collect())
    }

    async fn user_project_role_ids(
        user_id: u64,
        project_id: u64,
        user_groups: &HashSet<u64>,
    ) -> laravel::Result<HashSet<u64>> {
        let mut roles: HashSet<u64> = ProjectRoleAssignment::query()
            .filter(
                ProjectRoleAssignment::project_id.eq(project_id)
                    & ProjectRoleAssignment::subject_type.eq(SubjectType::User)
                    & ProjectRoleAssignment::subject_id.eq(user_id),
            )
            .pluck(ProjectRoleAssignment::project_role_id)
            .await?
            .into_iter()
            .collect();

        if !user_groups.is_empty() {
            let group_vec: Vec<u64> = user_groups.iter().copied().collect();
            let group_roles = ProjectRoleAssignment::query()
                .filter(
                    ProjectRoleAssignment::project_id.eq(project_id)
                        & ProjectRoleAssignment::subject_type.eq(SubjectType::Group)
                        & ProjectRoleAssignment::subject_id.is_in(group_vec),
                )
                .pluck(ProjectRoleAssignment::project_role_id)
                .await?;
            roles.extend(group_roles);
        }

        Ok(roles)
    }

    fn matches_members(
        user_id: u64,
        reporter_id: u64,
        assignee_id: Option<u64>,
        project_lead_id: Option<u64>,
        user_groups: &HashSet<u64>,
        user_roles: &HashSet<u64>,
        members: &[IssueSecurityLevelMember],
    ) -> bool {
        members.iter().any(|m| match m.member_type {
            SecurityMemberType::User => m.member_id == Some(user_id),
            SecurityMemberType::Group => m.member_id.is_some_and(|gid| user_groups.contains(&gid)),
            SecurityMemberType::ProjectRole => m.member_id.is_some_and(|rid| user_roles.contains(&rid)),
            SecurityMemberType::Reporter => reporter_id == user_id,
            SecurityMemberType::Assignee => assignee_id == Some(user_id),
            SecurityMemberType::ProjectLead => project_lead_id == Some(user_id),
        })
    }

    pub async fn visible_project_issues_by_key(
        user: &User,
        project: &Project,
        key: Option<&str>,
    ) -> laravel::Result<(Option<String>, Vec<Issue>)> {
        let key = key
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .map(str::to_ascii_uppercase);
        let mut query = Issue::query().filter(
            Issue::organization_id.eq(project.organization_id)
                & Issue::project_id.eq(project.id)
                & Issue::archived_at.is_null()
                & Issue::deleted_at.is_null(),
        );
        if let Some(key) = &key {
            query = query.filter(Issue::key.eq(key));
        }
        let issues = Self::filter_visible_issues(user, project.organization_id, query.get().await?).await?;
        if key.is_some() && issues.is_empty() {
            return Err(laravel::abort(404));
        }
        Ok((key, issues))
    }
}
