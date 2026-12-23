//! Page approvals on the shared approval module: what a reviewer is shown, what counts as a change
//! to it, and what the page says about its approval.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use async_trait::async_trait;
use compasify_approvals::engine::Target;
use compasify_approvals::{
    ApprovalAdapter, ApprovalRequest, Change, FlowScope, Notice, Revision, SubjectInfo, SubjectRef, Verdict, engine,
};
use laravel::auth::Access;
use laravel::db;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::events::PageApproved;
use crate::models::{
    Page, PageApprovalStatus, PageContentType, PagePolicy, PageSpace, PageVersion, PageVersionReason, ProjectPage, User,
};
use crate::services::docs_approval_content::{database_id_of, keeps_content_elsewhere, reviewed_document};
use crate::services::page_search::DocsVisibility;
use crate::services::{docs, docs_collab, docs_notifications, docs_publishing, tiptap};
use crate::support::provenance::{self, ActorType};

/// The `entity_type` of page approval requests.
pub const ENTITY_TYPE: &str = "page";

pub fn register() {
    compasify_approvals::register(&[ENTITY_TYPE], Arc::new(DocsApprovalAdapter));
}

pub fn subject(page_id: u64) -> SubjectRef {
    SubjectRef::new(ENTITY_TYPE, page_id)
}

/// Pages follow the approval flow of their space.
pub fn flow_scope(space_id: u64) -> FlowScope {
    FlowScope {
        scope_type: "page_space",
        scope_id: space_id,
    }
}

/// Fingerprint of what a reviewer is asked to approve: the title and the reviewed document,
/// without what reviewing itself changes (comment anchors, undecided suggestions, ticked tasks).
pub fn content_hash(title: &str, doc: &Value) -> String {
    let content = reviewed_node(&tiptap::approved_document(doc)).unwrap_or_default();
    hex::encode(Sha256::digest(json!([title, content]).to_string().as_bytes()))
}

/// A node in one canonical form, or `None` for a blank block, which a suggested paragraph or list
/// item leaves behind.
fn reviewed_node(node: &Value) -> Option<Value> {
    let object = node.as_object()?;
    let node_type = object.get("type").and_then(Value::as_str).unwrap_or_default();
    let mut out = BTreeMap::new();

    for (key, value) in object {
        let value = match key.as_str() {
            "content" => {
                let children = value
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(reviewed_node)
                    .collect();
                Value::Array(docs_collab::merge_adjacent_text_nodes(children))
            }
            "marks" => {
                let mut marks: Vec<Value> = value
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|mark| mark["type"] != "commentHighlight")
                    .map(canonical)
                    .collect();
                marks.sort_by_cached_key(Value::to_string);
                Value::Array(marks)
            }
            "attrs" => {
                let mut attrs = canonical(value);
                if let Some(attrs) = attrs.as_object_mut() {
                    if node_type == "taskItem" {
                        attrs.remove("checked");
                    }
                    if node_type == "mention" && attrs.remove("cell").is_some() {
                        attrs.remove("label");
                    }
                }
                attrs
            }
            _ => canonical(value),
        };
        let empty = value.as_array().is_some_and(Vec::is_empty) || value.as_object().is_some_and(|map| map.is_empty());
        if !empty && !value.is_null() {
            out.insert(key.clone(), value);
        }
    }

    let blank = !out.contains_key("content")
        && matches!(
            node_type,
            "paragraph"
                | "heading"
                | "blockquote"
                | "bulletList"
                | "orderedList"
                | "taskList"
                | "listItem"
                | "taskItem"
        );
    (!blank).then(|| out.into_iter().collect())
}

/// The same value with object keys in order and `null` entries dropped.
fn canonical(value: &Value) -> Value {
    match value {
        Value::Object(map) => map
            .iter()
            .filter(|(_, value)| !value.is_null())
            .map(|(key, value)| (key.clone(), canonical(value)))
            .collect::<BTreeMap<_, _>>()
            .into_iter()
            .collect(),
        Value::Array(items) => items.iter().map(canonical).collect(),
        other => other.clone(),
    }
}

/// The page version a request was submitted with. Approvals given before submissions were kept
/// have none.
pub fn submitted_version_id(request: &ApprovalRequest) -> Option<u64> {
    request.subject_revision.as_deref()?.parse().ok()
}

pub(crate) async fn space_id_of(page: &Page) -> laravel::Result<Option<u64>> {
    match page.space_id {
        Some(id) => Ok(Some(id)),
        None => Ok(page.resolve_space().await?.map(|space| space.id)),
    }
}

/// Whether the request was sent in the space the page is in now. Each space decides who approves,
/// so an answer given in one says nothing about publishing in another.
pub(crate) async fn given_where_page_is(request: &ApprovalRequest, page: &Page) -> laravel::Result<bool> {
    let given_in = request.subject_meta["space_id"].as_u64();
    Ok(given_in.is_some() && given_in == space_id_of(page).await?)
}

/// Fingerprint of the submitted version, when one was kept.
pub async fn submitted_hash(request: &ApprovalRequest) -> laravel::Result<Option<String>> {
    if let Some(hash) = &request.subject_hash {
        return Ok(Some(hash.clone()));
    }
    let Some(version_id) = submitted_version_id(request) else {
        return Ok(None);
    };
    Ok(PageVersion::find(version_id)
        .await?
        .map(|version| content_hash(&version.title, &version.content_json)))
}

/// Fingerprint of what the page shows now.
pub async fn current_hash(page: &Page) -> laravel::Result<String> {
    Ok(content_hash(&page.title, &reviewed_document(page).await?))
}

/// The open request on a page.
pub async fn open_request(page_id: u64) -> laravel::Result<Option<ApprovalRequest>> {
    ApprovalRequest::query()
        .filter(
            ApprovalRequest::entity_type.eq(ENTITY_TYPE)
                & ApprovalRequest::entity_id.eq(page_id)
                & ApprovalRequest::status.eq("pending"),
        )
        .order_by(ApprovalRequest::id.desc())
        .first()
        .await
}

/// The latest request on a page that ended with an answer, leaving out withdrawn and replaced ones.
pub async fn latest_settled(page_id: u64) -> laravel::Result<Option<ApprovalRequest>> {
    ApprovalRequest::query()
        .filter(
            ApprovalRequest::entity_type.eq(ENTITY_TYPE)
                & ApprovalRequest::entity_id.eq(page_id)
                & ApprovalRequest::status.is_in(["approved", "changes_requested", "rejected"]),
        )
        .order_by(ApprovalRequest::id.desc())
        .first()
        .await
}

/// Follows a change of a page's title or content. A page in review stays in review; an approval no
/// longer covers the content, and the space decides whether the page keeps it or returns to draft.
pub async fn page_changed(page: &mut Page, actor_id: u64) -> laravel::Result<()> {
    let Some(current) = Page::find(page.id).await? else {
        return Ok(());
    };
    let current = match current.approval_status {
        PageApprovalStatus::Approved => {
            db::transaction(async |_| {
                lock_page(current.id).await?;
                refresh_page_status(current.id, true, Some(actor_id)).await
            })
            .await?;
            Page::find(current.id).await?.unwrap_or(current)
        }
        PageApprovalStatus::InReview => {
            // Without a snapshot nothing else would remember that the content moved on: neither for
            // the open request, nor for the approval before it that withdrawing brings back.
            let page_id = current.id as i64;
            db::query!(
                "UPDATE approval_requests
                 SET subject_meta = subject_meta || jsonb_build_object('edited_after_approval', true)
                 WHERE entity_type = {ENTITY_TYPE} AND entity_id = {page_id}
                   AND status IN ('approved', 'pending') AND subject_revision IS NULL"
            )
            .update()
            .await?;
            current
        }
        PageApprovalStatus::Draft | PageApprovalStatus::ChangesRequested => current,
    };

    page.approval_status = current.approval_status;
    page.edited_after_approval = current.edited_after_approval;
    Ok(())
}

/// The one place that decides what a page says about its approval. `content_changed` says the text
/// was just edited, which is all there is to go on for an approval without a snapshot. The caller
/// holds the page's row lock.
async fn refresh_page_status(page_id: u64, content_changed: bool, actor_id: Option<u64>) -> laravel::Result<()> {
    let Some(page) = Page::find(page_id).await? else {
        return Ok(());
    };
    let latest = latest_settled(page_id).await?;

    let (status, edited) = if open_request(page_id).await?.is_some() {
        (PageApprovalStatus::InReview, false)
    } else {
        match latest {
            // Marked approved without any request on record; only an edit can change that.
            None if content_changed && page.approval_status == PageApprovalStatus::Approved => {
                if resets_on_edit(&page).await? {
                    (PageApprovalStatus::Draft, false)
                } else {
                    (PageApprovalStatus::Approved, true)
                }
            }
            None => (PageApprovalStatus::Draft, false),
            Some(request) if request.status != "approved" => (PageApprovalStatus::ChangesRequested, false),
            Some(request) if request.invalidated_at.is_some() => (PageApprovalStatus::Draft, false),
            Some(request) => {
                let changed = match submitted_hash(&request).await? {
                    Some(hash) => hash != current_hash(&page).await?,
                    None => content_changed || edited_without_snapshot(&request, &page),
                };
                if changed && resets_on_edit(&page).await? {
                    // Refreshes again through `apply`, which now finds the approval invalidated.
                    engine::invalidate(&subject(page_id), actor_id).await?;
                    return Ok(());
                }
                if request.subject_meta["edited_after_approval"] != json!(changed) {
                    merge_meta(request.id, json!({ "edited_after_approval": changed })).await?;
                }
                (PageApprovalStatus::Approved, changed)
            }
        }
    };

    let (pid, status) = (page_id as i64, status.as_str());
    let now: Timestamp = laravel::now().into();
    db::query!(
        "UPDATE pages
         SET approval_status = {status}, edited_after_approval = {edited}, updated_at = {now}
         WHERE id = {pid} AND (approval_status <> {status} OR edited_after_approval <> {edited})"
    )
    .update()
    .await?;
    Ok(())
}

/// Ticking a task raises the page's content version but changes nothing a reviewer approved. An
/// approval whose text was not kept is compared by that version, so it follows the tick.
pub async fn follow_task_tick(page_id: u64, from_version: i32, to_version: i32) -> laravel::Result<()> {
    let pid = page_id as i64;
    db::query!(
        "UPDATE approval_requests
         SET subject_meta = subject_meta || jsonb_build_object('content_version_at_decision', {to_version}::int)
         WHERE entity_type = {ENTITY_TYPE} AND entity_id = {pid}
           AND status = 'approved' AND subject_revision IS NULL
           AND COALESCE(subject_meta->>'content_version_at_decision', subject_meta->>'content_version')::int
               = {from_version}"
    )
    .update()
    .await?;
    Ok(())
}

fn edited_without_snapshot(request: &ApprovalRequest, page: &Page) -> bool {
    let meta = &request.subject_meta;
    let approved_version = meta["content_version_at_decision"]
        .as_i64()
        .or_else(|| meta["content_version"].as_i64());
    meta["edited_after_approval"].as_bool().unwrap_or(false)
        || approved_version.is_some_and(|version| version != i64::from(page.content_version))
}

async fn resets_on_edit(page: &Page) -> laravel::Result<bool> {
    Ok(page
        .resolve_space()
        .await?
        .as_ref()
        .map(PageSpace::approval_edit_behavior)
        == Some("reset_status"))
}

pub(crate) async fn merge_meta(request_id: u64, patch: Value) -> laravel::Result<()> {
    let id = request_id as i64;
    db::query!("UPDATE approval_requests SET subject_meta = subject_meta || {patch} WHERE id = {id}")
        .update()
        .await?;
    Ok(())
}

pub(crate) async fn lock_page(page_id: u64) -> laravel::Result<()> {
    let id = page_id as i64;
    db::query!("SELECT id FROM pages WHERE id = {id} FOR UPDATE")
        .scalar::<i64>()
        .await?;
    Ok(())
}

/// Withdraws the open requests of pages that move to another space, where other people may decide.
/// The caller has authorized the move and holds the pages' row locks.
pub(crate) async fn withdraw_open_requests(page_ids: &[i64], actor_id: Option<u64>) -> laravel::Result<()> {
    let ids: Vec<u64> = page_ids.iter().map(|id| *id as u64).collect();
    let open = ApprovalRequest::query()
        .filter(
            ApprovalRequest::entity_type.eq(ENTITY_TYPE)
                & ApprovalRequest::entity_id.is_in(ids)
                & ApprovalRequest::status.eq("pending"),
        )
        .pluck(ApprovalRequest::entity_id)
        .await?;
    for page_id in open {
        engine::withdraw(&subject(page_id), actor_id).await?;
    }
    Ok(())
}

/// Follows a change of a database or its rows, on every page under approval that shows it.
pub async fn database_changed(organization_id: u64, database_id: u64, actor_id: u64) -> laravel::Result<()> {
    let pages = Page::query()
        .filter(
            Page::organization_id.eq(organization_id)
                & Page::content_type.eq(PageContentType::Database)
                & Page::approval_status.is_in([PageApprovalStatus::Approved, PageApprovalStatus::InReview])
                & Page::deleted_at.is_null(),
        )
        .get()
        .await?;
    for mut page in pages {
        if database_id_of(&page) == Some(database_id) {
            page_changed(&mut page, actor_id).await?;
        }
    }
    Ok(())
}

/// The project automation rules see for a page.
pub async fn event_project_id(page: &Page) -> Option<u64> {
    if let Ok(Some(link)) = ProjectPage::first_where(ProjectPage::page_id.eq(page.id)).await {
        return Some(link.project_id);
    }
    PageSpace::find(page.space_id?)
        .await
        .ok()
        .flatten()
        .and_then(|space| space.project_id)
}

async fn announce_approved(page: &Page, request_id: u64, actor_id: u64) {
    // An edit during review can leave the page back in draft although the request was approved.
    if page.approval_status != PageApprovalStatus::Approved {
        return;
    }
    let prov = provenance::current();
    let depth = laravel::context::get::<u8>("automation.depth")
        .unwrap_or(if prov.actor_type == ActorType::Automation { 1 } else { 0 });
    if let Err(error) = (PageApproved {
        page_id: page.id,
        approval_id: request_id,
        organization_id: page.organization_id,
        space_id: page.space_id.unwrap_or(0),
        project_id: event_project_id(page).await,
        title: page.title.clone(),
        slug: page.slug.clone(),
        actor_id,
        actor_type: prov.actor_type,
        correlation_id: Some(prov.correlation_id),
        origin_rule_id: prov.origin_rule_id,
        automation_depth: depth,
    })
    .dispatch()
    .await
    {
        tracing::warn!(page_id = page.id, %error, "Failed to dispatch PageApproved event");
    }
}

pub struct DocsApprovalAdapter;

#[async_trait]
impl ApprovalAdapter for DocsApprovalAdapter {
    fn exclusive(&self) -> bool {
        true
    }

    fn allows_revision(&self) -> bool {
        true
    }

    async fn lock(&self, subject: &SubjectRef) -> laravel::Result<()> {
        lock_page(subject.entity_id).await
    }

    async fn describe(&self, subject: &SubjectRef) -> laravel::Result<Option<SubjectInfo>> {
        let Some(page) = Page::find(subject.entity_id).await?.filter(|page| !page.is_deleted()) else {
            return Ok(None);
        };
        Ok(Some(SubjectInfo {
            organization_id: page.organization_id,
            // A page's requests must not follow a project into its governance list or deletion.
            project_id: None,
            url: page.url_for(page.project_id().await?),
            title: page.title,
        }))
    }

    async fn capture(&self, subject: &SubjectRef, actor: &User) -> laravel::Result<Revision> {
        let page = Page::find_or_fail(subject.entity_id).await?;
        crate::host::current()
            .guard_page_snapshot_fence(&page)
            .await
            .map_err(|error| {
                if error.status().as_u16() == 409 {
                    laravel::abort_with(
                        409,
                        "A data snapshot of this organization is in progress. Try again shortly.",
                    )
                } else {
                    error
                }
            })?;
        let document = reviewed_document(&page).await?;
        let mut sent = page.clone();
        if keeps_content_elsewhere(page.content_type) {
            sent.content_html = tiptap::to_clean_html("", &document, true, &HashMap::new());
            sent.content_stripped = Some(tiptap::extract_text(&document));
            sent.content_json = document.clone();
        }
        let version = docs::snapshot(&sent, actor.id, PageVersionReason::Approval).await?;
        Ok(Revision {
            revision: Some(version.id.to_string()),
            hash: Some(content_hash(&page.title, &document)),
            meta: json!({
                "content_version": page.content_version,
                "version_number": version.version_number,
                "space_id": space_id_of(&page).await?,
            }),
        })
    }

    async fn can_view(&self, user: &User, subject: &SubjectRef) -> laravel::Result<bool> {
        let Some(page) = Page::find(subject.entity_id).await? else {
            return Ok(false);
        };
        let guest = PagePolicy::membership(user, page.organization_id)
            .await?
            .is_some_and(|member| member.role.is_guest());
        Ok(!guest && PagePolicy::view(user, &page).await? == Access::allow())
    }

    /// Judges the pages of each space together, so that a long inbox costs a few queries per space.
    async fn viewable_requests(&self, user: &User, requests: &[&ApprovalRequest]) -> laravel::Result<HashSet<u64>> {
        let ids: HashSet<u64> = requests.iter().map(|request| request.entity_id).collect();
        let mut spaces: HashMap<u64, u64> = HashMap::new();
        let mut viewable_pages = HashSet::new();
        for page in Page::find_many(ids.into_iter().collect::<Vec<_>>()).await? {
            match page.space_id {
                _ if page.is_deleted() => {}
                Some(space_id) => {
                    spaces.insert(space_id, page.organization_id);
                }
                None => {
                    if self.can_view(user, &subject(page.id)).await? {
                        viewable_pages.insert(page.id);
                    }
                }
            }
        }
        for space in PageSpace::find_many(spaces.into_keys().collect::<Vec<_>>()).await? {
            let visibility = DocsVisibility::for_user_org_or_space(user, space.organization_id, Some(&space)).await?;
            if !visibility.is_guest {
                viewable_pages.extend(visibility.visible_page_ids);
            }
        }
        Ok(requests
            .iter()
            .filter(|request| viewable_pages.contains(&request.entity_id))
            .map(|request| request.id)
            .collect())
    }

    async fn can_submit(&self, user: &User, subject: &SubjectRef) -> laravel::Result<bool> {
        let Some(page) = Page::find(subject.entity_id).await? else {
            return Ok(false);
        };
        Ok(self.can_view(user, subject).await? && PagePolicy::update(user, &page).await? == Access::allow())
    }

    async fn is_admin(&self, user: &User, subject: &SubjectRef) -> laravel::Result<bool> {
        match Page::find(subject.entity_id).await? {
            Some(page) => PagePolicy::is_space_admin(user, &page).await,
            None => Ok(false),
        }
    }

    async fn admin_ids(&self, subject: &SubjectRef) -> laravel::Result<Vec<u64>> {
        match Page::find(subject.entity_id).await? {
            Some(page) => PagePolicy::space_admin_ids(&page).await,
            None => Ok(Vec::new()),
        }
    }

    async fn flow_scope(&self, subject: &SubjectRef) -> laravel::Result<Option<FlowScope>> {
        let Some(page) = Page::find(subject.entity_id).await? else {
            return Ok(None);
        };
        Ok(page.resolve_space().await?.map(|space| flow_scope(space.id)))
    }

    /// Where only approved pages are published, nobody approves their own.
    async fn reviewer_refusal(&self, user: &User, target: Target<'_>) -> laravel::Result<Option<&'static str>> {
        let (page_id, sender_id) = match target {
            Target::Item(subject, sender) => (subject.entity_id, Some(sender.id)),
            Target::Request(request) => (request.entity_id, request.requester_id),
        };
        if sender_id != Some(user.id) {
            return Ok(None);
        }
        let Some(page) = Page::find(page_id).await? else {
            return Ok(None);
        };
        Ok(docs_publishing::requires_approval(&page)
            .await?
            .then_some("In this space, the person who sends a page for approval cannot review it."))
    }

    async fn apply(&self, request: &ApprovalRequest, change: &Change) -> laravel::Result<()> {
        if let Change::Finished(outcome) = change
            && let Some(page) = Page::find(request.entity_id).await?
        {
            merge_meta(
                request.id,
                json!({ "content_version_at_decision": page.content_version }),
            )
            .await?;
            if *outcome == Verdict::Approved {
                docs_publishing::publish_approved(request, &page).await?;
            }
        }
        refresh_page_status(request.entity_id, false, None).await
    }

    async fn notify(&self, request: &ApprovalRequest, notice: &Notice) -> laravel::Result<()> {
        use docs_notifications::ApprovalOutcome;

        let Some(page) = Page::find(request.entity_id).await? else {
            return Ok(());
        };
        let actor_id = match notice {
            Notice::Requested { actor_id, .. }
            | Notice::Decided { actor_id, .. }
            | Notice::Finished { actor_id, .. }
            | Notice::HandedOver { actor_id, .. } => *actor_id,
            Notice::DueSoon { reviewer_ids } => {
                return docs_notifications::dispatch_page_approval_due_soon(&page, reviewer_ids).await;
            }
        };
        let Some(actor) = User::find(actor_id).await? else {
            return Ok(());
        };
        let followers: Vec<u64> = request.requester_id.into_iter().chain([page.owned_by_id]).collect();

        match notice {
            // Sent above: a reminder comes from nobody.
            Notice::DueSoon { .. } => Ok(()),
            Notice::HandedOver {
                reviewer_id,
                comment,
                is_current,
                ..
            } => {
                docs_notifications::dispatch_page_approval_handed_over(
                    &page,
                    &actor,
                    *reviewer_id,
                    request.requester_id,
                    comment.as_deref(),
                    *is_current,
                )
                .await
            }
            Notice::Requested { reviewer_ids, .. } => {
                docs_notifications::dispatch_page_approval_requested(
                    &page,
                    &actor,
                    reviewer_ids,
                    request.description.as_deref(),
                )
                .await
            }
            Notice::Decided {
                verdict,
                comment,
                overridden,
                outcome,
                ..
            } => {
                if *outcome == Some(Verdict::Approved) {
                    announce_approved(&page, request.id, actor_id).await;
                }
                let kind = match (*verdict, *overridden) {
                    (Verdict::Approved, false) => ApprovalOutcome::Approved,
                    (Verdict::Approved, true) => ApprovalOutcome::ApprovedByAdmin,
                    (_, false) => ApprovalOutcome::ChangesRequested,
                    (_, true) => ApprovalOutcome::ChangesRequestedByAdmin,
                };
                docs_notifications::dispatch_page_approval_decided(&page, &actor, &followers, kind, comment.as_deref())
                    .await
            }
            Notice::Finished { outcome, .. } => {
                if *outcome != Verdict::Approved {
                    return Ok(());
                }
                announce_approved(&page, request.id, actor_id).await;
                docs_notifications::dispatch_page_approval_decided(
                    &page,
                    &actor,
                    &followers,
                    ApprovalOutcome::CompletedByReviewerRemoval,
                    None,
                )
                .await
            }
        }
    }
}
