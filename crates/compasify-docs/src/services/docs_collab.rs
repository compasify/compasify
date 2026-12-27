use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use laravel::auth::Access;
use laravel::broadcast;
use laravel::db;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use yrs::branch::{Branch, BranchPtr};
use yrs::types::text::YChange;
use yrs::types::{Attrs, Delta, ToJson};
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{
    Any, Doc, Map as YMap, MapRef, OffsetKind, Options, Out, ReadTxn, StateVector, Text, Transact, Update, WriteTxn,
    XmlElementPrelim, XmlElementRef, XmlFragment, XmlFragmentRef, XmlOut, XmlTextPrelim, XmlTextRef,
};

use crate::events::{ChangeRequestCrdtDeltaBroadcast, PageCrdtDeltaBroadcast};
use crate::models::{Page, PagePolicy, PageSpace, PageVersion, PageVersionReason, User};
use crate::services::{docs, docs_permissions, tiptap};

pub const PROSEMIRROR_FRAGMENT: &str = "prosemirror";
pub const MAX_CRDT_DELTA_BYTES: usize = 512 * 1024;
const AUTO_SNAPSHOT_INTERVAL_SECS: i64 = 300;
const MAJOR_EDIT_CHAR_DELTA: usize = 200;

#[derive(Debug, Clone)]
pub enum SectionPatchError {
    NotFound,
    Forbidden(String),
    ChangeRequestRequired,
    SectionNotFound(String),
    Validation(String),
}

#[derive(Debug, Clone, Serialize)]
pub struct ContentConflictPayload {
    pub conflict: bool,
    pub current_version: i32,
    pub current_title: String,
    pub current_content_json: Value,
}

#[derive(Debug, Clone)]
pub enum CollabError {
    NotFound,
    Forbidden(String),
    ChangeRequestRequired,
    Conflict(ContentConflictPayload),
    InvalidDelta(String),
    PayloadTooLarge(String),
    /// The update builds on Yjs history the stored document no longer has.
    StaleHistory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestionDecision {
    Accept,
    Reject,
}

impl SuggestionDecision {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "accept" => Some(Self::Accept),
            "reject" => Some(Self::Reject),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CollabStateResponse {
    pub state_b64: String,
    pub state_vector_b64: String,
    pub content_version: i32,
    pub can_edit: bool,
    pub can_suggest: bool,
    pub read_only_reason: Option<String>,
    pub require_change_requests: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PageDeltaOutcome {
    pub content_version: i32,
    pub state_vector_b64: String,
    pub updated_at: Timestamp,
    pub resync_required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canonical_state_b64: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SuggestionMutationOutcome {
    pub content_version: i32,
    pub content_json: Value,
    pub state_vector_b64: String,
    pub updated_at: Timestamp,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChangeRequestCollabState {
    pub change_request_id: u64,
    pub page_id: u64,
    pub state_b64: String,
    pub state_vector_b64: String,
    pub draft_version: i32,
    pub can_edit: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChangeRequestDeltaOutcome {
    pub change_request_id: u64,
    pub page_id: u64,
    pub draft_version: i32,
    pub state_vector_b64: String,
    pub draft_content_json: Value,
    pub resync_required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canonical_state_b64: Option<String>,
}

#[derive(db::FromRow)]
struct IdRow {
    #[allow(dead_code)]
    id: i64,
}

#[derive(db::FromRow)]
struct PageCrdtRow {
    content_crdt: Option<Vec<u8>>,
}

#[derive(db::FromRow)]
struct SyncedBlockSourceRow {
    source_page_id: i64,
}

#[derive(db::FromRow)]
struct ChangeRequestCrdtRow {
    id: i64,
    organization_id: i64,
    page_id: i64,
    status: String,
    author_id: i64,
    draft_content_json: Value,
    draft_content_crdt: Option<Vec<u8>>,
    draft_version: i32,
}

#[derive(db::FromRow)]
struct DraftVersionRow {
    draft_version: i32,
}

fn new_collab_doc() -> Doc {
    Doc::with_options(Options {
        offset_kind: OffsetKind::Utf16,
        ..Options::default()
    })
}

fn doc_from_state_bytes(state: &[u8]) -> Result<Doc, String> {
    let doc = new_collab_doc();
    if !state.is_empty() {
        let update = Update::decode_v1(state).map_err(|err| format!("Invalid Yjs state encoding: {err}"))?;
        let mut txn = doc.transact_mut();
        txn.apply_update(update)
            .map_err(|err| format!("Failed to apply Yjs state update: {err}"))?;
    }
    Ok(doc)
}

/// Whether the document holds changes that wait for history it does not have.
fn has_unmerged_changes(doc: &Doc) -> bool {
    let txn = doc.transact();
    txn.store().pending_update().is_some() || txn.store().pending_ds().is_some()
}

fn encode_full_state(doc: &Doc) -> Vec<u8> {
    let txn = doc.transact();
    txn.encode_state_as_update_v1(&StateVector::default())
}

fn encode_state_vector_b64(doc: &Doc) -> String {
    let txn = doc.transact();
    BASE64.encode(txn.state_vector().encode_v1())
}

fn space_requires_change_requests(space: &Option<PageSpace>) -> bool {
    space
        .as_ref()
        .and_then(|s| s.settings.get("require_change_requests"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn json_to_yrs_any(value: &Value) -> Any {
    match value {
        Value::Null => Any::Null,
        Value::Bool(b) => Any::Bool(*b),
        Value::Number(num) => {
            if let Some(i) = num.as_i64() {
                Any::from(i)
            } else if let Some(u) = num.as_u64() {
                if u <= i64::MAX as u64 {
                    Any::from(u as i64)
                } else {
                    Any::Number(u as f64)
                }
            } else {
                Any::Number(num.as_f64().unwrap_or(0.0))
            }
        }
        Value::String(s) => Any::String(Arc::from(s.as_str())),
        Value::Array(items) => {
            let arr: Vec<Any> = items.iter().map(json_to_yrs_any).collect();
            Any::Array(Arc::from(arr))
        }
        Value::Object(map) => {
            let mut out = HashMap::with_capacity(map.len());
            for (k, v) in map {
                out.insert(k.clone(), json_to_yrs_any(v));
            }
            Any::Map(Arc::new(out))
        }
    }
}

fn yrs_any_to_json(any: &Any) -> Value {
    match any {
        Any::Null | Any::Undefined => Value::Null,
        Any::Bool(b) => Value::Bool(*b),
        Any::Number(n) => {
            if n.is_finite() {
                let trunc = n.trunc();
                if trunc == *n && *n >= (i64::MIN as f64) && *n <= (i64::MAX as f64) {
                    json!(trunc as i64)
                } else {
                    json!(n)
                }
            } else {
                Value::Null
            }
        }
        Any::BigInt(i) => json!(i),
        Any::String(s) => Value::String(s.as_ref().to_owned()),
        Any::Buffer(bytes) => Value::Array(bytes.iter().map(|b| json!(*b)).collect()),
        Any::Array(items) => Value::Array(items.iter().map(yrs_any_to_json).collect()),
        Any::Map(map) => {
            let mut out = Map::with_capacity(map.len());
            for (k, v) in map.iter() {
                if !matches!(v, Any::Undefined) {
                    out.insert(k.clone(), yrs_any_to_json(v));
                }
            }
            Value::Object(out)
        }
    }
}

fn mark_hash_suffix(mark: &Value) -> String {
    let canonical = serde_json::to_vec(mark).unwrap_or_default();
    let digest = Sha256::digest(&canonical);
    let mut folded = [0_u8; 6];
    for (idx, byte) in digest.iter().enumerate() {
        folded[idx % 6] ^= *byte;
    }
    BASE64.encode(folded)
}

fn strip_yattr_mark_suffix(attr_name: &str) -> &str {
    if let Some((prefix, suffix)) = attr_name.rsplit_once("--")
        && suffix.len() == 8
        && suffix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
        && !prefix.is_empty()
    {
        return prefix;
    }
    attr_name
}

fn is_overlapping_mark_type(mark_type: &str) -> bool {
    matches!(mark_type, "commentHighlight" | "suggestionInsert" | "suggestionDelete")
}

fn build_xml_text_deltas_from_nodes(text_nodes: &[&Value]) -> Vec<Delta<yrs::In>> {
    let mut deltas = Vec::with_capacity(text_nodes.len());
    for node in text_nodes {
        let Some(text) = node.get("text").and_then(Value::as_str) else {
            continue;
        };
        if text.is_empty() {
            continue;
        }
        let mut attrs = Attrs::new();
        if let Some(marks) = node.get("marks").and_then(Value::as_array) {
            for mark in marks {
                let Some(mark_type) = mark.get("type").and_then(Value::as_str) else {
                    continue;
                };
                if mark_type == "ychange" {
                    continue;
                }
                let attr_map = match mark.get("attrs").and_then(Value::as_object) {
                    Some(obj) => {
                        let mut m = HashMap::with_capacity(obj.len());
                        for (k, v) in obj {
                            if !v.is_null() {
                                m.insert(k.clone(), json_to_yrs_any(v));
                            }
                        }
                        Any::Map(Arc::new(m))
                    }
                    None => Any::Map(Arc::new(HashMap::new())),
                };

                let base_key: Arc<str> = Arc::from(mark_type);
                let key = if is_overlapping_mark_type(mark_type) || attrs.contains_key(&base_key) {
                    let mut candidate = format!("{mark_type}--{}", mark_hash_suffix(mark));
                    let mut disambig = 1_usize;
                    while attrs.contains_key(candidate.as_str()) {
                        candidate = format!("{mark_type}--{:08}", disambig);
                        disambig += 1;
                    }
                    Arc::from(candidate)
                } else {
                    base_key
                };
                attrs.insert(key, attr_map);
            }
        }
        let boxed_attrs = (!attrs.is_empty()).then(|| Box::new(attrs));
        deltas.push(Delta::Inserted(yrs::In::Any(Any::String(Arc::from(text))), boxed_attrs));
    }
    deltas
}

fn populate_xml_children(
    txn: &mut yrs::TransactionMut<'_>,
    parent: &XmlFragmentRef,
    children: &[Value],
) -> Result<(), String> {
    let mut i = 0;
    while i < children.len() {
        let node = &children[i];
        let node_type = node
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| "TipTap child node is missing string 'type'".to_owned())?;

        if node_type == "text" {
            let start = i;
            while i < children.len() && children[i].get("type").and_then(Value::as_str) == Some("text") {
                i += 1;
            }
            let group: Vec<&Value> = children[start..i].iter().collect();
            let deltas = build_xml_text_deltas_from_nodes(&group);
            if !deltas.is_empty() {
                let text_ref = parent.push_back(txn, XmlTextPrelim::new(""));
                text_ref.apply_delta(txn, deltas);
            }
            continue;
        }

        let elem = parent.push_back(txn, XmlElementPrelim::empty(node_type));
        write_xml_element_from_tiptap(txn, &elem, node)?;
        i += 1;
    }
    Ok(())
}

fn insert_tiptap_node_into_fragment(
    txn: &mut yrs::TransactionMut<'_>,
    parent: &XmlFragmentRef,
    index: u32,
    node: &Value,
) -> Result<(), String> {
    let node_type = node
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| "TipTap block node is missing string 'type'".to_owned())?;
    if node_type == "text" {
        let deltas = build_xml_text_deltas_from_nodes(&[node]);
        if !deltas.is_empty() {
            let text_ref = parent.insert(txn, index, XmlTextPrelim::new(""));
            text_ref.apply_delta(txn, deltas);
        }
        return Ok(());
    }
    let elem = parent.insert(txn, index, XmlElementPrelim::empty(node_type));
    write_xml_element_from_tiptap(txn, &elem, node)
}

fn write_xml_element_from_tiptap(
    txn: &mut yrs::TransactionMut<'_>,
    elem: &XmlElementRef,
    node: &Value,
) -> Result<(), String> {
    if let Some(attrs) = node.get("attrs").and_then(Value::as_object) {
        let map_ref = MapRef::from(BranchPtr::from(AsRef::<Branch>::as_ref(elem)));
        for (k, v) in attrs {
            if !v.is_null() && k != "ychange" {
                map_ref.insert(txn, k.as_str(), json_to_yrs_any(v));
            }
        }
    }
    if let Some(children) = node.get("content").and_then(Value::as_array) {
        let as_frag: &XmlFragmentRef = elem.as_ref();
        populate_xml_children(txn, as_frag, children)?;
    }
    Ok(())
}

fn read_xml_element_attrs(txn: &impl ReadTxn, elem: &XmlElementRef) -> Option<Map<String, Value>> {
    let map_ref = MapRef::from(BranchPtr::from(AsRef::<Branch>::as_ref(elem)));
    let mut attrs = Map::new();
    for (k, out) in map_ref.iter(txn) {
        if k == "ychange" {
            continue;
        }
        let val = match out {
            Out::Any(any) => yrs_any_to_json(&any),
            other => yrs_any_to_json(&other.to_json(txn)),
        };
        if !val.is_null() {
            attrs.insert(k.to_owned(), val);
        }
    }
    (!attrs.is_empty()).then_some(attrs)
}

fn xml_text_to_tiptap_nodes(txn: &impl ReadTxn, text_ref: &XmlTextRef) -> Vec<Value> {
    let mut out = Vec::new();
    for diff in text_ref.diff(txn, YChange::identity) {
        let Out::Any(Any::String(s)) = diff.insert else {
            continue;
        };
        if s.is_empty() {
            continue;
        }
        let mut node = Map::new();
        node.insert("type".to_owned(), Value::String("text".to_owned()));
        node.insert("text".to_owned(), Value::String(s.as_ref().to_owned()));
        if let Some(attrs) = diff.attributes {
            let mut ordered: BTreeMap<String, Value> = BTreeMap::new();
            let mut marks = Vec::new();
            for (k, v) in attrs.iter() {
                ordered.insert(k.as_ref().to_owned(), yrs_any_to_json(v));
            }
            for (raw_key, val) in ordered {
                let mark_type = strip_yattr_mark_suffix(&raw_key);
                if mark_type == "ychange" {
                    continue;
                }
                let mut mark_obj = Map::new();
                mark_obj.insert("type".to_owned(), Value::String(mark_type.to_owned()));
                if let Value::Object(mut attr_map) = val {
                    attr_map.retain(|_, v| !v.is_null());
                    if !attr_map.is_empty() {
                        mark_obj.insert("attrs".to_owned(), Value::Object(attr_map));
                    }
                }
                marks.push(Value::Object(mark_obj));
            }
            if !marks.is_empty() {
                node.insert("marks".to_owned(), Value::Array(marks));
            }
        }
        out.push(Value::Object(node));
    }
    out
}

fn xml_element_to_tiptap_node(txn: &impl ReadTxn, elem: &XmlElementRef) -> Value {
    let tag = elem.tag().as_ref().to_owned();
    let mut out = Map::new();
    out.insert("type".to_owned(), Value::String(tag));
    if let Some(attrs) = read_xml_element_attrs(txn, elem) {
        out.insert("attrs".to_owned(), Value::Object(attrs));
    }
    let as_frag: &XmlFragmentRef = elem.as_ref();
    let children = xml_fragment_children_to_tiptap(txn, as_frag);
    if !children.is_empty() {
        out.insert("content".to_owned(), Value::Array(children));
    }
    Value::Object(out)
}

fn xml_fragment_children_to_tiptap(txn: &impl ReadTxn, frag: &XmlFragmentRef) -> Vec<Value> {
    let mut out = Vec::new();
    for child in frag.children(txn) {
        match child {
            XmlOut::Element(el) => out.push(xml_element_to_tiptap_node(txn, &el)),
            XmlOut::Text(txt) => out.extend(xml_text_to_tiptap_nodes(txn, &txt)),
            XmlOut::Fragment(nested) => out.extend(xml_fragment_children_to_tiptap(txn, &nested)),
        }
    }
    merge_adjacent_text_nodes(out)
}

fn doc_to_tiptap_json(doc: &Doc) -> Value {
    let txn = doc.transact();
    let content = match txn.get_xml_fragment(PROSEMIRROR_FRAGMENT) {
        Some(frag) => xml_fragment_children_to_tiptap(&txn, &frag),
        None => Vec::new(),
    };
    let final_content = if content.is_empty() {
        vec![json!({ "type": "paragraph" })]
    } else {
        content
    };
    json!({
        "type": "doc",
        "content": final_content,
    })
}

/// Converts a TipTap JSON document into a Yjs/Yrs v1 state update (`XmlFragment("prosemirror")`).
pub fn tiptap_json_to_yrs_bytes(doc: &Value) -> Result<Vec<u8>, String> {
    let root_type = doc.get("type").and_then(Value::as_str);
    if root_type != Some("doc") {
        return Err("Expected TipTap root node with type 'doc'.".to_owned());
    }
    let children = doc
        .get("content")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_else(|| vec![json!({ "type": "paragraph" })]);

    let ydoc = new_collab_doc();
    {
        let mut txn = ydoc.transact_mut();
        let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
        populate_xml_children(&mut txn, &frag, &children)?;
    }
    Ok(encode_full_state(&ydoc))
}

/// Decodes a Yjs/Yrs v1 state update (`XmlFragment("prosemirror")`) back into TipTap JSON.
pub fn yrs_bytes_to_tiptap_json(state: &[u8]) -> Result<Value, String> {
    let ydoc = doc_from_state_bytes(state)?;
    Ok(doc_to_tiptap_json(&ydoc))
}

async fn load_page_crdt_bytes(page_id: u64) -> laravel::Result<Option<Vec<u8>>> {
    let pid = page_id as i64;
    let row = db::query!("SELECT content_crdt FROM pages WHERE id = {pid}")
        .select_one_as::<PageCrdtRow>()
        .await?;
    Ok(row.and_then(|r| r.content_crdt).filter(|b| !b.is_empty()))
}

/// Ensures `pages.content_crdt` is populated for `page`, seeding deterministically from
/// `page.content_json` under a `FOR UPDATE` row lock if currently `NULL` or empty.
pub async fn ensure_doc_crdt(page: &Page) -> laravel::Result<Vec<u8>> {
    if let Some(existing) = load_page_crdt_bytes(page.id).await? {
        return Ok(existing);
    }

    let page_id = page.id;
    let pid = page.id as i64;
    db::transaction(async |_| {
        db::query!("SELECT id FROM pages WHERE id = {pid} FOR UPDATE")
            .select_as::<IdRow>()
            .await?;
        if let Some(existing) = load_page_crdt_bytes(page_id).await? {
            return Ok(existing);
        }
        let current = Page::find_or_fail(page_id).await?;
        let bytes = tiptap_json_to_yrs_bytes(&current.content_json)
            .map_err(|msg| laravel::abort_with(500, format!("Failed to initialize CRDT state: {msg}")))?;
        let now: Timestamp = laravel::now().into();
        db::query!(
            "UPDATE pages
             SET content_crdt = {bytes}, crdt_updated_at = {now}
             WHERE id = {pid}"
        )
        .update()
        .await?;
        Ok(bytes)
    })
    .await
}

/// Re-encodes `doc` into `pages.content_crdt` and updates `crdt_updated_at`.
/// Safe to call inside a caller's active `FOR UPDATE` transaction.
pub async fn sync_crdt_from_doc(page_id: u64, doc: &Value) -> laravel::Result<Vec<u8>> {
    let pid = page_id as i64;
    let bytes = tiptap_json_to_yrs_bytes(doc)
        .map_err(|msg| laravel::abort_with(422, format!("Invalid document structure for CRDT sync: {msg}")))?;
    let now: Timestamp = laravel::now().into();
    db::query!(
        "UPDATE pages
         SET content_crdt = {bytes}, crdt_updated_at = {now}
         WHERE id = {pid}"
    )
    .update()
    .await?;
    Ok(bytes)
}

/// Clears `pages.content_crdt` so the next collaborative session re-seeds from `content_json`.
/// Safe to call inside a caller's active `FOR UPDATE` transaction.
pub async fn invalidate_crdt(page_id: u64) -> laravel::Result<()> {
    let pid = page_id as i64;
    db::query!(
        "UPDATE pages
         SET content_crdt = NULL, crdt_updated_at = NULL
         WHERE id = {pid}"
    )
    .update()
    .await?;
    Ok(())
}

async fn collab_snapshot_reason_for(
    current: &Page,
    next_stripped: &str,
    now: Timestamp,
) -> laravel::Result<Option<PageVersionReason>> {
    let latest = PageVersion::query()
        .filter(PageVersion::page_id.eq(current.id))
        .order_by(PageVersion::version_number.desc())
        .first()
        .await?;
    let Some(latest) = latest else {
        return Ok(Some(PageVersionReason::Auto));
    };
    if now.as_second() - latest.created_at.as_second() >= AUTO_SNAPSHOT_INTERVAL_SECS {
        return Ok(Some(PageVersionReason::Auto));
    }
    let previous = current.content_stripped.as_deref().unwrap_or_default().chars().count();
    let next = next_stripped.chars().count();
    if previous.abs_diff(next) >= MAJOR_EDIT_CHAR_DELTA {
        return Ok(Some(PageVersionReason::PreMajorEdit));
    }
    Ok(None)
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct SuggestionMarkKey {
    mark_type: String,
    suggestion_id: String,
    author_id: Option<u64>,
    author_name: String,
    created_at: String,
}

fn collect_suggestion_mark_counts(node: &Value, counts: &mut HashMap<SuggestionMarkKey, usize>) {
    if node.get("type").and_then(Value::as_str) == Some("text")
        && let Some(marks) = node.get("marks").and_then(Value::as_array)
    {
        for mark in marks {
            let Some(mtype) = mark.get("type").and_then(Value::as_str) else {
                continue;
            };
            if !matches!(mtype, "suggestionInsert" | "suggestionDelete") {
                continue;
            }
            let attrs = mark.get("attrs").and_then(Value::as_object);
            let suggestion_id = attrs
                .and_then(|a| a.get("suggestion_id"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_owned();
            let author_id = attrs
                .and_then(|a| a.get("author_id"))
                .and_then(|v| v.as_u64().or_else(|| v.as_i64().and_then(|i| u64::try_from(i).ok())));
            let author_name = attrs
                .and_then(|a| a.get("author_name"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_owned();
            let created_at = attrs
                .and_then(|a| a.get("created_at"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_owned();

            let key = SuggestionMarkKey {
                mark_type: mtype.to_owned(),
                suggestion_id,
                author_id,
                author_name,
                created_at,
            };
            *counts.entry(key).or_insert(0) += 1;
        }
    }
    if let Some(children) = node.get("content").and_then(Value::as_array) {
        for child in children {
            collect_suggestion_mark_counts(child, counts);
        }
    }
}

fn is_valid_suggestion_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

fn verify_no_forged_suggestion_marks(baseline: &Value, candidate: &Value, actor_id: u64) -> Result<(), CollabError> {
    let mut base_counts = HashMap::new();
    let mut next_counts = HashMap::new();
    collect_suggestion_mark_counts(baseline, &mut base_counts);
    collect_suggestion_mark_counts(candidate, &mut next_counts);

    for (key, next_count) in next_counts {
        let prev_count = base_counts.get(&key).copied().unwrap_or(0);
        if next_count > prev_count {
            if !is_valid_suggestion_id(&key.suggestion_id) {
                return Err(CollabError::InvalidDelta(
                    "Invalid suggestion_id on suggestion mark.".to_owned(),
                ));
            }
            if key.author_id != Some(actor_id) {
                return Err(CollabError::Forbidden(
                    "Suggestion marks must carry the authenticated actor's author_id.".to_owned(),
                ));
            }
        }
    }
    Ok(())
}

fn collect_existing_synced_blocks(node: &Value, out: &mut HashMap<String, Value>) {
    if node.get("type").and_then(Value::as_str) == Some("syncedBlock") {
        if let Some(sid) = node
            .get("attrs")
            .and_then(|a| a.get("sync_group_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            out.entry(sid.to_owned()).or_insert_with(|| node.clone());
        }
        return;
    }
    if let Some(children) = node.get("content").and_then(Value::as_array) {
        for child in children {
            collect_existing_synced_blocks(child, out);
        }
    }
}

async fn lookup_synced_block_source_page(organization_id: u64, sync_group_id: &str) -> laravel::Result<Option<Page>> {
    let oid = organization_id as i64;
    let row = db::query!(
        "SELECT source_page_id
         FROM page_synced_blocks
         WHERE organization_id = {oid} AND sync_group_id = {sync_group_id}
         LIMIT 1"
    )
    .select_one_as::<SyncedBlockSourceRow>()
    .await?;

    let Some(row) = row else {
        return Ok(None);
    };
    Page::find(row.source_page_id as u64).await
}

fn restricted_synced_block_stub(sync_group_id: &str) -> Value {
    json!({
        "type": "syncedBlock",
        "attrs": {
            "sync_group_id": sync_group_id,
            "restricted": true,
        },
        "content": [
            {
                "type": "paragraph",
                "content": [{ "type": "text", "text": "[Restricted Block]" }],
            }
        ],
    })
}

async fn find_restricted_sync_group_ids(
    doc: &Value,
    organization_id: u64,
    viewer: &User,
) -> laravel::Result<HashSet<String>> {
    // Collect sync_group_ids first so we do not hold raw pointers across await points.
    let mut ids = HashSet::new();
    fn gather(node: &Value, ids: &mut HashSet<String>) {
        if node.get("type").and_then(Value::as_str) == Some("syncedBlock")
            && let Some(sid) = node
                .get("attrs")
                .and_then(|a| a.get("sync_group_id"))
                .and_then(Value::as_str)
        {
            ids.insert(sid.to_owned());
        }
        if let Some(children) = node.get("content").and_then(Value::as_array) {
            for child in children {
                gather(child, ids);
            }
        }
    }
    gather(doc, &mut ids);

    let mut restricted = HashSet::new();
    for sid in ids {
        let allowed = match lookup_synced_block_source_page(organization_id, &sid).await? {
            Some(source_page) if !source_page.is_deleted() => {
                PagePolicy::view(viewer, &source_page).await? == Access::allow()
            }
            _ => false,
        };
        if !allowed {
            restricted.insert(sid);
        }
    }

    Ok(restricted)
}

fn redact_doc_with_restricted_ids(doc: &mut Value, restricted_ids: &HashSet<String>) -> bool {
    if restricted_ids.is_empty() {
        return false;
    }

    let mut changed = false;
    fn apply_redaction(node: &mut Value, restricted_ids: &HashSet<String>, changed: &mut bool) {
        if node.get("type").and_then(Value::as_str) == Some("syncedBlock") {
            let sid = node
                .get("attrs")
                .and_then(|a| a.get("sync_group_id"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if restricted_ids.contains(&sid) {
                *node = restricted_synced_block_stub(&sid);
                *changed = true;
            }
            return;
        }
        if let Some(children) = node.get_mut("content").and_then(Value::as_array_mut) {
            for child in children {
                apply_redaction(child, restricted_ids, changed);
            }
        }
    }
    apply_redaction(doc, restricted_ids, &mut changed);
    changed
}

fn read_sync_group_id_from_elem(txn: &impl ReadTxn, elem: &XmlElementRef) -> String {
    let map_ref = MapRef::from(BranchPtr::from(AsRef::<yrs::branch::Branch>::as_ref(elem)));
    for (k, out) in map_ref.iter(txn) {
        if k == "sync_group_id"
            && let Out::Any(Any::String(s)) = out
        {
            return s.as_ref().to_owned();
        }
    }
    String::new()
}

fn redact_restricted_synced_blocks_in_fragment(
    txn: &mut yrs::TransactionMut<'_>,
    frag: &XmlFragmentRef,
    restricted_ids: &HashSet<String>,
) -> Result<bool, String> {
    let mut changed = false;
    let children: Vec<XmlOut> = frag.children(txn).collect();
    for child in children {
        match child {
            XmlOut::Element(el) => {
                if el.tag().as_ref() == "syncedBlock" {
                    let sid = read_sync_group_id_from_elem(txn, &el);
                    if restricted_ids.contains(&sid) {
                        let map_ref = MapRef::from(BranchPtr::from(AsRef::<yrs::branch::Branch>::as_ref(&el)));
                        map_ref.insert(txn, "restricted", Any::Bool(true));

                        let as_frag: &XmlFragmentRef = el.as_ref();
                        let child_len = as_frag.len(txn);
                        if child_len > 0 {
                            as_frag.remove_range(txn, 0, child_len);
                        }
                        insert_tiptap_node_into_fragment(
                            txn,
                            as_frag,
                            0,
                            &json!({
                                "type": "paragraph",
                                "content": [{ "type": "text", "text": "[Restricted Block]" }],
                            }),
                        )?;
                        changed = true;
                    }
                } else {
                    let as_frag: &XmlFragmentRef = el.as_ref();
                    if redact_restricted_synced_blocks_in_fragment(txn, as_frag, restricted_ids)? {
                        changed = true;
                    }
                }
            }
            XmlOut::Fragment(nested) => {
                if redact_restricted_synced_blocks_in_fragment(txn, &nested, restricted_ids)? {
                    changed = true;
                }
            }
            XmlOut::Text(_) => {}
        }
    }
    Ok(changed)
}

fn redact_restricted_synced_blocks_in_yrs_doc(ydoc: &Doc, restricted_ids: &HashSet<String>) -> Result<bool, String> {
    if restricted_ids.is_empty() {
        return Ok(false);
    }
    let mut txn = ydoc.transact_mut();
    let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
    redact_restricted_synced_blocks_in_fragment(&mut txn, &frag, restricted_ids)
}

async fn guard_synced_blocks_on_write(
    baseline: &Value,
    candidate: &mut Value,
    organization_id: u64,
    actor: &User,
) -> laravel::Result<bool> {
    let mut ids = HashSet::new();
    fn gather(node: &Value, ids: &mut HashSet<String>) {
        if node.get("type").and_then(Value::as_str) == Some("syncedBlock")
            && let Some(sid) = node
                .get("attrs")
                .and_then(|a| a.get("sync_group_id"))
                .and_then(Value::as_str)
        {
            ids.insert(sid.to_owned());
        }
        if let Some(children) = node.get("content").and_then(Value::as_array) {
            for child in children {
                gather(child, ids);
            }
        }
    }
    gather(candidate, &mut ids);
    if ids.is_empty() {
        return Ok(false);
    }

    let mut editable_map = HashMap::new();
    for sid in ids {
        let can_edit = match lookup_synced_block_source_page(organization_id, &sid).await? {
            Some(source_page) if !source_page.is_deleted() => {
                let space = source_page.resolve_space().await?;
                !space_requires_change_requests(&space)
                    && PagePolicy::update(actor, &source_page).await? == Access::allow()
            }
            _ => false,
        };
        editable_map.insert(sid, can_edit);
    }

    let mut existing = HashMap::new();
    collect_existing_synced_blocks(baseline, &mut existing);

    let mut modified = false;
    fn enforce(
        node: &mut Value,
        editable_map: &HashMap<String, bool>,
        existing: &HashMap<String, Value>,
        modified: &mut bool,
    ) {
        if node.get("type").and_then(Value::as_str) == Some("syncedBlock") {
            let sid = node
                .get("attrs")
                .and_then(|a| a.get("sync_group_id"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if !editable_map.get(&sid).copied().unwrap_or(false) {
                let replacement = existing
                    .get(&sid)
                    .cloned()
                    .unwrap_or_else(|| json!({ "type": "syncedBlock", "attrs": { "sync_group_id": sid }, "content": [{ "type": "paragraph" }] }));
                if *node != replacement {
                    *node = replacement;
                    *modified = true;
                }
            }
            return;
        }
        if let Some(children) = node.get_mut("content").and_then(Value::as_array_mut) {
            for child in children {
                enforce(child, editable_map, existing, modified);
            }
        }
    }
    enforce(candidate, &editable_map, &existing, &mut modified);
    Ok(modified)
}

/// Returns initial CRDT state + permissions for a viewer joining a page's collab session.
pub async fn get_collab_state_for_viewer(page: &Page, viewer: &User) -> laravel::Result<CollabStateResponse> {
    let raw_bytes = ensure_doc_crdt(page).await?;
    let space = page.resolve_space().await?;
    let require_cr = space_requires_change_requests(&space);
    let access = docs_permissions::effective_access_summary(viewer, page).await?;

    let can_edit = access.editable && !page.is_locked && !page.is_archived() && !require_cr;
    let can_suggest = (access.editable || access.commentable) && !page.is_locked && !page.is_archived() && !require_cr;
    let read_only_reason = if page.is_archived() {
        Some("archived".to_owned())
    } else if page.is_locked {
        Some("locked".to_owned())
    } else if require_cr {
        Some("change_request_required".to_owned())
    } else if !access.editable {
        Some(if can_suggest { "comment_only" } else { "read_only" }.to_owned())
    } else {
        None
    };

    let mut viewer_doc = yrs_bytes_to_tiptap_json(&raw_bytes)
        .map_err(|err| laravel::abort_with(500, format!("Corrupt CRDT state: {err}")))?;
    let restricted_ids = find_restricted_sync_group_ids(&viewer_doc, page.organization_id, viewer).await?;

    let (state_bytes, ydoc) = if restricted_ids.is_empty() {
        let doc = doc_from_state_bytes(&raw_bytes)
            .map_err(|err| laravel::abort_with(500, format!("Failed to decode CRDT state vector: {err}")))?;
        (raw_bytes, doc)
    } else if !can_edit {
        redact_doc_with_restricted_ids(&mut viewer_doc, &restricted_ids);
        let redacted_bytes = tiptap_json_to_yrs_bytes(&viewer_doc)
            .map_err(|err| laravel::abort_with(500, format!("Failed to encode viewer CRDT state: {err}")))?;
        let doc = doc_from_state_bytes(&redacted_bytes)
            .map_err(|err| laravel::abort_with(500, format!("Failed to decode CRDT state vector: {err}")))?;
        (redacted_bytes, doc)
    } else {
        // Editor cannot view one or more embedded syncedBlocks: redact only those syncedBlock
        // elements in-place inside an ephemeral yrs::Doc so all non-restricted blocks keep exact CRDT IDs.
        let doc = doc_from_state_bytes(&raw_bytes)
            .map_err(|err| laravel::abort_with(500, format!("Failed to decode CRDT state vector: {err}")))?;
        redact_restricted_synced_blocks_in_yrs_doc(&doc, &restricted_ids)
            .map_err(|err| laravel::abort_with(500, format!("Failed to redact restricted syncedBlock: {err}")))?;
        let redacted_bytes = encode_full_state(&doc);
        (redacted_bytes, doc)
    };

    Ok(CollabStateResponse {
        state_b64: BASE64.encode(&state_bytes),
        state_vector_b64: encode_state_vector_b64(&ydoc),
        content_version: page.content_version,
        can_edit,
        can_suggest,
        read_only_reason,
        require_change_requests: require_cr,
    })
}

/// Applies an untrusted client Yjs v1 update to a live page inside a `FOR UPDATE` transaction,
/// enforcing `PagePolicy::update`, lock/archive/change-request gates, suggestion authorship,
/// `syncedBlock` tamper prevention, and `tiptap::sanitize_doc_for_page`.
pub async fn apply_page_delta(
    page: &Page,
    actor: &User,
    update_b64: &str,
) -> laravel::Result<Result<PageDeltaOutcome, CollabError>> {
    let raw_bytes = match BASE64.decode(update_b64.trim()) {
        Ok(b) if !b.is_empty() => b,
        _ => {
            return Ok(Err(CollabError::InvalidDelta(
                "update_b64 must be a non-empty base64-encoded Yjs update.".to_owned(),
            )));
        }
    };
    if raw_bytes.len() > MAX_CRDT_DELTA_BYTES {
        return Ok(Err(CollabError::PayloadTooLarge(format!(
            "CRDT update exceeds maximum size of {MAX_CRDT_DELTA_BYTES} bytes."
        ))));
    }
    if let Err(err) = Update::decode_v1(&raw_bytes) {
        return Ok(Err(CollabError::InvalidDelta(format!(
            "Malformed Yjs v1 update payload: {err}"
        ))));
    }

    let page_id = page.id;
    let pid = page.id as i64;
    let actor_id_i64 = actor.id as i64;
    let now: Timestamp = laravel::now().into();

    let tx_outcome: Result<
        (
            Page,
            Vec<u8>,
            String,
            bool,
            Option<String>,
            Value,
            Vec<crate::http::handlers::page_synced_blocks::SyncedBlockPropagation>,
        ),
        CollabError,
    > = db::transaction(async |_| {
        db::query!("SELECT id FROM pages WHERE id = {pid} FOR UPDATE")
            .select_as::<IdRow>()
            .await?;

        let Some(current) = Page::find(page_id).await? else {
            return Ok(Err(CollabError::NotFound));
        };
        if current.is_deleted() {
            return Ok(Err(CollabError::NotFound));
        }

        let access = PagePolicy::update(actor, &current).await?;
        if access != Access::allow() {
            let can_view = PagePolicy::view(actor, &current).await? == Access::allow();
            return Ok(Err(if can_view {
                CollabError::Forbidden(
                    if current.is_locked || current.is_archived() {
                        "Page is locked or archived."
                    } else {
                        "You do not have permission to edit this page."
                    }
                    .to_owned(),
                )
            } else {
                CollabError::NotFound
            }));
        }
        if current.is_locked || current.archived_at.is_some() {
            return Ok(Err(CollabError::Forbidden("Page is locked or archived.".to_owned())));
        }

        let space = current.resolve_space().await?;
        if space_requires_change_requests(&space) {
            return Ok(Err(CollabError::ChangeRequestRequired));
        }

        let base_bytes = match load_page_crdt_bytes(page_id).await? {
            Some(b) => b,
            None => tiptap_json_to_yrs_bytes(&current.content_json)
                .map_err(|msg| laravel::abort_with(500, format!("Failed to seed CRDT state: {msg}")))?,
        };

        let ydoc = doc_from_state_bytes(&base_bytes)
            .map_err(|msg| laravel::abort_with(500, format!("Corrupt stored CRDT state: {msg}")))?;
        let before_sv = ydoc.transact().state_vector();
        let already_unmerged = has_unmerged_changes(&ydoc);

        {
            let client_update = match Update::decode_v1(&raw_bytes) {
                Ok(u) => u,
                Err(err) => {
                    return Ok(Err(CollabError::InvalidDelta(format!(
                        "Malformed Yjs v1 update payload: {err}"
                    ))));
                }
            };
            let mut txn = ydoc.transact_mut();
            if let Err(err) = txn.apply_update(client_update) {
                return Ok(Err(CollabError::InvalidDelta(format!(
                    "Failed to merge Yjs update: {err}"
                ))));
            }
        }
        if !already_unmerged && has_unmerged_changes(&ydoc) {
            return Ok(Err(CollabError::StaleHistory));
        }

        let raw_doc = doc_to_tiptap_json(&ydoc);
        if let Err(err) = verify_no_forged_suggestion_marks(&current.content_json, &raw_doc, actor.id) {
            return Ok(Err(err));
        }

        let mut clean_doc = tiptap::sanitize_doc_for_page(&raw_doc);
        let propagations = crate::http::handlers::page_synced_blocks::sanitize_and_propagate_on_page_save(
            actor,
            &current,
            &mut clean_doc,
        )
        .await?;

        let (final_crdt_bytes, broadcast_bytes, state_vector_b64, resync_required, canonical_state_b64) = if clean_doc
            != raw_doc
        {
            let canonical = tiptap_json_to_yrs_bytes(&clean_doc)
                .map_err(|msg| laravel::abort_with(500, format!("Failed to rebuild canonical CRDT state: {msg}")))?;
            let canonical_doc = doc_from_state_bytes(&canonical)
                .map_err(|msg| laravel::abort_with(500, format!("Failed to read canonical CRDT state: {msg}")))?;
            let sv_b64 = encode_state_vector_b64(&canonical_doc);
            let canonical_b64 = BASE64.encode(&canonical);
            (canonical.clone(), canonical, sv_b64, true, Some(canonical_b64))
        } else {
            let full = encode_full_state(&ydoc);
            let delta = ydoc.transact().encode_diff_v1(&before_sv);
            let sv_b64 = encode_state_vector_b64(&ydoc);
            (full, delta, sv_b64, false, None)
        };

        let content_html = tiptap::to_clean_html("", &clean_doc, true, &HashMap::new());
        let content_stripped = tiptap::extract_text(&clean_doc);
        let stripped = Some(content_stripped.as_str());
        let prev_doc = current.content_json.clone();

        if let Some(reason) = collab_snapshot_reason_for(&current, &content_stripped, now).await? {
            docs::snapshot(&current, actor.id, reason).await?;
        }

        db::query!(
            "UPDATE pages
                 SET content_crdt = {final_crdt_bytes},
                     crdt_updated_at = {now},
                     content_json = {clean_doc},
                     content_html = {content_html},
                     content_stripped = {stripped},
                     content_version = content_version + 1,
                     updated_by_id = {actor_id_i64},
                     updated_at = {now}
                 WHERE id = {pid}"
        )
        .update()
        .await?;

        let refreshed = Page::find_or_fail(page_id).await?;
        docs::sync_page_logs(&refreshed, &clean_doc, actor.id).await?;

        Ok(Ok((
            refreshed,
            broadcast_bytes,
            state_vector_b64,
            resync_required,
            canonical_state_b64,
            prev_doc,
            propagations,
        )))
    })
    .await?;

    let (
        mut refreshed,
        broadcast_bytes,
        state_vector_b64,
        resync_required,
        canonical_state_b64,
        prev_doc,
        propagations,
    ) = match tx_outcome {
        Ok(data) => data,
        Err(err) => return Ok(Err(err)),
    };

    crate::http::handlers::page_synced_blocks::emit_synced_block_propagations(&propagations).await;

    if refreshed.content_json != prev_doc {
        docs::on_page_content_or_title_changed(&mut refreshed, actor.id).await?;
    }

    let _ = broadcast::event(PageCrdtDeltaBroadcast {
        page_id: refreshed.id,
        actor_id: actor.id,
        actor_name: actor.name.clone(),
        update_b64: BASE64.encode(&broadcast_bytes),
        content_version: refreshed.content_version,
        updated_at: refreshed.updated_at,
        reset: resync_required,
    })
    .to_others()
    .await;

    Ok(Ok(PageDeltaOutcome {
        content_version: refreshed.content_version,
        state_vector_b64,
        updated_at: refreshed.updated_at,
        resync_required,
        canonical_state_b64,
    }))
}

fn find_heading_section_span(children: &[Value], heading_anchor_or_text: &str) -> Option<(usize, usize, bool)> {
    let raw_query = heading_anchor_or_text.trim().trim_start_matches('#');
    if raw_query.is_empty() {
        return None;
    }
    let target_slug = tiptap::heading_slug(raw_query);
    let mut slug_counts: HashMap<String, usize> = HashMap::new();

    for (idx, node) in children.iter().enumerate() {
        if node.get("type").and_then(Value::as_str) != Some("heading") {
            continue;
        }
        let level = node
            .get("attrs")
            .and_then(|a| a.get("level"))
            .and_then(|v| v.as_u64().or_else(|| v.as_i64().map(|i| i.max(1) as u64)))
            .unwrap_or(1)
            .clamp(1, 6);
        let text = tiptap::extract_text(node);
        let base_slug = tiptap::heading_slug(&text);
        let count = slug_counts.entry(base_slug.clone()).or_insert(0);
        *count += 1;
        let unique_slug = if *count == 1 {
            base_slug.clone()
        } else {
            format!("{base_slug}-{count}")
        };

        let matched = unique_slug == raw_query.to_ascii_lowercase()
            || base_slug == target_slug
            || text.trim().eq_ignore_ascii_case(raw_query);

        if matched {
            let mut end_idx = children.len();
            for (next_idx, next_node) in children.iter().enumerate().skip(idx + 1) {
                if next_node.get("type").and_then(Value::as_str) == Some("heading") {
                    let next_level = next_node
                        .get("attrs")
                        .and_then(|a| a.get("level"))
                        .and_then(|v| v.as_u64().or_else(|| v.as_i64().map(|i| i.max(1) as u64)))
                        .unwrap_or(1)
                        .clamp(1, 6);
                    if next_level <= level {
                        end_idx = next_idx;
                        break;
                    }
                }
            }
            return Some((idx, end_idx, true));
        }
    }
    None
}

/// Computes a sanitized TipTap document preview for a targeted heading-section patch
/// without mutating the live page or CRDT state.
pub fn preview_section_patch(
    current_doc: &Value,
    heading_anchor_or_text: &str,
    replacement_blocks: &[Value],
    create_if_missing: bool,
) -> Result<Value, SectionPatchError> {
    let target = heading_anchor_or_text.trim();
    if target.is_empty() {
        return Err(SectionPatchError::Validation(
            "Target heading anchor or text cannot be empty.".to_owned(),
        ));
    }

    let wrapped_replacement = json!({
        "type": "doc",
        "content": replacement_blocks,
    });
    let sanitized_wrapper = tiptap::sanitize_doc_for_page(&wrapped_replacement);
    let sanitized_blocks: Vec<Value> = if replacement_blocks.is_empty() {
        Vec::new()
    } else {
        sanitized_wrapper
            .get("content")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };

    let mut top_children = current_doc
        .get("content")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let (replace_start, replace_end, blocks_to_insert) =
        if let Some((heading_idx, section_end, _)) = find_heading_section_span(&top_children, target) {
            let starts_with_heading = sanitized_blocks
                .first()
                .and_then(|n| n.get("type"))
                .and_then(Value::as_str)
                == Some("heading");
            if starts_with_heading {
                (heading_idx, section_end, sanitized_blocks)
            } else {
                (heading_idx + 1, section_end, sanitized_blocks)
            }
        } else if create_if_missing {
            let mut appended = Vec::with_capacity(sanitized_blocks.len() + 1);
            let starts_with_heading = sanitized_blocks
                .first()
                .and_then(|n| n.get("type"))
                .and_then(Value::as_str)
                == Some("heading");
            if !starts_with_heading {
                appended.push(json!({
                    "type": "heading",
                    "attrs": { "level": 2 },
                    "content": [{ "type": "text", "text": target.trim_start_matches('#') }],
                }));
            }
            appended.extend(sanitized_blocks);
            (top_children.len(), top_children.len(), appended)
        } else {
            return Err(SectionPatchError::SectionNotFound(format!(
                "Heading section '{target}' was not found."
            )));
        };

    let clamped_start = replace_start.min(top_children.len());
    let clamped_end = replace_end.min(top_children.len());
    top_children.splice(clamped_start..clamped_end, blocks_to_insert);
    if top_children.is_empty() {
        top_children.push(json!({ "type": "paragraph" }));
    }

    Ok(tiptap::sanitize_doc_for_page(&json!({
        "type": "doc",
        "content": top_children,
    })))
}

/// Applies a targeted heading-section patch directly inside the `XmlFragment("prosemirror")`
/// CRDT tree so sibling sections remain untouched and concurrent human edits merge cleanly.
pub async fn apply_section_patch(
    page: &Page,
    actor: &User,
    heading_anchor_or_text: &str,
    replacement_blocks: &[Value],
    create_if_missing: bool,
) -> laravel::Result<Result<Page, SectionPatchError>> {
    let target = heading_anchor_or_text.trim();
    if target.is_empty() {
        return Ok(Err(SectionPatchError::Validation(
            "Target heading anchor or text cannot be empty.".to_owned(),
        )));
    }

    let wrapped_replacement = json!({
        "type": "doc",
        "content": replacement_blocks,
    });
    let sanitized_wrapper = tiptap::sanitize_doc_for_page(&wrapped_replacement);
    let sanitized_blocks: Vec<Value> = if replacement_blocks.is_empty() {
        Vec::new()
    } else {
        sanitized_wrapper
            .get("content")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };

    let page_id = page.id;
    let pid = page.id as i64;
    let actor_id_i64 = actor.id as i64;
    let now: Timestamp = laravel::now().into();

    let tx_outcome: Result<
        (
            Page,
            Vec<u8>,
            bool,
            Value,
            Vec<crate::http::handlers::page_synced_blocks::SyncedBlockPropagation>,
        ),
        SectionPatchError,
    > = db::transaction(async |_| {
        db::query!("SELECT id FROM pages WHERE id = {pid} FOR UPDATE")
            .select_as::<IdRow>()
            .await?;

        let Some(current) = Page::find(page_id).await? else {
            return Ok(Err(SectionPatchError::NotFound));
        };
        if current.is_deleted() {
            return Ok(Err(SectionPatchError::NotFound));
        }

        if PagePolicy::update(actor, &current).await? != Access::allow() {
            let can_view = PagePolicy::view(actor, &current).await? == Access::allow();
            return Ok(Err(if can_view {
                SectionPatchError::Forbidden("You do not have permission to edit this page.".to_owned())
            } else {
                SectionPatchError::NotFound
            }));
        }
        if current.is_locked || current.is_archived() {
            return Ok(Err(SectionPatchError::Forbidden(
                "Page is locked or archived.".to_owned(),
            )));
        }

        let space = current.resolve_space().await?;
        if space_requires_change_requests(&space) {
            return Ok(Err(SectionPatchError::ChangeRequestRequired));
        }

        let base_bytes = match load_page_crdt_bytes(page_id).await? {
            Some(b) => b,
            None => tiptap_json_to_yrs_bytes(&current.content_json)
                .map_err(|msg| laravel::abort_with(500, format!("Failed to seed CRDT state: {msg}")))?,
        };
        let ydoc = doc_from_state_bytes(&base_bytes)
            .map_err(|msg| laravel::abort_with(500, format!("Corrupt CRDT state: {msg}")))?;

        let current_doc = doc_to_tiptap_json(&ydoc);
        let top_children = current_doc
            .get("content")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let (replace_start, replace_end, blocks_to_insert) =
            if let Some((heading_idx, section_end, _)) = find_heading_section_span(&top_children, target) {
                let starts_with_heading = sanitized_blocks
                    .first()
                    .and_then(|n| n.get("type"))
                    .and_then(Value::as_str)
                    == Some("heading");
                if starts_with_heading {
                    (heading_idx, section_end, sanitized_blocks.clone())
                } else {
                    (heading_idx + 1, section_end, sanitized_blocks.clone())
                }
            } else if create_if_missing {
                let mut appended = Vec::with_capacity(sanitized_blocks.len() + 1);
                let starts_with_heading = sanitized_blocks
                    .first()
                    .and_then(|n| n.get("type"))
                    .and_then(Value::as_str)
                    == Some("heading");
                if !starts_with_heading {
                    appended.push(json!({
                        "type": "heading",
                        "attrs": { "level": 2 },
                        "content": [{ "type": "text", "text": target.trim_start_matches('#') }],
                    }));
                }
                appended.extend(sanitized_blocks.clone());
                (top_children.len(), top_children.len(), appended)
            } else {
                return Ok(Err(SectionPatchError::SectionNotFound(format!(
                    "Heading section '{target}' was not found."
                ))));
            };

        let before_sv = ydoc.transact().state_vector();
        {
            let mut txn = ydoc.transact_mut();
            let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
            let frag_len = frag.len(&txn) as usize;
            let clamped_start = replace_start.min(frag_len);
            let clamped_end = replace_end.min(frag_len);
            let remove_len = clamped_end.saturating_sub(clamped_start) as u32;
            if remove_len > 0 {
                frag.remove_range(&mut txn, clamped_start as u32, remove_len);
            }
            for (offset, block) in blocks_to_insert.iter().enumerate() {
                insert_tiptap_node_into_fragment(&mut txn, &frag, (clamped_start + offset) as u32, block)
                    .map_err(|msg| laravel::abort_with(422, format!("Failed to encode replacement block: {msg}")))?;
            }
        }

        let delta_bytes = ydoc.transact().encode_diff_v1(&before_sv);
        let full_bytes = encode_full_state(&ydoc);
        let raw_doc = doc_to_tiptap_json(&ydoc);
        let mut clean_doc = tiptap::sanitize_doc_for_page(&raw_doc);
        let propagations = crate::http::handlers::page_synced_blocks::sanitize_and_propagate_on_page_save(
            actor,
            &current,
            &mut clean_doc,
        )
        .await?;

        let broadcast_reset = clean_doc != raw_doc;
        let final_crdt_bytes = if broadcast_reset {
            tiptap_json_to_yrs_bytes(&clean_doc)
                .map_err(|msg| laravel::abort_with(500, format!("Failed to encode CRDT state: {msg}")))?
        } else {
            full_bytes
        };

        let content_html = tiptap::to_clean_html("", &clean_doc, true, &HashMap::new());
        let content_stripped = tiptap::extract_text(&clean_doc);
        let stripped = Some(content_stripped.as_str());
        let prev_doc = current.content_json.clone();

        docs::snapshot(&current, actor.id, PageVersionReason::Manual).await?;

        db::query!(
            "UPDATE pages
             SET content_crdt = {final_crdt_bytes},
                 crdt_updated_at = {now},
                 content_json = {clean_doc},
                 content_html = {content_html},
                 content_stripped = {stripped},
                 content_version = content_version + 1,
                 updated_by_id = {actor_id_i64},
                 updated_at = {now}
             WHERE id = {pid}"
        )
        .update()
        .await?;

        let refreshed = Page::find_or_fail(page_id).await?;
        docs::sync_page_logs(&refreshed, &clean_doc, actor.id).await?;

        let broadcast_bytes = if broadcast_reset { final_crdt_bytes } else { delta_bytes };

        Ok(Ok((
            refreshed,
            broadcast_bytes,
            broadcast_reset,
            prev_doc,
            propagations,
        )))
    })
    .await?;

    let (mut refreshed, broadcast_bytes, broadcast_reset, prev_doc, propagations) = match tx_outcome {
        Ok(res) => res,
        Err(err) => return Ok(Err(err)),
    };

    crate::http::handlers::page_synced_blocks::emit_synced_block_propagations(&propagations).await;

    if refreshed.content_json != prev_doc {
        docs::on_page_content_or_title_changed(&mut refreshed, actor.id).await?;
    }

    let _ = broadcast::event(PageCrdtDeltaBroadcast {
        page_id: refreshed.id,
        actor_id: actor.id,
        actor_name: actor.name.clone(),
        update_b64: BASE64.encode(&broadcast_bytes),
        content_version: refreshed.content_version,
        updated_at: refreshed.updated_at,
        reset: broadcast_reset,
    })
    .to_others()
    .await;

    Ok(Ok(refreshed))
}

fn marks_equal(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a.and_then(Value::as_array), b.and_then(Value::as_array)) {
        (None, None) => true,
        (Some(x), None) | (None, Some(x)) => x.is_empty(),
        (Some(x), Some(y)) => x == y,
    }
}

pub(crate) fn merge_adjacent_text_nodes(nodes: Vec<Value>) -> Vec<Value> {
    let mut merged: Vec<Value> = Vec::with_capacity(nodes.len());
    for node in nodes {
        let is_text = node.get("type").and_then(Value::as_str) == Some("text");
        if is_text
            && let Some(last) = merged.last_mut()
            && last.get("type").and_then(Value::as_str) == Some("text")
            && marks_equal(last.get("marks"), node.get("marks"))
        {
            let prev_txt = last.get("text").and_then(Value::as_str).unwrap_or_default();
            let add_txt = node.get("text").and_then(Value::as_str).unwrap_or_default();
            let combined = format!("{prev_txt}{add_txt}");
            if let Some(obj) = last.as_object_mut() {
                obj.insert("text".to_owned(), Value::String(combined));
            }
            continue;
        }
        merged.push(node);
    }
    merged
}

fn mark_matches_suggestion(mark: &Value, suggestion_ids: &HashSet<String>, expected_type: &str) -> bool {
    mark.get("type").and_then(Value::as_str) == Some(expected_type)
        && mark
            .get("attrs")
            .and_then(|a| a.get("suggestion_id"))
            .and_then(Value::as_str)
            .is_some_and(|sid| suggestion_ids.contains(sid))
}

/// Resolves one or more `suggestion_id`s in TipTap JSON according to `decision`:
/// - `Accept`: unwraps `suggestionInsert` marks and drops `suggestionDelete` text.
/// - `Reject`: drops `suggestionInsert` text and unwraps `suggestionDelete` marks.
pub fn apply_suggestion_decision_to_doc(doc: &Value, suggestion_id: &str, decision: SuggestionDecision) -> Value {
    let mut ids = HashSet::new();
    ids.insert(suggestion_id.to_owned());
    transform_suggestions_in_node(doc, &ids, decision).unwrap_or_else(tiptap::empty_doc)
}

fn transform_suggestions_in_node(
    node: &Value,
    suggestion_ids: &HashSet<String>,
    decision: SuggestionDecision,
) -> Option<Value> {
    let obj = node.as_object()?;
    let node_type = obj.get("type").and_then(Value::as_str)?;

    if node_type == "text" {
        let text = obj.get("text").and_then(Value::as_str).unwrap_or_default();
        if text.is_empty() {
            return None;
        }
        let marks = obj.get("marks").and_then(Value::as_array);
        if let Some(marks_arr) = marks {
            let has_insert = marks_arr
                .iter()
                .any(|m| mark_matches_suggestion(m, suggestion_ids, "suggestionInsert"));
            let has_delete = marks_arr
                .iter()
                .any(|m| mark_matches_suggestion(m, suggestion_ids, "suggestionDelete"));

            match decision {
                SuggestionDecision::Accept if has_delete => return None,
                SuggestionDecision::Reject if has_insert => return None,
                _ => {}
            }

            let target_unwrap = match decision {
                SuggestionDecision::Accept => "suggestionInsert",
                SuggestionDecision::Reject => "suggestionDelete",
            };
            let remaining_marks: Vec<Value> = marks_arr
                .iter()
                .filter(|m| !mark_matches_suggestion(m, suggestion_ids, target_unwrap))
                .cloned()
                .collect();

            let mut out = obj.clone();
            if remaining_marks.is_empty() {
                out.remove("marks");
            } else {
                out.insert("marks".to_owned(), Value::Array(remaining_marks));
            }
            return Some(Value::Object(out));
        }
        return Some(node.clone());
    }

    let mut out = obj.clone();
    if let Some(children) = obj.get("content").and_then(Value::as_array) {
        let transformed: Vec<Value> = children
            .iter()
            .filter_map(|child| transform_suggestions_in_node(child, suggestion_ids, decision))
            .collect();
        let merged = merge_adjacent_text_nodes(transformed);
        if merged.is_empty() {
            if node_type == "doc" {
                out.insert("content".to_owned(), json!([{ "type": "paragraph" }]));
            } else {
                out.remove("content");
            }
        } else {
            out.insert("content".to_owned(), Value::Array(merged));
        }
    }
    Some(Value::Object(out))
}

fn collect_suggestion_authors_by_id(node: &Value, out: &mut HashMap<String, Option<u64>>) {
    if node.get("type").and_then(Value::as_str) == Some("text")
        && let Some(marks) = node.get("marks").and_then(Value::as_array)
    {
        for mark in marks {
            if matches!(
                mark.get("type").and_then(Value::as_str),
                Some("suggestionInsert" | "suggestionDelete")
            ) && let Some(attrs) = mark.get("attrs").and_then(Value::as_object)
                && let Some(sid) = attrs.get("suggestion_id").and_then(Value::as_str)
            {
                let aid = attrs
                    .get("author_id")
                    .and_then(|v| v.as_u64().or_else(|| v.as_i64().and_then(|i| u64::try_from(i).ok())));
                out.entry(sid.to_owned()).or_insert(aid);
            }
        }
    }
    if let Some(children) = node.get("content").and_then(Value::as_array) {
        for child in children {
            collect_suggestion_authors_by_id(child, out);
        }
    }
}

fn normalize_doc_for_structural_eq(doc: &Value) -> Value {
    fn norm(node: &Value) -> Option<Value> {
        let obj = node.as_object()?;
        let node_type = obj.get("type").and_then(Value::as_str)?;
        if node_type == "text" {
            let text = obj.get("text").and_then(Value::as_str).unwrap_or_default();
            if text.is_empty() {
                return None;
            }
            let mut out = Map::new();
            out.insert("type".to_owned(), Value::String("text".to_owned()));
            out.insert("text".to_owned(), Value::String(text.to_owned()));
            if let Some(marks) = obj.get("marks").and_then(Value::as_array)
                && !marks.is_empty()
            {
                out.insert("marks".to_owned(), Value::Array(marks.clone()));
            }
            return Some(Value::Object(out));
        }
        let mut out = obj.clone();
        if let Some(children) = obj.get("content").and_then(Value::as_array) {
            let normalized: Vec<Value> = children.iter().filter_map(norm).collect();
            let merged = merge_adjacent_text_nodes(normalized);
            if merged.is_empty() {
                if node_type == "doc" {
                    out.insert("content".to_owned(), json!([{ "type": "paragraph" }]));
                } else {
                    out.remove("content");
                }
            } else {
                out.insert("content".to_owned(), Value::Array(merged));
            }
        }
        Some(Value::Object(out))
    }
    norm(doc).unwrap_or_else(tiptap::empty_doc)
}

/// Allows `Comment`-capable users (and editors) to propose `suggestionInsert` / `suggestionDelete`
/// marks without altering any non-suggestion content in the live page.
pub async fn propose_suggestion(
    page: &Page,
    actor: &User,
    expected_version: i32,
    proposed_content_json: &Value,
) -> laravel::Result<Result<SuggestionMutationOutcome, CollabError>> {
    if proposed_content_json.get("type").and_then(Value::as_str) != Some("doc") {
        return Ok(Err(CollabError::InvalidDelta(
            "proposed_content_json must be a TipTap document.".to_owned(),
        )));
    }

    let page_id = page.id;
    let pid = page.id as i64;
    let actor_id_i64 = actor.id as i64;
    let now: Timestamp = laravel::now().into();

    let tx_outcome: Result<(Page, Vec<u8>, Value), CollabError> = db::transaction(async |_| {
        db::query!("SELECT id FROM pages WHERE id = {pid} FOR UPDATE")
            .select_as::<IdRow>()
            .await?;

        let Some(current) = Page::find(page_id).await? else {
            return Ok(Err(CollabError::NotFound));
        };
        if current.is_deleted() {
            return Ok(Err(CollabError::NotFound));
        }

        let access = docs_permissions::effective_access_summary(actor, &current).await?;
        if !access.viewable {
            return Ok(Err(CollabError::NotFound));
        }
        if current.is_locked || current.is_archived() {
            return Ok(Err(CollabError::Forbidden("Page is locked or archived.".to_owned())));
        }
        if !access.commentable && !access.editable {
            return Ok(Err(CollabError::Forbidden(
                "You do not have permission to propose suggestions on this page.".to_owned(),
            )));
        }

        let space = current.resolve_space().await?;
        if space_requires_change_requests(&space) {
            return Ok(Err(CollabError::ChangeRequestRequired));
        }

        if current.content_version != expected_version {
            return Ok(Err(CollabError::Conflict(ContentConflictPayload {
                conflict: true,
                current_version: current.content_version,
                current_title: current.title.clone(),
                current_content_json: current.content_json.clone(),
            })));
        }

        if let Err(err) = verify_no_forged_suggestion_marks(&current.content_json, proposed_content_json, actor.id) {
            return Ok(Err(err));
        }

        let mut base_authors = HashMap::new();
        let mut next_authors = HashMap::new();
        collect_suggestion_authors_by_id(&current.content_json, &mut base_authors);
        collect_suggestion_authors_by_id(proposed_content_json, &mut next_authors);

        // The actor's own suggestions, pending or new: only their author may extend, trim or withdraw them.
        let mut own_ids: HashSet<String> = base_authors
            .iter()
            .filter(|(_, author)| **author == Some(actor.id))
            .map(|(sid, _)| sid.clone())
            .collect();
        for (sid, author_opt) in &next_authors {
            match base_authors.get(sid) {
                None => {
                    if *author_opt != Some(actor.id) {
                        return Ok(Err(CollabError::Forbidden(
                            "New suggestions must carry your user author_id.".to_owned(),
                        )));
                    }
                    own_ids.insert(sid.clone());
                }
                Some(existing_author) => {
                    if *existing_author != *author_opt {
                        return Ok(Err(CollabError::Forbidden(
                            "Cannot alter author_id of an existing suggestion.".to_owned(),
                        )));
                    }
                }
            }
        }

        let mut guarded = proposed_content_json.clone();
        guard_synced_blocks_on_write(&current.content_json, &mut guarded, current.organization_id, actor).await?;
        let sanitized_proposed = tiptap::sanitize_doc_for_page(&guarded);

        // Without the actor's own suggestions, the proposal and the current page must be the same
        // document (no silent edits to the text or to other people's suggestions by commenters).
        let without_own = |doc: &Value| {
            let rest = transform_suggestions_in_node(doc, &own_ids, SuggestionDecision::Reject)
                .unwrap_or_else(tiptap::empty_doc);
            normalize_doc_for_structural_eq(&rest)
        };
        let base_sanitized = tiptap::sanitize_doc_for_page(&current.content_json);
        if without_own(&sanitized_proposed) != without_own(&base_sanitized) {
            return Ok(Err(CollabError::Forbidden(
                "Suggestions may only add suggestionInsert or suggestionDelete marks without modifying underlying text."
                    .to_owned(),
            )));
        }

        let crdt_bytes = sync_crdt_from_doc(page_id, &sanitized_proposed).await?;
        let content_html = tiptap::to_clean_html("", &sanitized_proposed, true, &HashMap::new());
        let content_stripped = tiptap::extract_text(&sanitized_proposed);
        let stripped = Some(content_stripped.as_str());
        let prev_doc = current.content_json.clone();

        db::query!(
            "UPDATE pages
             SET content_json = {sanitized_proposed},
                 content_html = {content_html},
                 content_stripped = {stripped},
                 content_version = content_version + 1,
                 updated_by_id = {actor_id_i64},
                 updated_at = {now}
             WHERE id = {pid}"
        )
        .update()
        .await?;

        let refreshed = Page::find_or_fail(page_id).await?;
        docs::sync_page_logs(&refreshed, &sanitized_proposed, actor.id).await?;
        Ok(Ok((refreshed, crdt_bytes, prev_doc)))
    })
    .await?;

    let (mut refreshed, crdt_bytes, prev_doc) = match tx_outcome {
        Ok(res) => res,
        Err(err) => return Ok(Err(err)),
    };

    if refreshed.content_json != prev_doc {
        docs::on_page_content_or_title_changed(&mut refreshed, actor.id).await?;
    }

    let ydoc = doc_from_state_bytes(&crdt_bytes)
        .map_err(|msg| laravel::abort_with(500, format!("Corrupt CRDT state after proposal: {msg}")))?;
    let state_vector_b64 = encode_state_vector_b64(&ydoc);

    let _ = broadcast::event(PageCrdtDeltaBroadcast {
        page_id: refreshed.id,
        actor_id: actor.id,
        actor_name: actor.name.clone(),
        update_b64: BASE64.encode(&crdt_bytes),
        content_version: refreshed.content_version,
        updated_at: refreshed.updated_at,
        reset: true,
    })
    .to_others()
    .await;
    docs::broadcast_content(&refreshed, actor).await;

    Ok(Ok(SuggestionMutationOutcome {
        content_version: refreshed.content_version,
        content_json: refreshed.content_json,
        state_vector_b64,
        updated_at: refreshed.updated_at,
    }))
}

/// Applies a decision to every run it covers and drops blocks the decision leaves empty.
/// Returns whether any text was removed below `frag`.
fn apply_suggestion_decision_in_xml_fragment(
    txn: &mut yrs::TransactionMut<'_>,
    frag: &XmlFragmentRef,
    suggestion_id: &str,
    decision: SuggestionDecision,
) -> bool {
    let children: Vec<XmlOut> = frag.children(txn).collect();
    let mut removed_any = false;
    for (index, child) in children.into_iter().enumerate().rev() {
        match child {
            XmlOut::Element(el) => {
                let as_frag: &XmlFragmentRef = el.as_ref();
                if apply_suggestion_decision_in_xml_fragment(txn, as_frag, suggestion_id, decision) {
                    removed_any = true;
                    // Table cells stay so rows keep their shape.
                    let keep = matches!(el.tag().as_ref(), "tableCell" | "tableHeader");
                    if !keep && is_blank_fragment(txn, as_frag) {
                        frag.remove_range(txn, index as u32, 1);
                    }
                }
            }
            XmlOut::Fragment(nested) => {
                removed_any |= apply_suggestion_decision_in_xml_fragment(txn, &nested, suggestion_id, decision);
            }
            XmlOut::Text(txt) => {
                removed_any |= apply_suggestion_decision_in_xml_text(txn, &txt, suggestion_id, decision);
            }
        }
    }
    removed_any
}

/// Only empty text is left: no words and no inline or nested nodes.
fn is_blank_fragment<T: ReadTxn>(txn: &T, frag: &XmlFragmentRef) -> bool {
    frag.children(txn)
        .all(|child| matches!(child, XmlOut::Text(txt) if txt.len(txn) == 0))
}

enum TextPatchOp {
    Remove { offset: u32, len: u32 },
    ClearAttrs { offset: u32, len: u32, keys: Vec<Arc<str>> },
}

fn apply_suggestion_decision_in_xml_text(
    txn: &mut yrs::TransactionMut<'_>,
    txt: &XmlTextRef,
    suggestion_id: &str,
    decision: SuggestionDecision,
) -> bool {
    let mut ops = Vec::new();
    let mut offset: u32 = 0;

    for diff in txt.diff(txn, YChange::identity) {
        let utf16_len: u32 = match &diff.insert {
            Out::Any(Any::String(s)) => s.encode_utf16().count() as u32,
            _ => 1,
        };
        if let Some(attrs) = diff.attributes {
            let mut matched_insert_keys: Vec<Arc<str>> = Vec::new();
            let mut matched_delete_keys: Vec<Arc<str>> = Vec::new();
            for (raw_key, val) in attrs.iter() {
                let mark_type = strip_yattr_mark_suffix(raw_key.as_ref());
                let sid_matches = match val {
                    Any::Map(m) => m
                        .get("suggestion_id")
                        .and_then(|v| match v {
                            Any::String(s) => Some(s.as_ref()),
                            _ => None,
                        })
                        .is_some_and(|s| s == suggestion_id),
                    _ => false,
                };
                if sid_matches {
                    if mark_type == "suggestionInsert" {
                        matched_insert_keys.push(raw_key.clone());
                    } else if mark_type == "suggestionDelete" {
                        matched_delete_keys.push(raw_key.clone());
                    }
                }
            }

            match decision {
                SuggestionDecision::Accept => {
                    if !matched_delete_keys.is_empty() {
                        ops.push(TextPatchOp::Remove { offset, len: utf16_len });
                    } else if !matched_insert_keys.is_empty() {
                        ops.push(TextPatchOp::ClearAttrs {
                            offset,
                            len: utf16_len,
                            keys: matched_insert_keys,
                        });
                    }
                }
                SuggestionDecision::Reject => {
                    if !matched_insert_keys.is_empty() {
                        ops.push(TextPatchOp::Remove { offset, len: utf16_len });
                    } else if !matched_delete_keys.is_empty() {
                        ops.push(TextPatchOp::ClearAttrs {
                            offset,
                            len: utf16_len,
                            keys: matched_delete_keys,
                        });
                    }
                }
            }
        }
        offset += utf16_len;
    }

    let removes = ops
        .iter()
        .any(|op| matches!(op, TextPatchOp::Remove { len, .. } if *len > 0));
    for op in ops.into_iter().rev() {
        match op {
            TextPatchOp::Remove { offset, len } if len > 0 => {
                txt.remove_range(txn, offset, len);
            }
            TextPatchOp::ClearAttrs { offset, len, keys } if len > 0 => {
                let mut clear = Attrs::new();
                for k in keys {
                    clear.insert(k, Any::Null);
                }
                txt.format(txn, offset, len, clear);
            }
            _ => {}
        }
    }
    removes
}

/// Accepts or rejects a suggestion (`suggestionInsert` + `suggestionDelete` sharing `suggestion_id`)
/// atomically on `content_crdt` + `content_json`. Restricted to `PagePolicy::update` editors.
pub async fn decide_suggestion(
    page: &Page,
    actor: &User,
    suggestion_id: &str,
    decision: SuggestionDecision,
) -> laravel::Result<Result<SuggestionMutationOutcome, CollabError>> {
    let sid = suggestion_id.trim();
    if !is_valid_suggestion_id(sid) {
        return Ok(Err(CollabError::InvalidDelta("Invalid suggestion_id.".to_owned())));
    }

    let page_id = page.id;
    let pid = page.id as i64;
    let actor_id_i64 = actor.id as i64;
    let now: Timestamp = laravel::now().into();

    let tx_outcome: Result<(Page, Vec<u8>, String, bool, Value), CollabError> = db::transaction(async |_| {
        db::query!("SELECT id FROM pages WHERE id = {pid} FOR UPDATE")
            .select_as::<IdRow>()
            .await?;

        let Some(current) = Page::find(page_id).await? else {
            return Ok(Err(CollabError::NotFound));
        };
        if current.is_deleted() {
            return Ok(Err(CollabError::NotFound));
        }

        if PagePolicy::update(actor, &current).await? != Access::allow() {
            let can_view = PagePolicy::view(actor, &current).await? == Access::allow();
            return Ok(Err(if can_view {
                CollabError::Forbidden("Only page editors can accept or reject suggestions.".to_owned())
            } else {
                CollabError::NotFound
            }));
        }
        if current.is_locked || current.is_archived() {
            return Ok(Err(CollabError::Forbidden("Page is locked or archived.".to_owned())));
        }

        let space = current.resolve_space().await?;
        if space_requires_change_requests(&space) {
            return Ok(Err(CollabError::ChangeRequestRequired));
        }

        let base_bytes = match load_page_crdt_bytes(page_id).await? {
            Some(b) => b,
            None => tiptap_json_to_yrs_bytes(&current.content_json)
                .map_err(|msg| laravel::abort_with(500, format!("Failed to seed CRDT state: {msg}")))?,
        };
        let ydoc = doc_from_state_bytes(&base_bytes)
            .map_err(|msg| laravel::abort_with(500, format!("Corrupt CRDT state: {msg}")))?;
        let before_sv = ydoc.transact().state_vector();

        {
            let mut txn = ydoc.transact_mut();
            let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
            apply_suggestion_decision_in_xml_fragment(&mut txn, &frag, sid, decision);
        }

        let delta_bytes = ydoc.transact().encode_diff_v1(&before_sv);
        let full_bytes = encode_full_state(&ydoc);
        let raw_doc = doc_to_tiptap_json(&ydoc);
        let clean_doc = tiptap::sanitize_doc_for_page(&raw_doc);

        let (final_crdt_bytes, broadcast_bytes, state_vector_b64, broadcast_reset) = if clean_doc != raw_doc {
            let canonical = tiptap_json_to_yrs_bytes(&clean_doc)
                .map_err(|msg| laravel::abort_with(500, format!("Failed to encode CRDT state: {msg}")))?;
            let cdoc = doc_from_state_bytes(&canonical)
                .map_err(|msg| laravel::abort_with(500, format!("Failed to read CRDT state: {msg}")))?;
            (canonical.clone(), canonical, encode_state_vector_b64(&cdoc), true)
        } else {
            (full_bytes, delta_bytes, encode_state_vector_b64(&ydoc), false)
        };

        let content_html = tiptap::to_clean_html("", &clean_doc, true, &HashMap::new());
        let content_stripped = tiptap::extract_text(&clean_doc);
        let stripped = Some(content_stripped.as_str());
        let prev_doc = current.content_json.clone();

        db::query!(
            "UPDATE pages
             SET content_crdt = {final_crdt_bytes},
                 crdt_updated_at = {now},
                 content_json = {clean_doc},
                 content_html = {content_html},
                 content_stripped = {stripped},
                 content_version = content_version + 1,
                 updated_by_id = {actor_id_i64},
                 updated_at = {now}
             WHERE id = {pid}"
        )
        .update()
        .await?;

        let refreshed = Page::find_or_fail(page_id).await?;
        docs::sync_page_logs(&refreshed, &clean_doc, actor.id).await?;
        Ok(Ok((
            refreshed,
            broadcast_bytes,
            state_vector_b64,
            broadcast_reset,
            prev_doc,
        )))
    })
    .await?;

    let (mut refreshed, broadcast_bytes, state_vector_b64, broadcast_reset, prev_doc) = match tx_outcome {
        Ok(res) => res,
        Err(err) => return Ok(Err(err)),
    };

    if refreshed.content_json != prev_doc {
        docs::on_page_content_or_title_changed(&mut refreshed, actor.id).await?;
    }

    let _ = broadcast::event(PageCrdtDeltaBroadcast {
        page_id: refreshed.id,
        actor_id: actor.id,
        actor_name: actor.name.clone(),
        update_b64: BASE64.encode(&broadcast_bytes),
        content_version: refreshed.content_version,
        updated_at: refreshed.updated_at,
        reset: broadcast_reset,
    })
    .to_others()
    .await;

    Ok(Ok(SuggestionMutationOutcome {
        content_version: refreshed.content_version,
        content_json: refreshed.content_json,
        state_vector_b64,
        updated_at: refreshed.updated_at,
    }))
}

/// Ensures `page_change_requests.draft_content_crdt` is seeded and returns the Change Request's
/// isolated CRDT state for authorized viewers.
pub async fn get_change_request_collab_state(
    cr_id: u64,
    viewer: &User,
) -> laravel::Result<Result<ChangeRequestCollabState, CollabError>> {
    let cid = cr_id as i64;
    let Some(cr) = db::query!(
        "SELECT id, organization_id, page_id, status, author_id, draft_content_json, draft_content_crdt, draft_version
         FROM page_change_requests
         WHERE id = {cid}"
    )
    .select_one_as::<ChangeRequestCrdtRow>()
    .await?
    else {
        return Ok(Err(CollabError::NotFound));
    };

    let Some(page) = Page::find(cr.page_id as u64).await? else {
        return Ok(Err(CollabError::NotFound));
    };
    if page.is_deleted() || page.organization_id != cr.organization_id as u64 {
        return Ok(Err(CollabError::NotFound));
    }
    if PagePolicy::view(viewer, &page).await? != Access::allow() {
        return Ok(Err(CollabError::NotFound));
    }

    let can_edit = cr.status == "open"
        && !page.is_locked
        && !page.is_archived()
        && (viewer.id == cr.author_id as u64 || PagePolicy::update(viewer, &page).await? == Access::allow());

    let state_bytes = match cr.draft_content_crdt.filter(|b| !b.is_empty()) {
        Some(bytes) => bytes,
        None => {
            let seeded = tiptap_json_to_yrs_bytes(&cr.draft_content_json)
                .map_err(|msg| laravel::abort_with(500, format!("Failed to seed CR CRDT state: {msg}")))?;
            let now: Timestamp = laravel::now().into();
            db::query!(
                "UPDATE page_change_requests
                 SET draft_content_crdt = {seeded}, updated_at = {now}
                 WHERE id = {cid} AND draft_content_crdt IS NULL"
            )
            .update()
            .await?;
            seeded
        }
    };

    let ydoc = doc_from_state_bytes(&state_bytes)
        .map_err(|msg| laravel::abort_with(500, format!("Corrupt CR CRDT state: {msg}")))?;

    Ok(Ok(ChangeRequestCollabState {
        change_request_id: cr.id as u64,
        page_id: page.id,
        state_b64: BASE64.encode(&state_bytes),
        state_vector_b64: encode_state_vector_b64(&ydoc),
        draft_version: cr.draft_version,
        can_edit,
    }))
}

/// Applies an untrusted client Yjs v1 update to an isolated Change Request draft CRDT room
/// (`page_change_requests.draft_content_crdt`) and broadcasts `ChangeRequestCrdtDeltaBroadcast`.
pub async fn apply_change_request_delta(
    cr_id: u64,
    actor: &User,
    update_b64: &str,
) -> laravel::Result<Result<ChangeRequestDeltaOutcome, CollabError>> {
    let raw_bytes = match BASE64.decode(update_b64.trim()) {
        Ok(b) if !b.is_empty() => b,
        _ => {
            return Ok(Err(CollabError::InvalidDelta(
                "update_b64 must be a non-empty base64-encoded Yjs update.".to_owned(),
            )));
        }
    };
    if raw_bytes.len() > MAX_CRDT_DELTA_BYTES {
        return Ok(Err(CollabError::PayloadTooLarge(format!(
            "CRDT update exceeds maximum size of {MAX_CRDT_DELTA_BYTES} bytes."
        ))));
    }
    if let Err(err) = Update::decode_v1(&raw_bytes) {
        return Ok(Err(CollabError::InvalidDelta(format!(
            "Malformed Yjs v1 update payload: {err}"
        ))));
    }

    let cid = cr_id as i64;
    let now: Timestamp = laravel::now().into();

    let tx_outcome: Result<(ChangeRequestDeltaOutcome, Vec<u8>), CollabError> =
        db::transaction(async |_| {
            let Some(cr) = db::query!(
                "SELECT id, organization_id, page_id, status, author_id, draft_content_json, draft_content_crdt, draft_version
                 FROM page_change_requests
                 WHERE id = {cid}
                 FOR UPDATE"
            )
            .select_one_as::<ChangeRequestCrdtRow>()
            .await?
            else {
                return Ok(Err(CollabError::NotFound));
            };

            let Some(page) = Page::find(cr.page_id as u64).await? else {
                return Ok(Err(CollabError::NotFound));
            };
            if page.is_deleted() || page.organization_id != cr.organization_id as u64 {
                return Ok(Err(CollabError::NotFound));
            }
            if PagePolicy::view(actor, &page).await? != Access::allow() {
                return Ok(Err(CollabError::NotFound));
            }

            if cr.status != "open" {
                return Ok(Err(CollabError::Forbidden(
                    "Only open change requests can be edited.".to_owned(),
                )));
            }
            if page.is_locked || page.is_archived() {
                return Ok(Err(CollabError::Forbidden("Page is locked or archived.".to_owned())));
            }
            if actor.id != cr.author_id as u64 && PagePolicy::update(actor, &page).await? != Access::allow() {
                return Ok(Err(CollabError::Forbidden(
                    "You do not have permission to edit this change request.".to_owned(),
                )));
            }

            let base_bytes = match cr.draft_content_crdt.filter(|b| !b.is_empty()) {
                Some(b) => b,
                None => tiptap_json_to_yrs_bytes(&cr.draft_content_json)
                    .map_err(|msg| laravel::abort_with(500, format!("Failed to seed CR CRDT state: {msg}")))?,
            };
            let ydoc = doc_from_state_bytes(&base_bytes)
                .map_err(|msg| laravel::abort_with(500, format!("Corrupt CR CRDT state: {msg}")))?;
            let before_sv = ydoc.transact().state_vector();
            let already_unmerged = has_unmerged_changes(&ydoc);

            {
                let client_update = match Update::decode_v1(&raw_bytes) {
                    Ok(u) => u,
                    Err(err) => {
                        return Ok(Err(CollabError::InvalidDelta(format!(
                            "Malformed Yjs v1 update payload: {err}"
                        ))));
                    }
                };
                let mut txn = ydoc.transact_mut();
                if let Err(err) = txn.apply_update(client_update) {
                    return Ok(Err(CollabError::InvalidDelta(format!(
                        "Failed to merge CR Yjs update: {err}"
                    ))));
                }
            }
            if !already_unmerged && has_unmerged_changes(&ydoc) {
                return Ok(Err(CollabError::StaleHistory));
            }

            let raw_doc = doc_to_tiptap_json(&ydoc);
            if let Err(err) = verify_no_forged_suggestion_marks(&cr.draft_content_json, &raw_doc, actor.id) {
                return Ok(Err(err));
            }

            let mut guarded_doc = raw_doc.clone();
            let synced_modified =
                guard_synced_blocks_on_write(&cr.draft_content_json, &mut guarded_doc, page.organization_id, actor)
                    .await?;
            let clean_doc = tiptap::sanitize_doc_for_page(&guarded_doc);

            let (final_crdt_bytes, broadcast_bytes, state_vector_b64, resync_required, canonical_state_b64) =
                if synced_modified || clean_doc != raw_doc {
                    let canonical = tiptap_json_to_yrs_bytes(&clean_doc)
                        .map_err(|msg| laravel::abort_with(500, format!("Failed to rebuild CR CRDT state: {msg}")))?;
                    let cdoc = doc_from_state_bytes(&canonical)
                        .map_err(|msg| laravel::abort_with(500, format!("Failed to read CR CRDT state: {msg}")))?;
                    let sv_b64 = encode_state_vector_b64(&cdoc);
                    let canonical_b64 = BASE64.encode(&canonical);
                    (canonical.clone(), canonical, sv_b64, true, Some(canonical_b64))
                } else {
                    let full = encode_full_state(&ydoc);
                    let delta = ydoc.transact().encode_diff_v1(&before_sv);
                    let sv_b64 = encode_state_vector_b64(&ydoc);
                    (full, delta, sv_b64, false, None)
                };

            let updated = db::query!(
                "UPDATE page_change_requests
                 SET draft_content_json = {clean_doc},
                     draft_content_crdt = {final_crdt_bytes},
                     draft_version = draft_version + 1,
                     updated_at = {now}
                 WHERE id = {cid}
                 RETURNING draft_version"
            )
            .update_returning_as::<DraftVersionRow>()
            .await?
            .or_abort(500)?;

            Ok(Ok((
                ChangeRequestDeltaOutcome {
                    change_request_id: cr.id as u64,
                    page_id: page.id,
                    draft_version: updated.draft_version,
                    state_vector_b64,
                    draft_content_json: clean_doc,
                    resync_required,
                    canonical_state_b64,
                },
                broadcast_bytes,
            )))
        })
        .await?;

    let (outcome, broadcast_bytes) = match tx_outcome {
        Ok(res) => res,
        Err(err) => return Ok(Err(err)),
    };

    let _ = broadcast::event(ChangeRequestCrdtDeltaBroadcast {
        change_request_id: outcome.change_request_id,
        page_id: outcome.page_id,
        actor_id: actor.id,
        update_b64: BASE64.encode(&broadcast_bytes),
        draft_version: outcome.draft_version,
        reset: outcome.resync_required,
    })
    .to_others()
    .await;

    Ok(Ok(outcome))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiptap_json_yrs_round_trip_preserves_native_attrs_marks_and_hard_breaks() {
        let doc = json!({
            "type": "doc",
            "content": [
                {
                    "type": "heading",
                    "attrs": { "level": 2 },
                    "content": [{ "type": "text", "text": "Architecture Overview" }]
                },
                {
                    "type": "paragraph",
                    "content": [
                        { "type": "text", "text": "Hello " },
                        {
                            "type": "text",
                            "text": "bold",
                            "marks": [{ "type": "bold" }]
                        },
                        { "type": "hardBreak" },
                        {
                            "type": "text",
                            "text": "link",
                            "marks": [{ "type": "link", "attrs": { "href": "https://example.com", "target": "_blank" } }]
                        }
                    ]
                },
                {
                    "type": "taskList",
                    "content": [
                        {
                            "type": "taskItem",
                            "attrs": { "checked": true },
                            "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Done item" }] }]
                        }
                    ]
                },
                {
                    "type": "cqlIssuesBlock",
                    "attrs": {
                        "cql": "project = ENG",
                        "view_mode": "table",
                        "columns": ["key", "summary", "status"],
                        "limit": 25
                    }
                }
            ]
        });

        let bytes = tiptap_json_to_yrs_bytes(&doc).expect("encode yrs bytes");
        let decoded = yrs_bytes_to_tiptap_json(&bytes).expect("decode yrs bytes");

        assert_eq!(decoded["content"][0]["type"], "heading");
        assert_eq!(decoded["content"][0]["attrs"]["level"], 2);
        assert_eq!(decoded["content"][1]["content"][2]["type"], "hardBreak");
        assert_eq!(
            decoded["content"][1]["content"][3]["marks"][0]["attrs"]["href"],
            "https://example.com"
        );
        assert_eq!(decoded["content"][2]["content"][0]["attrs"]["checked"], true);
        assert_eq!(decoded["content"][3]["attrs"]["limit"], 25);
        assert_eq!(
            decoded["content"][3]["attrs"]["columns"],
            json!(["key", "summary", "status"])
        );
    }

    #[test]
    fn concurrent_crdt_deltas_converge_losslessly() {
        let initial = json!({
            "type": "doc",
            "content": [
                { "type": "paragraph", "content": [{ "type": "text", "text": "Section A" }] },
                { "type": "paragraph", "content": [{ "type": "text", "text": "Section B" }] }
            ]
        });
        let base_bytes = tiptap_json_to_yrs_bytes(&initial).unwrap();

        let peer_a = Doc::with_options(Options {
            client_id: 101,
            offset_kind: OffsetKind::Utf16,
            ..Options::default()
        });
        peer_a
            .transact_mut()
            .apply_update(Update::decode_v1(&base_bytes).unwrap())
            .unwrap();

        let peer_b = Doc::with_options(Options {
            client_id: 202,
            offset_kind: OffsetKind::Utf16,
            ..Options::default()
        });
        peer_b
            .transact_mut()
            .apply_update(Update::decode_v1(&base_bytes).unwrap())
            .unwrap();

        let sv_base = peer_a.transact().state_vector();

        // Peer A appends to paragraph 0.
        {
            let mut txn = peer_a.transact_mut();
            let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
            let p0 = frag.get(&txn, 0).unwrap().into_xml_element().unwrap();
            let txt = p0.get(&txn, 0).unwrap().into_xml_text().unwrap();
            txt.push(&mut txn, " edited-by-A");
        }

        // Peer B appends to paragraph 1 concurrently.
        {
            let mut txn = peer_b.transact_mut();
            let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
            let p1 = frag.get(&txn, 1).unwrap().into_xml_element().unwrap();
            let txt = p1.get(&txn, 0).unwrap().into_xml_text().unwrap();
            txt.push(&mut txn, " edited-by-B");
        }

        let delta_a = peer_a.transact().encode_diff_v1(&sv_base);
        let delta_b = peer_b.transact().encode_diff_v1(&sv_base);

        peer_a
            .transact_mut()
            .apply_update(Update::decode_v1(&delta_b).unwrap())
            .unwrap();
        peer_b
            .transact_mut()
            .apply_update(Update::decode_v1(&delta_a).unwrap())
            .unwrap();

        let json_a = doc_to_tiptap_json(&peer_a);
        let json_b = doc_to_tiptap_json(&peer_b);
        assert_eq!(json_a, json_b);
        assert_eq!(json_a["content"][0]["content"][0]["text"], "Section A edited-by-A");
        assert_eq!(json_a["content"][1]["content"][0]["text"], "Section B edited-by-B");
    }

    #[test]
    fn section_patch_span_preserves_sibling_sections() {
        let doc = json!({
            "type": "doc",
            "content": [
                { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "Intro" }] },
                { "type": "paragraph", "content": [{ "type": "text", "text": "Keep intro." }] },
                { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "API Spec" }] },
                { "type": "paragraph", "content": [{ "type": "text", "text": "Old API text." }] },
                { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "Footer" }] },
                { "type": "paragraph", "content": [{ "type": "text", "text": "Keep footer." }] }
            ]
        });

        let children = doc["content"].as_array().unwrap();
        let (start, end, _) = find_heading_section_span(children, "api-spec").expect("find api-spec section");
        assert_eq!(start, 2);
        assert_eq!(end, 4);

        let bytes = tiptap_json_to_yrs_bytes(&doc).unwrap();
        let ydoc = doc_from_state_bytes(&bytes).unwrap();
        {
            let mut txn = ydoc.transact_mut();
            let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
            frag.remove_range(&mut txn, (start + 1) as u32, (end - start - 1) as u32);
            let replacement = json!({
                "type": "paragraph",
                "content": [{ "type": "text", "text": "Updated API text." }]
            });
            insert_tiptap_node_into_fragment(&mut txn, &frag, (start + 1) as u32, &replacement).unwrap();
        }

        let updated = doc_to_tiptap_json(&ydoc);
        assert_eq!(updated["content"][1]["content"][0]["text"], "Keep intro.");
        assert_eq!(updated["content"][3]["content"][0]["text"], "Updated API text.");
        assert_eq!(updated["content"][5]["content"][0]["text"], "Keep footer.");
    }

    #[test]
    fn suggestion_marks_accept_and_reject_handle_replacements_cleanly() {
        let doc = json!({
            "type": "doc",
            "content": [
                {
                    "type": "paragraph",
                    "content": [
                        { "type": "text", "text": "We use " },
                        {
                            "type": "text",
                            "text": "MySQL",
                            "marks": [{
                                "type": "suggestionDelete",
                                "attrs": {
                                    "suggestion_id": "sug-1",
                                    "author_id": 7,
                                    "author_name": "Bob",
                                    "created_at": "2026-12-16T00:00:00Z"
                                }
                            }]
                        },
                        {
                            "type": "text",
                            "text": "PostgreSQL",
                            "marks": [{
                                "type": "suggestionInsert",
                                "attrs": {
                                    "suggestion_id": "sug-1",
                                    "author_id": 7,
                                    "author_name": "Bob",
                                    "created_at": "2026-12-16T00:00:00Z"
                                }
                            }]
                        },
                        { "type": "text", "text": " in production." }
                    ]
                }
            ]
        });

        let accepted = apply_suggestion_decision_to_doc(&doc, "sug-1", SuggestionDecision::Accept);
        assert_eq!(
            accepted["content"][0]["content"][0]["text"],
            "We use PostgreSQL in production."
        );
        assert!(accepted["content"][0]["content"][0].get("marks").is_none());

        let rejected = apply_suggestion_decision_to_doc(&doc, "sug-1", SuggestionDecision::Reject);
        assert_eq!(
            rejected["content"][0]["content"][0]["text"],
            "We use MySQL in production."
        );
        assert!(rejected["content"][0]["content"][0].get("marks").is_none());

        // Verify CRDT-level accept/reject also converges identically.
        let bytes = tiptap_json_to_yrs_bytes(&doc).unwrap();
        let ydoc_accept = doc_from_state_bytes(&bytes).unwrap();
        {
            let mut txn = ydoc_accept.transact_mut();
            let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
            apply_suggestion_decision_in_xml_fragment(&mut txn, &frag, "sug-1", SuggestionDecision::Accept);
        }
        let crdt_accepted = normalize_doc_for_structural_eq(&doc_to_tiptap_json(&ydoc_accept));
        assert_eq!(crdt_accepted, accepted);

        let ydoc_reject = doc_from_state_bytes(&bytes).unwrap();
        {
            let mut txn = ydoc_reject.transact_mut();
            let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
            apply_suggestion_decision_in_xml_fragment(&mut txn, &frag, "sug-1", SuggestionDecision::Reject);
        }
        let crdt_rejected = normalize_doc_for_structural_eq(&doc_to_tiptap_json(&ydoc_reject));
        assert_eq!(crdt_rejected, rejected);
    }

    #[test]
    fn verify_suggestion_marks_rejects_forged_author_id() {
        let base = json!({
            "type": "doc",
            "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Original" }] }]
        });
        let forged = json!({
            "type": "doc",
            "content": [{
                "type": "paragraph",
                "content": [{
                    "type": "text",
                    "text": "Injected",
                    "marks": [{
                        "type": "suggestionInsert",
                        "attrs": {
                            "suggestion_id": "sug-forged",
                            "author_id": 999,
                            "author_name": "Admin",
                            "created_at": "2026-12-16T00:00:00Z"
                        }
                    }]
                }]
            }]
        });

        let res = verify_no_forged_suggestion_marks(&base, &forged, 7);
        assert!(matches!(res, Err(CollabError::Forbidden(_))));
        assert!(verify_no_forged_suggestion_marks(&base, &forged, 999).is_ok());
    }

    #[test]
    fn inplace_synced_block_redaction_preserves_sibling_crdt_ids_and_merges_cleanly() {
        let server_initial = json!({
            "type": "doc",
            "content": [
                { "type": "paragraph", "content": [{ "type": "text", "text": "Sibling" }] },
                {
                    "type": "syncedBlock",
                    "attrs": { "sync_group_id": "sg-secret" },
                    "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Top secret" }] }]
                }
            ]
        });

        let raw_bytes = tiptap_json_to_yrs_bytes(&server_initial).unwrap();
        let server_doc = doc_from_state_bytes(&raw_bytes).unwrap();

        let editor_doc = doc_from_state_bytes(&raw_bytes).unwrap();
        let mut restricted = HashSet::new();
        restricted.insert("sg-secret".to_owned());
        assert!(redact_restricted_synced_blocks_in_yrs_doc(&editor_doc, &restricted).unwrap());

        let editor_bytes = encode_full_state(&editor_doc);
        let editor_json = yrs_bytes_to_tiptap_json(&editor_bytes).unwrap();
        assert_eq!(editor_json["content"][0]["content"][0]["text"], "Sibling");
        assert_eq!(
            editor_json["content"][1]["content"][0]["content"][0]["text"],
            "[Restricted Block]"
        );

        let editor_view = doc_from_state_bytes(&editor_bytes).unwrap();
        let delta = {
            let mut txn = editor_view.transact_mut();
            let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
            if let Some(XmlOut::Element(p)) = frag.get(&txn, 0) {
                let p_frag: &XmlFragmentRef = p.as_ref();
                if let Some(XmlOut::Text(txt)) = p_frag.get(&txn, 0) {
                    txt.push(&mut txn, " edited");
                }
            }
            // Mirrors Yjs `ydoc.on('update', ...)` in the browser: sends only this transaction's delta,
            // without re-sending earlier redaction tombstones from `editor_bytes`.
            txn.encode_update_v1()
        };
        {
            let mut txn = server_doc.transact_mut();
            txn.apply_update(Update::decode_v1(&delta).unwrap()).unwrap();
        }
        let server_merged = doc_to_tiptap_json(&server_doc);
        assert_eq!(server_merged["content"][0]["content"][0]["text"], "Sibling edited");
        assert_eq!(
            server_merged["content"][1]["content"][0]["content"][0]["text"],
            "Top secret"
        );
    }
}
