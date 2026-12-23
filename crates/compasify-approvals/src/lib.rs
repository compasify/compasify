//! Approval requests for any kind of item.
//!
//! The crate runs the steps of a request and reports the outcome. It knows an item only as a
//! [`SubjectRef`]; the domain that owns the item registers an [`ApprovalAdapter`] for its
//! `entity_type`.

pub mod engine;
pub mod events;
pub mod flows;
pub mod inbox;
pub mod models;
pub mod reminders;
pub mod resolver;
pub mod subjects;
pub mod views;

pub use engine::{Approver, Decided, MAX_REVIEWERS, PickedBy, Rule, StageSpec, Submission, Target};
pub use events::{ApprovalFinished, ApprovalRequested};
pub use models::{ApprovalDecision, ApprovalEvent, ApprovalFlow, ApprovalRequest, ApprovalStage, Verdict};
pub use subjects::{
    ApprovalAdapter, Change, FlowScope, Notice, Revision, SubjectInfo, SubjectRef, adapter_for, register,
};
