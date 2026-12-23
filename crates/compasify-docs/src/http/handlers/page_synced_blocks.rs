use std::collections::{HashMap, HashSet};

use laravel::auth::Access;
use laravel::broadcast;
use laravel::db;
use laravel::http::{Created, Response};
use laravel::model::create;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::{ValidRequest, invalid};
use serde_json::{Map, Value, json};

use crate::events::page_events::PageSyncedBlockUpdated;
use crate::models::{OrganizationMember, Page, PagePolicy, PageSyncedBlock, User, space_requires_change_requests};
use crate::services::tiptap;

const MAX_SYNC_REF_BROADCASTS: usize = 200;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreSyncedBlockInput {
    #[validate(max_length(64))]
    pub sync_group_id: Option<String>,
    pub content_json: Value,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateSyncedBlockInput {
    pub content_json: Value,
}

#[derive(db::FromRow)]
struct LockedSyncedBlockRow {
    content_version: i32,
}

#[derive(db::FromRow)]
struct RefPageRow {
    page_id: i64,
}

pub fn is_valid_sync_group_id(raw: &str) -> bool {
    let trimmed = raw.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 64
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn sanitize_synced_block_content(raw: &Value) -> Value {
    let raw_blocks = match raw {
        Value::Array(arr) => arr.clone(),
        Value::Object(obj) if obj.get("type").and_then(Value::as_str) == Some("doc") => obj
            .get("content")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        Value::Object(_) => vec![raw.clone()],
        _ => Vec::new(),
    };
    let wrapped = json!({ "type": "doc", "content": raw_blocks });
    let sanitized = tiptap::sanitize_doc_for_page(&wrapped);
    let mut cleaned = strip_nested_synced_blocks(
        sanitized
            .get("content")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]),
    );
    if cleaned.is_empty() {
        cleaned.push(json!({ "type": "paragraph" }));
    }
    Value::Array(cleaned)
}

pub fn strip_nested_synced_blocks(blocks: &[Value]) -> Vec<Value> {
    let mut out = Vec::with_capacity(blocks.len());
    for block in blocks {
        if block.get("type").and_then(Value::as_str) == Some("syncedBlock") {
            continue;
        }
        let mut cloned = block.clone();
        if let Some(children) = cloned.get("content").and_then(Value::as_array).cloned() {
            cloned["content"] = Value::Array(strip_nested_synced_blocks(&children));
        }
        out.push(cloned);
    }
    out
}

pub fn extract_sync_group_ids(doc: &Value) -> Vec<String> {
    fn walk(node: &Value, seen: &mut HashSet<String>, out: &mut Vec<String>) {
        if node.get("type").and_then(Value::as_str) == Some("syncedBlock")
            && let Some(id) = node
                .get("attrs")
                .and_then(|a| a.get("sync_group_id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|id| is_valid_sync_group_id(id))
            && seen.insert(id.to_owned())
        {
            out.push(id.to_owned());
        }
        if let Some(children) = node.get("content").and_then(Value::as_array) {
            for child in children {
                walk(child, seen, out);
            }
        }
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    walk(doc, &mut seen, &mut out);
    out
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<StoreSyncedBlockInput>,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::update, &page).await?;
    let (form, _req) = input.into_parts();

    if let Some(space) = page.resolve_space().await?
        && space_requires_change_requests(&space)
    {
        return Ok((
            StatusCode::CONFLICT,
            Json(json!({
                "change_request_required": true,
                "message": "Direct edits are disabled; use a Change Request.",
            })),
        )
            .into_response());
    }

    let sync_group_id = match form.sync_group_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(id) => {
            if !is_valid_sync_group_id(id) {
                invalid!(sync_group_id => "Sync group ID must be 1..=64 alphanumeric, '-', or '_' characters.");
            }
            if PageSyncedBlock::first_where(PageSyncedBlock::sync_group_id.eq(id))
                .await?
                .is_some()
            {
                invalid!(sync_group_id => "A synced block with this ID already exists.");
            }
            id.to_owned()
        }
        None => format!("sb_{}", laravel::str::random(24)),
    };

    let clean_content = sanitize_synced_block_content(&form.content_json);
    let org_id = page.organization_id;
    let source_page_id = page.id;
    let actor_id = user.id;

    let block = db::transaction(async |_| {
        let block = create!(PageSyncedBlock {
            organization_id: org_id,
            sync_group_id: &sync_group_id,
            source_page_id,
            content_json: clean_content.clone(),
            content_version: 1,
            created_by_id: actor_id,
            updated_by_id: Some(actor_id),
        })
        .await?;

        upsert_ref(org_id, source_page_id, &sync_group_id).await?;
        Ok(block)
    })
    .await?;

    Ok(Created(json!({
        "synced_block": {
            "id": block.id,
            "sync_group_id": block.sync_group_id,
            "source_page_id": block.source_page_id,
            "content_version": block.content_version,
            "content_json": block.content_json,
            "restricted": false,
            "can_edit": true,
        }
    }))
    .into_response())
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    Params(sync_group_id): Params<String>,
) -> laravel::Result<Json<Value>> {
    let clean_id = sync_group_id.trim().to_owned();
    if !is_valid_sync_group_id(&clean_id) {
        return Err(laravel::abort(404));
    }

    let block = PageSyncedBlock::first_where(PageSyncedBlock::sync_group_id.eq(&clean_id))
        .await?
        .or_abort(404)?;

    let is_org_member = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(block.organization_id) & OrganizationMember::user_id.eq(user.id))
        .exists()
        .await?;
    if !is_org_member {
        return Err(laravel::abort(404));
    }

    let Some(source_page) = Page::find(block.source_page_id).await? else {
        return Ok(Json(restricted_show_payload(&clean_id)));
    };
    if source_page.is_deleted()
        || source_page.organization_id != block.organization_id
        || PagePolicy::view(&user, &source_page).await? != Access::allow()
    {
        return Ok(Json(restricted_show_payload(&clean_id)));
    }

    let requires_cr = source_page
        .resolve_space()
        .await?
        .is_some_and(|s| space_requires_change_requests(&s));
    let can_edit = !requires_cr && PagePolicy::update(&user, &source_page).await? == Access::allow();

    Ok(Json(json!({
        "sync_group_id": block.sync_group_id,
        "restricted": false,
        "can_edit": can_edit,
        "source_page_id": block.source_page_id,
        "content_version": block.content_version,
        "content_json": block.content_json,
    })))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(sync_group_id): Params<String>,
    input: ValidRequest<UpdateSyncedBlockInput>,
) -> laravel::Result<Response> {
    let clean_id = sync_group_id.trim().to_owned();
    if !is_valid_sync_group_id(&clean_id) {
        return Err(laravel::abort(404));
    }

    let block = PageSyncedBlock::first_where(PageSyncedBlock::sync_group_id.eq(&clean_id))
        .await?
        .or_abort(404)?;

    let is_org_member = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(block.organization_id) & OrganizationMember::user_id.eq(user.id))
        .exists()
        .await?;
    if !is_org_member {
        return Err(laravel::abort(404));
    }

    let source_page = Page::find(block.source_page_id).await?.or_abort(404)?;
    if source_page.is_deleted() || source_page.organization_id != block.organization_id {
        return Err(laravel::abort(404));
    }

    if PagePolicy::update(&user, &source_page).await? != Access::allow() {
        return Err(laravel::abort_with(
            403,
            "You do not have permission to edit this synced block.",
        ));
    }

    if let Some(space) = source_page.resolve_space().await?
        && space_requires_change_requests(&space)
    {
        return Ok((
            StatusCode::CONFLICT,
            Json(json!({
                "change_request_required": true,
                "message": "Direct edits are disabled; use a Change Request.",
            })),
        )
            .into_response());
    }

    let (form, _req) = input.into_parts();
    let clean_content = sanitize_synced_block_content(&form.content_json);
    let block_id_i64 = block.id as i64;
    let actor_id = user.id;
    let actor_i64 = user.id as i64;
    let now: Timestamp = laravel::now().into();

    let (new_version, ref_page_ids) = db::transaction(async |_| {
        let locked = db::query!("SELECT content_version FROM page_synced_blocks WHERE id = {block_id_i64} FOR UPDATE")
            .select_one_as::<LockedSyncedBlockRow>()
            .await?
            .or_abort(404)?;

        let next_version = locked.content_version + 1;
        db::query!(
            "UPDATE page_synced_blocks
             SET content_json = {clean_content},
                 content_version = {next_version},
                 updated_by_id = {actor_i64},
                 updated_at = {now}
             WHERE id = {block_id_i64}"
        )
        .update()
        .await?;

        let ref_ids = load_ref_page_ids(&clean_id).await?;
        Ok((next_version, ref_ids))
    })
    .await?;

    broadcast_synced_block_updated(
        &clean_id,
        block.source_page_id,
        new_version,
        &clean_content,
        actor_id,
        &ref_page_ids,
    )
    .await;

    Ok(Json(json!({
        "sync_group_id": clean_id,
        "restricted": false,
        "can_edit": true,
        "source_page_id": block.source_page_id,
        "content_version": new_version,
        "content_json": clean_content,
    }))
    .into_response())
}

pub async fn hydrate_synced_blocks_for_viewer(viewer: &User, doc: &Value) -> laravel::Result<Value> {
    synced_blocks_for_viewer(viewer, doc, false).await
}

/// Hides what the viewer may not see in a saved version, and keeps the rest as it was saved.
pub async fn redact_synced_blocks_for_viewer(viewer: &User, doc: &Value) -> laravel::Result<Value> {
    synced_blocks_for_viewer(viewer, doc, true).await
}

async fn synced_blocks_for_viewer(viewer: &User, doc: &Value, as_saved: bool) -> laravel::Result<Value> {
    let sync_ids = extract_sync_group_ids(doc);
    if sync_ids.is_empty() {
        return Ok(doc.clone());
    }

    let blocks = PageSyncedBlock::query()
        .filter(PageSyncedBlock::sync_group_id.is_in(&sync_ids))
        .get()
        .await?;
    let block_map: HashMap<String, PageSyncedBlock> =
        blocks.into_iter().map(|b| (b.sync_group_id.clone(), b)).collect();

    let source_ids: Vec<u64> = block_map
        .values()
        .map(|b| b.source_page_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let source_pages: HashMap<u64, Page> = if source_ids.is_empty() {
        HashMap::new()
    } else {
        Page::find_many(source_ids)
            .await?
            .into_iter()
            .map(|p| (p.id, p))
            .collect()
    };

    #[derive(Clone)]
    enum HydratedBlock {
        Allowed {
            source_page_id: u64,
            can_edit: bool,
            content: Value,
        },
        Restricted,
    }

    let mut resolved: HashMap<String, HydratedBlock> = HashMap::new();
    for sid in &sync_ids {
        let Some(block) = block_map.get(sid) else {
            resolved.insert(sid.clone(), HydratedBlock::Restricted);
            continue;
        };
        let Some(sp) = source_pages.get(&block.source_page_id) else {
            resolved.insert(sid.clone(), HydratedBlock::Restricted);
            continue;
        };
        if sp.is_deleted()
            || sp.organization_id != block.organization_id
            || PagePolicy::view(viewer, sp).await? != Access::allow()
        {
            resolved.insert(sid.clone(), HydratedBlock::Restricted);
            continue;
        }
        let requires_cr = sp
            .resolve_space()
            .await?
            .is_some_and(|s| space_requires_change_requests(&s));
        let can_edit = !requires_cr && PagePolicy::update(viewer, sp).await? == Access::allow();
        resolved.insert(
            sid.clone(),
            HydratedBlock::Allowed {
                source_page_id: sp.id,
                can_edit,
                content: block.content_json.clone(),
            },
        );
    }

    fn rewrite(node: &Value, resolved: &HashMap<String, HydratedBlock>, as_saved: bool) -> Value {
        let Some(obj) = node.as_object() else {
            return node.clone();
        };
        if obj.get("type").and_then(Value::as_str) == Some("syncedBlock") {
            let sync_id = obj
                .get("attrs")
                .and_then(|a| a.get("sync_group_id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("")
                .to_owned();
            return match resolved.get(&sync_id) {
                Some(HydratedBlock::Allowed {
                    source_page_id,
                    can_edit,
                    content,
                }) => {
                    let saved = obj
                        .get("content")
                        .and_then(Value::as_array)
                        .filter(|_| as_saved)
                        .map(|blocks| {
                            blocks
                                .iter()
                                .map(|block| rewrite(block, resolved, as_saved))
                                .collect::<Vec<_>>()
                        });
                    let blocks = saved
                        .or_else(|| content.as_array().cloned())
                        .filter(|blocks| !blocks.is_empty())
                        .unwrap_or_else(|| vec![json!({ "type": "paragraph" })]);
                    json!({
                        "type": "syncedBlock",
                        "attrs": {
                            "sync_group_id": sync_id,
                            "source_page_id": source_page_id,
                            "restricted": false,
                            "can_edit": can_edit,
                        },
                        "content": blocks,
                    })
                }
                _ => {
                    json!({
                        "type": "syncedBlock",
                        "attrs": {
                            "sync_group_id": sync_id,
                            "restricted": true,
                            "can_edit": false,
                        },
                        "content": [{
                            "type": "paragraph",
                            "content": [{ "type": "text", "text": "[Restricted Block]" }]
                        }],
                    })
                }
            };
        }

        let mut out = Map::new();
        for (k, v) in obj {
            if k == "content"
                && let Some(arr) = v.as_array()
            {
                out.insert(
                    k.clone(),
                    Value::Array(arr.iter().map(|c| rewrite(c, resolved, as_saved)).collect()),
                );
            } else {
                out.insert(k.clone(), v.clone());
            }
        }
        Value::Object(out)
    }

    Ok(rewrite(doc, &resolved, as_saved))
}

#[derive(Clone, Debug)]
pub struct SyncedBlockPropagation {
    pub sync_group_id: String,
    pub source_page_id: u64,
    pub content_version: i32,
    pub content_json: Value,
    pub actor_id: u64,
    pub target_page_ids: Vec<u64>,
}

/// Validates and propagates authorized `syncedBlock` mutations during host-page saves,
/// while discarding client-supplied inner content for unauthorized or unknown `syncedBlock`s.
pub async fn sanitize_and_propagate_on_page_save(
    actor: &User,
    host_page: &Page,
    doc: &mut Value,
) -> laravel::Result<Vec<SyncedBlockPropagation>> {
    let sync_ids = extract_sync_group_ids(doc);
    if sync_ids.is_empty() {
        return Ok(Vec::new());
    }

    let blocks = PageSyncedBlock::query()
        .filter(
            PageSyncedBlock::organization_id.eq(host_page.organization_id)
                & PageSyncedBlock::sync_group_id.is_in(&sync_ids),
        )
        .get()
        .await?;
    let block_map: HashMap<String, PageSyncedBlock> =
        blocks.into_iter().map(|b| (b.sync_group_id.clone(), b)).collect();

    let source_ids: Vec<u64> = block_map
        .values()
        .map(|b| b.source_page_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let source_pages: HashMap<u64, Page> = if source_ids.is_empty() {
        HashMap::new()
    } else {
        Page::find_many(source_ids)
            .await?
            .into_iter()
            .map(|p| (p.id, p))
            .collect()
    };

    let mut writable: HashMap<String, (PageSyncedBlock, Page)> = HashMap::new();
    for (sid, block) in block_map {
        if let Some(sp) = source_pages.get(&block.source_page_id)
            && !sp.is_deleted()
            && sp.organization_id == host_page.organization_id
            && PagePolicy::update(actor, sp).await? == Access::allow()
        {
            let requires_cr = sp
                .resolve_space()
                .await?
                .is_some_and(|s| space_requires_change_requests(&s));
            if !requires_cr {
                writable.insert(sid, (block, sp.clone()));
            }
        }
    }

    let mut extracted_edits: HashMap<String, Value> = HashMap::new();
    rewrite_doc_synced_blocks_for_save(doc, &writable, &mut extracted_edits);

    let mut propagations = Vec::new();
    let now: Timestamp = laravel::now().into();
    let actor_i64 = actor.id as i64;

    for (sid, new_content) in extracted_edits {
        let Some((block, _sp)) = writable.get(&sid) else {
            continue;
        };
        if block.content_json == new_content {
            continue;
        }
        let block_id_i64 = block.id as i64;
        let locked =
            db::query!("SELECT id, content_version FROM page_synced_blocks WHERE id = {block_id_i64} FOR UPDATE")
                .select_one_as::<LockedSyncedBlockRow>()
                .await?;
        let Some(locked) = locked else {
            continue;
        };
        let next_version = locked.content_version + 1;
        db::query!(
            "UPDATE page_synced_blocks
             SET content_json = {new_content},
                 content_version = {next_version},
                 updated_by_id = {actor_i64},
                 updated_at = {now}
             WHERE id = {block_id_i64}"
        )
        .update()
        .await?;

        let target_page_ids = load_ref_page_ids(&sid).await?;
        propagations.push(SyncedBlockPropagation {
            sync_group_id: sid,
            source_page_id: block.source_page_id,
            content_version: next_version,
            content_json: new_content,
            actor_id: actor.id,
            target_page_ids,
        });
    }

    Ok(propagations)
}

pub async fn emit_synced_block_propagations(propagations: &[SyncedBlockPropagation]) {
    for prop in propagations {
        broadcast_synced_block_updated(
            &prop.sync_group_id,
            prop.source_page_id,
            prop.content_version,
            &prop.content_json,
            prop.actor_id,
            &prop.target_page_ids,
        )
        .await;
    }
}

pub async fn sync_synced_block_refs(page: &Page, doc: &Value) -> laravel::Result<()> {
    let pid = page.id as i64;
    let oid = page.organization_id as i64;
    let sync_ids = extract_sync_group_ids(doc);
    if sync_ids.is_empty() {
        db::query!("DELETE FROM page_synced_block_refs WHERE page_id = {pid}")
            .delete()
            .await?;
        return Ok(());
    }

    db::query!(
        "DELETE FROM page_synced_block_refs
         WHERE page_id = {pid} AND sync_group_id NOT IN ({...sync_ids})"
    )
    .delete()
    .await?;

    let valid_ids: Vec<String> = PageSyncedBlock::query()
        .filter(
            PageSyncedBlock::organization_id.eq(page.organization_id) & PageSyncedBlock::sync_group_id.is_in(&sync_ids),
        )
        .pluck(PageSyncedBlock::sync_group_id)
        .await?;

    let now: Timestamp = laravel::now().into();
    for sid in valid_ids {
        db::query!(
            "INSERT INTO page_synced_block_refs (organization_id, page_id, sync_group_id, created_at)
             VALUES ({oid}, {pid}, {sid}, {now})
             ON CONFLICT (page_id, sync_group_id) DO NOTHING"
        )
        .insert()
        .await?;
    }
    Ok(())
}

fn rewrite_doc_synced_blocks_for_save(
    node: &mut Value,
    writable: &HashMap<String, (PageSyncedBlock, Page)>,
    extracted_edits: &mut HashMap<String, Value>,
) {
    let Some(obj) = node.as_object_mut() else {
        return;
    };
    if obj.get("type").and_then(Value::as_str) == Some("syncedBlock") {
        let sync_id = obj
            .get("attrs")
            .and_then(|a| a.get("sync_group_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .to_owned();
        if writable.contains_key(&sync_id) {
            let raw_children = obj.get("content").cloned().unwrap_or_else(|| json!([]));
            let clean = sanitize_synced_block_content(&raw_children);
            obj.insert("content".to_owned(), clean.clone());
            extracted_edits.insert(sync_id, clean);
        } else {
            // Discard unauthorized client-supplied inner content so embedding Page B cannot store tampered prose.
            obj.insert("attrs".to_owned(), json!({ "sync_group_id": sync_id }));
            obj.insert("content".to_owned(), json!([{ "type": "paragraph" }]));
        }
        return;
    }
    if let Some(children) = obj.get_mut("content").and_then(Value::as_array_mut) {
        for child in children {
            rewrite_doc_synced_blocks_for_save(child, writable, extracted_edits);
        }
    }
}

async fn upsert_ref(organization_id: u64, page_id: u64, sync_group_id: &str) -> laravel::Result<()> {
    let oid = organization_id as i64;
    let pid = page_id as i64;
    let now: Timestamp = laravel::now().into();
    db::query!(
        "INSERT INTO page_synced_block_refs (organization_id, page_id, sync_group_id, created_at)
         VALUES ({oid}, {pid}, {sync_group_id}, {now})
         ON CONFLICT (page_id, sync_group_id) DO NOTHING"
    )
    .insert()
    .await?;
    Ok(())
}

async fn load_ref_page_ids(sync_group_id: &str) -> laravel::Result<Vec<u64>> {
    let limit = MAX_SYNC_REF_BROADCASTS as i64;
    let rows = db::query!(
        "SELECT page_id
         FROM page_synced_block_refs
         WHERE sync_group_id = {sync_group_id}
         ORDER BY id ASC
         LIMIT {limit}"
    )
    .select_as::<RefPageRow>()
    .await?;
    Ok(rows.into_iter().map(|r| r.page_id as u64).collect())
}

async fn broadcast_synced_block_updated(
    sync_group_id: &str,
    source_page_id: u64,
    content_version: i32,
    content_json: &Value,
    actor_id: u64,
    ref_page_ids: &[u64],
) {
    let mut targets = HashSet::new();
    targets.insert(source_page_id);
    for &pid in ref_page_ids {
        targets.insert(pid);
    }

    for target_page_id in targets {
        let _ = broadcast::event(PageSyncedBlockUpdated {
            page_id: target_page_id,
            sync_group_id: sync_group_id.to_owned(),
            source_page_id,
            content_version,
            content_json: content_json.clone(),
            actor_id,
        })
        .to_others()
        .await;
    }
}

fn restricted_show_payload(sync_group_id: &str) -> Value {
    json!({
        "sync_group_id": sync_group_id,
        "restricted": true,
        "can_edit": false,
        "content_json": Value::Null,
    })
}
