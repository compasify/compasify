//! Explicit native test host backed by temporary PostgreSQL tables. This is
//! a bounded implementation of the scripted test fixture, NOT a general SQL
//! compiler. Even a successful app commit releases only an inner savepoint.
use super::*;
use crate::native::Invoke;
use std::{env, time::Duration};
use tokio::runtime::Runtime;
use tokio_postgres::{Client, Config, NoTls};

struct PgFixture<'a> {
    host: Fixture,
    runtime: &'a Runtime,
    client: &'a Client,
}

async fn execute(client: &Client, call: Call, answer: Answer) -> Result<Answer, DbError> {
    let failure = |_| DbError::TransactionAborted;
    match call {
        Call::Begin(_) => client.batch_execute("SAVEPOINT app").await.map_err(failure)?,
        Call::Rollback(_) => client
            .batch_execute("ROLLBACK TO SAVEPOINT app")
            .await
            .map_err(failure)?,
        Call::Commit(_) => client.batch_execute("RELEASE SAVEPOINT app").await.map_err(failure)?,
        Call::Mutate(_, mutation) => {
            // next() already checked the complete typed operation and scope.
            let count = match mutation.operation_key.as_str() {
                "trial:case" => {
                    client
                        .execute(
                            "INSERT INTO pg_temp.cases(id,issue_id,title,status) VALUES ($1,$2,$3,'untested')",
                            &[&CASE, &ISSUE, &TITLE],
                        )
                        .await
                }
                "trial:run" => {
                    client
                        .execute("INSERT INTO pg_temp.runs(id,actor_id) VALUES ($1,$2)", &[&CASE, &ACTOR])
                        .await
                }
                "trial:status" => {
                    client
                        .execute(
                            "UPDATE pg_temp.cases SET status='passed' WHERE issue_id=$1 AND id=$2 AND EXISTS
                     (SELECT 1 FROM pg_temp.runs WHERE id=$2 AND actor_id=$3)",
                            &[&ISSUE, &CASE, &ACTOR],
                        )
                        .await
                }
                _ => return Err(DbError::Forbidden),
            }
            .map_err(failure)?;
            if count != 1 {
                return Err(DbError::Conflict);
            }
        }
        Call::Query(_, _) => {
            let result = client
                .query(
                    "SELECT id,title,status FROM pg_temp.cases WHERE issue_id=$1 ORDER BY id LIMIT 20",
                    &[&ISSUE],
                )
                .await
                .map_err(failure)?;
            let rows = result
                .into_iter()
                .map(|r| {
                    vec![
                        Cell {
                            column: "id".into(),
                            value: Value::Int64(r.get(0)),
                        },
                        Cell {
                            column: "title".into(),
                            value: Value::Text(r.get(1)),
                        },
                        Cell {
                            column: "status".into(),
                            value: Value::Text(r.get(2)),
                        },
                    ]
                })
                .collect();
            return Ok(Answer::Page(Page {
                rows,
                next_cursor: None,
            }));
        }
        Call::Bulk(_, _) => return Err(DbError::Forbidden),
    }
    Ok(answer)
}

impl Host for PgFixture<'_> {
    fn dispatch(&mut self, call: Call) -> Result<Answer, DbError> {
        let answer = self.host.next(&call)?;
        self.runtime.block_on(execute(self.client, call, answer))
    }
}

/// Run on a synchronous test thread. Requires an explicit loopback port,
/// nonempty test user and password, APP_ENV=testing and an isolated database
/// named compasify_sdk_test. No fallback to application environment or URL.
pub fn postgres_contract(invoke: Invoke) -> Result<(), DbError> {
    if env::var("APP_ENV").as_deref() != Ok("testing") || tokio::runtime::Handle::try_current().is_ok() {
        return Err(DbError::Forbidden);
    }
    let setting = |key| env::var(key).ok().filter(|v| !v.is_empty()).ok_or(DbError::Forbidden);
    let port = setting("COMPASIFY_SDK_TEST_PORT")?
        .parse::<u16>()
        .ok()
        .filter(|p| *p > 0)
        .ok_or(DbError::Forbidden)?;
    let mut config = Config::new();
    config
        .host("127.0.0.1")
        .port(port)
        .dbname("compasify_sdk_test")
        .user(setting("COMPASIFY_SDK_TEST_USER")?)
        .password(setting("COMPASIFY_SDK_TEST_PASSWORD")?)
        .connect_timeout(Duration::from_secs(3));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| DbError::TransactionAborted)?;
    let failure = |_| DbError::TransactionAborted;
    let (client, conn) = rt.block_on(config.connect(NoTls)).map_err(failure)?;
    let _connection = rt.spawn(conn);
    let row = rt
        .block_on(client.query_one(
            "SELECT current_database()='compasify_sdk_test' AND inet_server_addr()='127.0.0.1'::inet",
            &[],
        ))
        .map_err(failure)?;
    if !row.get::<_, bool>(0) {
        return Err(DbError::Forbidden);
    }
    for scenario in scenarios() {
        rt.block_on(client.batch_execute(
            "BEGIN; SET LOCAL search_path=pg_catalog,pg_temp; SET LOCAL statement_timeout='3s';
             CREATE TEMP TABLE cases(id bigint PRIMARY KEY,issue_id bigint,title text,status text) ON COMMIT DROP;
             CREATE TEMP TABLE runs(id bigint REFERENCES pg_temp.cases(id),actor_id bigint) ON COMMIT DROP;",
        ))
        .map_err(failure)?;
        let creating = matches!(scenario.input.command, Command::Create { .. });
        if !creating {
            rt.block_on(client.execute(
                "INSERT INTO pg_temp.cases VALUES ($1,$2,$3,'untested')",
                &[&CASE, &ISSUE, &TITLE],
            ))
            .map_err(failure)?;
        }
        let mut fixture = PgFixture {
            host: scenario.host,
            runtime: &rt,
            client: &client,
        };
        let result = invoke(scenario.input, &mut fixture);
        let writes = rt
            .block_on(client.query_one(
                "SELECT (SELECT count(*) FROM pg_temp.cases)+(SELECT count(*) FROM pg_temp.runs)",
                &[],
            ))
            .map_err(failure)?
            .get::<_, i64>(0);
        rt.block_on(client.batch_execute("ROLLBACK")).map_err(failure)?;
        let expected = if scenario.expected.is_err() && creating {
            0
        } else if scenario
            .expected
            .as_ref()
            .is_ok_and(|out| out.cases[0].status == "passed")
        {
            2
        } else {
            1
        };
        if result != scenario.expected || !fixture.host.verified() || writes != expected {
            return Err(DbError::Conflict);
        }
    }
    Ok(())
}
