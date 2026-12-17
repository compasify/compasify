use super::*;
use integration_sdk::{
    app_database as d,
    app_package::{EMPTY_COMPONENT, digest},
};
use std::time::{Duration, Instant};
use wit::compasify::app::database as w;

// The compile gate is intentionally non-queuing. Keep cold tests deterministic
// even when Cargo runs the unit tests in parallel.
pub(crate) static COLD: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn guest() -> Vec<u8> {
    let path = std::env::var_os("COMPASIFY_TEST_COMPONENT")
        .expect("build test-cases for wasm32-wasip2 --release and set COMPASIFY_TEST_COMPONENT");
    std::fs::read(path).expect("compiled Test Cases component")
}
fn input(command: Command) -> Input {
    Input {
        issue_id: 71,
        actor_id: 12,
        operation_key: "operation".into(),
        command,
    }
}
fn list() -> Input {
    input(Command::List { cursor: None })
}
fn run() -> Input {
    input(Command::Run {
        id: 45,
        result: "passed".into(),
        note: "Safari".into(),
    })
}

#[test]
fn manifests_match_the_checked_in_migrations_and_sdk_wit() {
    assert_eq!(include_str!("../wit/database.wit"), d::WIT);
    let snapshots = [
        include_bytes!("../../compasify-apps/src/actions/apps/host/profiles/1.json").as_slice(),
        include_bytes!("../../compasify-apps/src/actions/apps/host/profiles/2.json").as_slice(),
    ];
    for (i, bytes) in [
        include_bytes!("../../compasify-apps/src/actions/apps/host/profiles/v1.json").as_slice(),
        include_bytes!("../../compasify-apps/src/actions/apps/host/profiles/v2.json").as_slice(),
    ]
    .iter()
    .enumerate()
    {
        let descriptor = integration_sdk::app_manifest::AppManifest::parse(bytes).unwrap();
        assert_eq!(serde_json::to_vec(&descriptor).unwrap(), *bytes);
        let database = descriptor.database.unwrap();
        assert_eq!(database.version as usize, i + 1);
        assert_eq!(serde_json::to_vec(&database.tables).unwrap(), snapshots[i]);
        for (m, b) in database.migrations.iter().zip(snapshots) {
            assert_eq!(m.digest, digest(b));
        }
    }
}

#[tokio::test]
async fn verification_needs_the_exact_digest_and_wit_interface() {
    let _lock = COLD.lock().await;
    let bytes = guest();
    let hash = digest(&bytes);
    verify(&bytes, &hash).await.unwrap();
    assert_eq!(verify(EMPTY_COMPONENT, &hash).await, Err(Fault::Digest));
    assert_eq!(verify(EMPTY_COMPONENT, &digest(EMPTY_COMPONENT)).await, Err(Fault::Abi));
    assert_eq!(verify(&vec![0; 512 * 1024 + 1], &hash).await, Err(Fault::Limit));
    assert!(cache::hit(&hash).is_some());
}

fn page() -> Page {
    Page {
        rows: vec![vec![
            d::Cell {
                column: "id".into(),
                value: d::Value::Int64(45),
            },
            d::Cell {
                column: "title".into(),
                value: d::Value::Text("Mở bảng".into()),
            },
            d::Cell {
                column: "status".into(),
                value: d::Value::Text("passed".into()),
            },
        ]],
        next_cursor: Some("next".into()),
    }
}

async fn exercise(input: Input) -> (Output, Vec<Call>) {
    let bytes = guest();
    let (tx, mut rx) = mpsc::channel::<Request>(1);
    let driver = tokio::spawn(async move {
        let mut calls = Vec::new();
        while let Some(request) = rx.recv().await {
            let reply = match &request.call {
                Call::Query(None, q) => {
                    assert_eq!(q.source.table, "test_cases");
                    assert_eq!(q.limit, 20);
                    assert!(
                        matches!(&q.filter[..],[d::Condition::Test(test)] if test.field.column=="issue_id" && test.values==[d::Value::Int64(71)])
                    );
                    Answer::Page(page())
                }
                Call::Begin(key) if key == "operation" => Answer::Handle(9),
                Call::Commit(9) => Answer::Done,
                Call::Mutate(Some(9), _) => Answer::Write(WriteResult {
                    ids: vec![],
                    affected: 1,
                }),
                other => panic!("unexpected host request: {other:?}"),
            };
            calls.push(request.call);
            request.reply.send(Ok(reply)).unwrap();
        }
        calls
    });
    let result = invoke(&bytes, &digest(&bytes), input, tx).await.unwrap();
    (result, driver.await.unwrap())
}

#[tokio::test]
async fn real_component_reads_creates_and_records_results_through_wit() {
    let _lock = COLD.lock().await;
    let (out, reads) = exercise(list()).await;
    assert_eq!(reads.len(), 1);
    assert_eq!(out.cases[0].title, "Mở bảng");
    assert_eq!(out.next.as_deref(), Some("next"));
    let (_, created) = exercise(input(Command::Create { title: "Trial".into() })).await;
    assert!(
        matches!(&created[..],[Call::Begin(_),Call::Mutate(_,m),Call::Commit(9),Call::Query(None,_)] if m.operation_key=="operation:case")
    );
    let (_, calls) = exercise(run()).await;
    assert!(
        matches!(&calls[..],[Call::Begin(_),Call::Mutate(_,a),Call::Mutate(_,b),Call::Commit(9),Call::Query(None,_)]
                     if a.table=="test_runs" && b.table=="test_cases" && a.operation_key=="operation:run" && b.operation_key=="operation:status")
    );
}

#[tokio::test]
async fn denied_writes_abort_and_do_not_continue_to_commit() {
    let _lock = COLD.lock().await;
    let bytes = guest();
    let (tx, mut rx) = mpsc::channel::<Request>(1);
    let task = tokio::spawn(async move {
        let request = rx.recv().await.unwrap();
        assert!(matches!(request.call, Call::Begin(_)));
        request.reply.send(Ok(Answer::Handle(9))).unwrap();
        let request = rx.recv().await.unwrap();
        assert!(matches!(request.call, Call::Mutate(Some(9), _)));
        request.reply.send(Err(DatabaseError::Forbidden)).unwrap();
        assert!(rx.recv().await.is_none());
    });
    assert_eq!(
        invoke(&bytes, &digest(&bytes), run(), tx).await,
        Err(Fault::Database(DatabaseError::Forbidden))
    );
    task.await.unwrap();
}

#[tokio::test]
async fn fuel_and_elapsed_budgets_do_not_poison_the_next_store() {
    let _lock = COLD.lock().await;
    let bytes = guest();
    let prepared = engine::prepare(&bytes, &digest(&bytes)).await.unwrap();
    let (tx, _rx) = mpsc::channel(1);
    assert_eq!(
        engine::run_with_budget(&prepared, list().checked().unwrap(), tx.clone(), Instant::now(), 100),
        Err(Fault::Timeout)
    );
    assert_eq!(
        engine::run_with_budget(
            &prepared,
            list().checked().unwrap(),
            tx,
            Instant::now() + Duration::from_secs(2),
            0
        ),
        Err(Fault::Trap)
    );
    let (tx, mut rx) = mpsc::channel::<Request>(1);
    let worker = tokio::spawn(async move {
        let mut request = rx.recv().await.unwrap();
        request.reply.closed().await;
    });
    let start = Instant::now();
    assert_eq!(invoke(&bytes, &digest(&bytes), list(), tx).await, Err(Fault::Timeout));
    assert!(start.elapsed() < Duration::from_secs(2));
    worker.await.unwrap();
    assert_eq!(exercise(list()).await.0.cases.len(), 1);
}

#[test]
fn growth_limits_apply_to_each_store() {
    let (tx, _rx) = mpsc::channel(1);
    let state = bridge::State::new(tx, Instant::now() + Duration::from_secs(1));
    let engine = wasmtime::Engine::default();
    let mut store = wasmtime::Store::new(&engine, state);
    store.limiter(|s| &mut s.limits);
    let memory = wasmtime::Memory::new(&mut store, wasmtime::MemoryType::new(1, None)).unwrap();
    assert!(memory.grow(&mut store, 256).is_err());
}

#[test]
fn command_and_result_limits_are_checked_outside_the_guest() {
    assert!(serde_json::from_str::<Command>(r#"{"kind":"list","issue_id":4}"#).is_err());
    assert!(
        input(Command::Create {
            title: "é".repeat(101)
        })
        .checked()
        .is_err()
    );
    let case = || panel::TestCase {
        id: 1,
        title: "Trial".into(),
        status: "passed".into(),
    };
    let mut padded = case();
    padded.title = " Trial ".into();
    let invalid = panel::Output {
        cases: vec![padded],
        next: None,
    };
    assert_eq!(Output::try_from(invalid), Err(Fault::Limit));
    let duplicate = panel::Output {
        cases: vec![case(), case()],
        next: None,
    };
    assert_eq!(Output::try_from(duplicate), Err(Fault::Limit));
    let large = panel::Output {
        cases: (0..21).map(|_| case()).collect(),
        next: None,
    };
    assert_eq!(Output::try_from(large), Err(Fault::Limit));
}

#[test]
fn typed_batch_and_exact_values_round_trip() {
    let factor = "123.4567890123456789012345";
    let batch = w::Batch {
        kind: w::WriteKind::Upsert,
        table: "test_cases".into(),
        conflict_key: vec!["id".into()],
        changes: vec![w::Change {
            fields: vec![
                w::Cell {
                    column: "amount".into(),
                    value: w::Value::Decimal(factor.into()),
                },
                w::Cell {
                    column: "note".into(),
                    value: w::Value::Null,
                },
            ],
            filter: vec![],
            expected_version: Some(17),
        }],
        operation_key: "batch".into(),
    };
    let mapped = d::Bulk::from(batch);
    assert_eq!(mapped.changes[0].fields[0].value, d::Value::Decimal(factor.into()));
    assert_eq!(mapped.changes[0].fields[1].value, d::Value::Null);
    assert_eq!(mapped.changes[0].expected_version, Some(17));
    assert_eq!(mapped.kind, d::WriteKind::Upsert);
}

#[tokio::test]
async fn component_cannot_allocate_a_second_memory_in_the_same_store() {
    let _lock = COLD.lock().await;
    let bytes = guest();
    let pre = engine::prepare(&bytes, &digest(&bytes)).await.unwrap();
    let (tx, _rx) = mpsc::channel(1);
    let state = bridge::State::new(tx, Instant::now() + Duration::from_secs(2));
    let mut store = wasmtime::Store::new(pre.engine(), state);
    store.limiter(|s| &mut s.limits);
    store.set_fuel(8_000_000).unwrap();
    store.set_epoch_deadline(200);
    // StoreLimits counts instance resources, not host-created handles.
    pre.instantiate(&mut store).unwrap();
    assert!(pre.instantiate(&mut store).is_err());
}

#[cfg(feature = "sdk-examples")]
#[tokio::test]
async fn verification_guest_uses_grouped_joins_and_rolled_back_bulk_through_wit() {
    let _lock = COLD.lock().await;
    let path = std::env::var_os("COMPASIFY_TEST_SDK_COMPONENT").expect("build the separate sdk_probe example first");
    let bytes = std::fs::read(path).unwrap();
    let (tx, mut rx) = mpsc::channel::<Request>(1);
    let task = tokio::spawn(async move {
        for (kind, group) in [(d::JoinKind::Left, "id"), (d::JoinKind::Inner, "result")] {
            let request = rx.recv().await.unwrap();
            let Call::Query(None, q) = request.call else {
                panic!("expected an independent query")
            };
            assert_eq!(q.joins[0].kind, kind);
            assert_eq!(q.group_by[0].column, group);
            assert_eq!(q.select[1].aggregate, Some(d::Aggregate::Count));
            assert_eq!(q.select[1].field.as_ref().unwrap().source, "test_runs");
            let rows = if group == "id" {
                [(d::Value::Int64(1), 0), (d::Value::Int64(2), 3)]
            } else {
                [
                    (d::Value::Text("failed".into()), 1),
                    (d::Value::Text("passed".into()), 2),
                ]
            }
            .into_iter()
            .map(|(value, n)| {
                vec![
                    d::Cell {
                        column: group.into(),
                        value,
                    },
                    d::Cell {
                        column: "runs".into(),
                        value: d::Value::Int64(n),
                    },
                ]
            })
            .collect();
            request
                .reply
                .send(Ok(Answer::Page(Page {
                    rows,
                    next_cursor: None,
                })))
                .unwrap();
        }
        let request = rx.recv().await.unwrap();
        assert!(matches!(request.call, Call::Begin(_)));
        request.reply.send(Ok(Answer::Handle(7))).unwrap();
        let request = rx.recv().await.unwrap();
        let Call::Bulk(Some(7), batch) = request.call else {
            panic!("expected typed bulk")
        };
        assert_eq!(batch.changes.len(), 2);
        assert_eq!(batch.operation_key, "operation:batch");
        assert_eq!(batch.changes[1].fields[0].value, d::Value::Int64(71));
        request
            .reply
            .send(Ok(Answer::Batch(vec![
                WriteResult {
                    ids: vec![],
                    affected: 1
                };
                2
            ])))
            .unwrap();
        let request = rx.recv().await.unwrap();
        assert!(matches!(request.call, Call::Rollback(7)));
        request.reply.send(Ok(Answer::Done)).unwrap();
        assert!(rx.recv().await.is_none());
    });
    assert_eq!(
        invoke(&bytes, &digest(&bytes), list(), tx).await,
        Err(Fault::Database(DatabaseError::TransactionAborted))
    );
    task.await.unwrap();
}
