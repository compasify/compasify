//! Isolated Test Cases and HTTP probe Components, v1. The caller identifies the signed, approved
//! component and keeps its ambient database transaction until this call AND
//! the final ACL/generation check succeed. A guest commit is not a DB commit.
mod bridge;
mod cache;
pub mod egress;
mod engine;
mod wire;

use integration_sdk::app_database::{Bulk, DatabaseError, Mutation, Page, Query, WriteResult};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use tokio::sync::{mpsc, oneshot};

mod wit {
    wasmtime::component::bindgen!({ path: "wit", world: "test-cases" });
}
use wit::exports::compasify::app::panel;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    Digest,
    Abi,
    Limit,
    Busy,
    Timeout,
    Trap,
    Database(DatabaseError),
    Denied,
    Internal,
}

/// No tenant, schema, SQL or network authority is available to the component.
#[derive(Debug)]
pub enum Call {
    Query(Option<u64>, Query),
    Mutate(Option<u64>, Mutation),
    Bulk(Option<u64>, Bulk),
    Begin(String),
    Commit(u64),
    Rollback(u64),
}

#[derive(Debug)]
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
    pub reply: oneshot::Sender<Result<Answer, DatabaseError>>,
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

fn valid_id(id: i64) -> bool {
    (1..=9_007_199_254_740_991).contains(&id)
}

fn valid_cursor(value: &Option<String>) -> bool {
    value
        .as_ref()
        .is_none_or(|v| (1..=2048).contains(&v.len()) && !v.contains('\0'))
}

fn valid_title(value: &str) -> bool {
    value.len() <= 200 && !value.trim().is_empty() && !value.contains('\0')
}

fn valid_outcome(value: &str) -> bool {
    matches!(value, "passed" | "failed" | "blocked")
}

impl Input {
    fn checked(self) -> Result<panel::Input, Fault> {
        if !valid_id(self.issue_id)
            || !valid_id(self.actor_id)
            || !(1..=121).contains(&self.operation_key.len())
            || self.operation_key.contains('\0')
        {
            return Err(Fault::Limit);
        }
        let action = match self.command {
            Command::List { cursor } if valid_cursor(&cursor) => panel::Command::ListCases(cursor),
            Command::Create { title } if valid_title(&title) => panel::Command::Create(title.trim().to_owned()),
            Command::Run { id, result, note }
                if valid_id(id) && valid_outcome(&result) && note.len() <= 1000 && !note.contains('\0') =>
            {
                panel::Command::RunCase(panel::Execution {
                    id,
                    outcome: result,
                    note,
                })
            }
            _ => return Err(Fault::Limit),
        };
        Ok(panel::Input {
            issue_id: self.issue_id,
            actor_id: self.actor_id,
            operation_key: self.operation_key,
            action,
        })
    }
}

impl TryFrom<panel::Output> for Output {
    type Error = Fault;
    fn try_from(raw: panel::Output) -> Result<Self, Fault> {
        if raw.cases.len() > 20 || !valid_cursor(&raw.next) {
            return Err(Fault::Limit);
        }
        let mut seen = BTreeSet::new();
        let mut cases = Vec::with_capacity(raw.cases.len());
        for c in raw.cases {
            if !valid_id(c.id)
                || !seen.insert(c.id)
                || !valid_title(&c.title)
                || c.title != c.title.trim()
                || !(c.status == "untested" || valid_outcome(&c.status))
            {
                return Err(Fault::Limit);
            }
            cases.push(Case {
                id: c.id,
                title: c.title,
                status: c.status,
            });
        }
        Ok(Output { cases, next: raw.next })
    }
}

/// Validate the complete component interface without instantiating guest code.
pub async fn verify(component: &[u8], expected_sha256: &str) -> Result<(), Fault> {
    engine::prepare(component, expected_sha256).await.map(|_| ())
}

/// The channel must be newly created for this invocation only. No request,
/// transaction handle, guest memory or Store is cached across invocations.
pub async fn invoke(
    component: &[u8],
    expected_sha256: &str,
    input: Input,
    db: mpsc::Sender<Request>,
) -> Result<Output, Fault> {
    let input = input.checked()?;
    let prepared = engine::prepare(component, expected_sha256).await?;
    engine::execute(prepared, input, db).await
}

#[cfg(test)]
mod tests;
