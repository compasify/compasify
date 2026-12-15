//! App database SDK v1: wire data only, not a SQL compiler. The host binds
//! every source to an authenticated invocation and authorizes it before use.
pub mod builder;
mod schema;
use crate::{
    app_grants::{Actor, Denied, Permit, Policy},
    app_manifest::Capability,
};
pub use schema::{Column, CoreReference, DataType, DatabaseSchema, ForeignKey, Migration, Table};
use serde::{Deserialize, Serialize};
use std::marker::PhantomData;

pub const WIT: &str = include_str!("../wit/database.wit");

macro_rules! wire_enum {
    ($name:ident { $($case:ident),* $(,)? }) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all="snake_case")]
        pub enum $name { $($case),* }
    }
}

wire_enum!(DatabaseError {
    InvalidQuery,
    Forbidden,
    NotFound,
    Conflict,
    LimitExceeded,
    Timeout,
    TransactionAborted
});
wire_enum!(Comparison {
    Eq,
    Ne,
    Lt,
    Lte,
    Gt,
    Gte,
    In,
    NotIn,
    Between,
    IsNull,
    IsNotNull,
    Like
});
wire_enum!(Aggregate {
    Count,
    CountDistinct,
    Sum,
    Avg,
    Min,
    Max
});
wire_enum!(JoinKind { Inner, Left });
wire_enum!(WriteKind {
    Insert,
    Update,
    Delete,
    Upsert
});

macro_rules! record {
    ($name:ident { $($field:ident : $ty:ty),* $(,)? }) => {
        #[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct $name { $(pub $field: $ty),* }
    }
}

/// Decimal is a precise base-ten string, not a floating-point approximation.
/// JSON is schema-checked by the host. Missing fields and explicit null differ.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Value {
    Null,
    Boolean(bool),
    Int64(i64),
    Decimal(String),
    Text(String),
    Uuid(String),
    Date(String),
    Utc(String),
    Json(String),
}

record!(Source {
    table: String,
    alias: String
});
record!(Field {
    source: String,
    column: String
});
record!(Join { kind: JoinKind, source: Source, keys: Vec<(Field,Field)> });
record!(Projection { field: Option<Field>, aggregate: Option<Aggregate>, alias: String });
record!(Predicate { field: Field, op: Comparison, values: Vec<Value> });

/// Postfix tree: All(n)/Any(n) consume the n previous results. This makes
/// grouped predicates finite on WIT's non-recursive type system.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Condition {
    Test(Predicate),
    All(u32),
    Any(u32),
}

pub fn check_conditions(nodes: &[Condition]) -> Result<(), DatabaseError> {
    use DatabaseError::{InvalidQuery, LimitExceeded};
    if nodes.len() > 256 {
        return Err(LimitExceeded);
    }
    let mut stack = Vec::new();
    for node in nodes {
        match node {
            Condition::Test(test) => {
                if test.values.len() > 256 {
                    return Err(LimitExceeded);
                }
                let width = test.values.len();
                let valid = match test.op {
                    Comparison::IsNull | Comparison::IsNotNull => width == 0,
                    Comparison::Between => width == 2,
                    Comparison::In | Comparison::NotIn => true,
                    _ => width == 1,
                };
                if !valid || !schema::identifier(&test.field.column) || !schema::identifier(&test.field.source) {
                    return Err(InvalidQuery);
                }
                stack.push(1);
            }
            Condition::All(n) | Condition::Any(n) => {
                let index = stack.len().checked_sub(*n as usize).ok_or(InvalidQuery)?;
                let depth = stack[index..].iter().copied().max().ok_or(InvalidQuery)? + 1;
                if depth > 12 {
                    return Err(LimitExceeded);
                }
                stack.truncate(index);
                stack.push(depth);
            }
        }
    }
    if stack.len() > 1 {
        return Err(InvalidQuery);
    }
    Ok(())
}

record!(Ordering {
    field: Field,
    descending: bool
});
record!(Query {
    source: Source, joins: Vec<Join>, select: Vec<Projection>, distinct: bool,
    filter: Vec<Condition>, group_by: Vec<Field>, having: Vec<Condition>,
    order_by: Vec<Ordering>, limit: u32, cursor: Option<String>,
});
record!(Cell {
    column: String,
    value: Value
});
record!(Page { rows:Vec<Vec<Cell>>,next_cursor:Option<String> });
record!(Change { filter:Vec<Condition>, fields:Vec<Cell>, expected_version:Option<u64> });
record!(Mutation { kind:WriteKind, table:String, conflict_key:Vec<String>, change:Change, operation_key:String });
record!(Bulk { kind:WriteKind, table:String, conflict_key:Vec<String>, changes:Vec<Change>, operation_key:String });
record!(WriteResult { ids:Vec<Vec<Cell>>, affected:u64 });

/// Host-side operation proofs, never constructed from WIT or JSON.
#[derive(Debug)]
pub enum Read {}
#[derive(Debug)]
pub enum Write {}
#[derive(Debug)]
pub enum Transaction {}

/// Mint a fresh binding under the policy lock at every host call (including
/// commit). Handle ownership is the entire permit, not a guest-provided id.
/// The schema and tenant context are borrowed from trusted host facts only.
#[derive(Debug)]
pub struct DatabaseBinding<'a, Access = Transaction> {
    permit: &'a Permit,
    schema: &'a DatabaseSchema,
    access: PhantomData<Access>,
}

impl<'a> DatabaseBinding<'a> {
    pub fn authorize(permit: &'a Permit, policy: &Policy<'a>, actor: &Actor<'_>, now_ms: u64) -> Result<Self, Denied> {
        permit.recheck(policy, actor, now_ms)?;
        let schema = policy.release.manifest.database.as_ref().ok_or(Denied::Forbidden)?;
        let rights = &permit.request().required;
        if !rights.contains(&Capability::DatabaseRead) && !rights.contains(&Capability::DatabaseWrite) {
            return Err(Denied::Forbidden);
        }
        Ok(Self {
            permit,
            schema,
            access: PhantomData,
        })
    }

    pub fn read(self) -> Result<DatabaseBinding<'a, Read>, Denied> {
        self.require(Capability::DatabaseRead)
    }

    pub fn write(self) -> Result<DatabaseBinding<'a, Write>, Denied> {
        self.require(Capability::DatabaseWrite)
    }

    fn require<T>(self, right: Capability) -> Result<DatabaseBinding<'a, T>, Denied> {
        if !self.permit.request().required.contains(&right) {
            return Err(Denied::Forbidden);
        }
        Ok(DatabaseBinding {
            permit: self.permit,
            schema: self.schema,
            access: PhantomData,
        })
    }
}

impl<A> DatabaseBinding<'_, A> {
    pub fn permit(&self) -> &Permit {
        self.permit
    }
    pub fn schema(&self) -> &DatabaseSchema {
        self.schema
    }
    /// Compare the host's stored transaction owner before resolving any handle.
    pub fn check_owner(&self, owner: &Permit) -> Result<(), Denied> {
        if self.permit != owner {
            return Err(Denied::WrongScope);
        }
        Ok(())
    }
}

/// Host implementations bind every tx to its issuing permit, authorize each
/// operation independently and unconditionally discard abandoned handles.
pub trait DatabaseHost {
    fn query(
        &mut self,
        binding: DatabaseBinding<'_, Read>,
        tx: Option<u64>,
        query: Query,
    ) -> Result<Page, DatabaseError>;
    fn mutate(
        &mut self,
        binding: DatabaseBinding<'_, Write>,
        tx: Option<u64>,
        command: Mutation,
    ) -> Result<WriteResult, DatabaseError>;
    fn bulk(
        &mut self,
        binding: DatabaseBinding<'_, Write>,
        tx: Option<u64>,
        command: Bulk,
    ) -> Result<Vec<WriteResult>, DatabaseError>;
    fn begin(&mut self, binding: DatabaseBinding<'_>, operation_key: String) -> Result<u64, DatabaseError>;
    fn commit(&mut self, binding: DatabaseBinding<'_>, tx: u64) -> Result<(), DatabaseError>;
    fn rollback(&mut self, binding: DatabaseBinding<'_>, tx: u64) -> Result<(), DatabaseError>;
}
