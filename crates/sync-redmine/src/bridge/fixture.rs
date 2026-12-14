//! Explicit fixture controls. No environment or database value auto-registers a destination.

use super::*;

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Fault {
    Read,
    BeforeSend,
    AfterSend,
}

impl Remote {
    pub fn fixture(
        id: i64,
        project_id: i64,
        subject: impl Into<String>,
        status_id: i64,
        viewers: BTreeSet<i64>,
        actor_id: i64,
    ) -> Self {
        let now = Timestamp::now();
        Self {
            id,
            project_id,
            actor_id,
            subject: subject.into(),
            status_id,
            updated_at: Some(now),
            subject_at: Some(now),
            status_at: Some(now),
            observed_at: now,
            clock_trusted: true,
            revision: 1,
            acl_revision: 1,
            viewers: Some(viewers),
            notes: Vec::new(),
            receipt: None,
            version: 1,
            conditional: true,
            active: true,
            can_read: true,
            can_subject: true,
            can_status: true,
            can_note: true,
            evidence: None,
        }
    }
}

#[must_use = "dropping the registration revokes all sandbox handles"]
pub struct Registration {
    port: u16,
    sandbox: Sandbox,
}

impl Sandbox {
    /// Only a fixture owner can create the in-memory destination. The opt-in
    /// marker is not an authentication secret, and no registration is durable.
    pub fn register(origin: &str, token: &str, rows: Vec<Remote>) -> Result<Registration> {
        let port = loopback(origin, token)?;
        let mut initial = BTreeMap::new();
        for data in rows {
            if data.id <= 0 || data.evidence.is_some() || data.receipt.is_some() {
                return Err(Failure::Configuration);
            }
            let id = data.id;
            let row = Row {
                data,
                epoch: 1,
                attempt: 0,
                before_send: None,
            };
            if initial.insert(id, row).is_some() {
                return Err(Failure::Configuration);
            }
        }
        let instance = format!("{:032x}", rand::random_range(1..=u128::MAX));
        let shared = Arc::new(Mutex::new(State {
            instance: instance.clone(),
            registered: true,
            created: Instant::now(),
            rows: initial,
            receipts: BTreeMap::new(),
            fault: None,
            attempts: 0,
        }));
        let mut registry = REGISTRY.lock().map_err(|_| Failure::Denied)?;
        if registry.contains_key(&port) {
            return Err(Failure::Denied);
        }
        registry.insert(port, shared.clone());
        Ok(Registration {
            port,
            sandbox: Self { instance, shared },
        })
    }
}

impl Registration {
    pub fn instance(&self) -> &str {
        self.sandbox.instance()
    }

    /// Owner-only inspection; this snapshot is not a write permit.
    pub fn snapshot(&self, id: i64) -> Result<Remote> {
        let state = self.sandbox.live()?;
        Ok(state.rows.get(&id).ok_or(Failure::Missing)?.data.clone())
    }

    /// Model an external change. Tests choose new public revisions explicitly.
    pub fn edit(&self, id: i64, f: impl FnOnce(&mut Remote)) -> Result<()> {
        let mut state = self.sandbox.live()?;
        state.rows.get_mut(&id).ok_or(Failure::Missing)?.edit(f)
    }

    /// Apply a one-shot race just before checking the conditional mutation.
    pub fn before_send(&self, id: i64, f: impl FnOnce(&mut Remote) + Send + 'static) -> Result<()> {
        let mut state = self.sandbox.live()?;
        state.rows.get_mut(&id).ok_or(Failure::Missing)?.before_send = Some(Box::new(f));
        Ok(())
    }

    /// Inject one failure at the next matching point, never a retry.
    pub fn fault(&self, fault: Fault) -> Result<()> {
        self.sandbox.live()?.fault = Some(fault);
        Ok(())
    }

    pub fn attempts(&self) -> usize {
        self.sandbox.shared.lock().expect("fixture lock").attempts
    }

    pub fn sent(&self) -> usize {
        self.sandbox.shared.lock().expect("fixture lock").receipts.len()
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        if let Ok(mut state) = self.sandbox.shared.lock() {
            state.registered = false;
        }
        if let Ok(mut registry) = REGISTRY.lock() {
            registry.remove(&self.port);
        }
    }
}
