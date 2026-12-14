//! Host side of the Test Cases v1/v2 database contract. All entry points
//! require the dispatcher's live, authorized invocation transaction. Receipt,
//! generation and deadline checks remain at that boundary, not in guest data.
#[cfg(all(test, feature = "wasm-apps"))]
mod postgres;
mod read;
#[cfg(test)]
mod tests;
mod write;

use integration_sdk::app_database::{
    Aggregate, Bulk, Cell, Change, Comparison, Condition, DatabaseError as Error, Field, JoinKind, Mutation, Page,
    Projection, Query, Source, Value, WriteKind, WriteResult, check_conditions,
};
use laravel::db;
use std::collections::BTreeSet;

use Error::{Conflict, Forbidden, InvalidQuery, LimitExceeded, NotFound, Timeout, TransactionAborted};
type Result<T> = std::result::Result<T, Error>;
const MAX_ROWS: usize = 100;
const MAX_BYTES: usize = 64 * 1024;
const MAX_ID: i64 = 9_007_199_254_740_991;

pub(super) struct Context {
    pub schema: String,
    pub version: u32,
    pub org: i64,
    pub region: i64,
    pub scope: i64,
    pub actor: i64,
    pub issue: i64,
    pub installation: i64,
    pub generation: i64,
    pub can_write: bool,
    pub cursor_key: String,
}

fn sql_error(err: laravel::Error) -> Error {
    match err
        .downcast_ref::<db::DatabaseError>()
        .and_then(|e| e.as_server_error())
        .and_then(|s| s.code.as_deref())
    {
        Some("23505" | "23503" | "40001" | "40P01") => Conflict,
        Some("23502" | "23514" | "22P02" | "22025" | "22003") => InvalidQuery,
        Some("57014" | "55P03") => Timeout,
        _ => TransactionAborted,
    }
}

fn bounded<T: serde::Serialize>(input: &T) -> Result<Vec<u8>> {
    let bytes = serde_json::to_vec(input).map_err(|_| InvalidQuery)?;
    if bytes.len() > MAX_BYTES {
        return Err(LimitExceeded);
    }
    Ok(bytes)
}

fn identifier(name: &str) -> bool {
    (1..=48).contains(&name.len())
        && name.as_bytes()[0].is_ascii_lowercase()
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

const CASES: &str = "test_cases";
const RUNS: &str = "test_runs";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Int,
    Number,
    Text,
    Time,
}

impl Kind {
    fn cast(self) -> &'static str {
        match self {
            Self::Int => "bigint",
            Self::Number => "numeric",
            Self::Text => "text",
            Self::Time => "timestamptz",
        }
    }
    fn parse(self, value: Option<String>) -> Result<Value> {
        let Some(text) = value else { return Ok(Value::Null) };
        Ok(match self {
            Self::Int => Value::Int64(text.parse().map_err(|_| TransactionAborted)?),
            Self::Number => Value::Decimal(text),
            Self::Text => Value::Text(text),
            Self::Time => Value::Utc(text),
        })
    }
    fn wire(self, field: &str) -> String {
        if self == Self::Time {
            format!("to_char({field} AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"')")
        } else {
            format!("({field})::text")
        }
    }
}

impl Context {
    fn validate(&self) -> Result<()> {
        if self.schema.len() != 44
            || !self.schema.starts_with("app_")
            || !self.schema[4..]
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
            || !matches!(self.version, 1 | 2)
            || [
                self.org,
                self.region,
                self.scope,
                self.actor,
                self.issue,
                self.installation,
                self.generation,
            ]
            .iter()
            .any(|&n| n <= 0)
        {
            return Err(Forbidden);
        }
        Ok(())
    }
    // Only this exact reviewed schema is executable in this phase. Do not
    // resolve guest strings via search_path or permission to arbitrary tables.
    fn columns(&self, table: &str) -> Result<&'static [&'static str]> {
        match table {
            CASES => Ok(&["id", "issue_id", "title", "assignee_id", "status", "position"]),
            RUNS if self.version == 2 => Ok(&[
                "id",
                "test_case_id",
                "executed_by",
                "result",
                "note",
                "executed_at",
                "environment",
            ]),
            RUNS => Ok(&["id", "test_case_id", "executed_by", "result", "note", "executed_at"]),
            _ => Err(InvalidQuery),
        }
    }
    fn kind(&self, table: &str, col: &str) -> Result<Kind> {
        if !self.columns(table)?.contains(&col) {
            return Err(InvalidQuery);
        }
        Ok(match col {
            "title" | "note" | "status" | "result" | "environment" => Kind::Text,
            "executed_at" => Kind::Time,
            _ => Kind::Int,
        })
    }
    fn visible(&self, table: &str, alias: &str) -> String {
        let row = scope(alias);
        let parent = if table == CASES {
            format!(r#""{alias}".issue_id=$4"#)
        } else {
            self.parent(&format!(r#""{alias}".test_case_id"#))
        };
        format!("({row} AND {parent})")
    }
    fn parent(&self, id: &str) -> String {
        let schema = &self.schema;
        let row = scope("_parent");
        format!(
            r#"EXISTS (SELECT 1 FROM "{schema}".test_cases AS "_parent" WHERE {row} AND "_parent".issue_id=$4 AND "_parent".id={id})"#
        )
    }
    async fn start(&self, write: bool) -> Result<db::Transaction<'static>> {
        self.validate()?;
        if write && !self.can_write {
            return Err(Forbidden);
        }
        let mut tx = db::default_connection()
            .map_err(sql_error)?
            .begin()
            .await
            .map_err(sql_error)?;
        // Without an outer transaction the host could not atomically commit
        // the receipt alongside effects. Never turn such a call into a write.
        if tx.level() < 2 {
            tx.rollback().await.map_err(sql_error)?;
            return Err(TransactionAborted);
        }
        let role = if write { "writer" } else { "reader" };
        let set = format!(r#"SET LOCAL ROLE "{}_{role}""#, self.schema);
        if let Err(err) = tx.query(db::AssertSqlSafe(set)).statement().await {
            tx.rollback().await.map_err(sql_error)?;
            return Err(sql_error(err));
        }
        Ok(tx)
    }
    fn bind<'a>(&self, tx: &'a mut db::Transaction<'_>, sql: String, params: Params) -> db::Query<'a> {
        let mut cmd = tx
            .query(db::AssertSqlSafe(sql))
            .bind(self.org)
            .bind(self.region)
            .bind(self.scope)
            .bind(self.issue);
        for p in params.0 {
            cmd = cmd.bind(p);
        }
        cmd
    }
}

async fn finish<T>(mut tx: db::Transaction<'_>, out: Result<T>) -> Result<T> {
    match out {
        Ok(value) => {
            tx.query("SET LOCAL ROLE NONE").statement().await.map_err(sql_error)?;
            tx.commit().await.map_err(sql_error)?;
            Ok(value)
        }
        Err(e) => {
            tx.rollback().await.map_err(sql_error)?;
            Err(e)
        }
    }
}

fn scope(alias: &str) -> String {
    format!(r#""{alias}".org_id=$1 AND "{alias}".region_id=$2 AND "{alias}".scope_id=$3"#)
}

#[derive(Default)]
struct Params(Vec<String>);

impl Params {
    // Every user value is a non-visible bind. Even numeric input goes through
    // an explicit parameter cast, including the exact numeric aggregate path.
    fn bind(&mut self, kind: Kind, value: &Value) -> Result<String> {
        if self.0.len() >= 1024 {
            return Err(LimitExceeded);
        }
        let input = match (kind, value) {
            (Kind::Int | Kind::Number, Value::Int64(n)) => n.to_string(),
            (Kind::Text, Value::Text(s)) if s.len() <= 2048 && !s.contains('\0') => s.clone(),
            (Kind::Number, Value::Decimal(s)) if valid_decimal(s) => s.clone(),
            (Kind::Time, Value::Utc(s)) => {
                let t = s.parse::<laravel::time::Timestamp>().map_err(|_| InvalidQuery)?;
                if !s.ends_with('Z') || t.as_nanosecond() % 1000 != 0 {
                    return Err(InvalidQuery);
                }
                t.to_string()
            }
            _ => return Err(InvalidQuery),
        };
        self.0.push(input);
        Ok(format!("${}::text::{}", self.0.len() + 4, kind.cast()))
    }
    fn filter(&mut self, nodes: &[Condition], resolve: impl Fn(&Field) -> Result<(String, Kind)>) -> Result<String> {
        check_conditions(nodes)?;
        let mut expressions = Vec::new();
        for node in nodes {
            match node {
                Condition::Test(p) => {
                    use Comparison::*;
                    let (name, kind) = resolve(&p.field)?;
                    let values = p
                        .values
                        .iter()
                        .map(|v| self.bind(kind, v))
                        .collect::<Result<Vec<_>>>()?;
                    let sql = match p.op {
                        IsNull => format!("{name} IS NULL"),
                        IsNotNull => format!("{name} IS NOT NULL"),
                        In | NotIn if values.is_empty() => if p.op == In { "FALSE" } else { "TRUE" }.into(),
                        In | NotIn => format!(
                            "{name} {}IN ({})",
                            if p.op == In { "" } else { "NOT " },
                            values.join(",")
                        ),
                        Between => format!("{name} BETWEEN {} AND {}", values[0], values[1]),
                        op => {
                            let cmp = match op {
                                Eq => "=",
                                Ne => "<>",
                                Gt => ">",
                                Gte => ">=",
                                Lt => "<",
                                Lte => "<=",
                                Like if kind == Kind::Text => "LIKE",
                                _ => return Err(InvalidQuery),
                            };
                            format!("{name} {cmp} {}", values[0])
                        }
                    };
                    expressions.push(format!("({sql})"));
                }
                Condition::All(n) | Condition::Any(n) => {
                    let sep = if matches!(node, Condition::All(_)) {
                        " AND "
                    } else {
                        " OR "
                    };
                    let part = expressions.split_off(expressions.len() - *n as usize);
                    expressions.push(format!("({})", part.join(sep)));
                }
            }
        }
        Ok(expressions.pop().unwrap_or_else(|| "TRUE".into()))
    }
}

fn valid_decimal(s: &str) -> bool {
    let body = s.strip_prefix('-').unwrap_or(s);
    let (integer, fraction) = body.split_once('.').unwrap_or((body, "0"));
    s.len() <= 96
        && !integer.is_empty()
        && !fraction.is_empty()
        && integer.bytes().chain(fraction.bytes()).all(|b| b.is_ascii_digit())
}
