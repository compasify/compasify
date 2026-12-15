//! Explicit, disposable PostgreSQL only. No supplied roles, schema, rows or
//! persisted edits: all fixture DDL is enclosed by an explicit rollback.
use super::super::schema;
use super::{CASES, Context, Error, RUNS};
use crate::actions::organizations::bootstrap::create_organization_with_defaults;
use crate::models::{Issue, IssueType, PermissionScheme, Priority, Project, Status, User};
use integration_sdk::app_database::{
    Aggregate, Cell, Change,
    Value::{self, Int64, Text},
    builder::{Direction::Asc, Filter, change, table, write},
};
use laravel::{db, model::create};

fn guarded_app() -> laravel::Application {
    assert_eq!(
        std::env::var("COMPASIFY_WASM_DB_TEST").as_deref(),
        Ok("1"),
        "requires a disposable local PostgreSQL cluster"
    );
    assert_eq!(std::env::var("APP_ENV").as_deref(), Ok("testing"));
    let url = url::Url::parse(&std::env::var("DATABASE_URL").expect("explicit local PostgreSQL DATABASE_URL"))
        .expect("database URL");
    assert!(matches!(url.scheme(), "postgres" | "postgresql"));
    assert!(matches!(url.host_str(), Some("127.0.0.1" | "[::1]")));
    assert!(url.path().len() > 1);
    crate::testing::create()
}

// laravel-rust-database 0.3.0 uses the migration macro's cfg!(test)
// to reserve <base>_unit_<n> for --lib. Integration slots (<base>_<n>)
// belong to a different executable and must not be admitted here.
fn is_unit_slot(base: &str, slot: &str) -> bool {
    // Longer names may use a hashed prefix or PostgreSQL truncation.
    // Fail closed rather than guessing which database the fixture owns.
    if base.is_empty() || base.len() > 53 || slot.len() > 63 {
        return false;
    }
    let Some(number) = slot.strip_prefix(base).and_then(|s| s.strip_prefix("_unit_")) else {
        return false;
    };
    number.parse::<u32>().is_ok_and(|n| n > 0 && number == n.to_string())
}

#[test]
fn wasm_database_postgres_requires_an_exact_unit_slot() {
    assert!(is_unit_slot("laravel", "laravel_unit_1"));
    assert!(is_unit_slot("app_test", "app_test_unit_12"));
    for other in [
        "laravel",
        "laravel_1",
        "other_unit_1",
        "laravel_unit_",
        "laravel_unit_0",
        "laravel_unit_01",
        "laravel_unit_+1",
        "laravel_unit_1_extra",
        "laravel_unit_seed_1",
    ] {
        assert!(!is_unit_slot("laravel", other));
    }
    assert!(!is_unit_slot("", "_unit_1"));
    assert!(!is_unit_slot(&"x".repeat(54), &format!("{}_unit_1", "x".repeat(54))));
}

async fn prepare(s: &str) -> laravel::Result<()> {
    // The framework leases an isolated, migrated slot rather than the base DB.
    let slot = db::query!("SELECT current_database()::text")
        .scalar::<String>()
        .await?
        .unwrap();
    let base = url::Url::parse(&std::env::var("DATABASE_URL").unwrap()).unwrap();
    assert!(is_unit_slot(base.path().trim_start_matches('/'), &slot));
    assert_eq!(db::query!("SELECT rolsuper AND inet_server_addr() IN ('127.0.0.1'::inet,'::1'::inet) FROM pg_roles WHERE rolname=current_user").scalar::<bool>().await?,Some(true));
    assert_eq!(
        db::query!("SELECT count(*) FROM organizations").scalar::<i64>().await?,
        Some(0)
    );
    db::query!("SET LOCAL statement_timeout='3s'").statement().await?;
    for role in ["owner", "reader", "writer"] {
        schema::ddl(format!(
            "CREATE ROLE {s}_{role} NOLOGIN NOINHERIT NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS"
        ))
        .await?;
    }
    schema::apply(s, 1).await
}

async fn tenant(s: &str, owner: &User, org: u64, key: &str, region: i64) -> laravel::Result<Context> {
    let scheme = PermissionScheme::first_where(
        PermissionScheme::organization_id.eq(org) & PermissionScheme::is_default.eq(true),
    )
    .await?
    .unwrap();
    let project = create!(Project {
        organization_id: org,
        key: key,
        name: key,
        permission_scheme_id: scheme.id
    })
    .await?;
    let issue_type = IssueType::first_where(IssueType::organization_id.eq(org))
        .await?
        .unwrap();
    let status = Status::first_where(Status::organization_id.eq(org) & Status::slug.eq("to-do"))
        .await?
        .unwrap();
    let priority = Priority::first_where(Priority::organization_id.eq(org)).await?.unwrap();
    let mut issues = Vec::new();
    for n in 1..=2_i64 {
        let issue = create!(Issue {
            organization_id: org,
            project_id: project.id,
            issue_type_id: issue_type.id,
            status_id: status.id,
            priority_id: priority.id,
            key: format!("{key}-{n}"),
            issue_number: n,
            summary: "Scoped fixture",
            reporter_id: owner.id
        })
        .await?;
        issues.push(issue.id as i64);
    }
    Ok(Context {
        schema: s.into(),
        version: 1,
        org: org as i64,
        region,
        scope: project.id as i64,
        actor: owner.id as i64,
        issue: issues[0],
        installation: region,
        generation: 1,
        can_write: true,
        cursor_key: "local-cursor-only".into(),
    })
}

fn cell(column: &str, value: Value) -> Cell {
    Cell {
        column: column.into(),
        value,
    }
}
fn case(id: i64, ctx: &Context, title: &str) -> Change {
    change(
        vec![
            cell("id", Int64(id)),
            cell("issue_id", Int64(ctx.issue)),
            cell("title", Text(title.into())),
            cell("position", Int64(1)),
            cell("status", Text("untested".into())),
            cell("assignee_id", Value::Null),
        ],
        Filter::new(CASES),
    )
}
fn run(parent: i64, ctx: &Context, result: &str) -> Change {
    change(
        vec![
            cell("test_case_id", Int64(parent)),
            cell("executed_by", Int64(ctx.actor)),
            cell("result", Text(result.into())),
            cell("note", Value::Null),
        ],
        Filter::new(RUNS),
    )
}

async fn check_reads(a: &Context) {
    let page = |c| {
        table(CASES)
            .filter(|p| {
                p.where_in("issue_id", vec![Int64(a.issue)]).where_group(|g| {
                    g.where_eq("assignee_id", Int64(a.actor))
                        .or_where(|o| o.where_null("assignee_id"))
                })
            })
            .select("id", "id")
            .order_by("position", Asc)
            .paginate(1, c)
    };
    let first = a.query(page(None)).await.unwrap();
    assert_eq!(first.rows, vec![vec![cell("id", Int64(100))]]);
    let next = a.query(page(Some(first.next_cursor.unwrap()))).await.unwrap();
    assert_eq!(next.rows, vec![vec![cell("id", Int64(200))]]);
    assert_eq!(next.next_cursor, None);
    let joined = table(CASES)
        .left_join(RUNS, "id", "test_case_id")
        .select("id", "id")
        .group_by("id")
        .aggregate(Aggregate::Count, Some("test_runs.id"), "runs")
        .order_by("id", Asc);
    let cases = a.query(joined.clone().get()).await.unwrap().rows;
    assert_eq!(
        cases,
        vec![
            vec![cell("id", Int64(100)), cell("runs", Int64(3))],
            vec![cell("id", Int64(200)), cell("runs", Int64(0))]
        ]
    );
    assert_eq!(
        a.query(joined.having(|f| f.where_gt("runs", Int64(0))).get())
            .await
            .unwrap()
            .rows,
        cases[..1]
    );
    let groups = table(RUNS)
        .inner_join(CASES, "test_case_id", "id")
        .count_by("result")
        .order_by("result", Asc)
        .get();
    assert_eq!(
        a.query(groups).await.unwrap().rows,
        vec![
            vec![cell("key", Text("failed".into())), cell("count", Int64(1))],
            vec![cell("key", Text("passed".into())), cell("count", Int64(2))]
        ]
    );
    let empty = table(CASES)
        .filter(|f| f.where_in("id", vec![]))
        .aggregate(Aggregate::Count, None, "n")
        .aggregate(Aggregate::Avg, Some("position"), "avg")
        .get();
    assert_eq!(
        a.query(empty).await.unwrap().rows,
        vec![vec![cell("n", Int64(0)), cell("avg", Value::Null)]]
    );
}

async fn exercise(s: &str) -> laravel::Result<()> {
    let left = User::factory().create().await?;
    let right = User::factory().create().await?;
    let org = create_organization_with_defaults(&left, "First local tenant", None)
        .await?
        .id;
    let other = create_organization_with_defaults(&right, "Second local tenant", None)
        .await?
        .id;
    // A and B share an org installation and region but use different projects.
    let mut a = Box::pin(tenant(s, &left, org, "AAA", 80)).await?;
    let b = Box::pin(tenant(s, &left, org, "BBB", 80)).await?;
    let c = Box::pin(tenant(s, &right, other, "CCC", 90)).await?;
    for ctx in [&a, &b, &c] {
        let inserted = ctx
            .bulk(write(CASES, "cases").insert_many(vec![case(100, ctx, "First"), case(200, ctx, "Second")]))
            .await
            .unwrap();
        assert_eq!(inserted[1].ids, vec![vec![cell("id", Int64(200))]]);
    }
    let hidden = Issue::first_where(Issue::project_id.eq(a.scope as u64) & Issue::issue_number.eq(2_i64))
        .await?
        .unwrap();
    let original = a.issue;
    a.issue = hidden.id as i64;
    a.mutate(write(CASES, "hidden").insert(case(900, &a, "Other issue")))
        .await
        .unwrap();
    a.mutate(write(RUNS, "hidden-run").insert(run(900, &a, "blocked")))
        .await
        .unwrap();
    a.issue = original;
    for ctx in [&b, &c] {
        ctx.mutate(write(RUNS, "other-run").insert(run(100, ctx, "blocked")))
            .await
            .unwrap();
    }
    a.bulk(write(RUNS, "history").insert_many(vec![
        run(100, &a, "passed"),
        run(100, &a, "passed"),
        run(100, &a, "failed"),
    ]))
    .await
    .unwrap();
    let bad = a
        .bulk(write(RUNS, "wrong-parent").insert_many(vec![run(100, &a, "passed"), run(900, &a, "passed")]))
        .await;
    assert_eq!(bad, Err(Error::NotFound));
    assert_eq!(
        a.bulk(write(CASES, "wrong-row").delete_many(vec![200, 900])).await,
        Err(Error::NotFound)
    );
    assert_eq!(
        a.bulk(write(CASES, "fk").delete_many(vec![100])).await,
        Err(Error::Conflict)
    );
    assert!(a.query(table(CASES).find(900)).await.unwrap().rows.is_empty());
    let assign = change(
        vec![cell("assignee_id", Int64(c.actor))],
        Filter::new(CASES).where_eq("id", Int64(100)),
    );
    assert_eq!(
        a.mutate(write(CASES, "unrelated-person").update(assign)).await,
        Err(Error::NotFound)
    );
    Box::pin(check_reads(&a)).await;
    let patch = |n| {
        change(
            vec![cell("position", Int64(n))],
            Filter::new(CASES).where_eq("id", Int64(n)),
        )
    };
    a.bulk(write(CASES, "sort").update_many(vec![patch(200), patch(100)]))
        .await
        .unwrap();
    a.bulk(write(CASES, "replace").upsert_many(vec![case(200, &a, "New title")], vec!["id".into()]))
        .await
        .unwrap();
    let lookup = || table(CASES).select("title", "title").find(200);
    assert_eq!(
        a.query(lookup()).await.unwrap().rows[0][0].value,
        Text("New title".into())
    );
    a.bulk(write(CASES, "remove").delete_many(vec![200])).await.unwrap();
    assert!(a.query(lookup()).await.unwrap().rows.is_empty());
    for ctx in [&b, &c] {
        assert_eq!(
            ctx.query(lookup()).await.unwrap().rows[0][0].value,
            Text("Second".into())
        );
    }
    schema::apply(s, 2).await?;
    let env = || table(RUNS).select("environment", "environment").first();
    assert_eq!(a.query(env()).await, Err(Error::InvalidQuery));
    a.version = 2;
    assert_eq!(a.query(env()).await.unwrap().rows[0][0].value, Value::Null);
    Ok(())
}

#[laravel::test(app = guarded_app)]
async fn wasm_database_postgres() -> laravel::Result<()> {
    let s = format!("app_{}", hex::encode(rand::random::<[u8; 20]>()));
    let mut tx = db::default_connection()?.begin().await?;
    let result = tx
        .scope(async |_| {
            prepare(&s).await?;
            Box::pin(exercise(&s)).await
        })
        .await;
    tx.rollback().await?;
    result?;
    assert_eq!(
        db::query!("SELECT count(*) FROM pg_namespace WHERE nspname={s}")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    let role = format!("{s}_reader");
    assert_eq!(
        db::query!("SELECT count(*) FROM pg_roles WHERE rolname={role}")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    Ok(())
}
