//! Typed, process-local transport. The application receives only the Ctx
//! adapter, never a connection, authentication material, or a URL resolver.
use super::*;
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

/// No tenant, schema, SQL or network authority is available to the component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    Query(Option<u64>, Query),
    Mutate(Option<u64>, Mutation),
    Bulk(Option<u64>, Bulk),
    Begin(String),
    Commit(u64),
    Rollback(u64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Page(Page),
    Write(WriteResult),
    Batch(Vec<WriteResult>),
    Handle(u64),
    Done,
}

#[derive(Debug)]
pub struct Request {
    pub call: Call,
    pub reply: oneshot::Sender<Result<Answer, DbError>>,
}

#[derive(Clone, Debug)]
pub struct Input {
    pub issue_id: i64,
    pub actor_id: i64,
    pub operation_key: String,
    pub command: Command,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    List { cursor: Option<String> },
    Create { title: String },
    Run { id: i64, result: String, note: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Output {
    pub cases: Vec<Case>,
    pub next: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: i64,
    pub title: String,
    pub status: String,
}

pub type Invoke = fn(Input, &mut dyn Host) -> Result<Output, DbError>;

/// Each call belongs to the invocation opening this transport. The host owns
/// authorization, deadlines, the outer transaction and failure accounting.
pub trait Host {
    fn dispatch(&mut self, call: Call) -> Result<Answer, DbError>;
}

struct InProcess<'a>(&'a mut dyn Host);

impl Db for InProcess<'_> {
    fn query(&mut self, tx: Option<u64>, request: Query) -> Result<Page, DbError> {
        match self.0.dispatch(Call::Query(tx, request))? {
            Answer::Page(page) => Ok(page),
            _ => Err(DbError::TransactionAborted),
        }
    }
    fn mutate(&mut self, tx: Option<u64>, request: Mutation) -> Result<WriteResult, DbError> {
        match self.0.dispatch(Call::Mutate(tx, request))? {
            Answer::Write(write) => Ok(write),
            _ => Err(DbError::TransactionAborted),
        }
    }
    fn bulk(&mut self, tx: Option<u64>, request: Bulk) -> Result<Vec<WriteResult>, DbError> {
        match self.0.dispatch(Call::Bulk(tx, request))? {
            Answer::Batch(batch) => Ok(batch),
            _ => Err(DbError::TransactionAborted),
        }
    }
    fn begin(&mut self, key: &str) -> Result<u64, DbError> {
        match self.0.dispatch(Call::Begin(key.into()))? {
            Answer::Handle(id) => Ok(id),
            _ => Err(DbError::TransactionAborted),
        }
    }
    fn commit(&mut self, id: u64) -> Result<(), DbError> {
        match self.0.dispatch(Call::Commit(id))? {
            Answer::Done => Ok(()),
            _ => Err(DbError::TransactionAborted),
        }
    }
    fn rollback(&mut self, id: u64) -> Result<(), DbError> {
        match self.0.dispatch(Call::Rollback(id))? {
            Answer::Done => Ok(()),
            _ => Err(DbError::TransactionAborted),
        }
    }
}

impl Http for InProcess<'_> {}
impl Kv for InProcess<'_> {}
impl Secrets for InProcess<'_> {}

#[doc(hidden)]
pub fn invoke<A: App>(input: Input, host: &mut dyn Host) -> Result<Output, DbError> {
    A::run(&mut InProcess(host), input)
}
