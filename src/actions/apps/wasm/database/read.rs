//! Build each restricted relation first. Neither an OR nor a LEFT JOIN can
//! widen the issue visible to the host invocation.
use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

#[derive(Clone)]
struct Output {
    alias: String,
    expr: String,
    kind: Kind,
}
struct Order {
    expr: String,
    kind: Kind,
    descending: bool,
}
pub(super) struct Select {
    pub(super) sql: String,
    pub(super) params: Params,
    columns: Vec<Output>,
    order: Vec<Order>,
}

fn reference(context: &Context, sources: &[Source], f: &Field) -> Result<(String, Kind)> {
    let source = sources.iter().find(|s| s.alias == f.source).ok_or(InvalidQuery)?;
    let kind = context.kind(&source.table, &f.column)?;
    Ok((format!(r#""{}"."{}""#, source.alias, f.column), kind))
}

impl Context {
    fn relation(&self, s: &Source) -> Result<String> {
        if !identifier(&s.alias) || s.alias == "result" {
            return Err(InvalidQuery);
        }
        let columns = self
            .columns(&s.table)?
            .iter()
            .map(|c| format!(r#""_row"."{c}""#))
            .collect::<Vec<_>>()
            .join(",");
        let filter = self.visible(&s.table, "_row");
        Ok(format!(
            r#"(SELECT {columns} FROM "{}"."{}" AS "_row" WHERE {filter}) AS "{}""#,
            self.schema, s.table, s.alias
        ))
    }

    fn sources(&self, q: &Query) -> Result<(String, Vec<Source>)> {
        let mut sql = self.relation(&q.source)?;
        let mut sources = vec![q.source.clone()];
        for join in &q.joins {
            let [(left, right)] = join.keys.as_slice() else {
                return Err(InvalidQuery);
            };
            let new = &join.source;
            if sources.iter().any(|s| s.alias == new.alias) {
                return Err(InvalidQuery);
            }
            let (old_col, new_col) = if left.source == new.alias {
                (right, left)
            } else {
                (left, right)
            };
            let old = sources.iter().find(|s| s.alias == old_col.source).ok_or(InvalidQuery)?;
            if new_col.source != new.alias
                || !matches!(
                    (
                        old.table.as_str(),
                        old_col.column.as_str(),
                        new.table.as_str(),
                        new_col.column.as_str()
                    ),
                    (CASES, "id", RUNS, "test_case_id") | (RUNS, "test_case_id", CASES, "id")
                )
            {
                return Err(InvalidQuery);
            }
            let next = self.relation(new)?;
            sources.push(new.clone());
            let kind = match join.kind {
                JoinKind::Inner => "INNER",
                JoinKind::Left => "LEFT",
            };
            let (a, _) = reference(self, &sources, old_col)?;
            let (b, _) = reference(self, &sources, new_col)?;
            sql.push_str(&format!(" {kind} JOIN {next} ON {a}={b}"));
        }
        Ok((sql, sources))
    }

    fn project(&self, q: &Query, sources: &[Source], grouped: bool) -> Result<Vec<Output>> {
        let mut fields = q.select.clone();
        if fields.is_empty() {
            if !q.joins.is_empty() || grouped {
                return Err(InvalidQuery);
            }
            for &col in self.columns(&q.source.table)? {
                fields.push(Projection {
                    field: Some(Field {
                        source: q.source.alias.clone(),
                        column: col.into(),
                    }),
                    aggregate: None,
                    alias: col.into(),
                });
            }
        }
        let mut names = BTreeSet::new();
        let mut out = Vec::new();
        for p in fields {
            if !identifier(&p.alias) || !names.insert(p.alias.clone()) {
                return Err(InvalidQuery);
            }
            let (expr, kind) = match &p.field {
                Some(f) => {
                    if grouped && p.aggregate.is_none() && !q.group_by.contains(f) {
                        return Err(InvalidQuery);
                    }
                    reference(self, sources, f)?
                }
                None if p.aggregate == Some(Aggregate::Count) => ("*".to_owned(), Kind::Int),
                None => return Err(InvalidQuery),
            };
            use Aggregate::*;
            let (expr, kind) = match p.aggregate {
                Some(Count) => (format!("COUNT({expr})"), Kind::Int),
                Some(CountDistinct) => (format!("COUNT(DISTINCT {expr})"), Kind::Int),
                Some(Sum) if kind == Kind::Int => (format!("SUM({expr})"), Kind::Number),
                Some(Avg) if kind == Kind::Int => (format!("AVG({expr})"), Kind::Number),
                Some(Min) => (format!("MIN({expr})"), kind),
                Some(Max) => (format!("MAX({expr})"), kind),
                None => (expr, kind),
                _ => return Err(InvalidQuery),
            };
            out.push(Output {
                alias: p.alias,
                expr,
                kind,
            });
        }
        Ok(out)
    }

    fn signature(&self, q: &Query, payload: &[u8]) -> Result<Hmac<Sha256>> {
        if self.cursor_key.trim().is_empty() {
            return Err(Forbidden);
        }
        let mut mac = Hmac::<Sha256>::new_from_slice(self.cursor_key.as_bytes()).map_err(|_| Forbidden)?;
        mac.update(b"compasify:app-db:cursor:v1\0");
        mac.update(self.schema.as_bytes());
        mac.update(&self.version.to_be_bytes());
        for id in [
            self.org,
            self.region,
            self.scope,
            self.actor,
            self.issue,
            self.installation,
            self.generation,
        ] {
            mac.update(&id.to_be_bytes());
        }
        let query = bounded(q)?;
        mac.update(&(query.len() as u64).to_be_bytes());
        mac.update(&query);
        mac.update(payload);
        Ok(mac)
    }
    pub(super) fn cursor(&self, q: &Query, values: &[Option<String>]) -> Result<String> {
        let data = bounded(&values)?;
        let sig = self.signature(q, &data)?.finalize().into_bytes();
        let cursor = format!("{}.{}", URL_SAFE_NO_PAD.encode(data), URL_SAFE_NO_PAD.encode(sig));
        if cursor.len() > 2048 {
            return Err(LimitExceeded);
        }
        Ok(cursor)
    }
    fn decode(&self, q: &Query, cursor: &str) -> Result<Vec<Option<String>>> {
        if cursor.len() > 2048 {
            return Err(LimitExceeded);
        }
        let (data, sig) = cursor.split_once('.').ok_or(InvalidQuery)?;
        let data = URL_SAFE_NO_PAD.decode(data).map_err(|_| InvalidQuery)?;
        let sig = URL_SAFE_NO_PAD.decode(sig).map_err(|_| InvalidQuery)?;
        self.signature(q, &data)?.verify_slice(&sig).map_err(|_| InvalidQuery)?;
        serde_json::from_slice(&data).map_err(|_| InvalidQuery)
    }
    pub(super) fn select(&self, q: &Query, cursor: Option<&str>) -> Result<Select> {
        self.validate()?;
        bounded(q)?;
        if !(1..=MAX_ROWS as u32).contains(&q.limit)
            || q.joins.len() > 3
            || q.select.len() > 16
            || q.group_by.len() > 8
            || q.order_by.len() > 8
        {
            return Err(LimitExceeded);
        }
        let (sources_sql, sources) = self.sources(q)?;
        let field = |f: &Field| reference(self, &sources, f);
        let grouped = !q.group_by.is_empty() || q.select.iter().any(|p| p.aggregate.is_some());
        if !grouped && !q.having.is_empty() {
            return Err(InvalidQuery);
        }
        let columns = self.project(q, &sources, grouped)?;
        let output = |f: &Field| {
            if f.source == "result" {
                let c = columns.iter().find(|c| c.alias == f.column).ok_or(InvalidQuery)?;
                Ok((c.expr.clone(), c.kind))
            } else {
                if grouped && !q.group_by.contains(f) {
                    return Err(InvalidQuery);
                }
                field(f)
            }
        };
        let mut params = Params::default();
        let filter = params.filter(&q.filter, field)?;
        let groups = q.group_by.iter().map(field).collect::<Result<Vec<_>>>()?;
        let mut tail = format!(" FROM {sources_sql} WHERE {filter}");
        if !groups.is_empty() {
            tail.push_str(" GROUP BY ");
            tail.push_str(&groups.iter().map(|(s, _)| s.as_str()).collect::<Vec<_>>().join(","));
        }
        if !q.having.is_empty() {
            tail.push_str(" HAVING ");
            tail.push_str(&params.filter(&q.having, output)?);
        }
        let mut order = Vec::new();
        let mut seen = BTreeSet::new();
        for o in &q.order_by {
            let (expr, kind) = output(&o.field)?;
            if !seen.insert(expr.clone()) || q.distinct && !columns.iter().any(|c| c.expr == expr) {
                return Err(InvalidQuery);
            }
            order.push(Order {
                expr,
                kind,
                descending: o.descending,
            });
        }
        // Add a deterministic unique suffix without changing the semantics
        // of DISTINCT or GROUP BY. LEFT JOINs retain their explicit nulls.
        let ties = if q.distinct {
            columns.iter().map(|c| (c.expr.clone(), c.kind)).collect()
        } else if grouped {
            groups
        } else {
            sources
                .iter()
                .map(|s| (format!(r#""{}"."id""#, s.alias), Kind::Int))
                .collect()
        };
        for (expr, kind) in ties {
            if seen.insert(expr.clone()) {
                order.push(Order {
                    expr,
                    kind,
                    descending: false,
                });
            }
        }
        let mut expressions = Vec::new();
        let mut rendered = Vec::new();
        let mut ordering = Vec::new();
        for (i, col) in columns.iter().enumerate() {
            expressions.push(format!("{} AS p{i}", col.expr));
            rendered.push(col.kind.wire(&format!("p{i}")));
        }
        for (i, key) in order.iter().enumerate() {
            expressions.push(format!("{} AS k{i}", key.expr));
            rendered.push(key.kind.wire(&format!("k{i}")));
            ordering.push(format!(
                "k{i} {} NULLS LAST",
                if key.descending { "DESC" } else { "ASC" }
            ));
        }
        let distinct = if q.distinct { "DISTINCT " } else { "" };
        let mut sql = format!(
            "SELECT jsonb_build_array({})::text FROM (SELECT {distinct}{}{tail}) AS _page",
            rendered.join(","),
            expressions.join(",")
        );
        if let Some(cursor) = cursor {
            let values = self.decode(q, cursor)?;
            sql.push_str(" WHERE ");
            sql.push_str(&seek(&mut params, &order, values)?);
        }
        if !ordering.is_empty() {
            sql.push_str(" ORDER BY ");
            sql.push_str(&ordering.join(","));
        }
        sql.push_str(&format!(" LIMIT {}", q.limit + 1));
        Ok(Select {
            sql,
            params,
            columns,
            order,
        })
    }
    pub async fn query(&self, mut q: Query) -> Result<Page> {
        let cursor = q.cursor.take();
        let Select {
            sql,
            params,
            columns,
            order,
        } = self.select(&q, cursor.as_deref())?;
        let mut tx = self.start(false).await?;
        let result = self
            .bind(&mut tx, sql, params)
            .select_as::<String>()
            .await
            .map_err(sql_error);
        let raw = finish(tx, result).await?;
        let limit = q.limit as usize;
        let more = raw.len() > limit;
        let mut page = Page {
            rows: vec![],
            next_cursor: None,
        };
        let mut bytes = 0;
        for row in raw.into_iter().take(limit) {
            bytes += row.len();
            if bytes > MAX_BYTES {
                return Err(LimitExceeded);
            }
            let mut cells: Vec<Option<String>> = serde_json::from_str(&row).map_err(|_| TransactionAborted)?;
            if cells.len() != columns.len() + order.len() {
                return Err(TransactionAborted);
            }
            let keys = cells.split_off(columns.len());
            let result = columns
                .iter()
                .zip(cells)
                .map(|(col, value)| {
                    Ok(Cell {
                        column: col.alias.clone(),
                        value: col.kind.parse(value)?,
                    })
                })
                .collect::<Result<_>>()?;
            page.rows.push(result);
            if more && page.rows.len() == limit {
                page.next_cursor = Some(self.cursor(&q, &keys)?);
            }
        }
        bounded(&page)?;
        Ok(page)
    }
}

/// Seek on all keys, including the implicit unique suffix. A null sorts
/// after every non-null value, for both ascending and descending keys.
fn seek(params: &mut Params, order: &[Order], values: Vec<Option<String>>) -> Result<String> {
    if order.is_empty() || values.len() != order.len() {
        return Err(InvalidQuery);
    }
    let mut branches = Vec::new();
    let mut previous = Vec::new();
    for (i, (key, value)) in order.iter().zip(values).enumerate() {
        if value.is_none() {
            previous.push(format!("k{i} IS NULL"));
            continue;
        }
        let bind = params.bind(key.kind, &key.kind.parse(value)?)?;
        let op = if key.descending { "<" } else { ">" };
        let mut branch = previous.clone();
        branch.push(format!("(k{i} {op} {bind} OR k{i} IS NULL)"));
        branches.push(format!("({})", branch.join(" AND ")));
        previous.push(format!("k{i}={bind}"));
    }
    Ok(if branches.is_empty() {
        "FALSE".into()
    } else {
        branches.join(" OR ")
    })
}
