//! Conditional-write contract for an explicitly registered **in-process fixture only**.
//! This module has no HTTP write path, network client or automatic retry. A normal
//! Redmine service cannot prove atomic viewer membership, version and idempotency.
//! See `BRIDGE.md` for the caller's separate source-side authorization obligations.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use jiff::Timestamp;
use sha2::{Digest, Sha256};

use crate::{Auth, Client, Failure, Result};

mod fixture;
pub use fixture::{Fault, Registration};

const OPT_IN: &str = "compasify-m12-bridge-sandbox-v1";
const LEASE: Duration = Duration::from_secs(1800);
const FRESHNESS: Duration = Duration::from_secs(15);

type Shared = Arc<Mutex<State>>;
type Edit = Box<dyn FnOnce(&mut Remote) + Send>;
static REGISTRY: Mutex<BTreeMap<u16, Shared>> = Mutex::new(BTreeMap::new());

// Strict literal origin; no fallback to production, subpaths or alternative aliases.
fn loopback(origin: &str, token: &str) -> Result<u16> {
    let raw = origin.strip_suffix('/').unwrap_or(origin);
    let port = raw
        .strip_prefix("http://127.0.0.1:")
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|&port| port != 0)
        .ok_or(Failure::Destination)?;
    if token != OPT_IN || raw != format!("http://127.0.0.1:{port}") {
        return Err(Failure::Denied);
    }
    Ok(port)
}

#[derive(Clone, Eq, PartialEq)]
pub enum Change {
    Subject(String),
    Status(i64),
    /// Append an issue-visible note. No edit, delete or private-note conversion.
    Note(String),
}

impl Change {
    pub fn checksum(&self) -> [u8; 32] {
        let sha = Sha256::new();
        let typed = match self {
            Self::Subject(value) => sha.chain_update(b"subject\0").chain_update(value.as_bytes()),
            Self::Status(id) => sha.chain_update(b"status\0").chain_update(id.to_be_bytes()),
            Self::Note(value) => sha.chain_update(b"note\0").chain_update(value.as_bytes()),
        };
        typed.finalize().into()
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct Note {
    pub id: i64,
    pub author_id: i64,
    pub body: String,
    pub private: bool,
    pub created_at: Timestamp,
    pub origin: Option<String>,
}

#[derive(Clone, Eq, PartialEq)]
pub struct Receipt {
    pub op: String,
    pub issue_id: i64,
    pub project_id: i64,
    pub prior_revision: i64,
    pub revision: i64,
    pub acl_revision: i64,
    pub note_id: Option<i64>,
    checksum: [u8; 32],
}

impl Receipt {
    pub fn checksum(&self) -> [u8; 32] {
        self.checksum
    }

    /// Operation identity is checked on lookup; compare the *typed* expected
    /// content as well. Current remote content alone is not a receipt.
    pub fn matches(&self, change: &Change) -> bool {
        self.checksum == change.checksum()
    }
}

#[derive(Clone, Eq, PartialEq)]
struct Evidence {
    instance: String,
    issue: i64,
    epoch: u64,
    attempt: u64,
    op: String,
    issued: Instant,
    observed_at: Timestamp,
}

/// Snapshot without Debug/Serialize: notes, ACLs and titles must not leak through errors.
#[derive(Clone, Eq, PartialEq)]
pub struct Remote {
    pub id: i64,
    pub project_id: i64,
    pub actor_id: i64,
    pub subject: String,
    pub status_id: i64,
    pub updated_at: Option<Timestamp>,
    pub subject_at: Option<Timestamp>,
    pub status_at: Option<Timestamp>,
    pub observed_at: Timestamp,
    pub clock_trusted: bool,
    pub revision: i64,
    pub acl_revision: i64,
    pub viewers: Option<BTreeSet<i64>>,
    pub notes: Vec<Note>,
    pub receipt: Option<Receipt>,
    pub version: u16,
    pub conditional: bool,
    pub active: bool,
    pub can_read: bool,
    pub can_subject: bool,
    pub can_status: bool,
    pub can_note: bool,
    evidence: Option<Evidence>,
}

impl Remote {
    /// Snapshot fence, including same-revision edits. A hand-built fixture has no fence.
    pub fn epoch(&self) -> u64 {
        self.evidence.as_ref().map_or(0, |proof| proof.epoch)
    }

    fn readable(&self, id: i64) -> bool {
        self.version == 1
            && self.conditional
            && self.active
            && self.can_read
            && self.id == id
            && self.id > 0
            && self.project_id > 0
            && self.actor_id > 0
            && self.revision > 0
            && self.acl_revision > 0
    }

    fn allows(&self, change: &Change) -> bool {
        if !self
            .viewers
            .as_ref()
            .is_some_and(|v| !v.is_empty() && v.iter().all(|&id| id > 0))
        {
            return false;
        }
        match change {
            Change::Subject(s) => {
                self.can_subject && !s.trim().is_empty() && s.chars().count() <= 255 && !s.chars().any(char::is_control)
            }
            Change::Status(id) => self.can_status && *id > 0,
            Change::Note(s) => {
                self.can_note
                    && self.notes.len() < 1000
                    && !s.trim().is_empty()
                    && s.len() <= 65_536
                    && !s.contains('\0')
            }
        }
    }
}

struct State {
    instance: String,
    registered: bool,
    created: Instant,
    rows: BTreeMap<i64, Row>,
    receipts: BTreeMap<String, Receipt>,
    fault: Option<Fault>,
    attempts: usize,
}

struct Row {
    data: Remote,
    // An edit invalidates the entire read, even if an external writer did
    // not advance the public revision or changed a field back (ABA).
    epoch: u64,
    attempt: u64,
    before_send: Option<Edit>,
}

impl Row {
    fn advance(&mut self) -> Result<()> {
        self.epoch = self.epoch.checked_add(1).ok_or(Failure::Limit)?;
        Ok(())
    }

    fn edit(&mut self, change: impl FnOnce(&mut Remote)) -> Result<()> {
        self.advance()?;
        let old = &self.data;
        let (subject, status, updated) = (old.subject.clone(), old.status_id, old.updated_at);
        let (subject_at, status_at) = (old.subject_at, old.status_at);
        let data = &mut self.data;
        change(data);
        // An unrelated edit must not push a field ahead in Last-Write-Wins.
        let attributed = if data.updated_at != updated {
            data.updated_at
        } else {
            None
        };
        if subject != data.subject && data.subject_at == subject_at {
            data.subject_at = attributed;
        }
        if status != data.status_id && data.status_at == status_at {
            data.status_at = attributed;
        }
        self.data.evidence = None;
        self.data.receipt = None;
        Ok(())
    }

    fn validate(&self, instance: &str, expected: &Remote, change: &Change, op: &str) -> Result<()> {
        let mut supplied = expected.clone();
        let proof = supplied.evidence.take().ok_or(Failure::Denied)?;
        if proof.instance != instance
            || proof.issue != expected.id
            || proof.op != op
            || op.is_empty()
            || proof.issued.elapsed() >= FRESHNESS
            || proof.observed_at != expected.observed_at
            || !self.data.readable(expected.id)
            || !self.data.allows(change)
        {
            return Err(Failure::Denied);
        }
        supplied.observed_at = self.data.observed_at;
        if proof.epoch != self.epoch || proof.attempt != self.attempt || supplied != self.data {
            return Err(Failure::Inconsistent);
        }
        Ok(())
    }
}

/// A handle to one registration; it never rebinds to a replacement at that port.
pub struct Sandbox {
    instance: String,
    shared: Shared,
}

impl Sandbox {
    /// Caller constructs a fresh Client with the current operator origin policy
    /// and checks its own local policy and test environment before every use.
    pub fn open(client: &Client, token: &str) -> Result<Self> {
        let settings = client.settings();
        let port = loopback(&settings.base_url, token)?;
        if !matches!(settings.auth_type, Auth::ApiKey)
            || settings.password != "fixture-key"
            || settings.username.is_some()
            || !settings.acknowledge_http
        {
            return Err(Failure::Denied);
        }
        let shared = REGISTRY
            .lock()
            .map_err(|_| Failure::Denied)?
            .get(&port)
            .cloned()
            .ok_or(Failure::Denied)?;
        let instance = shared.lock().map_err(|_| Failure::Denied)?.instance.clone();
        let sandbox = Self { instance, shared };
        drop(sandbox.live()?);
        Ok(sandbox)
    }

    /// Persist at enrollment. A missing or different instance blocks all old intents.
    pub fn instance(&self) -> &str {
        &self.instance
    }

    fn live(&self) -> Result<MutexGuard<'_, State>> {
        let state = self.shared.lock().map_err(|_| Failure::Denied)?;
        if !state.registered || state.created.elapsed() >= LEASE {
            return Err(Failure::Denied);
        }
        Ok(state)
    }

    /// Empty operation means inspect only. Readback is scoped to both the
    /// requested operation and issue, and still requires live read rights.
    pub fn read(&self, id: i64, op: &str) -> Result<Remote> {
        if op.len() > 256 || op.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return Err(Failure::Configuration);
        }
        let mut state = self.live()?;
        if state.fault == Some(Fault::Read) {
            state.fault = None;
            return Err(Failure::Timeout);
        }
        let row = state.rows.get(&id).ok_or(Failure::Missing)?;
        if !row.data.readable(id) {
            return Err(Failure::Denied);
        }
        let mut snapshot = row.data.clone();
        snapshot.observed_at = Timestamp::now();
        if let Some(receipt) = state.receipts.get(op) {
            if receipt.issue_id != id || receipt.project_id != snapshot.project_id {
                return Err(Failure::Inconsistent);
            }
            snapshot.receipt = Some(receipt.clone());
        }
        snapshot.evidence = Some(Evidence {
            instance: self.instance.clone(),
            issue: id,
            epoch: row.epoch,
            attempt: row.attempt,
            op: op.into(),
            issued: Instant::now(),
            observed_at: snapshot.observed_at,
        });
        Ok(snapshot)
    }

    /// Under the same lock: recheck the destination permission, full audience,
    /// revision and operation, mutate once and store the authoritative receipt.
    /// The caller must still check that the exact returned audience is a subset
    /// of the locally authorized one and hold that decision valid through send.
    pub fn send(&self, expected: &Remote, change: &Change, op: &str) -> Result<()> {
        self.send_above(expected, change, op, 0)
    }

    /// The supplemental feed must never reuse historical IDs from a mirror,
    /// including IDs of private journals not visible in the public feed.
    pub fn send_above(&self, expected: &Remote, change: &Change, op: &str, journal_floor: i64) -> Result<()> {
        let mut state = self.live()?;
        state.attempts += 1;
        if state.receipts.contains_key(op) {
            return Err(Failure::Inconsistent);
        }
        let State {
            rows,
            receipts,
            fault,
            created,
            ..
        } = &mut *state;
        let next_note = rows
            .values()
            .flat_map(|r| &r.data.notes)
            .map(|note| note.id)
            .chain(receipts.values().filter_map(|r| r.note_id))
            .max()
            .unwrap_or(0)
            .max(journal_floor)
            .checked_add(1);
        let row = rows.get_mut(&expected.id).ok_or(Failure::Missing)?;
        if let Some(hook) = row.before_send.take() {
            row.edit(hook)?;
        }
        if created.elapsed() >= LEASE {
            return Err(Failure::Denied);
        }
        row.validate(&self.instance, expected, change, op)?;
        if *fault == Some(Fault::BeforeSend) {
            // Burn the read permit, not the public row epoch: a safe retry
            // requires a fresh read but observes unchanged remote content.
            row.attempt = row.attempt.checked_add(1).ok_or(Failure::Limit)?;
            *fault = None;
            return Err(Failure::Timeout);
        }
        row.advance()?;
        let revision = expected.revision.checked_add(1).ok_or(Failure::Limit)?;
        let now = Timestamp::now();
        let mut note_id = None;
        match change {
            Change::Subject(s) => {
                row.data.subject.clone_from(s);
                row.data.subject_at = Some(now);
            }
            Change::Status(id) => {
                row.data.status_id = *id;
                row.data.status_at = Some(now);
            }
            Change::Note(body) => {
                let id = next_note.ok_or(Failure::Limit)?;
                row.data.notes.push(Note {
                    id,
                    author_id: row.data.actor_id,
                    body: body.clone(),
                    private: false,
                    created_at: now,
                    origin: Some(op.to_owned()),
                });
                note_id = Some(id);
            }
        }
        row.data.revision = revision;
        row.data.updated_at = Some(now);
        receipts.insert(
            op.to_owned(),
            Receipt {
                op: op.to_owned(),
                issue_id: expected.id,
                project_id: expected.project_id,
                prior_revision: expected.revision,
                revision,
                acl_revision: expected.acl_revision,
                note_id,
                checksum: change.checksum(),
            },
        );
        if *fault == Some(Fault::AfterSend) {
            *fault = None;
            return Err(Failure::Timeout);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
