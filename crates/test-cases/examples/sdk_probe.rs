//! Verification-only guest for a scripted database. Not the package entry
//! point. Even if run against a real host this probe never requests commit.
#![cfg(target_arch = "wasm32")]
#![no_std]

extern crate alloc;

use alloc::{format, vec};
#[path = "../src/guest/heap.rs"]
mod heap;

wit_bindgen::generate!({
    path:"../app-runtime-wasm/wit",
    world:"test-cases",
    generate_all,
});

use compasify::app::database::{self as db, *};
use exports::compasify::app::panel::{Command, Guest, Input, Output};
struct Probe;
export!(Probe);

fn source(name: &str) -> Source {
    Source {
        table: name.into(),
        alias: name.into(),
    }
}
fn field(table: &str, key: &str) -> Field {
    Field {
        source: table.into(),
        column: key.into(),
    }
}
fn cell(column: &str, value: Value) -> Cell {
    Cell {
        column: column.into(),
        value,
    }
}

fn summary(issue: i64, by_case: bool) -> QueryRequest {
    let cases = "test_cases";
    let runs = "test_runs";
    let (left, right, kind, group) = if by_case {
        (cases, runs, JoinKind::Left, field(cases, "id"))
    } else {
        (runs, cases, JoinKind::Inner, field(runs, "result"))
    };
    QueryRequest {
        source: source(left),
        joins: vec![Join {
            kind,
            source: source(right),
            keys: vec![(field(cases, "id"), field(runs, "test_case_id"))],
        }],
        select: vec![
            Projection {
                field: Some(group.clone()),
                aggregate: None,
                alias: group.column.clone(),
            },
            Projection {
                field: Some(field(runs, "id")),
                aggregate: Some(Aggregate::Count),
                alias: "runs".into(),
            },
        ],
        distinct: false,
        filter: vec![Condition::Test(Predicate {
            field: field(cases, "issue_id"),
            op: Comparison::Eq,
            values: vec![Value::Int64(issue)],
        })],
        group_by: vec![group.clone()],
        having: vec![],
        order_by: vec![Ordering {
            field: group,
            descending: false,
        }],
        limit: 20,
        cursor: None,
    }
}

impl Guest for Probe {
    fn run(input: Input) -> Result<Output, DbError> {
        if !matches!(input.action, Command::ListCases(None)) {
            return Err(DbError::Forbidden);
        }
        // Count the same rows through both sides of the declared relationship.
        let left = db::query(None, &summary(input.issue_id, true))?;
        let grouped = db::query(None, &summary(input.issue_id, false))?;
        if left.rows.len() != 2 || grouped.rows.len() != 2 {
            return Err(DbError::InvalidQuery);
        }
        let tx = db::begin(&input.operation_key)?;
        let batch = Batch {
            table: "test_cases".into(),
            kind: WriteKind::Insert,
            conflict_key: vec![],
            operation_key: format!("{}:batch", input.operation_key),
            changes: (1..=2)
                .map(|n| Change {
                    fields: vec![
                        cell("issue_id", Value::Int64(input.issue_id)),
                        cell("title", Value::Text(format!("Trial {n}"))),
                        cell("status", Value::Text("untested".into())),
                        cell("position", Value::Int64(n)),
                    ],
                    filter: vec![],
                    expected_version: None,
                })
                .collect(),
        };
        let results = db::bulk(Some(tx), &batch)?;
        if results.len() != 2 || results.iter().any(|r| r.affected != 1) {
            return Err(DbError::Conflict);
        }
        db::rollback(tx)?;
        Err(DbError::TransactionAborted)
    }
}
