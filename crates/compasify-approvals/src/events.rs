//! Dispatched after the change is committed.

use laravel::event::Event;
use laravel::queue::Queueable;

use crate::models::Verdict;

#[derive(Clone, Debug, Event, Queueable)]
pub struct ApprovalRequested {
    pub request_id: u64,
    pub entity_type: String,
    pub entity_id: u64,
    pub requester_id: u64,
}

#[derive(Clone, Debug, Event, Queueable)]
pub struct ApprovalFinished {
    pub request_id: u64,
    pub entity_type: String,
    pub entity_id: u64,
    pub outcome: Verdict,
    pub revision: Option<String>,
    pub hash: Option<String>,
}
