//! Exhaustive conversion at the Rust SDK ↔ canonical WIT boundary.
//! No serde strings or lossy numbers are used to carry typed queries.
use crate::wit::compasify::app::database as w;
use integration_sdk::app_database as d;

macro_rules! enumeration {
    ($from:ty => $to:ty, $($case:ident),+) => {
        impl From<$from> for $to {
            fn from(v: $from) -> Self {
                match v { $(<$from>::$case => Self::$case,)+ }
            }
        }
    }
}
enumeration!(w::Comparison => d::Comparison, Eq,Ne,Lt,Lte,Gt,Gte,In,NotIn,Between,IsNull,IsNotNull,Like);
enumeration!(w::Aggregate => d::Aggregate, Count,CountDistinct,Sum,Avg,Min,Max);
enumeration!(w::JoinKind => d::JoinKind, Inner,Left);
enumeration!(w::WriteKind => d::WriteKind, Insert,Update,Delete,Upsert);
enumeration!(w::DbError => d::DatabaseError, InvalidQuery,Forbidden,NotFound,Conflict,LimitExceeded,Timeout,TransactionAborted);
enumeration!(d::DatabaseError => w::DbError, InvalidQuery,Forbidden,NotFound,Conflict,LimitExceeded,Timeout,TransactionAborted);

macro_rules! scalar {
    ($from:ident => $to:ident, $($case:ident),+) => {
        impl From<$from::Value> for $to::Value {
            fn from(v: $from::Value) -> Self {
                match v {
                    $from::Value::Null => Self::Null,
                    $($from::Value::$case(value) => Self::$case(value),)+
                }
            }
        }
    }
}
scalar!(w => d, Boolean,Int64,Decimal,Text,Uuid,Date,Utc,Json);
scalar!(d => w, Boolean,Int64,Decimal,Text,Uuid,Date,Utc,Json);

fn convert<T, U: From<T>>(items: Vec<T>) -> Vec<U> {
    items.into_iter().map(Into::into).collect()
}

impl From<w::Field> for d::Field {
    fn from(f: w::Field) -> Self {
        Self {
            source: f.source,
            column: f.column,
        }
    }
}

impl From<w::Source> for d::Source {
    fn from(s: w::Source) -> Self {
        Self {
            table: s.table,
            alias: s.alias,
        }
    }
}

impl From<w::Condition> for d::Condition {
    fn from(c: w::Condition) -> Self {
        match c {
            w::Condition::All(n) => Self::All(n),
            w::Condition::Any(n) => Self::Any(n),
            w::Condition::Test(p) => Self::Test(d::Predicate {
                field: p.field.into(),
                op: p.op.into(),
                values: convert(p.values),
            }),
        }
    }
}

impl From<w::QueryRequest> for d::Query {
    fn from(q: w::QueryRequest) -> Self {
        Self {
            source: q.source.into(),
            joins: q
                .joins
                .into_iter()
                .map(|j| d::Join {
                    kind: j.kind.into(),
                    source: j.source.into(),
                    keys: j.keys.into_iter().map(|(a, b)| (a.into(), b.into())).collect(),
                })
                .collect(),
            select: q
                .select
                .into_iter()
                .map(|p| d::Projection {
                    field: p.field.map(Into::into),
                    aggregate: p.aggregate.map(Into::into),
                    alias: p.alias,
                })
                .collect(),
            distinct: q.distinct,
            filter: convert(q.filter),
            group_by: convert(q.group_by),
            having: convert(q.having),
            order_by: q
                .order_by
                .into_iter()
                .map(|o| d::Ordering {
                    field: o.field.into(),
                    descending: o.descending,
                })
                .collect(),
            limit: q.limit,
            cursor: q.cursor,
        }
    }
}

impl From<w::Change> for d::Change {
    fn from(c: w::Change) -> Self {
        Self {
            filter: convert(c.filter),
            fields: c
                .fields
                .into_iter()
                .map(|f| d::Cell {
                    column: f.column,
                    value: f.value.into(),
                })
                .collect(),
            expected_version: c.expected_version,
        }
    }
}

impl From<w::Mutation> for d::Mutation {
    fn from(m: w::Mutation) -> Self {
        Self {
            kind: m.kind.into(),
            table: m.table,
            conflict_key: m.conflict_key,
            change: m.change.into(),
            operation_key: m.operation_key,
        }
    }
}

impl From<w::Batch> for d::Bulk {
    fn from(m: w::Batch) -> Self {
        Self {
            kind: m.kind.into(),
            table: m.table,
            conflict_key: m.conflict_key,
            changes: convert(m.changes),
            operation_key: m.operation_key,
        }
    }
}

fn rows(rows: Vec<Vec<d::Cell>>) -> Vec<Vec<w::Cell>> {
    rows.into_iter()
        .map(|row| {
            row.into_iter()
                .map(|c| w::Cell {
                    column: c.column,
                    value: c.value.into(),
                })
                .collect()
        })
        .collect()
}

impl From<d::Page> for w::Page {
    fn from(p: d::Page) -> Self {
        Self {
            rows: rows(p.rows),
            next_cursor: p.next_cursor,
        }
    }
}

impl From<d::WriteResult> for w::WriteResult {
    fn from(r: d::WriteResult) -> Self {
        Self {
            ids: rows(r.ids),
            affected: r.affected,
        }
    }
}
