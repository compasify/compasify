//! Test Cases: the same logic runs via the trusted registry or the WIT panel.
#![cfg_attr(target_arch = "wasm32", no_std)]

extern crate alloc;
use alloc::{string::String, vec, vec::Vec};
use compasify_app_sdk::*;

struct TestCases;
export_app!(TestCases);

fn field(column: &str) -> Field {
    Field {
        source: "test_cases".into(),
        column: column.into(),
    }
}

fn eq(column: &str, id: i64) -> Condition {
    Condition::Test(Predicate {
        field: field(column),
        op: Comparison::Eq,
        values: vec![Value::Int64(id)],
    })
}

fn cell(column: &str, value: Value) -> Cell {
    Cell {
        column: column.into(),
        value,
    }
}

fn list(ctx: &mut dyn Ctx, issue: i64, cursor: Option<String>) -> Result<Output, DbError> {
    let page = ctx.query(
        None,
        Query {
            source: Source {
                table: "test_cases".into(),
                alias: "test_cases".into(),
            },
            joins: vec![],
            select: ["id", "title", "status"]
                .into_iter()
                .map(|key| Projection {
                    field: Some(field(key)),
                    aggregate: None,
                    alias: key.into(),
                })
                .collect(),
            distinct: false,
            filter: vec![eq("issue_id", issue)],
            group_by: vec![],
            having: vec![],
            order_by: ["position", "id"]
                .into_iter()
                .map(|key| Ordering {
                    field: field(key),
                    descending: false,
                })
                .collect(),
            limit: 20,
            cursor,
        },
    )?;
    let mut cases = Vec::with_capacity(page.rows.len());
    for row in page.rows {
        let value = |key: &str| row.iter().find(|c| c.column == key).map(|c| &c.value);
        let (Some(Value::Int64(id)), Some(Value::Text(title)), Some(Value::Text(status))) =
            (value("id"), value("title"), value("status"))
        else {
            return Err(DbError::InvalidQuery);
        };
        cases.push(Case {
            id: *id,
            title: title.clone(),
            status: status.clone(),
        });
    }
    Ok(Output {
        cases,
        next: page.next_cursor,
    })
}

fn write(
    ctx: &mut dyn Ctx,
    tx: u64,
    key: &str,
    step: &str,
    table: &str,
    filter: Vec<Condition>,
    fields: Vec<Cell>,
) -> Result<(), DbError> {
    let outcome = ctx.mutate(
        Some(tx),
        Mutation {
            kind: if filter.is_empty() {
                WriteKind::Insert
            } else {
                WriteKind::Update
            },
            table: table.into(),
            conflict_key: vec![],
            change: Change {
                filter,
                fields,
                expected_version: None,
            },
            operation_key: alloc::format!("{key}:{step}"),
        },
    )?;
    if outcome.affected > 1 || (outcome.affected != 1 && step != "status") {
        return Err(DbError::Conflict);
    }
    Ok(())
}

impl App for TestCases {
    fn run(ctx: &mut dyn Ctx, input: Input) -> Result<Output, DbError> {
        let issue = input.issue_id;
        let key = input.operation_key;
        if let Command::List { cursor } = input.command {
            return list(ctx, issue, cursor);
        }
        let tx = ctx.begin(&key)?;
        let changed = (|| match input.command {
            Command::Create { title } => write(
                ctx,
                tx,
                &key,
                "case",
                "test_cases",
                vec![],
                vec![
                    cell("issue_id", Value::Int64(issue)),
                    cell("title", Value::Text(title)),
                    cell("assignee_id", Value::Null),
                    cell("status", Value::Text("untested".into())),
                    cell("position", Value::Int64(0)),
                ],
            ),
            Command::Run { id, result, note } => {
                write(
                    ctx,
                    tx,
                    &key,
                    "run",
                    "test_runs",
                    vec![],
                    vec![
                        cell("test_case_id", Value::Int64(id)),
                        cell("executed_by", Value::Int64(input.actor_id)),
                        cell("result", Value::Text(result.clone())),
                        cell("note", Value::Text(note)),
                    ],
                )?;
                write(
                    ctx,
                    tx,
                    &key,
                    "status",
                    "test_cases",
                    vec![eq("id", id), eq("issue_id", issue), Condition::All(2)],
                    vec![cell("status", Value::Text(result))],
                )
            }
            Command::List { .. } => Err(DbError::InvalidQuery),
        })();
        if let Err(err) = changed {
            let _ = ctx.rollback(tx);
            return Err(err);
        }
        // The host still owns the outer transaction until the bounded result,
        // current actor permissions and installation generation are checked.
        ctx.commit(tx)?;
        list(ctx, issue, None)
    }
}
