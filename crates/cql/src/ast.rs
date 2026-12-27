use serde::{Deserialize, Serialize};
use thiserror::Error;

/// 1-based source location span for diagnostics and autocomplete.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub line: usize,
    pub column: usize,
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(line: usize, column: usize, start: usize, end: usize) -> Self {
        Self {
            line,
            column,
            start,
            end,
        }
    }
}

/// Unified error type for CQL lexing, parsing, and compilation.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CqlError {
    #[error("Syntax error at line {line}, column {column}: {message}")]
    Syntax {
        line: usize,
        column: usize,
        message: String,
    },

    #[error("Unknown CQL field '{field}' at line {line}, column {column}")]
    UnknownField { field: String, line: usize, column: usize },

    #[error("Operator '{operator}' is not supported for field '{field}'")]
    UnsupportedOperator { field: String, operator: String },

    #[error("Invalid value for field '{field}': {message}")]
    InvalidValue { field: String, message: String },

    #[error("Invalid function call '{name}': {message}")]
    InvalidFunction { name: String, message: String },
}

/// Top-level parsed CQL query.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CqlQuery {
    pub filter: Option<Expr>,
    pub order_by: Vec<OrderClause>,
}

/// Field reference in a CQL predicate or `ORDER BY` clause.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldRef {
    Standard(String),
    CustomField(u64),
}

impl FieldRef {
    pub fn display_name(&self) -> String {
        match self {
            FieldRef::Standard(name) => name.clone(),
            FieldRef::CustomField(id) => format!("cf[{id}]"),
        }
    }
}

/// Sort direction in `ORDER BY`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderDirection {
    Asc,
    Desc,
}

/// Single `ORDER BY` item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderClause {
    pub field: FieldRef,
    pub direction: OrderDirection,
}

/// Comparison operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComparisonOp {
    Eq,
    Ne,
    Contains,
    NotContains,
    Gt,
    Gte,
    Lt,
    Lte,
}

impl ComparisonOp {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Eq => "=",
            Self::Ne => "!=",
            Self::Contains => "~",
            Self::NotContains => "!~",
            Self::Gt => ">",
            Self::Gte => ">=",
            Self::Lt => "<",
            Self::Lte => "<=",
        }
    }
}

/// Literal scalar values in CQL.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Literal {
    String(String),
    Int(i64),
    Float(f64),
    Duration(String),
    Empty,
}

/// Value expression on the RHS of operators, `IN (...)`, or history predicates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Value {
    Literal(Literal),
    FunctionCall(String, Vec<String>),
}

/// History predicates attached to `WAS` or `CHANGED`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum HistoryPredicate {
    From(Value),
    To(Value),
    By(Value),
    On(Value),
    Before(Value),
    After(Value),
    During(Value, Value),
}

/// Target of a `WAS` expression (single value or `IN (...)` list).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WasTarget {
    Value(Value),
    InList(Vec<Value>),
}

/// Boolean AST expression for CQL filter clauses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Expr {
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Not(Box<Expr>),
    Comparison {
        field: FieldRef,
        op: ComparisonOp,
        value: Value,
    },
    InList {
        field: FieldRef,
        negated: bool,
        values: Vec<Value>,
    },
    IsEmpty {
        field: FieldRef,
        negated: bool,
    },
    Was {
        field: FieldRef,
        negated: bool,
        target: WasTarget,
        predicates: Vec<HistoryPredicate>,
    },
    Changed {
        field: FieldRef,
        predicates: Vec<HistoryPredicate>,
    },
}
