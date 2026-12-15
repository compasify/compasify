//! Descriptions, not an executor. Pass the resulting command to the bound
//! invocation/transaction host. The host always validates it again.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Asc,
    Desc,
}

fn field(source: &str, name: &str) -> Field {
    let (source, column) = name.split_once('.').unwrap_or((source, name));
    Field {
        source: source.into(),
        column: column.into(),
    }
}

#[derive(Clone, Debug)]
pub struct Filter {
    source: String,
    nodes: Vec<Condition>,
}

macro_rules! comparisons {
    ($($method:ident:$op:ident),*) => {$(
        pub fn $method(self,name:&str, value:Value)->Self {
            self.compare(name, Comparison::$op, vec![value])
        }
    )*};
}
impl Filter {
    pub fn new(source: &str) -> Self {
        Self {
            source: source.to_owned(),
            nodes: Vec::new(),
        }
    }
    fn append(mut self, other: Vec<Condition>, any: bool) -> Self {
        let grouped = !self.nodes.is_empty();
        self.nodes.extend(other);
        if grouped {
            self.nodes.push(if any { Condition::Any(2) } else { Condition::All(2) });
        }
        self
    }
    fn group(self, build: impl FnOnce(Self) -> Self, any: bool) -> Self {
        let mut nodes = build(Self::new(&self.source)).nodes;
        // A malformed group must not silently drop a write predicate.
        if nodes.is_empty() {
            nodes.push(Condition::All(0));
        }
        self.append(nodes, any)
    }
    pub fn where_group(self, build: impl FnOnce(Self) -> Self) -> Self {
        self.group(build, false)
    }
    pub fn or_where(self, build: impl FnOnce(Self) -> Self) -> Self {
        self.group(build, true)
    }
    pub fn compare(self, name: &str, op: Comparison, values: Vec<Value>) -> Self {
        let field = field(&self.source, name);
        self.append(vec![Condition::Test(Predicate { field, op, values })], false)
    }
    comparisons!(where_eq:Eq,where_ne:Ne,where_lt:Lt,where_lte:Lte,where_gt:Gt,where_gte:Gte,where_like:Like);
    pub fn where_in(self, name: &str, values: Vec<Value>) -> Self {
        self.compare(name, Comparison::In, values)
    }
    pub fn where_not_in(self, name: &str, values: Vec<Value>) -> Self {
        self.compare(name, Comparison::NotIn, values)
    }
    pub fn where_between(self, name: &str, low: Value, high: Value) -> Self {
        self.compare(name, Comparison::Between, vec![low, high])
    }
    pub fn where_null(self, name: &str) -> Self {
        self.compare(name, Comparison::IsNull, vec![])
    }
    pub fn where_not_null(self, name: &str) -> Self {
        self.compare(name, Comparison::IsNotNull, vec![])
    }
    pub fn finish(self) -> Vec<Condition> {
        self.nodes
    }
}

#[derive(Clone, Debug)]
pub struct QueryBuilder(Query);

pub fn table(name: &str) -> QueryBuilder {
    QueryBuilder(Query {
        source: Source {
            table: name.to_owned(),
            alias: name.to_owned(),
        },
        joins: vec![],
        select: vec![],
        distinct: false,
        filter: vec![],
        group_by: vec![],
        having: vec![],
        order_by: vec![],
        limit: 20,
        cursor: None,
    })
}
impl QueryBuilder {
    pub fn alias(mut self, name: &str) -> Self {
        self.0.source.alias = name.to_owned();
        self
    }
    pub fn select(mut self, name: &str, alias: &str) -> Self {
        self.0.select.push(Projection {
            field: Some(field(&self.0.source.alias, name)),
            aggregate: None,
            alias: alias.to_owned(),
        });
        self
    }
    pub fn distinct(mut self) -> Self {
        self.0.distinct = true;
        self
    }
    pub fn filter(mut self, build: impl FnOnce(Filter) -> Filter) -> Self {
        self.0.filter = build(Filter {
            source: self.0.source.alias.clone(),
            nodes: self.0.filter,
        })
        .finish();
        self
    }
    pub fn join(mut self, kind: JoinKind, table: &str, alias: &str, left: &str, right: &str) -> Self {
        self.0.joins.push(Join {
            kind,
            source: Source {
                table: table.into(),
                alias: alias.into(),
            },
            keys: vec![(field(&self.0.source.alias, left), field(alias, right))],
        });
        self
    }
    pub fn left_join(self, table: &str, left: &str, right: &str) -> Self {
        self.join(JoinKind::Left, table, table, left, right)
    }
    pub fn inner_join(self, table: &str, left: &str, right: &str) -> Self {
        self.join(JoinKind::Inner, table, table, left, right)
    }
    pub fn aggregate(mut self, func: Aggregate, name: Option<&str>, alias: &str) -> Self {
        self.0.select.push(Projection {
            field: name.map(|n| field(&self.0.source.alias, n)),
            aggregate: Some(func),
            alias: alias.into(),
        });
        self
    }
    pub fn count_by(self, name: &str) -> Self {
        self.select(name, "key")
            .group_by(name)
            .aggregate(Aggregate::Count, None, "count")
    }
    pub fn group_by(mut self, name: &str) -> Self {
        self.0.group_by.push(field(&self.0.source.alias, name));
        self
    }
    /// Unqualified HAVING fields denote selected result aliases, not table columns.
    pub fn having(mut self, build: impl FnOnce(Filter) -> Filter) -> Self {
        self.0.having = build(Filter {
            source: "result".into(),
            nodes: self.0.having,
        })
        .finish();
        self
    }
    pub fn order_by(mut self, name: &str, direction: Direction) -> Self {
        self.0.order_by.push(Ordering {
            field: field(&self.0.source.alias, name),
            descending: direction == Direction::Desc,
        });
        self
    }
    pub fn limit(mut self, size: u32) -> Self {
        self.0.limit = size;
        self
    }
    pub fn paginate(mut self, size: u32, cursor: Option<String>) -> Query {
        self.0.limit = size;
        self.0.cursor = cursor;
        self.0
    }
    pub fn get(self) -> Query {
        self.0
    }
    pub fn first(self) -> Query {
        self.limit(1).get()
    }
    pub fn find(self, id: i64) -> Query {
        self.filter(|f| f.where_eq("id", Value::Int64(id))).first()
    }
    /// Select a single id; only the presence of the row is significant.
    pub fn exists(mut self) -> Query {
        self.0.select.clear();
        self.select("id", "id").first()
    }
}

pub fn change(fields: Vec<Cell>, filter: Filter) -> Change {
    Change {
        fields,
        filter: filter.finish(),
        expected_version: None,
    }
}

#[derive(Clone, Debug)]
pub struct Writer {
    table: String,
    operation_key: String,
}
pub fn write(table: &str, key: &str) -> Writer {
    Writer {
        table: table.into(),
        operation_key: key.into(),
    }
}
impl Writer {
    fn batch(self, kind: WriteKind, changes: Vec<Change>, conflict_key: Vec<String>) -> Bulk {
        Bulk {
            kind,
            table: self.table,
            conflict_key,
            changes,
            operation_key: self.operation_key,
        }
    }
    fn single(self, kind: WriteKind, change: Change, conflict_key: Vec<String>) -> Mutation {
        Mutation {
            kind,
            table: self.table,
            conflict_key,
            change,
            operation_key: self.operation_key,
        }
    }
    pub fn insert(self, change: Change) -> Mutation {
        self.single(WriteKind::Insert, change, vec![])
    }
    pub fn update(self, change: Change) -> Mutation {
        self.single(WriteKind::Update, change, vec![])
    }
    pub fn delete(self, change: Change) -> Mutation {
        self.single(WriteKind::Delete, change, vec![])
    }
    pub fn upsert(self, change: Change, key: Vec<String>) -> Mutation {
        self.single(WriteKind::Upsert, change, key)
    }
    pub fn insert_many(self, changes: Vec<Change>) -> Bulk {
        self.batch(WriteKind::Insert, changes, vec![])
    }
    pub fn update_many(self, changes: Vec<Change>) -> Bulk {
        self.batch(WriteKind::Update, changes, vec![])
    }
    pub fn delete_many(self, ids: Vec<i64>) -> Bulk {
        let changes = ids
            .into_iter()
            .map(|id| change(vec![], Filter::new(&self.table).where_eq("id", Value::Int64(id))))
            .collect();
        self.batch(WriteKind::Delete, changes, vec![])
    }
    pub fn upsert_many(self, changes: Vec<Change>, key: Vec<String>) -> Bulk {
        self.batch(WriteKind::Upsert, changes, key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grouped_filter_and_join_description_round_trip() {
        let q = table("test_cases")
            .left_join("test_runs", "id", "test_case_id")
            .filter(|f| {
                f.where_in("issue_id", vec![Value::Int64(9)]).where_group(|g| {
                    g.where_eq("assignee_id", Value::Int64(1))
                        .or_where(|b| b.where_null("assignee_id"))
                })
            })
            .select("id", "id")
            .group_by("id")
            .aggregate(Aggregate::Count, Some("test_runs.id"), "runs")
            .having(|h| h.where_gt("runs", Value::Int64(0)))
            .order_by("id", Direction::Asc)
            .paginate(20, None);
        assert_eq!(q.joins[0].keys[0].1.source, "test_runs");
        assert_eq!(&q.filter[3..], &[Condition::Any(2), Condition::All(2)]);
        check_conditions(&q.filter).unwrap();
        assert_eq!(
            serde_json::from_slice::<Query>(&serde_json::to_vec(&q).unwrap()).unwrap(),
            q
        );
    }
    #[test]
    fn bulk_preserves_order_and_identity() {
        let cmd = write("test_cases", "op1").delete_many(vec![4, 2]);
        assert_eq!(cmd.kind, WriteKind::Delete);
        assert_eq!(cmd.operation_key, "op1");
        assert_eq!(cmd.changes[1].filter, table("test_cases").find(2).filter);
        assert!(write("test_runs", "op2").insert_many(vec![]).changes.is_empty());
        assert!(check_conditions(&Filter::new("test_cases").where_group(|q| q).finish()).is_err());
    }
}
