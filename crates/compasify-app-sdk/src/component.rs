//! Wire-only translation. Authorization is always enforced by the host.
use super::{App, Bulk, Db, DbError, Http, Kv, Mutation, Page, Query, Secrets, WriteResult};
use crate::panel_wit::compasify::app::database as db;
pub use crate::panel_wit::exports::compasify::app::panel;
use alloc::{string::String, vec::Vec};
pub use panel::{Output, TestCase as Case};

pub struct Input {
    pub issue_id: i64,
    pub actor_id: i64,
    pub operation_key: String,
    pub command: Command,
}

pub enum Command {
    List { cursor: Option<String> },
    Create { title: String },
    Run { id: i64, result: String, note: String },
}

struct Component;

impl Db for Component {
    fn query(&mut self, tx: Option<u64>, request: Query) -> Result<Page, DbError> {
        db::query(tx, &request)
    }
    fn mutate(&mut self, tx: Option<u64>, request: Mutation) -> Result<WriteResult, DbError> {
        db::mutate(tx, &request)
    }
    fn bulk(&mut self, tx: Option<u64>, request: Bulk) -> Result<Vec<WriteResult>, DbError> {
        db::bulk(tx, &request)
    }
    fn begin(&mut self, key: &str) -> Result<u64, DbError> {
        db::begin(key)
    }
    fn commit(&mut self, id: u64) -> Result<(), DbError> {
        db::commit(id)
    }
    fn rollback(&mut self, id: u64) -> Result<(), DbError> {
        db::rollback(id)
    }
}

impl Http for Component {}
impl Kv for Component {}
impl Secrets for Component {}

pub fn invoke<A: App>(raw: panel::Input) -> Result<Output, DbError> {
    let command = match raw.action {
        panel::Command::ListCases(cursor) => Command::List { cursor },
        panel::Command::Create(title) => Command::Create { title },
        panel::Command::RunCase(action) => Command::Run {
            id: action.id,
            result: action.outcome,
            note: action.note,
        },
    };
    A::run(
        &mut Component,
        Input {
            issue_id: raw.issue_id,
            actor_id: raw.actor_id,
            operation_key: raw.operation_key,
            command,
        },
    )
}
