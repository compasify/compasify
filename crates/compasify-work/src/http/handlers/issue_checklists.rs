use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::http::{Created, Response};
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::issues::create::{
    CreateIssueParams, create_checklist_subtask, lock_issue_write_project, lock_visible_subtask_parent,
};
use laravel::time::civil::Date;
use crate::models::{
    Issue, IssueChecklistItem, IssuePolicy, IssueType, OrganizationMember, ProjectPolicy, User, UserSummary,
};
use crate::services::issue_security::IssueSecurityService;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreChecklistItemInput {
    #[validate(required, max_length(500))]
    pub title: String,
    pub assignee_id: Option<u64>,
    pub due_date: Option<Date>,
    pub position: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateChecklistItemInput {
    #[validate(required, max_length(500))]
    pub title: Sometimes<String>,
    pub is_completed: Sometimes<bool>,
    pub assignee_id: Sometimes<Option<u64>>,
    pub due_date: Sometimes<Option<Date>>,
    pub position: Sometimes<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ReorderChecklistInput {
    pub item_ids: Vec<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ConvertChecklistItemInput {
    pub issue_type_id: Option<u64>,
}

pub async fn items_for_issue(viewer: &User, organization_id: u64, issue_id: u64) -> laravel::Result<Vec<Value>> {
    let items = IssueChecklistItem::query()
        .filter(IssueChecklistItem::issue_id.eq(issue_id))
        .order_by(IssueChecklistItem::position.asc())
        .order_by(IssueChecklistItem::id.asc())
        .get()
        .await?;

    serialize_items(viewer, organization_id, items).await
}

async fn serialize_items(
    viewer: &User,
    organization_id: u64,
    items: Vec<IssueChecklistItem>,
) -> laravel::Result<Vec<Value>> {
    let assignee_ids: Vec<u64> = items
        .iter()
        .filter_map(|i| i.assignee_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let user_map: HashMap<u64, UserSummary> = if assignee_ids.is_empty() {
        HashMap::new()
    } else {
        User::find_many(assignee_ids)
            .await?
            .into_iter()
            .map(|u| (u.id, u.to_summary()))
            .collect()
    };

    let converted_ids: Vec<u64> = items
        .iter()
        .filter_map(|i| i.converted_issue_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let converted_map: HashMap<u64, Issue> = if converted_ids.is_empty() {
        HashMap::new()
    } else {
        let raw_converted = Issue::query()
            .filter(Issue::id.is_in(converted_ids) & Issue::deleted_at.is_null())
            .get()
            .await?;
        IssueSecurityService::filter_visible_issues(viewer, organization_id, raw_converted)
            .await?
            .into_iter()
            .map(|iss| (iss.id, iss))
            .collect()
    };

    Ok(items
        .into_iter()
        .map(|item| {
            let assignee = item.assignee_id.and_then(|uid| user_map.get(&uid).cloned());
            let converted_issue = item.converted_issue_id.and_then(|cid| {
                converted_map.get(&cid).map(|iss| {
                    json!({
                        "id": iss.id,
                        "key": iss.key,
                        "summary": iss.summary,
                        "url": format!("/browse/{}", iss.key),
                    })
                })
            });
            json!({
                "id": item.id,
                "issue_id": item.issue_id,
                "title": item.title,
                "is_completed": item.is_completed,
                "position": item.position,
                "assignee_id": item.assignee_id,
                "assignee": assignee,
                "due_date": item.due_date,
                "converted_issue_id": item.converted_issue_id,
                "converted_issue": converted_issue,
                "created_at": item.created_at,
                "updated_at": item.updated_at,
            })
        })
        .collect())
}

async fn progress_counts(issue_id: u64) -> laravel::Result<(u64, u64)> {
    let total = IssueChecklistItem::query()
        .filter(IssueChecklistItem::issue_id.eq(issue_id))
        .count()
        .await?;
    let completed = IssueChecklistItem::query()
        .filter(IssueChecklistItem::issue_id.eq(issue_id) & IssueChecklistItem::is_completed.eq(true))
        .count()
        .await?;
    Ok((completed, total))
}

pub async fn index(Authenticated(user): Authenticated<User>, issue: Issue) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::view, &issue).await?;
    let items = items_for_issue(&user, issue.organization_id, issue.id).await?;
    let completed_count = items.iter().filter(|i| i["is_completed"] == true).count();
    let total_count = items.len();

    Ok(Json(json!({
        "items": items,
        "completed_count": completed_count,
        "total_count": total_count,
    }))
    .into_response())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<StoreChecklistItemInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::update, &issue).await?;
    let (form, request) = input.into_parts();

    if let Some(aid) = form.assignee_id {
        ensure_org_member(issue.organization_id, aid).await?;
    }

    let iid = issue.id as i64;
    let position = match form.position {
        Some(pos) => pos,
        None => db::query!("SELECT COALESCE(MAX(position), -1) + 1 FROM issue_checklist_items WHERE issue_id = {iid}")
            .scalar::<i32>()
            .await?
            .unwrap_or(0),
    };

    let title = form.title.trim().to_owned();
    let item = create!(IssueChecklistItem {
        issue_id: issue.id,
        title: &title,
        is_completed: false,
        position,
        assignee_id: form.assignee_id,
        due_date: form.due_date,
        created_by: Some(user.id),
    })
    .await?;

    let (completed_count, total_count) = progress_counts(issue.id).await?;
    let item_dto = serialize_items(&user, issue.organization_id, vec![item])
        .await?
        .into_iter()
        .next()
        .unwrap_or(Value::Null);

    if wants_json(&request) {
        return Ok(Created(json!({
            "item": item_dto,
            "completed_count": completed_count,
            "total_count": total_count,
        }))
        .into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<UpdateChecklistItemInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let mut checklist_item: IssueChecklistItem = request.model("checklist_item").await?;
    if checklist_item.issue_id != issue.id {
        return Err(laravel::abort(404));
    }
    user.authorize(IssuePolicy::update, &issue).await?;

    if let Sometimes::Present(Some(aid)) = form.assignee_id {
        ensure_org_member(issue.organization_id, aid).await?;
    }

    if let Sometimes::Present(title) = form.title {
        let trimmed = title.trim();
        update!(checklist_item { title: trimmed }).await?;
    }
    if let Sometimes::Present(is_completed) = form.is_completed {
        update!(checklist_item { is_completed }).await?;
    }
    if let Sometimes::Present(assignee_id) = form.assignee_id {
        update!(checklist_item { assignee_id }).await?;
    }
    if let Sometimes::Present(due_date) = form.due_date {
        update!(checklist_item { due_date }).await?;
    }
    if let Sometimes::Present(position) = form.position {
        update!(checklist_item { position }).await?;
    }

    let (completed_count, total_count) = progress_counts(issue.id).await?;
    let item_dto = serialize_items(&user, issue.organization_id, vec![checklist_item])
        .await?
        .into_iter()
        .next()
        .unwrap_or(Value::Null);

    if wants_json(&request) {
        return Ok(Json(json!({
            "item": item_dto,
            "completed_count": completed_count,
            "total_count": total_count,
        }))
        .into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn reorder(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<ReorderChecklistInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::update, &issue).await?;
    let (form, request) = input.into_parts();

    let existing = IssueChecklistItem::query()
        .filter(IssueChecklistItem::issue_id.eq(issue.id))
        .order_by(IssueChecklistItem::position.asc())
        .order_by(IssueChecklistItem::id.asc())
        .get()
        .await?;
    let existing_ids: HashSet<u64> = existing.iter().map(|i| i.id).collect();

    let mut ordered_ids = Vec::with_capacity(existing.len());
    let mut seen = HashSet::new();
    for id in form.item_ids {
        if !existing_ids.contains(&id) {
            invalid!(item_ids => "One or more checklist items do not belong to this issue.");
        }
        if seen.insert(id) {
            ordered_ids.push(id);
        }
    }
    for item in &existing {
        if seen.insert(item.id) {
            ordered_ids.push(item.id);
        }
    }

    let iid = issue.id as i64;
    let now = laravel::now();
    db::transaction(async |_| {
        for (idx, item_id) in ordered_ids.iter().enumerate() {
            let pos = idx as i32;
            let cid = *item_id as i64;
            db::query!(
                "UPDATE issue_checklist_items
                 SET position = {pos}, updated_at = {now}
                 WHERE id = {cid} AND issue_id = {iid}"
            )
            .update()
            .await?;
        }
        Ok(())
    })
    .await?;

    let items = items_for_issue(&user, issue.organization_id, issue.id).await?;
    let completed_count = items.iter().filter(|i| i["is_completed"] == true).count();
    let total_count = items.len();

    if wants_json(&request) {
        return Ok(Json(json!({
            "items": items,
            "completed_count": completed_count,
            "total_count": total_count,
        }))
        .into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    request: Request,
) -> laravel::Result<Response> {
    let checklist_item: IssueChecklistItem = request.model("checklist_item").await?;
    if checklist_item.issue_id != issue.id {
        return Err(laravel::abort(404));
    }
    user.authorize(IssuePolicy::update, &issue).await?;
    checklist_item.delete().await?;

    let (completed_count, total_count) = progress_counts(issue.id).await?;

    if wants_json(&request) {
        return Ok(Json(json!({
            "deleted": true,
            "completed_count": completed_count,
            "total_count": total_count,
        }))
        .into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn convert_to_subtask(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    request: Request,
) -> laravel::Result<Response> {
    laravel::abort_unless(user.can(IssuePolicy::view, &issue).await?, 404)?;
    let checklist_item: IssueChecklistItem = request.model("checklist_item").await?;
    let requested_type_id = if request.content().is_some_and(|b| !b.is_empty()) {
        request
            .parse::<ConvertChecklistItemInput>()
            .ok()
            .and_then(|input| input.issue_type_id)
    } else {
        None
    };

    let (checklist_item, subtask) = Box::pin(db::transaction(async |_| {
        let project = lock_issue_write_project(issue.project_id).await?;
        let parent = lock_visible_subtask_parent(&project, &user, issue.id).await?;
        laravel::abort_unless(parent.organization_id == issue.organization_id, 404)?;
        user.authorize(IssuePolicy::update, &parent).await?;
        user.authorize(ProjectPolicy::create_issues, &project).await?;

        let item_id = checklist_item.id as i64;
        let parent_id = parent.id as i64;
        let mut checklist_item = db::query!(
            "SELECT * FROM issue_checklist_items WHERE id = {item_id} AND issue_id = {parent_id} FOR UPDATE"
        )
        .select_one_as::<IssueChecklistItem>()
        .await?
        .or_abort(404)?;
        if checklist_item.converted_issue_id.is_some() {
            invalid!(checklist_item => "This checklist item has already been converted to a sub-task.");
        }
        let parent_type = IssueType::find_or_fail(parent.issue_type_id).await?;
        if parent_type.is_subtask || parent_type.hierarchy_level == 0 {
            invalid!(checklist_item => "Cannot create a sub-task under another sub-task.");
        }
        let subtask_type = IssueType::query()
            .filter(IssueType::organization_id.eq(project.organization_id))
            .order_by(IssueType::id.asc())
            .get()
            .await?
            .into_iter()
            .find(|issue_type| {
                requested_type_id.is_none_or(|id| issue_type.id == id)
                    && (issue_type.is_subtask || issue_type.hierarchy_level == 0)
                    && project.allows_issue_type(issue_type.id)
            });
        let Some(subtask_type) = subtask_type else {
            invalid!(issue_type_id => "No sub-task issue type is available in this project.");
        };

        let params = CreateIssueParams {
            project,
            reporter: user.clone(),
            issue_type_id: subtask_type.id,
            status_id: None,
            priority_id: None,
            summary: checklist_item.title.clone(),
            description_json: None,
            assignee_id: checklist_item.assignee_id,
            team_id: None,
            parent_id: Some(parent.id),
            epic_id: None,
            story_points: None,
            original_estimate_minutes: None,
            start_date: None,
            due_date: None,
            labels: Vec::new(),
            component_ids: Vec::new(),
            fix_version_ids: Vec::new(),
            affects_version_ids: Vec::new(),
            automation_depth: 0,
        };
        let subtask = create_checklist_subtask(params, checklist_item.assignee_id.is_some()).await?;

        update!(checklist_item {
            converted_issue_id: Some(subtask.id),
        })
        .await?;
        Ok((checklist_item, subtask))
    }))
    .await?;

    let item_dto = serialize_items(&user, issue.organization_id, vec![checklist_item])
        .await?
        .into_iter()
        .next()
        .unwrap_or(Value::Null);

    if wants_json(&request) {
        return Ok(Created(json!({
            "item": item_dto,
            "subtask": {
                "id": subtask.id,
                "key": subtask.key,
                "summary": subtask.summary,
                "url": format!("/browse/{}", subtask.key),
            },
        }))
        .into_response());
    }

    inertia::flash(
        "toast",
        format!("Converted checklist item to sub-task {}.", subtask.key),
    )?;
    Ok(Redirect::back().into_response())
}

async fn ensure_org_member(organization_id: u64, user_id: u64) -> laravel::Result<()> {
    let is_member = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(organization_id) & OrganizationMember::user_id.eq(user_id))
        .exists()
        .await?;
    if !is_member {
        invalid!(assignee_id => "Checklist assignee must belong to this organization.");
    }
    Ok(())
}

fn wants_json(request: &Request) -> bool {
    request.wants_json() && request.header("x-inertia").is_none()
}
