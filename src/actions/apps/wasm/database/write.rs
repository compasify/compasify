//! A finite target is required for a mutation. Restrict every existing row
//! (including the old side of an upsert) and every newly assigned parent.
use super::*;
use crate::models::{Issue, IssuePolicy, User};
use laravel::auth::Access;

pub(super) struct Command {
    pub(super) sql: String,
    params: Params,
    ids: BTreeSet<i64>,
    member: Option<i64>,
    require_match: bool,
    versioned: bool,
}

fn id(value: &Value) -> Result<i64> {
    match value {
        Value::Int64(n) if (1..=MAX_ID).contains(n) => Ok(*n),
        _ => Err(InvalidQuery),
    }
}

// Determine the maximum finite target set guaranteed by the expression.
// Intersection may narrow the bound; OR is bounded only on both branches.
fn targets(filter: &[Condition]) -> Result<BTreeSet<i64>> {
    check_conditions(filter)?;
    let mut stack: Vec<Option<BTreeSet<i64>>> = Vec::new();
    for node in filter {
        match node {
            Condition::Test(p) if p.field.column == "id" && matches!(p.op, Comparison::Eq | Comparison::In) => {
                let ids = p.values.iter().map(id).collect::<Result<BTreeSet<_>>>()?;
                if ids.len() != p.values.len() {
                    return Err(InvalidQuery);
                }
                stack.push(Some(ids));
            }
            Condition::Test(_) => stack.push(None),
            Condition::Any(n) | Condition::All(n) => {
                let parts = stack.split_off(stack.len() - *n as usize);
                let combined = if matches!(node, Condition::Any(_)) {
                    if parts.iter().any(Option::is_none) {
                        None
                    } else {
                        Some(parts.into_iter().flatten().flatten().collect())
                    }
                } else {
                    parts
                        .into_iter()
                        .flatten()
                        .reduce(|a, b| a.intersection(&b).copied().collect())
                };
                stack.push(combined);
            }
        }
    }
    let ids = stack.pop().flatten().ok_or(InvalidQuery)?;
    if ids.len() > MAX_ROWS {
        return Err(LimitExceeded);
    }
    Ok(ids)
}

fn assign(ctx: &Context, table: &str, cell: &Cell, params: &mut Params) -> Result<String> {
    let name = cell.column.as_str();
    let kind = ctx.kind(table, name)?;
    let value = &cell.value;
    if *value == Value::Null {
        return if matches!(name, "note" | "environment" | "assignee_id") {
            Ok("NULL".into())
        } else {
            Err(InvalidQuery)
        };
    }
    match (name, value) {
        ("id" | "test_case_id" | "assignee_id", _) => {
            id(value)?;
        }
        ("issue_id", _) => {
            if id(value)? != ctx.issue {
                return Err(NotFound);
            }
            return Ok("$4::bigint".into());
        }
        ("executed_by", _) => {
            if id(value)? != ctx.actor {
                return Err(Forbidden);
            }
        }
        ("position", Value::Int64(position)) if (0..=MAX_ID).contains(position) => {}
        ("status", Value::Text(s)) if s == "untested" => {}
        ("status" | "result", Value::Text(s)) if matches!(s.as_str(), "passed" | "failed" | "blocked") => {}
        ("title", Value::Text(s)) if !s.is_empty() && s.trim() == s && s.len() <= 200 => {}
        ("note", Value::Text(s)) if s.len() <= 1000 => {}
        ("environment", Value::Text(s)) if s.len() <= 200 => {}
        ("executed_at", Value::Utc(_)) => {}
        _ => return Err(InvalidQuery),
    }
    params.bind(kind, value)
}

impl Context {
    async fn member(&self, id: i64) -> Result<()> {
        let user = User::find(id as u64)
            .await
            .map_err(sql_error)?
            .filter(|u| u.suspended_at.is_none())
            .ok_or(NotFound)?;
        let issue = Issue::find(self.issue as u64)
            .await
            .map_err(sql_error)?
            .ok_or(NotFound)?;
        if issue.organization_id != self.org as u64
            || issue.project_id != self.scope as u64
            || Box::pin(IssuePolicy::view(&user, &issue)).await.map_err(sql_error)? != Access::allow()
        {
            return Err(NotFound);
        }
        Ok(())
    }
    fn command(&self, table: &str, kind: WriteKind, c: &Change, batch: bool) -> Result<Command> {
        use WriteKind::*;
        let insert = matches!(kind, Insert | Upsert);
        if (kind == Delete) != c.fields.is_empty()
            || insert && !c.filter.is_empty()
            || c.expected_version.is_some() && insert
        {
            return Err(InvalidQuery);
        }
        let mut ids = BTreeSet::new();
        if !insert {
            ids = targets(&c.filter)?;
            if (batch || c.expected_version.is_some()) && ids.len() != 1 {
                return Err(InvalidQuery);
            }
        }
        let schema = &self.schema;
        let mut names = BTreeSet::new();
        let mut columns = Vec::new();
        let mut vals = Vec::new();
        let mut sets = Vec::new();
        let mut params = Params::default();
        let mut guard = Vec::new();
        let mut member = None;
        for cell in &c.fields {
            let name = cell.column.as_str();
            if !names.insert(name) {
                return Err(InvalidQuery);
            }
            let value = assign(self, table, cell, &mut params)?;
            match name {
                "id" if !insert => return Err(InvalidQuery),
                "id" => {
                    ids.insert(id(&cell.value)?);
                }
                "executed_by" | "assignee_id" if cell.value != Value::Null => {
                    member = Some(id(&cell.value)?);
                }
                "test_case_id" => guard.push(self.parent(&value)),
                _ => {}
            }
            columns.push(format!(r#""{name}""#));
            if name != "id" {
                let rhs = if kind == Upsert {
                    format!(r#"EXCLUDED."{name}""#)
                } else {
                    value.clone()
                };
                sets.push(format!(r#""{name}"={rhs}"#));
            }
            vals.push(value);
        }
        let mut writable = self.visible(table, "_old");
        if table == RUNS && names.contains("executed_by") && kind != Insert {
            // An author in the history cannot be reassigned to the caller.
            let actor = params.bind(Kind::Int, &Value::Int64(self.actor))?;
            writable.push_str(&format!(r#" AND "_old".executed_by={actor}"#));
        }
        sets.push(r#""row_version"="_old".row_version+1"#.into());
        let qualified = format!(r#""{schema}"."{table}" AS "_old""#);
        let sql = if insert {
            let needed = if table == CASES {
                ["issue_id", "title", "status", "position"].as_slice()
            } else {
                ["test_case_id", "executed_by", "result"].as_slice()
            };
            if needed.iter().any(|n| !names.contains(n)) || kind == Upsert && ids.is_empty() {
                return Err(InvalidQuery);
            }
            let predicate = if guard.is_empty() {
                "TRUE".to_owned()
            } else {
                guard.join(" AND ")
            };
            let mut sql = format!(
                "INSERT INTO {qualified} (org_id,region_id,scope_id,{}) SELECT $1,$2,$3,{} WHERE {predicate}",
                columns.join(","),
                vals.join(",")
            );
            if kind == Upsert {
                sql.push_str(&format!(
                    " ON CONFLICT (org_id,region_id,scope_id,id) DO UPDATE SET {} WHERE {writable}",
                    sets.join(",")
                ));
            }
            sql
        } else {
            let filter = params.filter(&c.filter, |f| {
                if f.source != table {
                    return Err(InvalidQuery);
                }
                let ty = self.kind(table, &f.column)?;
                Ok((format!(r#""_old"."{}""#, f.column), ty))
            })?;
            if let Some(version) = c.expected_version {
                let n = i64::try_from(version).ok().filter(|v| *v > 0).ok_or(InvalidQuery)?;
                let version = params.bind(Kind::Int, &Value::Int64(n))?;
                guard.push(format!(r#""_old".row_version={version}"#));
            }
            guard.push(writable);
            guard.push(format!("({filter})"));
            let sql = if kind == Delete {
                format!("DELETE FROM {qualified}")
            } else {
                format!("UPDATE {qualified} SET {}", sets.join(","))
            };
            format!("{sql} WHERE {}", guard.join(" AND "))
        };
        Ok(Command {
            sql: format!(r#"{sql} RETURNING "_old"."id""#),
            params,
            ids,
            member,
            require_match: batch || insert || names.contains("test_case_id"),
            versioned: c.expected_version.is_some(),
        })
    }
    pub(super) fn commands(&self, cmd: &Bulk, batch: bool) -> Result<Vec<Command>> {
        self.validate()?;
        if !self.can_write {
            return Err(Forbidden);
        }
        bounded(cmd)?;
        if cmd.changes.len() > MAX_ROWS {
            return Err(LimitExceeded);
        }
        if cmd.operation_key.trim().is_empty()
            || cmd.operation_key.len() > 128
            || cmd.operation_key.chars().any(char::is_control)
        {
            return Err(InvalidQuery);
        }
        self.columns(&cmd.table)?;
        if cmd.kind == WriteKind::Upsert {
            if cmd.conflict_key != ["id"] {
                return Err(InvalidQuery);
            }
        } else if !cmd.conflict_key.is_empty() {
            return Err(InvalidQuery);
        }
        let mut out = Vec::with_capacity(cmd.changes.len());
        let mut seen = BTreeSet::new();
        for c in &cmd.changes {
            let command = self.command(&cmd.table, cmd.kind, c, batch)?;
            if command.ids.iter().any(|&i| !seen.insert(i)) {
                return Err(InvalidQuery);
            }
            out.push(command);
        }
        Ok(out)
    }
    async fn apply(&self, cmd: Bulk, batch: bool) -> Result<Vec<WriteResult>> {
        // Validate every command and resolve core references through the
        // domain policy before assuming the data-only role. Never split a
        // batch into multiple commits.
        let commands = self.commands(&cmd, batch)?;
        let members = commands.iter().filter_map(|c| c.member).collect::<BTreeSet<_>>();
        for id in members {
            Box::pin(self.member(id)).await?;
        }
        let mut tx = self.start(true).await?;
        let result = async {
            let mut results = Vec::with_capacity(commands.len());
            for command in commands {
                let ids = self
                    .bind(&mut tx, command.sql, command.params)
                    .select_as::<i64>()
                    .await
                    .map_err(sql_error)?;
                if ids.is_empty() && command.versioned {
                    return Err(Conflict);
                }
                if ids.is_empty() && command.require_match {
                    return Err(NotFound);
                }
                if ids.len() > MAX_ROWS || ids.iter().any(|n| !(1..=MAX_ID).contains(n)) {
                    return Err(LimitExceeded);
                }
                let affected = ids.len() as u64;
                let ids = ids
                    .into_iter()
                    .map(|n| {
                        vec![Cell {
                            column: "id".into(),
                            value: Value::Int64(n),
                        }]
                    })
                    .collect();
                results.push(WriteResult { ids, affected });
            }
            bounded(&results)?;
            Ok(results)
        }
        .await;
        finish(tx, result).await
    }
    pub async fn mutate(&self, m: Mutation) -> Result<WriteResult> {
        let cmd = Bulk {
            kind: m.kind,
            table: m.table,
            changes: vec![m.change],
            conflict_key: m.conflict_key,
            operation_key: m.operation_key,
        };
        self.apply(cmd, false).await?.pop().ok_or(TransactionAborted)
    }
    pub async fn bulk(&self, b: Bulk) -> Result<Vec<WriteResult>> {
        self.apply(b, true).await
    }
}
