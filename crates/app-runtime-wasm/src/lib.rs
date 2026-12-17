//! Isolated Test Cases and HTTP probe Components, v1. The caller identifies the signed, approved
//! component and keeps its ambient database transaction until this call AND
//! the final ACL/generation check succeed. A guest commit is not a DB commit.
mod bridge;
mod cache;
pub mod egress;
mod engine;
pub mod tool;
mod wire;

pub use compasify_app_sdk::native::{Answer, Call, Case, Command, Input, Output, Request};
use integration_sdk::app_database::DatabaseError;
#[cfg(test)]
use integration_sdk::app_database::{Page, WriteResult};
use std::collections::BTreeSet;
use tokio::sync::mpsc;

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

trait CheckedInput {
    fn checked(self) -> Result<panel::Input, Fault>;
}
impl CheckedInput for Input {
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
