use super::*;
use integration_sdk::app_database::builder::{Direction::*, Filter, change, table, write};

fn context() -> Context {
    Context {
        schema: format!("app_{}", "7".repeat(40)),
        version: 1,
        org: 1,
        region: 20,
        scope: 2,
        actor: 3,
        issue: 4,
        installation: 5,
        generation: 6,
        can_write: true,
        cursor_key: "test-only-cursor-key".into(),
    }
}

fn cell(column: &str, value: Value) -> Cell {
    Cell {
        column: column.into(),
        value,
    }
}

#[test]
fn every_relation_is_scoped_before_join_and_aggregate() {
    let q = table(CASES)
        .left_join(RUNS, "id", "test_case_id")
        .select("id", "id")
        .select("title", "title")
        .group_by("id")
        .group_by("title")
        .aggregate(Aggregate::Count, Some("test_runs.id"), "runs")
        .having(|h| h.where_gt("runs", Value::Int64(0)))
        .order_by("id", Asc)
        .get();
    let ctx = context();
    let select = ctx.select(&q, None).unwrap();
    let (first, joined) = select.sql.split_once(" LEFT JOIN ").unwrap();
    assert!(first.contains("issue_id=$4"));
    let (restricted, tail) = joined.split_once(" ON ").unwrap();
    for key in ["org_id=$1", "region_id=$2", "scope_id=$3", "issue_id=$4"] {
        assert!(first.contains(key) && restricted.contains(key));
    }
    assert!(restricted.contains("EXISTS") && tail.contains(" GROUP BY ") && tail.contains("HAVING (COUNT("));
    assert_eq!(select.params.0, ["0"]);
    let q = table(RUNS)
        .inner_join(CASES, "test_case_id", "id")
        .count_by("result")
        .get();
    assert!(ctx.select(&q, None).unwrap().sql.contains(" INNER JOIN "));
}

#[test]
fn all_operators_are_typed_binds_and_aggregate_precision_is_preserved() {
    let ctx = context();
    let q = table(CASES)
        .filter(|f| {
            f.where_null("assignee_id")
                .or_where(|g| g.where_not_null("assignee_id"))
                .where_eq("id", Value::Int64(7))
                .where_ne("position", Value::Int64(5))
                .where_lt("position", Value::Int64(9))
                .where_lte("position", Value::Int64(10))
                .where_gt("id", Value::Int64(2))
                .where_gte("id", Value::Int64(3))
                .where_between("position", Value::Int64(2), Value::Int64(6))
                .where_like("title", Value::Text("Safari%".into()))
                .where_in("issue_id", vec![])
                .where_not_in("id", vec![])
        })
        .aggregate(Aggregate::Count, None, "total")
        .aggregate(Aggregate::CountDistinct, Some("assignee_id"), "people")
        .aggregate(Aggregate::Sum, Some("position"), "total_position")
        .aggregate(Aggregate::Avg, Some("position"), "mean")
        .aggregate(Aggregate::Min, Some("title"), "first")
        .aggregate(Aggregate::Max, Some("id"), "last")
        .having(|h| h.where_gte("mean", Value::Decimal("0.125".into())))
        .get();
    let select = ctx.select(&q, None).unwrap();
    assert!(!select.sql.contains("Safari") && select.sql.contains("(FALSE)") && select.sql.contains("(TRUE)"));
    assert_eq!(select.params.0.last().unwrap(), "0.125");
    assert_eq!(
        Kind::Number.parse(Some("0.123456789012345678".into())),
        Ok(Value::Decimal("0.123456789012345678".into()))
    );
    assert_eq!(Kind::Number.parse(None), Ok(Value::Null));
    let q = table(CASES).filter(|f| f.where_like("id", Value::Int64(1))).get();
    assert!(matches!(ctx.select(&q, None), Err(InvalidQuery)));
}

#[test]
fn keyset_is_stable_for_equal_and_null_keys_and_bound_to_authority() {
    let mut ctx = context();
    let mut q = table(CASES)
        .order_by("position", Asc)
        .order_by("assignee_id", Desc)
        .paginate(2, None);
    let cursor = ctx.cursor(&q, &[Some("2".into()), None, Some("5".into())]).unwrap();
    let select = ctx.select(&q, Some(&cursor)).unwrap();
    assert!(select.sql.contains("k1 IS NULL AND (k2 >") && select.sql.contains("k2 ASC NULLS LAST"));
    assert_eq!(select.params.0, ["2", "5"]);
    let altered = format!("{cursor}x");
    assert!(matches!(ctx.select(&q, Some(&altered)), Err(InvalidQuery)));
    q.limit = 3;
    assert!(matches!(ctx.select(&q, Some(&cursor)), Err(InvalidQuery)));
    q.limit = 2;
    ctx.generation += 1;
    assert!(matches!(ctx.select(&q, Some(&cursor)), Err(InvalidQuery)));
    ctx.generation -= 1;
    ctx.actor += 1;
    assert!(matches!(ctx.select(&q, Some(&cursor)), Err(InvalidQuery)));
    ctx.actor -= 1;
    ctx.issue += 1;
    assert!(matches!(ctx.select(&q, Some(&cursor)), Err(InvalidQuery)));
}

#[test]
fn schema_and_join_edges_are_an_allowlist() {
    let mut ctx = context();
    for q in [
        table("projects").get(),
        table(CASES).select("region_id", "region").get(),
        table(CASES).select("title", "id").select("status", "id").get(),
        table(CASES).select("id", "id").group_by("title").get(),
        table(CASES)
            .select("title", "title")
            .distinct()
            .order_by("id", Asc)
            .get(),
        table(CASES).inner_join(RUNS, "id", "id").select("id", "id").get(),
    ] {
        assert!(matches!(ctx.select(&q, None), Err(InvalidQuery)));
    }
    assert!(matches!(
        ctx.select(&table(CASES).limit(101).get(), None),
        Err(LimitExceeded)
    ));
    let q = table(RUNS).select("environment", "environment").get();
    assert!(matches!(ctx.select(&q, None), Err(InvalidQuery)));
    ctx.version = 2;
    assert!(ctx.select(&q, None).is_ok());
    ctx.schema = "unmapped".into();
    assert!(matches!(ctx.select(&q, None), Err(Forbidden)));
}

#[test]
fn bulk_validates_all_targets_and_rejects_duplicate_or_unbounded_ids() {
    let mut ctx = context();
    let command = write(CASES, "empty").delete_many(vec![]);
    assert!(ctx.commands(&command, true).unwrap().is_empty());
    let dup = write(CASES, "duplicate").delete_many(vec![2, 2]);
    assert!(matches!(ctx.commands(&dup, true), Err(InvalidQuery)));
    let missing = change(
        vec![cell("position", Value::Int64(2))],
        Filter::new(CASES)
            .where_eq("id", Value::Int64(3))
            .or_where(|q| q.where_null("assignee_id")),
    );
    assert!(matches!(
        ctx.commands(&write(CASES, "target").update_many(vec![missing]), true),
        Err(InvalidQuery)
    ));
    let finite = change(
        vec![cell("status", Value::Text("blocked".into()))],
        Filter::new(CASES).where_in("id", vec![Value::Int64(2), Value::Int64(3)]),
    );
    let bulk = write(CASES, "target").update_many(vec![finite]);
    assert!(ctx.commands(&bulk, false).is_ok());
    assert!(matches!(ctx.commands(&bulk, true), Err(InvalidQuery)));
    ctx.can_write = false;
    assert!(matches!(ctx.commands(&bulk, false), Err(Forbidden)));
}

#[test]
fn upsert_restricts_old_row_and_new_parent_and_refuses_untrusted_fields() {
    let ctx = context();
    let run = change(
        vec![
            cell("id", Value::Int64(2)),
            cell("test_case_id", Value::Int64(10)),
            cell("executed_by", Value::Int64(3)),
            cell("result", Value::Text("passed".into())),
            cell("note", Value::Null),
        ],
        Filter::new(RUNS),
    );
    let mut batch = write(RUNS, "op").upsert_many(vec![run], vec!["id".into()]);
    let plan = ctx.commands(&batch, true).unwrap();
    let (new, old) = plan[0]
        .sql
        .split_once("ON CONFLICT (org_id,region_id,scope_id,id)")
        .unwrap();
    assert!(new.contains("EXISTS") && old.contains("EXISTS"));
    assert!(old.contains("row_version") && !old.contains("passed"));
    batch.conflict_key = vec!["test_case_id".into()];
    assert!(matches!(ctx.commands(&batch, true), Err(InvalidQuery)));
    batch.conflict_key = vec!["id".into()];
    batch.changes[0].fields.push(cell("scope_id", Value::Int64(20)));
    assert!(matches!(ctx.commands(&batch, true), Err(InvalidQuery)));
    batch.changes[0].fields.pop();
    batch.changes[0].fields[2].value = Value::Int64(5);
    assert!(matches!(ctx.commands(&batch, true), Err(Forbidden)));
}

#[test]
fn exact_timestamp_and_byte_limits() {
    let mut params = Params::default();
    assert!(
        params
            .bind(Kind::Time, &Value::Utc("2026-12-14T10:00:00.123456Z".into()))
            .is_ok()
    );
    assert_eq!(
        params.bind(Kind::Time, &Value::Utc("2026-12-14T10:00:00.1234567Z".into())),
        Err(InvalidQuery)
    );
    assert_eq!(
        params.bind(Kind::Text, &Value::Text("x".repeat(2049))),
        Err(InvalidQuery)
    );
    assert_eq!(bounded(&"x".repeat(MAX_BYTES)), Err(LimitExceeded));
}

#[test]
fn titles_must_match_the_trimmed_panel_contract_before_sql() {
    let ctx = context();
    let submit = |title: &str| {
        let fields = vec![
            cell("issue_id", Value::Int64(ctx.issue)),
            cell("title", Value::Text(title.into())),
            cell("status", Value::Text("untested".into())),
            cell("position", Value::Int64(0)),
        ];
        let batch = write(CASES, "create-title").insert_many(vec![change(fields, Filter::new(CASES))]);
        ctx.commands(&batch, true)
    };
    for title in ["", " ", " Leading", "Trailing ", "\tTitle", "Title\n", "\u{2003}Title"] {
        assert!(matches!(submit(title), Err(InvalidQuery)));
    }
    assert!(submit("Two words").is_ok());
    assert!(submit(&"á".repeat(100)).is_ok());
    assert!(matches!(submit(&"á".repeat(101)), Err(InvalidQuery)));
}

#[tokio::test(flavor = "current_thread")]
async fn all_entry_points_refuse_missing_project_scope_before_database_access() {
    // An org installation still requires a real project for every issue.
    let mut ctx = context();
    ctx.scope = 0;
    let target = change(vec![], Filter::new(CASES).where_eq("id", Value::Int64(1)));
    let single = write(CASES, "scoped-delete").delete(target);
    let batch = write(CASES, "scoped-batch").delete_many(vec![1]);
    assert!(matches!(ctx.query(table(CASES).find(1)).await, Err(Forbidden)));
    assert!(matches!(ctx.mutate(single).await, Err(Forbidden)));
    assert!(matches!(ctx.bulk(batch).await, Err(Forbidden)));
}
