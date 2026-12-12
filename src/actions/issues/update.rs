use std::collections::{HashMap, HashSet};

use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::{Sometimes, invalid};
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::issues::create::{resolve_hierarchy, resolve_mentioned_targets};
use crate::events::{BoardCardMoved, IssueCommented, IssueUpdated};
use crate::models::{
    ActivityAction, Component, Issue, IssueActivity, IssueSecurityLevel, IssueStatusHistory, IssueType, IssueWatcher,
    Label, OrganizationMember, Priority, Project, ProjectPolicy, Resolution, Sprint, SprintEvent, SprintEventType,
    SprintState, Team, User, Version,
};
use crate::services::custom_fields::CustomFieldService;
use crate::services::tiptap;
use crate::services::workflow_engine::{TransitionError, TransitionInput, TransitionTxOutcome, WorkflowEngine};

#[derive(db::FromRow)]
struct LockedIssueIdRow {
    #[allow(dead_code)]
    id: i64,
}

#[derive(Debug, Default)]
pub struct UpdateIssueParams {
    pub summary: Sometimes<String>,
    pub issue_type_id: Sometimes<u64>,
    pub status_id: Sometimes<u64>,
    pub priority_id: Sometimes<u64>,
    pub resolution_id: Sometimes<Option<u64>>,
    pub assignee_id: Sometimes<Option<u64>>,
    pub team_id: Sometimes<Option<u64>>,
    pub parent_id: Sometimes<Option<u64>>,
    pub epic_id: Sometimes<Option<u64>>,
    pub sprint_id: Sometimes<Option<u64>>,
    pub story_points: Sometimes<Option<f64>>,
    pub original_estimate_minutes: Sometimes<Option<i32>>,
    pub remaining_estimate_minutes: Sometimes<Option<i32>>,
    pub start_date: Sometimes<Option<Date>>,
    pub due_date: Sometimes<Option<Date>>,
    pub labels: Sometimes<Vec<String>>,
    pub component_ids: Sometimes<Vec<u64>>,
    pub fix_version_ids: Sometimes<Vec<u64>>,
    pub affects_version_ids: Sometimes<Vec<u64>>,
    pub security_level_id: Sometimes<Option<u64>>,
    pub custom_fields: Sometimes<serde_json::Map<String, Value>>,
}

#[derive(Debug, Serialize)]
pub struct DescriptionConflictPayload {
    pub conflict: bool,
    pub current_description_version: i32,
    pub current_description_json: Option<Value>,
    pub updated_by: Option<String>,
    pub updated_at: Timestamp,
}

#[derive(db::FromRow)]
struct UpdatedVersionRow {
    description_version: i32,
}

pub async fn update_issue(
    issue: Issue,
    actor: &User,
    params: UpdateIssueParams,
    automation_depth: u8,
) -> laravel::Result<Issue> {
    Box::pin(update_issue_inner(issue, actor, params, automation_depth)).await
}

async fn update_issue_inner(
    issue: Issue,
    actor: &User,
    params: UpdateIssueParams,
    automation_depth: u8,
) -> laravel::Result<Issue> {
    let org_id = issue.organization_id;
    let project = Project::find_or_fail(issue.project_id).await?;

    // --- Pre-validate all inputs BEFORE mutating any rows ---
    let prepared_custom_fields = if let Sometimes::Present(ref raw_cfs) = params.custom_fields
        && !raw_cfs.is_empty()
    {
        CustomFieldService::prepare_update_values(&issue, &project, raw_cfs).await?
    } else {
        HashMap::new()
    };

    if let Sometimes::Present(new_sprint_id) = params.sprint_id
        && new_sprint_id != issue.sprint_id
    {
        actor.authorize(ProjectPolicy::manage_sprints, &project).await?;
        if let Some(sid) = new_sprint_id {
            let Some(sp) = Sprint::first_where(Sprint::id.eq(sid) & Sprint::project_id.eq(issue.project_id)).await?
            else {
                invalid!(sprint_id => "Invalid sprint for this project.");
            };
            if sp.state == SprintState::Closed {
                invalid!(sprint_id => "Cannot move issues into a closed sprint.");
            }
        }
    }

    if let Sometimes::Present(ref comp_ids) = params.component_ids {
        let unique: Vec<u64> = comp_ids.iter().copied().collect::<HashSet<_>>().into_iter().collect();
        if !unique.is_empty() {
            let cnt = Component::query()
                .filter(Component::project_id.eq(issue.project_id) & Component::id.is_in(&unique))
                .count()
                .await?;
            if cnt != unique.len() as u64 {
                invalid!(component_ids => "One or more components do not belong to this project.");
            }
        }
    }

    if let Sometimes::Present(ref fv_ids) = params.fix_version_ids {
        let unique: Vec<u64> = fv_ids.iter().copied().collect::<HashSet<_>>().into_iter().collect();
        if !unique.is_empty() {
            let cnt = Version::query()
                .filter(Version::project_id.eq(issue.project_id) & Version::id.is_in(&unique))
                .count()
                .await?;
            if cnt != unique.len() as u64 {
                invalid!(fix_version_ids => "One or more fix versions do not belong to this project.");
            }
        }
    }

    if let Sometimes::Present(ref av_ids) = params.affects_version_ids {
        let unique: Vec<u64> = av_ids.iter().copied().collect::<HashSet<_>>().into_iter().collect();
        if !unique.is_empty() {
            let cnt = Version::query()
                .filter(Version::project_id.eq(issue.project_id) & Version::id.is_in(&unique))
                .count()
                .await?;
            if cnt != unique.len() as u64 {
                invalid!(affects_version_ids => "One or more affects versions do not belong to this project.");
            }
        }
    }

    let validated_type = if let Sometimes::Present(new_type_id) = params.issue_type_id
        && new_type_id != issue.issue_type_id
    {
        let new_type = IssueType::first_where(IssueType::id.eq(new_type_id) & IssueType::organization_id.eq(org_id))
            .await?
            .or_abort(422)?;
        if !project.allows_issue_type(new_type.id) {
            invalid!(issue_type_id => "This issue type is not available in this project.");
        }
        Some(new_type)
    } else {
        None
    };

    let validated_priority = if let Sometimes::Present(new_priority_id) = params.priority_id
        && new_priority_id != issue.priority_id
    {
        let new_prio = Priority::first_where(Priority::id.eq(new_priority_id) & Priority::organization_id.eq(org_id))
            .await?
            .or_abort(422)?;
        Some(new_prio)
    } else {
        None
    };

    if let Sometimes::Present(Some(rid)) = params.resolution_id
        && Some(rid) != issue.resolution_id
    {
        Resolution::first_where(Resolution::id.eq(rid) & Resolution::organization_id.eq(org_id))
            .await?
            .or_abort(422)?;
    }

    if let Sometimes::Present(Some(aid)) = params.assignee_id
        && Some(aid) != issue.assignee_id
    {
        let member = OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(org_id) & OrganizationMember::user_id.eq(aid))
            .exists()
            .await?;
        if !member {
            invalid!(assignee_id => "Assignee must be a member of this organization.");
        }
    }

    if let Sometimes::Present(Some(tid)) = params.team_id
        && Some(tid) != issue.team_id
    {
        let exists = Team::query()
            .filter(Team::id.eq(tid) & Team::organization_id.eq(org_id))
            .exists()
            .await?;
        if !exists {
            invalid!(team_id => "Invalid team for this organization.");
        }
    }

    let resolved_hierarchy_val = if params.parent_id.present().is_some() || params.epic_id.present().is_some() {
        let issue_type = match validated_type {
            Some(ref t) => t.clone(),
            None => IssueType::find(issue.issue_type_id).await?.or_abort(500)?,
        };
        let next_parent = match params.parent_id {
            Sometimes::Present(v) => v,
            Sometimes::Missing => issue.parent_id,
        };
        let next_epic = match params.epic_id {
            Sometimes::Present(v) => v,
            Sometimes::Missing => issue.epic_id,
        };
        if next_parent == Some(issue.id) || next_epic == Some(issue.id) {
            invalid!(parent_id => "An issue cannot be its own parent or epic.");
        }
        Some(resolve_hierarchy(org_id, issue.project_id, &issue_type, next_parent, next_epic).await?)
    } else {
        None
    };

    if let Sometimes::Present(next_sec_id) = params.security_level_id
        && next_sec_id != issue.security_level_id
        && let Some(lid) = next_sec_id
    {
        let Some(scheme_id) = project.issue_security_scheme_id else {
            invalid!(security_level_id => "Project has no issue security scheme configured.");
        };
        let valid = IssueSecurityLevel::query()
            .filter(IssueSecurityLevel::id.eq(lid) & IssueSecurityLevel::issue_security_scheme_id.eq(scheme_id))
            .exists()
            .await?;
        if !valid {
            invalid!(security_level_id => "Security level does not belong to this project's security scheme.");
        }
    }

    let issue_id = issue.id;
    let iid_i64 = issue_id as i64;
    let actor_id = actor.id;

    let (
        updated_issue,
        updated_fields,
        assignee_changed,
        board_moved,
        transition_comment_id,
        transition_comment_excerpt,
        old_epic_id,
        old_parent_id,
    ) = db::transaction(async |_| {
        db::query!("SELECT id FROM issues WHERE id = {iid_i64} FOR UPDATE")
            .select_as::<LockedIssueIdRow>()
            .await?;
        let mut issue = Issue::find_or_fail(issue_id).await?;
        let old_epic_id = issue.epic_id;
        let old_parent_id = issue.parent_id;

        let mut updated_fields: Vec<String> = Vec::new();
        let mut assignee_changed = false;
        let mut board_moved = false;
        let mut transition_comment_id: Option<u64> = None;
        let mut transition_comment_excerpt: Option<String> = None;

        // Route status changes strictly through WorkflowEngine
        if let Sometimes::Present(new_status_id) = params.status_id
            && new_status_id != issue.status_id
        {
            let mut fields_map = HashMap::new();
            if let Sometimes::Present(ref raw_cfs) = params.custom_fields {
                for (k, v) in raw_cfs {
                    fields_map.insert(k.clone(), v.clone());
                }
            }
            let t_input = TransitionInput {
                transition_id: None,
                to_status_id: Some(new_status_id),
                resolution_id: params.resolution_id.present().copied().flatten(),
                assignee_id: params.assignee_id.present().copied().flatten(),
                priority_id: params.priority_id.present().copied(),
                team_id: params.team_id.present().copied().flatten(),
                epic_id: params.epic_id.present().copied().flatten(),
                story_points: params.story_points.present().copied().flatten(),
                original_estimate_minutes: params.original_estimate_minutes.present().copied().flatten(),
                remaining_estimate_minutes: params.remaining_estimate_minutes.present().copied().flatten(),
                start_date: params.start_date.present().copied().flatten(),
                due_date: params.due_date.present().copied().flatten(),
                comment: None,
                fields: fields_map,
            };

            let outcome: TransitionTxOutcome =
                match WorkflowEngine::execute_transition_in_tx(issue, actor, t_input).await {
                    Ok(out) => out,
                    Err(TransitionError::NotFound) => return Err(laravel::abort(404)),
                    Err(TransitionError::Forbidden(_)) => return Err(laravel::abort(403)),
                    Err(TransitionError::Validation { message, .. }) => {
                        invalid!(status_id => message);
                    }
                    Err(TransitionError::Internal(err)) => return Err(err),
                };
            issue = outcome.issue;
            assignee_changed |= outcome.assignee_changed;
            transition_comment_id = outcome.created_comment_id;
            transition_comment_excerpt = outcome.comment_excerpt;
            for f in outcome.updated_fields {
                if !updated_fields.contains(&f) {
                    updated_fields.push(f);
                }
            }
            board_moved = true;
        }

        if let Sometimes::Present(ref summary) = params.summary {
            let trimmed = summary.trim().to_owned();
            if trimmed != issue.summary {
                let old = issue.summary.clone();
                update!(issue { summary: &trimmed }).await?;
                record_activity(
                    issue.id,
                    actor_id,
                    "summary",
                    Some(json!(old)),
                    Some(json!(trimmed)),
                    Some(old),
                    Some(trimmed),
                )
                .await?;
                updated_fields.push("summary".into());
            }
        }

        if let Some(new_type) = validated_type
            && new_type.id != issue.issue_type_id
        {
            let old_type = IssueType::find(issue.issue_type_id).await?;
            let old_id = issue.issue_type_id;
            update!(issue {
                issue_type_id: new_type.id,
            })
            .await?;
            record_activity(
                issue.id,
                actor_id,
                "issue_type_id",
                Some(json!(old_id)),
                Some(json!(new_type.id)),
                old_type.map(|t| t.name),
                Some(new_type.name),
            )
            .await?;
            updated_fields.push("issue_type_id".into());
        }

        if let Some(new_prio) = validated_priority
            && new_prio.id != issue.priority_id
        {
            let old_prio = Priority::find(issue.priority_id).await?;
            let old_id = issue.priority_id;
            update!(issue {
                priority_id: new_prio.id,
            })
            .await?;
            record_activity(
                issue.id,
                actor_id,
                "priority_id",
                Some(json!(old_id)),
                Some(json!(new_prio.id)),
                old_prio.map(|p| p.name),
                Some(new_prio.name),
            )
            .await?;
            updated_fields.push("priority_id".into());
        }

        if let Sometimes::Present(new_res_id) = params.resolution_id
            && new_res_id != issue.resolution_id
        {
            let old_res = match issue.resolution_id {
                Some(id) => Resolution::find(id).await?.map(|r| r.name),
                None => None,
            };
            let new_res = match new_res_id {
                Some(id) => Resolution::find(id).await?.map(|r| r.name),
                None => None,
            };
            let old_id = issue.resolution_id;
            update!(issue {
                resolution_id: new_res_id,
            })
            .await?;
            record_activity(
                issue.id,
                actor_id,
                "resolution_id",
                old_id.map(|id| json!(id)),
                new_res_id.map(|id| json!(id)),
                old_res,
                new_res,
            )
            .await?;
            if !updated_fields.contains(&"resolution_id".to_owned()) {
                updated_fields.push("resolution_id".into());
            }
        }

        if let Sometimes::Present(new_assignee_id) = params.assignee_id
            && new_assignee_id != issue.assignee_id
        {
            let old_id = issue.assignee_id;
            let old_name = match old_id {
                Some(id) => User::find(id).await?.map(|u| u.name),
                None => None,
            };
            let new_name = match new_assignee_id {
                Some(id) => User::find(id).await?.map(|u| u.name),
                None => None,
            };
            update!(issue {
                assignee_id: new_assignee_id,
            })
            .await?;
            if let Some(aid) = new_assignee_id {
                IssueWatcher::watch(issue.id, aid).await?;
            }
            record_activity(
                issue.id,
                actor_id,
                "assignee_id",
                old_id.map(|id| json!(id)),
                new_assignee_id.map(|id| json!(id)),
                old_name,
                new_name,
            )
            .await?;
            assignee_changed = true;
            if !updated_fields.contains(&"assignee_id".to_owned()) {
                updated_fields.push("assignee_id".into());
            }
        }

        if let Sometimes::Present(new_team_id) = params.team_id
            && new_team_id != issue.team_id
        {
            let old_id = issue.team_id;
            let old_name = match old_id {
                Some(id) => Team::find(id).await?.map(|t| t.name),
                None => None,
            };
            let new_name = match new_team_id {
                Some(id) => Team::find(id).await?.map(|t| t.name),
                None => None,
            };
            update!(issue { team_id: new_team_id }).await?;
            record_activity(
                issue.id,
                actor_id,
                "team_id",
                old_id.map(|id| json!(id)),
                new_team_id.map(|id| json!(id)),
                old_name,
                new_name,
            )
            .await?;
            updated_fields.push("team_id".into());
        }

        if let Some((resolved_parent, resolved_epic)) = resolved_hierarchy_val
            && (resolved_parent != issue.parent_id || resolved_epic != issue.epic_id)
        {
            let old_epic = issue.epic_id;
            update!(issue {
                parent_id: resolved_parent,
                epic_id: resolved_epic,
            })
            .await?;
            if resolved_epic != old_epic {
                record_activity(
                    issue.id,
                    actor_id,
                    "epic_id",
                    old_epic.map(|id| json!(id)),
                    resolved_epic.map(|id| json!(id)),
                    old_epic.map(|id| format!("#{id}")),
                    resolved_epic.map(|id| format!("#{id}")),
                )
                .await?;
            }
            updated_fields.push("hierarchy".into());
        }

        if let Sometimes::Present(new_sprint_id) = params.sprint_id
            && new_sprint_id != issue.sprint_id
        {
            let old_sprint_id = issue.sprint_id;
            let old_name = match old_sprint_id {
                Some(id) => Sprint::find(id).await?.map(|s| s.name),
                None => None,
            };
            let new_name = match new_sprint_id {
                Some(id) => Sprint::find(id).await?.map(|s| s.name),
                None => None,
            };
            update!(issue {
                sprint_id: new_sprint_id,
            })
            .await?;
            let now = laravel::now();
            if let Some(old_sid) = old_sprint_id {
                create!(SprintEvent {
                    sprint_id: old_sid,
                    issue_id: issue.id,
                    event_type: SprintEventType::Removed,
                    story_points: issue.story_points,
                    occurred_at: &now,
                })
                .await?;
            }
            if let Some(new_sid) = new_sprint_id {
                create!(SprintEvent {
                    sprint_id: new_sid,
                    issue_id: issue.id,
                    event_type: SprintEventType::Added,
                    story_points: issue.story_points,
                    occurred_at: &now,
                })
                .await?;
            }
            record_activity(
                issue.id,
                actor_id,
                "sprint_id",
                old_sprint_id.map(|id| json!(id)),
                new_sprint_id.map(|id| json!(id)),
                old_name,
                new_name,
            )
            .await?;
            updated_fields.push("sprint_id".into());
            board_moved = true;
        }

        if let Sometimes::Present(sp) = params.story_points
            && sp != issue.story_points
        {
            let old = issue.story_points;
            update!(issue { story_points: sp }).await?;
            if let Some(sid) = issue.sprint_id {
                create!(SprintEvent {
                    sprint_id: sid,
                    issue_id: issue.id,
                    event_type: SprintEventType::PointsChanged,
                    story_points: sp,
                    occurred_at: laravel::now(),
                })
                .await?;
            }
            record_activity(
                issue.id,
                actor_id,
                "story_points",
                old.map(|v| json!(v)),
                sp.map(|v| json!(v)),
                old.map(|v| v.to_string()),
                sp.map(|v| v.to_string()),
            )
            .await?;
            if !updated_fields.contains(&"story_points".to_owned()) {
                updated_fields.push("story_points".into());
            }
        }

        if let Sometimes::Present(orig) = params.original_estimate_minutes
            && orig != issue.original_estimate_minutes
        {
            let old = issue.original_estimate_minutes;
            let rem = if issue.remaining_estimate_minutes.is_none() {
                orig
            } else {
                issue.remaining_estimate_minutes
            };
            update!(issue {
                original_estimate_minutes: orig,
                remaining_estimate_minutes: rem,
            })
            .await?;
            record_activity(
                issue.id,
                actor_id,
                "original_estimate_minutes",
                old.map(|v| json!(v)),
                orig.map(|v| json!(v)),
                old.map(|v| format!("{v}m")),
                orig.map(|v| format!("{v}m")),
            )
            .await?;
            updated_fields.push("original_estimate_minutes".into());
        }

        if let Sometimes::Present(rem) = params.remaining_estimate_minutes
            && rem != issue.remaining_estimate_minutes
        {
            let old = issue.remaining_estimate_minutes;
            update!(issue {
                remaining_estimate_minutes: rem,
            })
            .await?;
            record_activity(
                issue.id,
                actor_id,
                "remaining_estimate_minutes",
                old.map(|v| json!(v)),
                rem.map(|v| json!(v)),
                old.map(|v| format!("{v}m")),
                rem.map(|v| format!("{v}m")),
            )
            .await?;
            updated_fields.push("remaining_estimate_minutes".into());
        }

        if let Sometimes::Present(start_date) = params.start_date
            && start_date != issue.start_date
        {
            let old = issue.start_date;
            update!(issue { start_date }).await?;
            record_activity(
                issue.id,
                actor_id,
                "start_date",
                old.map(|d| json!(d.to_string())),
                start_date.map(|d| json!(d.to_string())),
                old.map(|d| d.to_string()),
                start_date.map(|d| d.to_string()),
            )
            .await?;
            updated_fields.push("start_date".into());
        }

        if let Sometimes::Present(due_date) = params.due_date
            && due_date != issue.due_date
        {
            let old = issue.due_date;
            update!(issue { due_date }).await?;
            record_activity(
                issue.id,
                actor_id,
                "due_date",
                old.map(|d| json!(d.to_string())),
                due_date.map(|d| json!(d.to_string())),
                old.map(|d| d.to_string()),
                due_date.map(|d| d.to_string()),
            )
            .await?;
            updated_fields.push("due_date".into());
        }

        if let Sometimes::Present(label_names) = params.labels {
            let mut label_ids = Vec::new();
            for raw in label_names {
                let name = raw.trim().to_owned();
                if name.is_empty() {
                    continue;
                }
                let label = match Label::first_where(Label::organization_id.eq(org_id) & Label::name.eq(&name)).await? {
                    Some(existing) => existing,
                    None => {
                        create!(Label {
                            organization_id: org_id,
                            name: &name,
                            color: Some("#0C66E4"),
                        })
                        .await?
                    }
                };
                label_ids.push(label.id);
            }
            issue.labels().sync(&label_ids).await?;
            updated_fields.push("labels".into());
        }

        if let Sometimes::Present(comp_ids) = params.component_ids {
            issue.components().sync(&comp_ids).await?;
            updated_fields.push("components".into());
        }
        if let Sometimes::Present(fv_ids) = params.fix_version_ids {
            issue.fix_versions().sync(&fv_ids).await?;
            updated_fields.push("fix_versions".into());
        }
        if let Sometimes::Present(av_ids) = params.affects_version_ids {
            issue.affects_versions().sync(&av_ids).await?;
            updated_fields.push("affects_versions".into());
        }

        if let Sometimes::Present(next_sec_id) = params.security_level_id
            && next_sec_id != issue.security_level_id
        {
            let old_id = issue.security_level_id;
            update!(issue {
                security_level_id: next_sec_id,
            })
            .await?;
            record_activity(
                issue.id,
                actor_id,
                "security_level_id",
                old_id.map(|id| json!(id)),
                next_sec_id.map(|id| json!(id)),
                None,
                None,
            )
            .await?;
            updated_fields.push("security_level_id".into());
        }

        if !prepared_custom_fields.is_empty() && !updated_fields.contains(&"custom_fields".to_owned()) {
            let next_cf =
                CustomFieldService::sync_values_in_tx(issue.id, &issue.custom_fields, &prepared_custom_fields).await?;
            issue.custom_fields = next_cf;
            record_activity(
                issue.id,
                actor_id,
                "custom_fields",
                None,
                None,
                None,
                Some("Updated custom fields".to_owned()),
            )
            .await?;
            updated_fields.push("custom_fields".into());
        }

        Ok((
            issue,
            updated_fields,
            assignee_changed,
            board_moved,
            transition_comment_id,
            transition_comment_excerpt,
            old_epic_id,
            old_parent_id,
        ))
    })
    .await?;

    if !updated_fields.is_empty() {
        let _ = broadcast::event(IssueUpdated {
            issue_id: updated_issue.id,
            organization_id: updated_issue.organization_id,
            project_id: updated_issue.project_id,
            issue_key: updated_issue.key.clone(),
            actor_id,
            updated_fields,
            description_version: updated_issue.description_version,
            assignee_changed,
            mentioned_user_ids: Vec::new(),
            mentioned_team_ids: Vec::new(),
            automation_depth,
        })
        .to_others()
        .await;
    }

    if board_moved {
        let _ = broadcast::event(BoardCardMoved {
            project_id: updated_issue.project_id,
            issue_id: updated_issue.id,
            issue_key: updated_issue.key.clone(),
            status_id: updated_issue.status_id,
            sprint_id: updated_issue.sprint_id,
            rank: updated_issue.rank.clone(),
            actor_id,
        })
        .to_others()
        .await;
    }

    if let Some(cid) = transition_comment_id {
        let excerpt = transition_comment_excerpt.unwrap_or_else(|| "Transition comment".to_owned());
        let _ = broadcast::event(IssueCommented {
            issue_id: updated_issue.id,
            comment_id: cid,
            organization_id: updated_issue.organization_id,
            project_id: updated_issue.project_id,
            issue_key: updated_issue.key.clone(),
            actor_id,
            excerpt,
            mentioned_user_ids: Vec::new(),
            mentioned_team_ids: Vec::new(),
            automation_depth,
        })
        .to_others()
        .await;
    }

    crate::actions::goals::rollup::recalculate_for_issue(&updated_issue).await?;

    let mut old_target_ids = Vec::new();
    if let Some(eid) = old_epic_id
        && Some(eid) != updated_issue.epic_id
    {
        old_target_ids.push(eid);
    }
    if let Some(pid) = old_parent_id
        && Some(pid) != updated_issue.parent_id
        && !old_target_ids.contains(&pid)
    {
        old_target_ids.push(pid);
    }
    if !old_target_ids.is_empty() {
        crate::actions::goals::rollup::recalculate_for_issue_ids_and_projects(&old_target_ids, &[]).await?;
    }

    Ok(updated_issue)
}

pub async fn update_description_optimistic(
    issue: Issue,
    actor: &User,
    description_json: Option<Value>,
    expected_version: i32,
) -> laravel::Result<Result<Issue, DescriptionConflictPayload>> {
    let description_text = description_json
        .as_ref()
        .map(tiptap::extract_text)
        .filter(|s| !s.is_empty());

    let mentions = description_json
        .as_ref()
        .map(tiptap::extract_mentions)
        .unwrap_or_default();

    let (mentioned_user_ids, mentioned_team_ids) = resolve_mentioned_targets(issue.organization_id, &mentions).await?;

    let iid = issue.id as i64;
    let issue_id = issue.id;
    let actor_id = actor.id;
    let now = laravel::now();

    let tx_outcome = db::transaction(async |_| {
        let updated_row = db::query!(
            "UPDATE issues
             SET description_json = {description_json},
                 description_text = {description_text},
                 description_version = description_version + 1,
                 updated_at = {now}
             WHERE id = {iid} AND description_version = {expected_version}
             RETURNING description_version"
        )
        .update_returning_as::<UpdatedVersionRow>()
        .await?;

        let Some(row) = updated_row else {
            return Ok(None);
        };

        for &uid in &mentioned_user_ids {
            IssueWatcher::watch(issue_id, uid).await?;
        }

        record_activity(
            issue_id,
            actor_id,
            "description",
            None,
            None,
            None,
            Some("Updated description".to_owned()),
        )
        .await?;

        Ok(Some(row.description_version))
    })
    .await?;

    let Some(next_version) = tx_outcome else {
        let latest = Issue::find_or_fail(issue_id).await?;
        let last_activity = IssueActivity::query()
            .filter(IssueActivity::issue_id.eq(issue_id) & IssueActivity::field_name.eq("description"))
            .order_by(IssueActivity::id.desc())
            .with(IssueActivity::actor)
            .first()
            .await?;
        let updated_by = last_activity.and_then(|a| a.actor.as_ref().map(|u| u.name.clone()));

        return Ok(Err(DescriptionConflictPayload {
            conflict: true,
            current_description_version: latest.description_version,
            current_description_json: latest.description_json,
            updated_by,
            updated_at: latest.updated_at,
        }));
    };

    let refreshed = Issue::find_or_fail(issue_id).await?;

    let _ = broadcast::event(IssueUpdated {
        issue_id: refreshed.id,
        organization_id: refreshed.organization_id,
        project_id: refreshed.project_id,
        issue_key: refreshed.key.clone(),
        actor_id,
        updated_fields: vec!["description".into()],
        description_version: next_version,
        assignee_changed: false,
        mentioned_user_ids,
        mentioned_team_ids,
        automation_depth: 0,
    })
    .to_others()
    .await;

    Ok(Ok(refreshed))
}

pub async fn record_activity(
    issue_id: u64,
    actor_id: u64,
    field_name: &str,
    old_value: Option<Value>,
    new_value: Option<Value>,
    old_display: Option<String>,
    new_display: Option<String>,
) -> laravel::Result<IssueActivity> {
    create!(IssueActivity {
        issue_id,
        actor_id: Some(actor_id),
        action: ActivityAction::Updated,
        field_name: Some(field_name),
        old_value,
        new_value,
        old_display,
        new_display,
        created_at: laravel::now(),
    })
    .await
}

pub async fn record_status_history_transition(
    issue_id: u64,
    from_status_id: Option<u64>,
    to_status_id: u64,
) -> laravel::Result<()> {
    let now: Timestamp = laravel::now().into();
    let iid = issue_id as i64;
    db::query!(
        "UPDATE issue_status_histories
         SET exited_at = {now},
             duration_seconds = GREATEST(0, EXTRACT(EPOCH FROM ({now} - entered_at))::bigint)
         WHERE issue_id = {iid} AND exited_at IS NULL"
    )
    .update()
    .await?;

    create!(IssueStatusHistory {
        issue_id,
        from_status_id,
        to_status_id,
        entered_at: now,
    })
    .await?;
    Ok(())
}
