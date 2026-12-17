use std::collections::HashMap;

use laravel::time::ToSpan;
use laravel::time::civil::{Date, Weekday};
use serde_json::{Map, Value, json};

use crate::models::Issue;

/// Structured evaluation context for Smart Values expressions inside automation
/// templates (`{{ ... }}`).
#[derive(Debug, Clone, Default)]
pub struct SmartValueContext {
    pub root: Map<String, Value>,
}

impl SmartValueContext {
    pub fn from_issue(
        issue: Option<&Issue>,
        custom_fields: Option<&HashMap<String, Value>>,
        lookup_issues: &[Value],
        webhook_data: Option<&Value>,
        now_date: Date,
    ) -> Self {
        let mut root = Map::new();
        root.insert("now".to_owned(), Value::String(now_date.to_string()));

        if let Some(issue) = issue {
            let mut cf_map = Map::new();
            if let Some(cfs) = custom_fields {
                for (k, v) in cfs {
                    cf_map.insert(k.clone(), v.clone());
                }
            }
            root.insert(
                "issue".to_owned(),
                json!({
                    "id": issue.id,
                    "key": issue.key,
                    "summary": issue.summary,
                    "project_id": issue.project_id,
                    "status_id": issue.status_id,
                    "priority_id": issue.priority_id,
                    "assignee_id": issue.assignee_id,
                    "reporter_id": issue.reporter_id,
                    "story_points": issue.story_points,
                    "start_date": issue.start_date.map(|d| d.to_string()),
                    "due_date": issue.due_date.map(|d| d.to_string()),
                    "original_estimate_minutes": issue.original_estimate_minutes,
                    "remaining_estimate_minutes": issue.remaining_estimate_minutes,
                    "time_spent_minutes": issue.time_spent_minutes,
                    "custom_fields": Value::Object(cf_map),
                }),
            );
        }

        root.insert("lookupIssues".to_owned(), Value::Array(lookup_issues.to_vec()));
        if let Some(wd) = webhook_data {
            root.insert("webhookData".to_owned(), wd.clone());
        } else {
            root.insert("webhookData".to_owned(), json!({}));
        }

        Self { root }
    }

    pub fn set(&mut self, key: impl Into<String>, value: Value) {
        self.root.insert(key.into(), value);
    }

    pub fn render(&self, template: &str) -> String {
        let mut out = String::with_capacity(template.len());
        let mut rest = template;
        while let Some(start) = rest.find("{{") {
            out.push_str(&rest[..start]);
            let after_open = &rest[start + 2..];
            let Some(end) = after_open.find("}}") else {
                out.push_str(&rest[start..]);
                return out;
            };
            let expr = after_open[..end].trim();
            let val = self.eval_expr(expr);
            out.push_str(&value_to_string(&val));
            rest = &after_open[end + 2..];
        }
        out.push_str(rest);
        out
    }

    pub fn eval_expr(&self, expr: &str) -> Value {
        let expr = expr.trim();
        if expr.is_empty() {
            return Value::Null;
        }
        // Handle `round(...)` wrapper
        if let Some(inner) = expr.strip_prefix("round(").and_then(|s| s.strip_suffix(')')) {
            if let Some(n) = self.eval_expr(inner).as_f64() {
                return json!(n.round() as i64);
            }
            return Value::Null;
        }
        // Handle top-level arithmetic (+, -, *, /) when not inside quotes or parens
        if let Some(val) = self.try_eval_arithmetic(expr) {
            return val;
        }
        self.eval_chain(expr)
    }

    fn try_eval_arithmetic(&self, expr: &str) -> Option<Value> {
        // Scan right-to-left for lowest precedence (+ / -), then (* / /)
        for ops in [&['+', '-'][..], &['*', '/'][..]] {
            if let Some((idx, op)) = find_top_level_operator(expr, ops) {
                let lhs_str = expr[..idx].trim();
                let rhs_str = expr[idx + 1..].trim();
                if lhs_str.is_empty() || rhs_str.is_empty() {
                    continue;
                }
                // Avoid splitting ISO dates like 2026-01-15
                if op == '-' && is_iso_date_literal(expr) {
                    continue;
                }
                let lhs = value_to_f64(&self.eval_expr(lhs_str))?;
                let rhs = value_to_f64(&self.eval_expr(rhs_str))?;
                let res = match op {
                    '+' => lhs + rhs,
                    '-' => lhs - rhs,
                    '*' => lhs * rhs,
                    '/' => {
                        if rhs.abs() < f64::EPSILON {
                            return Some(Value::Null);
                        }
                        lhs / rhs
                    }
                    _ => return None,
                };
                if (res.fract()).abs() < 1e-9 {
                    return Some(json!(res.round() as i64));
                }
                return Some(json!((res * 1000.0).round() / 1000.0));
            }
        }
        None
    }

    fn eval_chain(&self, expr: &str) -> Value {
        // String literal
        if (expr.starts_with('"') && expr.ends_with('"')) || (expr.starts_with('\'') && expr.ends_with('\'')) {
            if expr.len() >= 2 {
                return Value::String(expr[1..expr.len() - 1].to_owned());
            }
        }
        // Numeric literal
        if let Ok(i) = expr.parse::<i64>() {
            return json!(i);
        }
        if let Ok(f) = expr.parse::<f64>() {
            return json!(f);
        }

        // Split chain by top-level `.` (respecting parentheses, brackets, and quotes)
        let segments = split_chain_segments(expr);
        if segments.is_empty() {
            return Value::Null;
        }

        // Handle JSONPath shorthand inside `webhookData.$.foo.bar[0]`
        let mut iter_start = 1;
        let mut current = self.root.get(segments[0].as_str()).cloned().unwrap_or(Value::Null);
        if segments.len() > 1 && segments[1] == "$" {
            iter_start = 2;
        }

        for seg in &segments[iter_start..] {
            current = apply_segment(current, seg);
        }
        current
    }
}

fn find_top_level_operator(expr: &str, ops: &[char]) -> Option<(usize, char)> {
    let mut depth_paren = 0_i32;
    let mut depth_bracket = 0_i32;
    let mut in_quote: Option<char> = None;
    let chars: Vec<(usize, char)> = expr.char_indices().collect();

    for &(idx, ch) in chars.iter().rev() {
        if let Some(q) = in_quote {
            if ch == q {
                in_quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => in_quote = Some(ch),
            ')' => depth_paren += 1,
            '(' => depth_paren -= 1,
            ']' => depth_bracket += 1,
            '[' => depth_bracket -= 1,
            _ if depth_paren == 0 && depth_bracket == 0 && ops.contains(&ch) => {
                // Only treat `-` as binary operator when surrounded by whitespace or preceded by non-operator
                if ch == '-' {
                    let prev = expr[..idx].trim_end().chars().last();
                    if matches!(prev, None | Some('+' | '-' | '*' | '/' | '(' | ',')) {
                        continue;
                    }
                    // Also require at least one space around `-` so keys like `PROJ-1` or `2026-01-02` aren't split
                    let before_char = expr[..idx].chars().last();
                    let after_char = expr[idx + 1..].chars().next();
                    if before_char != Some(' ') && after_char != Some(' ') {
                        continue;
                    }
                }
                return Some((idx, ch));
            }
            _ => {}
        }
    }
    None
}

fn is_iso_date_literal(s: &str) -> bool {
    s.len() == 10 && s.parse::<Date>().is_ok()
}

fn split_chain_segments(expr: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut buf = String::new();
    let mut depth_paren = 0_i32;
    let mut depth_bracket = 0_i32;
    let mut in_quote: Option<char> = None;

    for ch in expr.chars() {
        if let Some(q) = in_quote {
            buf.push(ch);
            if ch == q {
                in_quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                in_quote = Some(ch);
                buf.push(ch);
            }
            '(' => {
                depth_paren += 1;
                buf.push(ch);
            }
            ')' => {
                depth_paren -= 1;
                buf.push(ch);
            }
            '[' => {
                depth_bracket += 1;
                buf.push(ch);
            }
            ']' => {
                depth_bracket -= 1;
                buf.push(ch);
            }
            '.' if depth_paren == 0 && depth_bracket == 0 => {
                if !buf.is_empty() {
                    parts.push(buf.trim().to_owned());
                    buf.clear();
                }
            }
            _ => buf.push(ch),
        }
    }
    if !buf.is_empty() {
        parts.push(buf.trim().to_owned());
    }
    parts
}

fn apply_segment(current: Value, seg: &str) -> Value {
    // Method invocation: `name(arg)`
    if let Some(open) = seg.find('(')
        && seg.ends_with(')')
    {
        let method = seg[..open].trim();
        let raw_arg = seg[open + 1..seg.len() - 1].trim();
        let arg_str = strip_quotes(raw_arg);
        return match method {
            "plusDays" => {
                let n = arg_str.parse::<i64>().unwrap_or(0);
                add_calendar_days(&current, n)
            }
            "minusDays" => {
                let n = arg_str.parse::<i64>().unwrap_or(0);
                add_calendar_days(&current, -n)
            }
            "businessDays" => {
                let n = arg_str.parse::<i64>().unwrap_or(0);
                add_business_days(&current, n)
            }
            "split" => {
                let s = value_to_string(&current);
                let items: Vec<Value> = if arg_str.is_empty() {
                    s.split_whitespace().map(|p| Value::String(p.to_owned())).collect()
                } else {
                    s.split(&arg_str).map(|p| Value::String(p.trim().to_owned())).collect()
                };
                Value::Array(items)
            }
            "join" => match current {
                Value::Array(arr) => {
                    let joined: Vec<String> = arr.iter().map(value_to_string).collect();
                    Value::String(joined.join(&arg_str))
                }
                other => Value::String(value_to_string(&other)),
            },
            _ => Value::Null,
        };
    }

    // Index access: `field[0]`
    if let Some(br_open) = seg.find('[')
        && seg.ends_with(']')
    {
        let field = seg[..br_open].trim();
        let idx_str = seg[br_open + 1..seg.len() - 1].trim();
        let target = if field.is_empty() {
            current
        } else {
            apply_property(current, field)
        };
        if let Ok(idx) = idx_str.parse::<usize>()
            && let Value::Array(arr) = target
        {
            return arr.get(idx).cloned().unwrap_or(Value::Null);
        }
        return Value::Null;
    }

    apply_property(current, seg)
}

fn apply_property(current: Value, prop: &str) -> Value {
    match prop {
        "size" | "length" => match current {
            Value::Array(arr) => json!(arr.len()),
            Value::String(s) => json!(s.chars().count()),
            Value::Object(map) => json!(map.len()),
            _ => json!(0),
        },
        "first" => match current {
            Value::Array(arr) => arr.into_iter().next().unwrap_or(Value::Null),
            other => other,
        },
        "last" => match current {
            Value::Array(arr) => arr.into_iter().last().unwrap_or(Value::Null),
            other => other,
        },
        "upper" | "toUpperCase" => Value::String(value_to_string(&current).to_uppercase()),
        "lower" | "toLowerCase" => Value::String(value_to_string(&current).to_lowercase()),
        "trim" => Value::String(value_to_string(&current).trim().to_owned()),
        "keys" => match current {
            Value::Array(arr) => {
                let keys: Vec<Value> = arr
                    .iter()
                    .filter_map(|v| v.get("key").cloned())
                    .collect();
                Value::Array(keys)
            }
            Value::Object(map) => Value::Array(map.keys().cloned().map(Value::String).collect()),
            _ => Value::Array(Vec::new()),
        },
        _ => match current {
            Value::Object(mut map) => map.remove(prop).unwrap_or(Value::Null),
            Value::Array(arr) => {
                // Map projection over array of objects (e.g. `lookupIssues.key` -> array of keys)
                let projected: Vec<Value> = arr
                    .into_iter()
                    .filter_map(|item| item.get(prop).cloned())
                    .collect();
                if projected.is_empty() {
                    Value::Null
                } else {
                    Value::Array(projected)
                }
            }
            _ => Value::Null,
        },
    }
}

fn add_calendar_days(val: &Value, days: i64) -> Value {
    let Some(date_str) = val.as_str() else {
        return Value::Null;
    };
    let date_part = date_str.get(..10).unwrap_or(date_str);
    let Ok(date) = date_part.parse::<Date>() else {
        return Value::Null;
    };
    match date.checked_add(days.days()) {
        Ok(next) => Value::String(next.to_string()),
        Err(_) => Value::Null,
    }
}

fn add_business_days(val: &Value, days: i64) -> Value {
    let Some(date_str) = val.as_str() else {
        return Value::Null;
    };
    let date_part = date_str.get(..10).unwrap_or(date_str);
    let Ok(mut date) = date_part.parse::<Date>() else {
        return Value::Null;
    };
    let step = if days >= 0 { 1_i64 } else { -1_i64 };
    let mut remaining = days.abs();
    while remaining > 0 {
        let Ok(next) = date.checked_add(step.days()) else {
            return Value::Null;
        };
        date = next;
        if !matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday) {
            remaining -= 1;
        }
    }
    Value::String(date.to_string())
}

fn strip_quotes(s: &str) -> String {
    if (s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')) {
        if s.len() >= 2 {
            return s[1..s.len() - 1].to_owned();
        }
    }
    s.to_owned()
}

fn value_to_f64(val: &Value) -> Option<f64> {
    match val {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

pub fn value_to_string(val: &Value) -> String {
    match val {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::Array(arr) => arr.iter().map(value_to_string).collect::<Vec<_>>().join(", "),
        Value::Object(_) => val.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_dates_business_days_math_strings_and_jsonpath() {
        let now = "2026-06-05".parse::<Date>().unwrap(); // Friday
        let mut ctx = SmartValueContext::default();
        ctx.set("now", json!(now.to_string()));
        ctx.set(
            "issue",
            json!({
                "key": "ENG-42",
                "summary": "alpha, beta, gamma",
                "due_date": "2026-06-05",
                "story_points": 5,
                "custom_fields": { "cf_budget": 1200 }
            }),
        );
        ctx.set(
            "lookupIssues",
            json!([
                { "key": "ENG-1", "summary": "First" },
                { "key": "ENG-2", "summary": "Second" }
            ]),
        );
        ctx.set(
            "webhookData",
            json!({ "release": { "tags": ["v1.0", "v2.0"] } }),
        );

        // Date arithmetic + business days skipping weekend (Fri + 2 business days = Tue 2026-06-09)
        assert_eq!(ctx.render("{{ issue.due_date.plusDays(3) }}"), "2026-06-08");
        assert_eq!(ctx.render("{{ issue.due_date.businessDays(2) }}"), "2026-06-09");
        // Inline math & round
        assert_eq!(ctx.render("{{ issue.story_points * 2 + 3 }}"), "13");
        assert_eq!(ctx.render("{{ round(issue.custom_fields.cf_budget / 7) }}"), "171");
        // String split/join & case transforms
        assert_eq!(
            ctx.render("{{ issue.summary.split(',').join(' | ').upper }}"),
            "ALPHA | BETA | GAMMA"
        );
        // Lookup issues & JSONPath webhook data
        assert_eq!(
            ctx.render("Found {{ lookupIssues.size }}: {{ lookupIssues.first.key }} -> {{ lookupIssues.keys.join('+') }}"),
            "Found 2: ENG-1 -> ENG-1+ENG-2"
        );
        assert_eq!(
            ctx.render("Tag={{ webhookData.$.release.tags[1] }}"),
            "Tag=v2.0"
        );
    }
}
