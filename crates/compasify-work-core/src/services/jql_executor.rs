use std::collections::{HashMap, HashSet};

use jql::{
    AutocompleteCustomField, AutocompleteSchema, CustomFieldMeta, JqlContext, JqlError, JqlParam, JqlQuery,
    compile_jql_with_offset, parse_jql,
};
use laravel::db::{self, AssertSqlSafe, Query, Value as DbValue, col};
use laravel::pagination::Paginator;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::Serialize;
use serde_json::Value;

use crate::models::{
    Component, CustomField, Group, GroupMember, Issue, IssueSecurityLevel, IssueType, Label, OrganizationMember,
    Priority, Project, Resolution, Sprint, SprintState, Status, StatusCategory, Team, User, UserSummary, Version,
};
use crate::services::custom_fields::parse_string_options;
use crate::services::issue_security::IssueSecurityService;
use crate::services::permissions::PermissionService;

#[derive(Debug)]
pub enum JqlExecError {
    Jql(JqlError),
    Framework(laravel::Error),
}

impl From<JqlError> for JqlExecError {
    fn from(value: JqlError) -> Self {
        Self::Jql(value)
    }
}

impl From<laravel::Error> for JqlExecError {
    fn from(value: laravel::Error) -> Self {
        Self::Framework(value)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct NavigatorIssueDto {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub project_key: String,
    pub project_name: String,
    pub key: String,
    pub issue_number: i64,
    pub summary: String,
    pub description_text: Option<String>,
    pub issue_type: IssueType,
    pub status: Status,
    pub priority: Priority,
    pub resolution: Option<Resolution>,
    pub assignee: Option<UserSummary>,
    pub reporter: UserSummary,
    pub team: Option<Team>,
    pub sprint: Option<Sprint>,
    pub labels: Vec<Label>,
    pub story_points: Option<f64>,
    pub original_estimate_minutes: Option<i32>,
    pub remaining_estimate_minutes: Option<i32>,
    pub time_spent_minutes: i32,
    pub start_date: Option<Date>,
    pub due_date: Option<Date>,
    pub resolved_at: Option<Timestamp>,
    pub custom_fields: Value,
    pub security_level_id: Option<u64>,
    pub security_level_name: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Debug, Default)]
struct HydrateLookups {
    projects: HashMap<u64, Project>,
    statuses: HashMap<u64, Status>,
    priorities: HashMap<u64, Priority>,
    issue_types: HashMap<u64, IssueType>,
    resolutions: HashMap<u64, Resolution>,
    users: HashMap<u64, UserSummary>,
    teams: HashMap<u64, Team>,
    sprints: HashMap<u64, Sprint>,
    labels: HashMap<u64, Label>,
}

pub struct JqlExecutor;

impl JqlExecutor {
    pub async fn build_context(
        user: &User,
        organization_id: u64,
        browsable_projects: &[Project],
    ) -> laravel::Result<JqlContext> {
        let (ctx, _) = Self::build_context_with_lookups(user, organization_id, browsable_projects).await?;
        Ok(ctx)
    }

    async fn build_context_with_lookups(
        user: &User,
        organization_id: u64,
        browsable_projects: &[Project],
    ) -> laravel::Result<(JqlContext, HydrateLookups)> {
        let mut ctx = JqlContext {
            organization_id,
            current_user_id: user.id,
            restrict_user_operands: user.is_agent(),
            restrict_redacted_fields: user.is_agent(),
            now: laravel::now().timestamp(),
            ..Default::default()
        };
        let mut lookups = HydrateLookups::default();

        for p in browsable_projects {
            ctx.projects.insert(p.key.clone(), p.id);
            ctx.projects.insert(p.name.clone(), p.id);
            lookups.projects.insert(p.id, p.clone());
        }

        let project_ids: Vec<u64> = browsable_projects.iter().map(|p| p.id).collect();
        let (groups, statuses, priorities, issue_types, resolutions, org_members, teams, labels, custom_fields) = tokio::try_join!(
            Group::query().filter(Group::organization_id.eq(organization_id)).get(),
            Status::query()
                .filter(Status::organization_id.eq(organization_id))
                .get(),
            Priority::query()
                .filter(Priority::organization_id.eq(organization_id))
                .get(),
            IssueType::query()
                .filter(IssueType::organization_id.eq(organization_id))
                .get(),
            Resolution::query()
                .filter(Resolution::organization_id.eq(organization_id))
                .get(),
            OrganizationMember::query()
                .filter(OrganizationMember::organization_id.eq(organization_id))
                .with(OrganizationMember::user)
                .get(),
            Team::query().filter(Team::organization_id.eq(organization_id)).get(),
            Label::query().filter(Label::organization_id.eq(organization_id)).get(),
            CustomField::query()
                .filter(CustomField::organization_id.eq(organization_id))
                .get(),
        )?;

        if !groups.is_empty() {
            let group_ids: Vec<u64> = groups.iter().map(|g| g.id).collect();
            let memberships = GroupMember::query()
                .filter(GroupMember::group_id.is_in(group_ids))
                .get()
                .await?;
            let mut by_gid: HashMap<u64, Vec<u64>> = HashMap::new();
            for gm in memberships {
                by_gid.entry(gm.group_id).or_default().push(gm.user_id);
            }
            for g in groups {
                let uids = by_gid.remove(&g.id).unwrap_or_default();
                ctx.groups.insert(g.name, uids.clone());
                ctx.groups.insert(g.slug, uids);
            }
        }

        if !project_ids.is_empty() {
            let (sprints, components, versions) = tokio::try_join!(
                Sprint::query().filter(Sprint::project_id.is_in(&project_ids)).get(),
                Component::query()
                    .filter(Component::project_id.is_in(&project_ids))
                    .get(),
                Version::query().filter(Version::project_id.is_in(&project_ids)).get(),
            )?;
            let mut by_project_future: HashMap<u64, Vec<&Sprint>> = HashMap::new();
            let mut by_project_closed: HashMap<u64, Vec<&Sprint>> = HashMap::new();
            for sp in &sprints {
                match sp.state {
                    SprintState::Active => {
                        ctx.open_sprint_ids.push(sp.id);
                        ctx.current_sprint_ids.push(sp.id);
                    }
                    SprintState::Future => {
                        ctx.future_sprint_ids.push(sp.id);
                        by_project_future.entry(sp.project_id).or_default().push(sp);
                    }
                    SprintState::Closed => {
                        ctx.closed_sprint_ids.push(sp.id);
                        by_project_closed.entry(sp.project_id).or_default().push(sp);
                    }
                }
            }
            for (_, mut list) in by_project_future {
                list.sort_by_key(|s| (s.start_date, s.position, s.id));
                if let Some(first) = list.first() {
                    ctx.next_sprint_ids.push(first.id);
                }
            }
            for (_, mut list) in by_project_closed {
                list.sort_by(|a, b| {
                    b.closed_at
                        .cmp(&a.closed_at)
                        .then_with(|| b.end_date.cmp(&a.end_date))
                        .then_with(|| b.id.cmp(&a.id))
                });
                if let Some(latest) = list.first() {
                    ctx.previous_sprint_ids.push(latest.id);
                }
            }
            for sp in sprints {
                lookups.sprints.insert(sp.id, sp);
            }
            for c in components {
                ctx.components.insert(c.name, c.id);
            }
            for v in versions {
                ctx.versions.insert(v.name, v.id);
            }
        }

        for s in statuses {
            let keys: &[&str] = match s.category {
                StatusCategory::ToDo => &["to_do", "todo", "to do"],
                StatusCategory::InProgress => &["in_progress", "inprogress", "in progress"],
                StatusCategory::Done => &["done"],
            };
            for k in keys {
                ctx.status_categories.entry((*k).to_owned()).or_default().push(s.id);
            }
            ctx.statuses.insert(s.name.clone(), s.id);
            ctx.statuses.insert(s.slug.clone(), s.id);
            lookups.statuses.insert(s.id, s);
        }

        for p in priorities {
            ctx.priority_ranks.insert(p.id, p.rank);
            ctx.priorities.insert(p.name.clone(), p.id);
            ctx.priorities.insert(p.slug.clone(), p.id);
            lookups.priorities.insert(p.id, p);
        }

        for it in issue_types {
            ctx.issue_types.insert(it.name.clone(), it.id);
            ctx.issue_types.insert(it.slug.clone(), it.id);
            lookups.issue_types.insert(it.id, it);
        }

        for r in resolutions {
            ctx.resolutions.insert(r.name.clone(), r.id);
            ctx.resolutions.insert(r.slug.clone(), r.id);
            lookups.resolutions.insert(r.id, r);
        }

        for om in org_members {
            if !user.is_agent() {
                ctx.users.insert(om.user.name.clone(), om.user.id);
                ctx.users.insert(om.user.email.clone(), om.user.id);
            }
            lookups.users.insert(om.user.id, om.user.to_summary());
        }

        for t in teams {
            ctx.teams.insert(t.name.clone(), t.id);
            ctx.teams.insert(t.handle.clone(), t.id);
            lookups.teams.insert(t.id, t);
        }

        for l in labels {
            ctx.labels.insert(l.name.clone(), l.id);
            lookups.labels.insert(l.id, l);
        }

        for cf in custom_fields {
            let meta = CustomFieldMeta {
                id: cf.id,
                name: cf.name.clone(),
                field_key: cf.field_key.clone(),
                field_type: cf.field_type.into(),
            };
            ctx.custom_fields.insert(format!("cf[{}]", cf.id), meta.clone());
            ctx.custom_fields.insert(format!("cf_{}", cf.id), meta.clone());
            ctx.custom_fields.insert(cf.name, meta);
        }

        Ok((ctx, lookups))
    }

    pub async fn build_autocomplete_schema(user: &User, organization_id: u64) -> laravel::Result<AutocompleteSchema> {
        let mut schema = AutocompleteSchema::default();
        let browsable = PermissionService::browsable_projects(user, organization_id).await?;
        let project_ids: Vec<u64> = browsable.iter().map(|p| p.id).collect();
        schema.projects = browsable.into_iter().map(|p| p.key).collect();

        schema.statuses = Status::query()
            .filter(Status::organization_id.eq(organization_id))
            .order_by(Status::id)
            .pluck(Status::name)
            .await?;
        schema.priorities = Priority::query()
            .filter(Priority::organization_id.eq(organization_id))
            .order_by(Priority::rank)
            .pluck(Priority::name)
            .await?;
        schema.issue_types = IssueType::query()
            .filter(IssueType::organization_id.eq(organization_id))
            .order_by(IssueType::id)
            .pluck(IssueType::name)
            .await?;
        schema.resolutions = Resolution::query()
            .filter(Resolution::organization_id.eq(organization_id))
            .order_by(Resolution::id)
            .pluck(Resolution::name)
            .await?;

        let members = OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(organization_id))
            .with(OrganizationMember::user)
            .get()
            .await?;
        schema.users = members.into_iter().map(|m| m.user.name.clone()).collect();

        schema.teams = Team::query()
            .filter(Team::organization_id.eq(organization_id))
            .order_by(Team::name)
            .pluck(Team::name)
            .await?;
        schema.labels = Label::query()
            .filter(Label::organization_id.eq(organization_id))
            .order_by(Label::name)
            .pluck(Label::name)
            .await?;
        schema.groups = Group::query()
            .filter(Group::organization_id.eq(organization_id))
            .order_by(Group::name)
            .pluck(Group::name)
            .await?;

        if !project_ids.is_empty() {
            schema.components = Component::query()
                .filter(Component::project_id.is_in(&project_ids))
                .order_by(Component::name)
                .pluck(Component::name)
                .await?;
            schema.versions = Version::query()
                .filter(Version::project_id.is_in(&project_ids))
                .order_by(Version::name)
                .pluck(Version::name)
                .await?;
            schema.sprints = Sprint::query()
                .filter(Sprint::project_id.is_in(&project_ids))
                .order_by(Sprint::id.desc())
                .pluck(Sprint::name)
                .await?;
        }

        let cfs = CustomField::query()
            .filter(CustomField::organization_id.eq(organization_id))
            .order_by(CustomField::id)
            .get()
            .await?;
        schema.custom_fields = cfs
            .into_iter()
            .map(|cf| AutocompleteCustomField {
                id: cf.id,
                name: cf.name,
                field_key: cf.field_key,
                field_type: cf.field_type.into(),
                options: parse_string_options(&cf.options),
            })
            .collect();

        Ok(schema)
    }

    pub async fn validate_jql(user: &User, organization_id: u64, jql_str: &str) -> Result<(), JqlExecError> {
        let browsable = PermissionService::browsable_projects(user, organization_id).await?;
        let ctx = Self::build_context(user, organization_id, &browsable).await?;
        let parsed = parse_jql(jql_str)?;
        compile_jql_with_offset(&parsed, &ctx, 1)?;
        Ok(())
    }

    pub async fn search_ids(
        user: &User,
        organization_id: u64,
        scoped_project_ids: Option<&[u64]>,
        jql_str: &str,
        limit: u64,
        offset: u64,
        with_count: bool,
    ) -> Result<(Vec<u64>, u64), JqlExecError> {
        let (ids, total, _) = Self::search_ids_with_lookups(
            user,
            organization_id,
            scoped_project_ids,
            jql_str,
            limit,
            offset,
            with_count,
        )
        .await?;
        Ok((ids, total))
    }

    async fn search_ids_with_lookups(
        user: &User,
        organization_id: u64,
        scoped_project_ids: Option<&[u64]>,
        jql_str: &str,
        limit: u64,
        offset: u64,
        with_count: bool,
    ) -> Result<(Vec<u64>, u64, HydrateLookups), JqlExecError> {
        let all_browsable = PermissionService::browsable_projects(user, organization_id).await?;
        let all_browsable_ids: Vec<u64> = all_browsable.iter().map(|p| p.id).collect();
        let mut browsable = all_browsable.clone();
        if let Some(scoped) = scoped_project_ids {
            let set: HashSet<u64> = scoped.iter().copied().collect();
            browsable.retain(|p| set.contains(&p.id));
        }
        let allowed_ids: Vec<u64> = browsable.iter().map(|p| p.id).collect();

        if allowed_ids.is_empty() {
            return Ok((Vec::new(), 0, HydrateLookups::default()));
        }

        let context_projects = if scoped_project_ids.is_some() {
            &all_browsable
        } else {
            &browsable
        };
        let ((ctx, lookups), (prefix_sql, prefix_binds, next_idx)) = tokio::try_join!(
            Self::build_context_with_lookups(user, organization_id, context_projects),
            async {
                let mut binds = Vec::with_capacity(1 + allowed_ids.len() + all_browsable_ids.len());
                binds.push(DbValue::UnsignedInteger(Some(organization_id)));
                let mut idx = 2_usize;
                let mut proj_placeholders = Vec::with_capacity(allowed_ids.len());
                for &pid in &allowed_ids {
                    proj_placeholders.push(format!("${idx}"));
                    binds.push(DbValue::UnsignedInteger(Some(pid)));
                    idx += 1;
                }
                let scope_clause = if scoped_project_ids.is_some() {
                    let mut all_placeholders = Vec::with_capacity(all_browsable_ids.len());
                    for &pid in &all_browsable_ids {
                        all_placeholders.push(format!("${idx}"));
                        binds.push(DbValue::UnsignedInteger(Some(pid)));
                        idx += 1;
                    }
                    let scoped_csv = proj_placeholders.join(", ");
                    let all_csv = all_placeholders.join(", ");
                    format!(
                        "(i.project_id IN ({all_csv}) AND (i.project_id IN ({scoped_csv}) OR EXISTS (SELECT 1 FROM issue_project_placements ipp WHERE ipp.issue_id = i.id AND ipp.project_id IN ({scoped_csv}))))"
                    )
                } else {
                    format!("(i.project_id IN ({}))", proj_placeholders.join(", "))
                };
                let (sec_sql, sec_binds) =
                    IssueSecurityService::sql_filter_for_user(user.id, organization_id, context_projects, &mut idx)
                        .await?;
                binds.extend(sec_binds);
                let prefix_sql = format!(
                    "(i.organization_id = $1) AND {scope_clause} AND {sec_sql} AND (i.archived_at IS NULL) AND (i.deleted_at IS NULL) AND (i.intake_status IS NULL OR i.intake_status = 'accepted')"
                );
                Ok::<_, laravel::Error>((prefix_sql, binds, idx))
            }
        )?;

        let parsed = parse_jql(jql_str)?;
        let compiled = compile_jql_with_offset(&parsed, &ctx, next_idx)?;

        let full_where = format!("{prefix_sql} AND ({})", compiled.where_sql);
        let order_sql = if compiled.order_by_sql.is_empty() {
            "i.updated_at DESC, i.id DESC".to_owned()
        } else {
            format!("{}, i.id DESC", compiled.order_by_sql)
        };

        let limit_idx = next_idx + compiled.params.len();
        let offset_idx = limit_idx + 1;
        let data_sql = format!(
            "SELECT i.id FROM issues i WHERE {full_where} ORDER BY {order_sql} LIMIT ${limit_idx} OFFSET ${offset_idx}"
        );

        let conn = db::default_connection()?;
        let data_fut = async {
            let mut data_query = conn.query(AssertSqlSafe(data_sql));
            data_query = bind_db_values(data_query, &prefix_binds);
            data_query = bind_jql_params(data_query, &compiled.params);
            data_query = data_query.bind(limit as i64).bind(offset as i64);
            let raw_ids = data_query.select_as::<i64>().await?;
            Ok::<Vec<u64>, laravel::Error>(raw_ids.into_iter().map(|id| id as u64).collect())
        };

        let (page_ids, total) = if with_count {
            let count_compiled = if parsed.order_by.is_empty() {
                compiled.clone()
            } else {
                compile_jql_with_offset(
                    &JqlQuery {
                        filter: parsed.filter,
                        order_by: Vec::new(),
                    },
                    &ctx,
                    next_idx,
                )?
            };
            let count_where = format!("{prefix_sql} AND ({})", count_compiled.where_sql);
            let count_sql = format!("SELECT COUNT(*) FROM issues i WHERE {count_where}");
            let count_fut = async {
                let mut count_query = conn.query(AssertSqlSafe(count_sql));
                count_query = bind_db_values(count_query, &prefix_binds);
                count_query = bind_jql_params(count_query, &count_compiled.params);
                Ok::<u64, laravel::Error>(count_query.scalar::<i64>().await?.unwrap_or(0) as u64)
            };
            tokio::try_join!(data_fut, count_fut)?
        } else {
            let ids = data_fut.await?;
            let len = ids.len() as u64;
            (ids, len)
        };

        Ok((page_ids, total, lookups))
    }

    /// Derive continuation from the authorized ID query, never from hydrated rows:
    /// the lookahead may disappear before the second query. Do not expose its ID.
    pub async fn assignment_batch(
        user: &User,
        organization_id: u64,
        projects: &[u64],
        after: u64,
        limit: u64,
    ) -> Result<(Vec<NavigatorIssueDto>, Option<u64>), JqlExecError> {
        let query = format!("assignee = currentUser() AND resolution IS EMPTY AND id > {after} ORDER BY id ASC");
        let (mut ids, _, lookups) =
            Self::search_ids_with_lookups(user, organization_id, Some(projects), &query, limit + 1, 0, false).await?;
        let more = ids.len() > limit as usize;
        ids.truncate(limit as usize);
        let rows = Self::hydrate_issues_with_lookups(&ids, &lookups, Some((user, organization_id))).await?;
        // Retry the same cursor if a selected row disappeared or changed scope.
        if rows.len() != ids.len()
            || rows.iter().zip(&ids).any(|(row, id)| {
                row.id != *id
                    || row.organization_id != organization_id
                    || !projects.contains(&row.project_id)
                    || row.assignee.as_ref().map(|u| u.id) != Some(user.id)
                    || row.resolution.is_some()
            })
        {
            return Err(laravel::abort(409).into());
        }
        let next = if more { ids.last().copied() } else { None };
        Ok((rows, next))
    }

    pub async fn search_paginated(
        user: &User,
        organization_id: u64,
        jql_str: &str,
        page: u64,
        per_page: u64,
    ) -> Result<Paginator<NavigatorIssueDto>, JqlExecError> {
        Self::search_paginated_scoped(user, organization_id, None, jql_str, page, per_page).await
    }

    pub async fn search_paginated_scoped(
        user: &User,
        organization_id: u64,
        scoped_project_ids: Option<&[u64]>,
        jql_str: &str,
        page: u64,
        per_page: u64,
    ) -> Result<Paginator<NavigatorIssueDto>, JqlExecError> {
        let per_page = per_page.clamp(1, 200);
        let page = page.max(1);
        let offset = (page - 1) * per_page;

        let (ids, total, lookups) = Box::pin(Self::search_ids_with_lookups(
            user,
            organization_id,
            scoped_project_ids,
            jql_str,
            per_page,
            offset,
            true,
        ))
        .await?;
        let agent = user.is_agent().then_some((user, organization_id));
        let mut items = Box::pin(Self::hydrate_issues_with_lookups(&ids, &lookups, agent)).await?;
        // A move between the ID query and hydration must not cross the token boundary.
        if let Some(scoped) = scoped_project_ids {
            items.retain(|row| scoped.contains(&row.project_id) && row.organization_id == organization_id);
        }

        Ok(Paginator::new(items, total, per_page, page))
    }

    pub async fn export_issues(
        user: &User,
        organization_id: u64,
        jql_str: &str,
        limit: u64,
    ) -> Result<Vec<NavigatorIssueDto>, JqlExecError> {
        let (ids, _, lookups) = Box::pin(Self::search_ids_with_lookups(
            user,
            organization_id,
            None,
            jql_str,
            limit,
            0,
            false,
        ))
        .await?;
        let items = Box::pin(Self::hydrate_issues_with_lookups(&ids, &lookups, None)).await?;
        Ok(items)
    }

    pub async fn matching_issue_ids_in_set(
        user: &User,
        organization_id: u64,
        project_id: u64,
        jql_str: &str,
    ) -> Result<HashSet<u64>, JqlExecError> {
        let (ids, _) = Self::search_ids(user, organization_id, Some(&[project_id]), jql_str, 5000, 0, false).await?;
        Ok(ids.into_iter().collect())
    }

    pub async fn issue_matches_jql(user: &User, issue: &Issue, jql_str: &str) -> Result<bool, JqlExecError> {
        let trimmed = jql_str.trim();
        if trimmed.is_empty() {
            return Ok(true);
        }
        let browsable = PermissionService::browsable_projects(user, issue.organization_id).await?;
        let ctx = Self::build_context(user, issue.organization_id, &browsable).await?;
        let parsed = parse_jql(trimmed)?;
        let compiled = compile_jql_with_offset(&parsed, &ctx, 3)?;
        let sql = format!(
            "SELECT 1 FROM issues i WHERE i.id = $1 AND i.organization_id = $2 AND i.archived_at IS NULL AND i.deleted_at IS NULL AND ({}) LIMIT 1",
            compiled.where_sql
        );
        let conn = db::default_connection()?;
        let mut query = conn
            .query(AssertSqlSafe(sql))
            .bind(issue.id as i64)
            .bind(issue.organization_id as i64);
        query = bind_jql_params(query, &compiled.params);
        let hit = query.scalar::<i32>().await?.is_some();
        Ok(hit)
    }

    async fn hydrate_issues_with_lookups(
        ids: &[u64],
        lookups: &HydrateLookups,
        agent: Option<(&User, u64)>,
    ) -> laravel::Result<Vec<NavigatorIssueDto>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }

        #[derive(db::FromRow)]
        struct IssueLabelRow {
            issue_id: i64,
            label_id: i64,
        }

        let (issues, label_rows) = tokio::try_join!(Issue::find_many(ids.to_vec()), async {
            if lookups.labels.is_empty() {
                Ok::<_, laravel::Error>(Vec::new())
            } else {
                db::table("issue_labels")
                    .select(["issue_id", "label_id"])
                    .filter(col("issue_id").is_in(ids.to_vec()))
                    .get::<IssueLabelRow>()
                    .await
            }
        })?;
        // Recheck the actual rows returned by the second read. An issue may have
        // moved, been archived, or acquired a security level since ID selection.
        let issues = if let Some((user, org)) = agent {
            if issues.iter().any(|i| {
                i.organization_id != org
                    || !lookups.projects.contains_key(&i.project_id)
                    || i.archived_at.is_some()
                    || i.deleted_at.is_some()
            }) {
                return Err(laravel::abort(409));
            }
            let visible = IssueSecurityService::filter_visible_issues(user, org, issues).await?;
            if visible.len() != ids.len() {
                return Err(laravel::abort(409));
            }
            visible
        } else {
            issues
        };
        if issues.is_empty() {
            return Ok(Vec::new());
        }

        let level_ids: Vec<u64> = issues
            .iter()
            .filter_map(|i| i.security_level_id)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();

        let mut missing_user_ids: Vec<u64> = Vec::new();
        for i in &issues {
            if !lookups.users.contains_key(&i.reporter_id) && !missing_user_ids.contains(&i.reporter_id) {
                missing_user_ids.push(i.reporter_id);
            }
            if let Some(aid) = i.assignee_id
                && !lookups.users.contains_key(&aid)
                && !missing_user_ids.contains(&aid)
            {
                missing_user_ids.push(aid);
            }
        }

        let (level_names, extra_users) = if level_ids.is_empty() && missing_user_ids.is_empty() {
            (HashMap::new(), HashMap::new())
        } else {
            tokio::try_join!(
                async {
                    if level_ids.is_empty() {
                        Ok::<_, laravel::Error>(HashMap::new())
                    } else {
                        Ok(IssueSecurityLevel::find_many(level_ids)
                            .await?
                            .into_iter()
                            .map(|l| (l.id, l.name))
                            .collect())
                    }
                },
                async {
                    if missing_user_ids.is_empty() {
                        Ok::<_, laravel::Error>(HashMap::new())
                    } else {
                        Ok(User::find_many(missing_user_ids)
                            .await?
                            .into_iter()
                            .map(|u| (u.id, u.to_summary()))
                            .collect())
                    }
                }
            )?
        };

        let mut labels_by_issue: HashMap<u64, Vec<Label>> = HashMap::new();
        for row in label_rows {
            if let Some(lbl) = lookups.labels.get(&(row.label_id as u64)) {
                labels_by_issue
                    .entry(row.issue_id as u64)
                    .or_default()
                    .push(lbl.clone());
            }
        }

        let mut by_id: HashMap<u64, NavigatorIssueDto> = HashMap::with_capacity(issues.len());
        for i in issues {
            let (Some(proj), Some(it), Some(st), Some(pr), Some(rep)) = (
                lookups.projects.get(&i.project_id),
                lookups.issue_types.get(&i.issue_type_id),
                lookups.statuses.get(&i.status_id),
                lookups.priorities.get(&i.priority_id),
                lookups
                    .users
                    .get(&i.reporter_id)
                    .or_else(|| extra_users.get(&i.reporter_id)),
            ) else {
                // Never fetch a new, unchecked copy for an agent.
                if agent.is_some() {
                    return Err(laravel::abort(409));
                }
                // Rare fallback if a lookup wasn't preloaded
                return Self::hydrate_issues_in_order(ids).await;
            };

            let sec_name = i.security_level_id.and_then(|lid| level_names.get(&lid).cloned());
            let dto = NavigatorIssueDto {
                id: i.id,
                organization_id: i.organization_id,
                project_id: i.project_id,
                project_key: proj.key.clone(),
                project_name: proj.name.clone(),
                key: i.key,
                issue_number: i.issue_number,
                summary: i.summary,
                description_text: i.description_text,
                issue_type: it.clone(),
                status: st.clone(),
                priority: pr.clone(),
                resolution: i.resolution_id.and_then(|rid| lookups.resolutions.get(&rid).cloned()),
                assignee: i
                    .assignee_id
                    .and_then(|aid| lookups.users.get(&aid).or_else(|| extra_users.get(&aid)).cloned()),
                reporter: rep.clone(),
                team: i.team_id.and_then(|tid| lookups.teams.get(&tid).cloned()),
                sprint: i.sprint_id.and_then(|sid| lookups.sprints.get(&sid).cloned()),
                labels: labels_by_issue.remove(&i.id).unwrap_or_default(),
                story_points: i.story_points,
                original_estimate_minutes: i.original_estimate_minutes,
                remaining_estimate_minutes: i.remaining_estimate_minutes,
                time_spent_minutes: i.time_spent_minutes,
                start_date: i.start_date,
                due_date: i.due_date,
                resolved_at: i.resolved_at,
                custom_fields: i.custom_fields,
                security_level_id: i.security_level_id,
                security_level_name: sec_name,
                created_at: i.created_at,
                updated_at: i.updated_at,
            };
            by_id.insert(dto.id, dto);
        }

        let mut ordered = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(dto) = by_id.remove(id) {
                ordered.push(dto);
            }
        }
        Ok(ordered)
    }

    pub async fn hydrate_issues_in_order(ids: &[u64]) -> laravel::Result<Vec<NavigatorIssueDto>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }

        let issues = Issue::query()
            .filter(Issue::id.is_in(ids))
            .with((
                Issue::project,
                Issue::issue_type,
                Issue::status,
                Issue::priority,
                Issue::assignee,
                Issue::reporter,
                Issue::labels,
            ))
            .get()
            .await?;

        let res_ids: Vec<u64> = issues
            .iter()
            .filter_map(|i| i.resolution_id)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let team_ids: Vec<u64> = issues
            .iter()
            .filter_map(|i| i.team_id)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let sprint_ids: Vec<u64> = issues
            .iter()
            .filter_map(|i| i.sprint_id)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let level_ids: Vec<u64> = issues
            .iter()
            .filter_map(|i| i.security_level_id)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let (res_map, team_map, sprint_map, level_names) = tokio::try_join!(
            async {
                if res_ids.is_empty() {
                    Ok::<_, laravel::Error>(HashMap::new())
                } else {
                    Ok(Resolution::find_many(res_ids)
                        .await?
                        .into_iter()
                        .map(|r| (r.id, r))
                        .collect())
                }
            },
            async {
                if team_ids.is_empty() {
                    Ok::<_, laravel::Error>(HashMap::new())
                } else {
                    Ok(Team::find_many(team_ids)
                        .await?
                        .into_iter()
                        .map(|t| (t.id, t))
                        .collect())
                }
            },
            async {
                if sprint_ids.is_empty() {
                    Ok::<_, laravel::Error>(HashMap::new())
                } else {
                    Ok(Sprint::find_many(sprint_ids)
                        .await?
                        .into_iter()
                        .map(|s| (s.id, s))
                        .collect())
                }
            },
            async {
                if level_ids.is_empty() {
                    Ok::<_, laravel::Error>(HashMap::new())
                } else {
                    Ok(IssueSecurityLevel::find_many(level_ids)
                        .await?
                        .into_iter()
                        .map(|l| (l.id, l.name))
                        .collect())
                }
            },
        )?;

        let mut by_id: HashMap<u64, NavigatorIssueDto> = issues
            .into_iter()
            .map(|i| {
                let sec_name = i.security_level_id.and_then(|lid| level_names.get(&lid).cloned());
                let dto = NavigatorIssueDto {
                    id: i.id,
                    organization_id: i.organization_id,
                    project_id: i.project_id,
                    project_key: i.project.key.clone(),
                    project_name: i.project.name.clone(),
                    key: i.key,
                    issue_number: i.issue_number,
                    summary: i.summary,
                    description_text: i.description_text,
                    issue_type: (*i.issue_type).clone(),
                    status: (*i.status).clone(),
                    priority: (*i.priority).clone(),
                    resolution: i.resolution_id.and_then(|rid| res_map.get(&rid).cloned()),
                    assignee: i.assignee.as_ref().map(User::to_summary),
                    reporter: i.reporter.to_summary(),
                    team: i.team_id.and_then(|tid| team_map.get(&tid).cloned()),
                    sprint: i.sprint_id.and_then(|sid| sprint_map.get(&sid).cloned()),
                    labels: i.labels.to_vec(),
                    story_points: i.story_points,
                    original_estimate_minutes: i.original_estimate_minutes,
                    remaining_estimate_minutes: i.remaining_estimate_minutes,
                    time_spent_minutes: i.time_spent_minutes,
                    start_date: i.start_date,
                    due_date: i.due_date,
                    resolved_at: i.resolved_at,
                    custom_fields: i.custom_fields,
                    security_level_id: i.security_level_id,
                    security_level_name: sec_name,
                    created_at: i.created_at,
                    updated_at: i.updated_at,
                };
                (dto.id, dto)
            })
            .collect();

        let mut ordered = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(dto) = by_id.remove(id) {
                ordered.push(dto);
            }
        }
        Ok(ordered)
    }

    pub async fn project_browsable_ids(user: &User, organization_id: u64) -> laravel::Result<Vec<u64>> {
        Ok(PermissionService::browsable_projects(user, organization_id)
            .await?
            .into_iter()
            .map(|p| p.id)
            .collect())
    }
}

fn bind_db_values<'a>(mut query: Query<'a>, values: &[DbValue<'static>]) -> Query<'a> {
    for v in values {
        query = query.bind(v.clone());
    }
    query
}

fn bind_jql_params<'a>(mut query: Query<'a>, params: &[JqlParam]) -> Query<'a> {
    for p in params {
        query = match p {
            JqlParam::Bool(b) => query.bind(*b),
            JqlParam::I64(n) => query.bind(*n),
            JqlParam::U64(n) => query.bind(*n),
            JqlParam::F64(f) => query.bind(*f),
            JqlParam::Str(s) => query.bind(s.clone()),
            JqlParam::Timestamp(ts) => query.bind(*ts),
            JqlParam::Date(d) => query.bind(*d),
            JqlParam::Json(v) => query.bind(DbValue::json(v)),
        };
    }
    query
}
