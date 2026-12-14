//! Shared deterministic Test Cases conformance suite. Only available to
//! native test drivers, never linked into an untrusted Component. A script
//! validates each typed call, including errors and transaction transitions.
use crate::{
    native::{Answer, Call, Host},
    *,
};
use std::collections::VecDeque;
mod postgres;
pub use postgres::postgres_contract;

pub struct Scenario {
    pub name: &'static str,
    pub input: Input,
    pub expected: Result<Output, DbError>,
    pub host: Fixture,
}

#[derive(Debug, Clone, Copy)]
enum Step {
    Begin,
    Create,
    Record,
    Status,
    Commit,
    Read,
    RejectRead,
    RejectWrite,
}

pub struct Fixture {
    steps: VecDeque<Step>,
    failed: bool,
    rejected_write: bool,
    status: &'static str,
    issue: i64,
}

/// Test-only HTTP double. The fixture is seeded by its driver with a
/// destination index and status. There is no client or credential storage.
#[derive(Default)]
pub struct FakeHttp {
    routes: std::collections::BTreeMap<u16, u16>,
}

impl FakeHttp {
    pub fn allow(&mut self, destination: u16, status: u16) -> Result<(), DbError> {
        if !(100..=599).contains(&status) {
            return Err(DbError::InvalidQuery);
        }
        self.routes.insert(destination, status);
        Ok(())
    }
}

impl Http for FakeHttp {
    fn status(&mut self, destination: u16) -> Result<u16, DbError> {
        self.routes.get(&destination).copied().ok_or(DbError::Forbidden)
    }
}

const ISSUE: i64 = 71;
const ACTOR: i64 = 12;
const CASE: i64 = 45;
const TX: u64 = 9;
const TITLE: &str = "Mở bảng";

fn output(status: &str) -> Output {
    Output {
        cases: vec![Case {
            id: CASE,
            title: TITLE.into(),
            status: status.into(),
        }],
        next: None,
    }
}

fn page(status: &str) -> Page {
    let cell = |column: &str, value| Cell {
        column: column.into(),
        value,
    };
    Page {
        rows: vec![vec![
            cell("id", Value::Int64(CASE)),
            cell("title", Value::Text(TITLE.into())),
            cell("status", Value::Text(status.into())),
        ]],
        next_cursor: None,
    }
}

fn lookup(column: &str, id: i64) -> Condition {
    Condition::Test(Predicate {
        field: Field {
            source: "test_cases".into(),
            column: column.into(),
        },
        op: Comparison::Eq,
        values: vec![Value::Int64(id)],
    })
}

fn row_matches(m: &Mutation, expected: &[(&str, Value)]) -> bool {
    m.change.fields.len() == expected.len()
        && expected
            .iter()
            .all(|(k, v)| m.change.fields.iter().any(|c| c.column == *k && c.value == *v))
}

fn create(m: &Mutation, issue: i64) -> bool {
    m.operation_key == "trial:case"
        && m.table == "test_cases"
        && m.kind == WriteKind::Insert
        && m.change.filter.is_empty()
        && row_matches(
            m,
            &[
                ("issue_id", Value::Int64(issue)),
                ("title", Value::Text(TITLE.into())),
                ("status", Value::Text("untested".into())),
                ("assignee_id", Value::Null),
                ("position", Value::Int64(0)),
            ],
        )
}

fn record(m: &Mutation) -> bool {
    m.operation_key == "trial:run"
        && m.table == "test_runs"
        && m.kind == WriteKind::Insert
        && m.change.filter.is_empty()
        && row_matches(
            m,
            &[
                ("test_case_id", Value::Int64(CASE)),
                ("executed_by", Value::Int64(ACTOR)),
                ("result", Value::Text("passed".into())),
                ("note", Value::Text("Safari".into())),
            ],
        )
}

fn update(m: &Mutation) -> bool {
    m.operation_key == "trial:status"
        && m.table == "test_cases"
        && m.kind == WriteKind::Update
        && m.change.filter == [lookup("id", CASE), lookup("issue_id", ISSUE), Condition::All(2)]
        && row_matches(m, &[("status", Value::Text("passed".into()))])
}

fn read(q: &Query, issue: i64) -> bool {
    q.source.table == "test_cases"
        && q.source.alias == "test_cases"
        && q.filter == [lookup("issue_id", issue)]
        && q.limit == 20
        && q.cursor.is_none()
        && q.joins.is_empty()
        && !q.distinct
        && q.having.is_empty()
        && q.group_by.is_empty()
        && q.select.iter().map(|p| p.alias.as_str()).eq(["id", "title", "status"])
        && q.select.iter().all(|p| {
            p.aggregate.is_none()
                && p.field
                    .as_ref()
                    .is_some_and(|f| f.column == p.alias && f.source == "test_cases")
        })
        && q.order_by
            .iter()
            .map(|o| o.field.column.as_str())
            .eq(["position", "id"])
        && q.order_by
            .iter()
            .all(|o| !o.descending && o.field.source == "test_cases")
}

impl Fixture {
    /// An empty fixture grants nothing. Use scenarios() for the contract tests.
    pub fn new() -> Self {
        Self {
            steps: VecDeque::new(),
            failed: false,
            rejected_write: false,
            status: "untested",
            issue: ISSUE,
        }
    }
    pub fn verified(&self) -> bool {
        !self.failed && self.steps.is_empty()
    }

    fn next(&mut self, call: &Call) -> Result<Answer, DbError> {
        // The native client can explicitly roll back after an error; the
        // Component bridge already closed its channel at the first denial.
        if self.rejected_write && matches!(call, Call::Rollback(TX)) {
            self.rejected_write = false;
            return Ok(Answer::Done);
        }
        let written = || {
            Ok(Answer::Write(WriteResult {
                ids: vec![],
                affected: 1,
            }))
        };
        match (self.steps.pop_front(), call) {
            (Some(Step::Begin), Call::Begin(key)) if key == "trial" => Ok(Answer::Handle(TX)),
            (Some(Step::Read), Call::Query(None, q)) if read(q, ISSUE) => Ok(Answer::Page(page(self.status))),
            (Some(Step::RejectRead), Call::Query(None, q)) if read(q, self.issue) && self.issue != ISSUE => {
                Err(DbError::Forbidden)
            }
            (Some(Step::RejectWrite), Call::Mutate(Some(TX), m)) if create(m, self.issue) && self.issue != ISSUE => {
                self.rejected_write = true;
                Err(DbError::Forbidden)
            }
            (Some(Step::Create), Call::Mutate(Some(TX), m)) if create(m, ISSUE) => written(),
            (Some(Step::Record), Call::Mutate(Some(TX), m)) if record(m) => written(),
            (Some(Step::Status), Call::Mutate(Some(TX), m)) if update(m) => written(),
            (Some(Step::Commit), Call::Commit(TX)) => Ok(Answer::Done),
            _ => {
                self.failed = true;
                Err(DbError::InvalidQuery)
            }
        }
    }
}

impl Default for Fixture {
    fn default() -> Self {
        Self::new()
    }
}

impl Host for Fixture {
    fn dispatch(&mut self, call: Call) -> Result<Answer, DbError> {
        self.next(&call)
    }
}

/// Use the identical inputs, host transcript and expected result in both
/// runners. The out-of-scope issue is a synthetic host denial, not a test
/// of a production ACL. See app_platform for full host verification.
pub fn scenarios() -> Vec<Scenario> {
    use Step::*;
    let case = |name, issue, command, steps: &[Step], status| {
        let input = Input {
            issue_id: issue,
            actor_id: ACTOR,
            operation_key: "trial".into(),
            command,
        };
        let host = Fixture {
            steps: steps.iter().copied().collect(),
            status,
            issue,
            ..Fixture::new()
        };
        Scenario {
            name,
            input,
            expected: if issue == ISSUE {
                Ok(output(status))
            } else {
                Err(DbError::Forbidden)
            },
            host,
        }
    };
    let list = Command::List { cursor: None };
    let create = Command::Create { title: TITLE.into() };
    let run = Command::Run {
        id: CASE,
        result: "passed".into(),
        note: "Safari".into(),
    };
    vec![
        case("list", ISSUE, list.clone(), &[Read], "untested"),
        case(
            "create",
            ISSUE,
            create.clone(),
            &[Begin, Create, Commit, Read],
            "untested",
        ),
        case(
            "record result",
            ISSUE,
            run,
            &[Begin, Record, Status, Commit, Read],
            "passed",
        ),
        case("issue not visible", 72, list, &[RejectRead], "untested"),
        case("wrong project", 73, create, &[Begin, RejectWrite], "untested"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixture_requires_actual_typed_calls() {
        for mut s in scenarios() {
            assert!(!s.host.verified());
            assert!(s.host.dispatch(Call::Commit(4)).is_err());
            assert!(!s.host.verified());
        }
    }
    #[test]
    fn fake_http_uses_only_declared_indices() {
        let mut http = FakeHttp::default();
        assert_eq!(http.status(0), Err(DbError::Forbidden));
        http.allow(0, 204).unwrap();
        assert_eq!(http.status(0), Ok(204));
        assert_eq!(http.status(1), Err(DbError::Forbidden));
        assert!(http.allow(2, 0).is_err());
    }
}
