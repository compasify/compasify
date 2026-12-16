use std::sync::{Mutex, OnceLock};

use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct DevMailEntry {
    pub id: String,
    pub to: String,
    pub subject: String,
    pub kind: String,
    pub url: Option<String>,
    pub token: Option<String>,
    pub preview: String,
    pub sent_at: String,
}

static MAILBOX: OnceLock<Mutex<Vec<DevMailEntry>>> = OnceLock::new();

fn mailbox() -> &'static Mutex<Vec<DevMailEntry>> {
    MAILBOX.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn record(
    to: impl Into<String>,
    subject: impl Into<String>,
    kind: impl Into<String>,
    url: Option<String>,
    token: Option<String>,
    preview: impl Into<String>,
) {
    if !laravel::config().app.debug {
        return;
    }

    let entry = DevMailEntry {
        id: laravel::str::ulid().to_string(),
        to: to.into(),
        subject: subject.into(),
        kind: kind.into(),
        url,
        token,
        preview: preview.into(),
        sent_at: laravel::now().timestamp().to_string(),
    };

    if let Ok(mut guard) = mailbox().lock() {
        guard.insert(0, entry);
        if guard.len() > 100 {
            guard.truncate(100);
        }
    }
}

pub fn list() -> Vec<DevMailEntry> {
    mailbox().lock().map(|guard| guard.clone()).unwrap_or_default()
}

pub fn clear() {
    if let Ok(mut guard) = mailbox().lock() {
        guard.clear();
    }
}
