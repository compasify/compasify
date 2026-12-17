use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::time::{ToSpan, civil::Date, tz::TimeZone};
use serde_json::{Map, Value, json};

use crate::models::{CustomField, CustomFieldType, Issue, Priority, Status, StatusCategory};
use crate::services::custom_fields::{CustomFieldService, NormalizedCustomValue};

/// Value type produced by the server-side formula & rollup evaluator.
#[derive(Clone, Debug, PartialEq)]
pub enum FormulaValue {
    Null,
    Number(f64),
    Bool(bool),
    Text(String),
    Date(Date),
}

impl FormulaValue {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Number(n) if n.is_finite() => Some(*n),
            Self::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            Self::Text(s) => s.trim().parse::<f64>().ok().filter(|n| n.is_finite()),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> bool {
        match self {
            Self::Null => false,
            Self::Bool(b) => *b,
            Self::Number(n) => n.abs() > f64::EPSILON,
            Self::Text(s) => !s.trim().is_empty() && !s.eq_ignore_ascii_case("false") && s.trim() != "0",
            Self::Date(_) => true,
        }
    }

    pub fn as_text(&self) -> String {
        match self {
            Self::Null => String::new(),
            Self::Bool(b) => b.to_string(),
            Self::Number(n) => {
                if (n - n.round()).abs() < 1e-9 && n.abs() < 1e15 {
                    format!("{}", n.round() as i64)
                } else {
                    format!("{:.4}", n)
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .to_owned()
                }
            }
            Self::Text(s) => s.clone(),
            Self::Date(d) => d.to_string(),
        }
    }

    pub fn as_date(&self) -> Option<Date> {
        match self {
            Self::Date(d) => Some(*d),
            Self::Text(s) => s.trim().get(..10).and_then(|p| p.parse::<Date>().ok()),
            _ => None,
        }
    }

    pub fn to_normalized(&self) -> NormalizedCustomValue {
        match self {
            Self::Null => NormalizedCustomValue::empty(),
            Self::Number(n) if n.is_finite() => NormalizedCustomValue {
                value_json: json!(n),
                value_text: Some(self.as_text()),
                value_number: Some(*n),
                value_date: None,
                cleared: false,
            },
            Self::Number(_) => NormalizedCustomValue::empty(),
            Self::Bool(b) => NormalizedCustomValue {
                value_json: json!(b),
                value_text: Some(b.to_string()),
                value_number: Some(if *b { 1.0 } else { 0.0 }),
                value_date: None,
                cleared: false,
            },
            Self::Text(s) if s.is_empty() => NormalizedCustomValue::empty(),
            Self::Text(s) => NormalizedCustomValue {
                value_json: json!(s),
                value_text: Some(s.clone()),
                value_number: s.trim().parse::<f64>().ok().filter(|n| n.is_finite()),
                value_date: None,
                cleared: false,
            },
            Self::Date(d) => {
                let ts = d
                    .at(0, 0, 0, 0)
                    .to_zoned_datetime(TimeZone::UTC)
                    .ok()
                    .map(|z| z.timestamp());
                NormalizedCustomValue {
                    value_json: json!(d.to_string()),
                    value_text: Some(d.to_string()),
                    value_number: None,
                    value_date: ts,
                    cleared: false,
                }
            }
        }
    }
}

/// Evaluates a formula expression string against a map of variable bindings.
pub fn evaluate_formula(expr: &str, vars: &HashMap<String, FormulaValue>) -> Result<FormulaValue, String> {
    let tokens = tokenize(expr)?;
    if tokens.is_empty() {
        return Ok(FormulaValue::Null);
    }
    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
        vars,
        depth: 0,
    };
    let val = parser.parse_or()?;
    Ok(val)
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    LParen,
    RParen,
    Comma,
    EqEq,
    NotEq,
    Lt,
    Lte,
    Gt,
    Gte,
    AndAnd,
    OrOr,
    Bang,
}

fn tokenize(input: &str) -> Result<Vec<Tok>, String> {
    let bytes = input.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < bytes.len() {
        let ch = input[i..].chars().next().unwrap();
        if ch.is_whitespace() {
            i += ch.len_utf8();
            continue;
        }
        match ch {
            '+' => {
                out.push(Tok::Plus);
                i += 1;
            }
            '-' => {
                out.push(Tok::Minus);
                i += 1;
            }
            '*' => {
                out.push(Tok::Star);
                i += 1;
            }
            '/' => {
                out.push(Tok::Slash);
                i += 1;
            }
            '%' => {
                out.push(Tok::Percent);
                i += 1;
            }
            '(' => {
                out.push(Tok::LParen);
                i += 1;
            }
            ')' => {
                out.push(Tok::RParen);
                i += 1;
            }
            ',' => {
                out.push(Tok::Comma);
                i += 1;
            }
            '=' => {
                if bytes.get(i + 1) == Some(&b'=') {
                    i += 2;
                } else {
                    i += 1;
                }
                out.push(Tok::EqEq);
            }
            '!' => {
                if bytes.get(i + 1) == Some(&b'=') {
                    out.push(Tok::NotEq);
                    i += 2;
                } else {
                    out.push(Tok::Bang);
                    i += 1;
                }
            }
            '<' => {
                if bytes.get(i + 1) == Some(&b'=') {
                    out.push(Tok::Lte);
                    i += 2;
                } else if bytes.get(i + 1) == Some(&b'>') {
                    out.push(Tok::NotEq);
                    i += 2;
                } else {
                    out.push(Tok::Lt);
                    i += 1;
                }
            }
            '>' => {
                if bytes.get(i + 1) == Some(&b'=') {
                    out.push(Tok::Gte);
                    i += 2;
                } else {
                    out.push(Tok::Gt);
                    i += 1;
                }
            }
            '&' if bytes.get(i + 1) == Some(&b'&') => {
                out.push(Tok::AndAnd);
                i += 2;
            }
            '|' if bytes.get(i + 1) == Some(&b'|') => {
                out.push(Tok::OrOr);
                i += 2;
            }
            '"' | '\'' => {
                let quote = ch;
                i += 1;
                let mut s = String::new();
                let mut closed = false;
                while i < bytes.len() {
                    let c = input[i..].chars().next().unwrap();
                    if c == '\\' && i + 1 < bytes.len() {
                        i += 1;
                        let esc = input[i..].chars().next().unwrap();
                        s.push(esc);
                        i += esc.len_utf8();
                        continue;
                    }
                    if c == quote {
                        i += 1;
                        closed = true;
                        break;
                    }
                    s.push(c);
                    i += c.len_utf8();
                }
                if !closed {
                    return Err("Unterminated string literal in formula".into());
                }
                out.push(Tok::Str(s));
            }
            c if c.is_ascii_digit() || (c == '.' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit)) => {
                let start = i;
                let mut dot = false;
                while i < bytes.len() {
                    let b = bytes[i];
                    if b.is_ascii_digit() {
                        i += 1;
                    } else if b == b'.' && !dot {
                        dot = true;
                        i += 1;
                    } else {
                        break;
                    }
                }
                let n = input[start..i]
                    .parse::<f64>()
                    .map_err(|_| format!("Invalid number '{}'", &input[start..i]))?;
                out.push(Tok::Num(n));
            }
            c if c.is_alphabetic() || c == '_' => {
                let start = i;
                while i < bytes.len() {
                    let cur = input[i..].chars().next().unwrap();
                    if cur.is_alphanumeric() || matches!(cur, '_' | '.' | '[' | ']') {
                        i += cur.len_utf8();
                    } else {
                        break;
                    }
                }
                out.push(Tok::Ident(input[start..i].to_owned()));
            }
            other => return Err(format!("Unexpected character '{other}' in formula")),
        }
    }
    Ok(out)
}

struct Parser<'a> {
    tokens: &'a [Tok],
    pos: usize,
    vars: &'a HashMap<String, FormulaValue>,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.tokens.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn guard(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > 64 {
            return Err("Formula nesting depth exceeded".into());
        }
        Ok(())
    }

    fn parse_or(&mut self) -> Result<FormulaValue, String> {
        self.guard()?;
        let mut left = self.parse_and()?;
        while matches!(self.peek(), Some(Tok::OrOr)) {
            self.next();
            let right = self.parse_and()?;
            left = FormulaValue::Bool(left.as_bool() || right.as_bool());
        }
        self.depth -= 1;
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<FormulaValue, String> {
        let mut left = self.parse_cmp()?;
        while matches!(self.peek(), Some(Tok::AndAnd)) {
            self.next();
            let right = self.parse_cmp()?;
            left = FormulaValue::Bool(left.as_bool() && right.as_bool());
        }
        Ok(left)
    }

    fn parse_cmp(&mut self) -> Result<FormulaValue, String> {
        let mut left = self.parse_add()?;
        while let Some(op @ (Tok::EqEq | Tok::NotEq | Tok::Lt | Tok::Lte | Tok::Gt | Tok::Gte)) = self.peek().cloned() {
            self.next();
            let right = self.parse_add()?;
            let res = match (&left, &right) {
                (FormulaValue::Null, FormulaValue::Null) => matches!(op, Tok::EqEq | Tok::Lte | Tok::Gte),
                _ => {
                    if let (Some(a), Some(b)) = (left.as_f64(), right.as_f64()) {
                        match op {
                            Tok::EqEq => (a - b).abs() < 1e-9,
                            Tok::NotEq => (a - b).abs() >= 1e-9,
                            Tok::Lt => a < b,
                            Tok::Lte => a <= b,
                            Tok::Gt => a > b,
                            Tok::Gte => a >= b,
                            _ => false,
                        }
                    } else {
                        let a = left.as_text().to_ascii_lowercase();
                        let b = right.as_text().to_ascii_lowercase();
                        match op {
                            Tok::EqEq => a == b,
                            Tok::NotEq => a != b,
                            Tok::Lt => a < b,
                            Tok::Lte => a <= b,
                            Tok::Gt => a > b,
                            Tok::Gte => a >= b,
                            _ => false,
                        }
                    }
                }
            };
            left = FormulaValue::Bool(res);
        }
        Ok(left)
    }

    fn parse_add(&mut self) -> Result<FormulaValue, String> {
        let mut left = self.parse_mul()?;
        while let Some(op @ (Tok::Plus | Tok::Minus)) = self.peek().cloned() {
            self.next();
            let right = self.parse_mul()?;
            left = match op {
                Tok::Plus => {
                    if let (Some(a), Some(b)) = (left.as_f64(), right.as_f64()) {
                        FormulaValue::Number(a + b)
                    } else if matches!(left, FormulaValue::Text(_)) || matches!(right, FormulaValue::Text(_)) {
                        FormulaValue::Text(format!("{}{}", left.as_text(), right.as_text()))
                    } else {
                        FormulaValue::Number(left.as_f64().unwrap_or(0.0) + right.as_f64().unwrap_or(0.0))
                    }
                }
                Tok::Minus => FormulaValue::Number(left.as_f64().unwrap_or(0.0) - right.as_f64().unwrap_or(0.0)),
                _ => unreachable!(),
            };
        }
        Ok(left)
    }

    fn parse_mul(&mut self) -> Result<FormulaValue, String> {
        let mut left = self.parse_unary()?;
        while let Some(op @ (Tok::Star | Tok::Slash | Tok::Percent)) = self.peek().cloned() {
            self.next();
            let right = self.parse_unary()?;
            let a = left.as_f64().unwrap_or(0.0);
            let b = right.as_f64().unwrap_or(0.0);
            left = match op {
                Tok::Star => FormulaValue::Number(a * b),
                Tok::Slash => {
                    if b.abs() < 1e-12 {
                        FormulaValue::Null
                    } else {
                        FormulaValue::Number(a / b)
                    }
                }
                Tok::Percent => {
                    if b.abs() < 1e-12 {
                        FormulaValue::Null
                    } else {
                        FormulaValue::Number(a % b)
                    }
                }
                _ => unreachable!(),
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<FormulaValue, String> {
        match self.peek() {
            Some(Tok::Minus) => {
                self.next();
                let v = self.parse_unary()?;
                Ok(FormulaValue::Number(-v.as_f64().unwrap_or(0.0)))
            }
            Some(Tok::Bang) => {
                self.next();
                let v = self.parse_unary()?;
                Ok(FormulaValue::Bool(!v.as_bool()))
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<FormulaValue, String> {
        match self.next() {
            Some(Tok::Num(n)) => Ok(FormulaValue::Number(n)),
            Some(Tok::Str(s)) => Ok(FormulaValue::Text(s)),
            Some(Tok::LParen) => {
                let inner = self.parse_or()?;
                if !matches!(self.next(), Some(Tok::RParen)) {
                    return Err("Expected ')' in formula".into());
                }
                Ok(inner)
            }
            Some(Tok::Ident(name)) => {
                if matches!(self.peek(), Some(Tok::LParen)) {
                    self.next();
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(Tok::RParen)) {
                        loop {
                            args.push(self.parse_or()?);
                            if matches!(self.peek(), Some(Tok::Comma)) {
                                self.next();
                            } else {
                                break;
                            }
                        }
                    }
                    if !matches!(self.next(), Some(Tok::RParen)) {
                        return Err(format!("Expected ')' after arguments to {name}"));
                    }
                    return eval_function(&name, &args);
                }
                let lower = name.to_ascii_lowercase();
                match lower.as_str() {
                    "true" => Ok(FormulaValue::Bool(true)),
                    "false" => Ok(FormulaValue::Bool(false)),
                    "null" | "empty" => Ok(FormulaValue::Null),
                    _ => Ok(self
                        .vars
                        .get(&lower)
                        .or_else(|| self.vars.get(&name))
                        .cloned()
                        .unwrap_or(FormulaValue::Null)),
                }
            }
            _ => Err("Unexpected token in formula".into()),
        }
    }
}

fn eval_function(name: &str, args: &[FormulaValue]) -> Result<FormulaValue, String> {
    match name.to_ascii_uppercase().as_str() {
        "IF" => {
            let cond = args.first().is_some_and(FormulaValue::as_bool);
            if cond {
                Ok(args.get(1).cloned().unwrap_or(FormulaValue::Null))
            } else {
                Ok(args.get(2).cloned().unwrap_or(FormulaValue::Null))
            }
        }
        "SWITCH" => {
            let Some(target) = args.first() else {
                return Ok(FormulaValue::Null);
            };
            let target_str = target.as_text().to_ascii_lowercase();
            let mut idx = 1;
            while idx + 1 < args.len() {
                if args[idx].as_text().to_ascii_lowercase() == target_str {
                    return Ok(args[idx + 1].clone());
                }
                idx += 2;
            }
            if idx < args.len() {
                Ok(args[idx].clone())
            } else {
                Ok(FormulaValue::Null)
            }
        }
        "AND" => Ok(FormulaValue::Bool(args.iter().all(FormulaValue::as_bool))),
        "OR" => Ok(FormulaValue::Bool(args.iter().any(FormulaValue::as_bool))),
        "NOT" => Ok(FormulaValue::Bool(!args.first().is_some_and(FormulaValue::as_bool))),
        "ISBLANK" => Ok(FormulaValue::Bool(match args.first() {
            None | Some(FormulaValue::Null) => true,
            Some(FormulaValue::Text(s)) => s.trim().is_empty(),
            _ => false,
        })),
        "COALESCE" => {
            for a in args {
                if !matches!(a, FormulaValue::Null) && !matches!(a, FormulaValue::Text(s) if s.is_empty()) {
                    return Ok(a.clone());
                }
            }
            Ok(FormulaValue::Null)
        }
        "ROUND" => {
            let n = args.first().and_then(FormulaValue::as_f64).unwrap_or(0.0);
            let places = args
                .get(1)
                .and_then(FormulaValue::as_f64)
                .unwrap_or(0.0)
                .clamp(0.0, 6.0) as i32;
            let mult = 10_f64.powi(places);
            Ok(FormulaValue::Number((n * mult).round() / mult))
        }
        "FLOOR" => Ok(FormulaValue::Number(
            args.first().and_then(FormulaValue::as_f64).unwrap_or(0.0).floor(),
        )),
        "CEIL" => Ok(FormulaValue::Number(
            args.first().and_then(FormulaValue::as_f64).unwrap_or(0.0).ceil(),
        )),
        "ABS" => Ok(FormulaValue::Number(
            args.first().and_then(FormulaValue::as_f64).unwrap_or(0.0).abs(),
        )),
        "MIN" => Ok(args
            .iter()
            .filter_map(FormulaValue::as_f64)
            .reduce(f64::min)
            .map_or(FormulaValue::Null, FormulaValue::Number)),
        "MAX" => Ok(args
            .iter()
            .filter_map(FormulaValue::as_f64)
            .reduce(f64::max)
            .map_or(FormulaValue::Null, FormulaValue::Number)),
        "SUM" => Ok(FormulaValue::Number(args.iter().filter_map(FormulaValue::as_f64).sum())),
        "AVG" => {
            let nums: Vec<f64> = args.iter().filter_map(FormulaValue::as_f64).collect();
            if nums.is_empty() {
                Ok(FormulaValue::Null)
            } else {
                Ok(FormulaValue::Number(nums.iter().sum::<f64>() / nums.len() as f64))
            }
        }
        "CONCAT" => Ok(FormulaValue::Text(
            args.iter().map(FormulaValue::as_text).collect::<Vec<_>>().join(""),
        )),
        "LEN" => Ok(FormulaValue::Number(
            args.first().map_or(0, |v| v.as_text().chars().count()) as f64,
        )),
        "LOWER" => Ok(FormulaValue::Text(
            args.first().map_or_else(String::new, |v| v.as_text().to_lowercase()),
        )),
        "UPPER" => Ok(FormulaValue::Text(
            args.first().map_or_else(String::new, |v| v.as_text().to_uppercase()),
        )),
        "TODAY" | "NOW" => {
            let d = laravel::now()
                .timestamp()
                .in_tz("UTC")
                .map(|z| z.date())
                .unwrap_or(Date::ZERO);
            Ok(FormulaValue::Date(d))
        }
        "DAYS_BETWEEN" => {
            let Some(d1) = args.first().and_then(FormulaValue::as_date) else {
                return Ok(FormulaValue::Null);
            };
            let Some(d2) = args.get(1).and_then(FormulaValue::as_date) else {
                return Ok(FormulaValue::Null);
            };
            let days = d1.until(d2).map(|sp| sp.get_days() as f64).unwrap_or(0.0);
            Ok(FormulaValue::Number(days))
        }
        "DATE_ADD" => {
            let Some(d) = args.first().and_then(FormulaValue::as_date) else {
                return Ok(FormulaValue::Null);
            };
            let days = args.get(1).and_then(FormulaValue::as_f64).unwrap_or(0.0).round() as i64;
            Ok(d.checked_add(days.days())
                .map_or(FormulaValue::Null, FormulaValue::Date))
        }
        "DATE_SUB" => {
            let Some(d) = args.first().and_then(FormulaValue::as_date) else {
                return Ok(FormulaValue::Null);
            };
            let days = args.get(1).and_then(FormulaValue::as_f64).unwrap_or(0.0).round() as i64;
            Ok(d.checked_sub(days.days())
                .map_or(FormulaValue::Null, FormulaValue::Date))
        }
        "WORKDAYS" => {
            let Some(mut d1) = args.first().and_then(FormulaValue::as_date) else {
                return Ok(FormulaValue::Null);
            };
            let Some(mut d2) = args.get(1).and_then(FormulaValue::as_date) else {
                return Ok(FormulaValue::Null);
            };
            let sign = if d2 < d1 {
                std::mem::swap(&mut d1, &mut d2);
                -1.0
            } else {
                1.0
            };
            let mut count = 0_i64;
            let mut cur = d1;
            let mut guard = 0;
            while cur <= d2 && guard < 3660 {
                let wd = cur.weekday().to_monday_one_offset();
                if wd <= 5 {
                    count += 1;
                }
                let Ok(next) = cur.checked_add(1.days()) else {
                    break;
                };
                cur = next;
                guard += 1;
            }
            Ok(FormulaValue::Number((count as f64) * sign))
        }
        other => Err(format!("Unsupported formula function '{other}'")),
    }
}

fn json_to_formula_value(v: &Value) -> FormulaValue {
    match v {
        Value::Null => FormulaValue::Null,
        Value::Bool(b) => FormulaValue::Bool(*b),
        Value::Number(n) => n.as_f64().map_or(FormulaValue::Null, FormulaValue::Number),
        Value::String(s) => {
            if s.len() == 10
                && let Ok(d) = s.parse::<Date>()
            {
                return FormulaValue::Date(d);
            }
            FormulaValue::Text(s.clone())
        }
        Value::Array(arr) => FormulaValue::Number(arr.len() as f64),
        Value::Object(_) => FormulaValue::Text(v.to_string()),
    }
}

fn build_issue_vars(
    issue: &Issue,
    status_name: Option<&str>,
    priority_name: Option<&str>,
    all_fields: &[CustomField],
    current_cf_map: &Map<String, Value>,
) -> HashMap<String, FormulaValue> {
    let mut vars = HashMap::new();
    vars.insert("id".into(), FormulaValue::Number(issue.id as f64));
    vars.insert("key".into(), FormulaValue::Text(issue.key.clone()));
    vars.insert("summary".into(), FormulaValue::Text(issue.summary.clone()));
    vars.insert(
        "story_points".into(),
        issue.story_points.map_or(FormulaValue::Null, FormulaValue::Number),
    );
    vars.insert(
        "original_estimate_minutes".into(),
        issue
            .original_estimate_minutes
            .map_or(FormulaValue::Null, |m| FormulaValue::Number(f64::from(m))),
    );
    vars.insert(
        "remaining_estimate_minutes".into(),
        issue
            .remaining_estimate_minutes
            .map_or(FormulaValue::Null, |m| FormulaValue::Number(f64::from(m))),
    );
    vars.insert(
        "time_spent_minutes".into(),
        FormulaValue::Number(f64::from(issue.time_spent_minutes)),
    );
    vars.insert(
        "rolled_up_estimate_minutes".into(),
        issue
            .rolled_up_estimate_minutes
            .map_or(FormulaValue::Null, |m| FormulaValue::Number(f64::from(m))),
    );
    vars.insert(
        "rolled_up_spent_minutes".into(),
        issue
            .rolled_up_spent_minutes
            .map_or(FormulaValue::Null, |m| FormulaValue::Number(f64::from(m))),
    );
    vars.insert(
        "rolled_up_percent_done".into(),
        issue
            .rolled_up_percent_done
            .map_or(FormulaValue::Null, |p| FormulaValue::Number(f64::from(p))),
    );
    vars.insert(
        "rollup_children_total".into(),
        FormulaValue::Number(f64::from(issue.rollup_children_total)),
    );
    vars.insert(
        "rollup_children_done".into(),
        FormulaValue::Number(f64::from(issue.rollup_children_done)),
    );
    vars.insert(
        "start_date".into(),
        issue.start_date.map_or(FormulaValue::Null, FormulaValue::Date),
    );
    vars.insert(
        "due_date".into(),
        issue.due_date.map_or(FormulaValue::Null, FormulaValue::Date),
    );
    vars.insert("is_flagged".into(), FormulaValue::Bool(issue.is_flagged));
    vars.insert("is_on_hold".into(), FormulaValue::Bool(issue.is_on_hold));
    if let Some(s) = status_name {
        vars.insert("status".into(), FormulaValue::Text(s.to_owned()));
    }
    if let Some(p) = priority_name {
        vars.insert("priority".into(), FormulaValue::Text(p.to_owned()));
    }

    for (k, v) in current_cf_map {
        let fv = json_to_formula_value(v);
        vars.insert(k.to_ascii_lowercase(), fv.clone());
        if let Some(id_str) = k.strip_prefix("cf_") {
            vars.insert(format!("cf[{id_str}]"), fv);
        }
    }
    for cf in all_fields {
        let cf_key = format!("cf_{}", cf.id);
        if let Some(v) = current_cf_map.get(&cf_key) {
            let fv = json_to_formula_value(v);
            vars.insert(cf.field_key.to_ascii_lowercase(), fv);
        }
    }
    vars
}

fn extract_issue_field_num(issue: &Issue, source_field: &str) -> Option<f64> {
    match source_field.trim().to_ascii_lowercase().as_str() {
        "story_points" => issue.story_points,
        "original_estimate_minutes" => issue.original_estimate_minutes.map(f64::from),
        "remaining_estimate_minutes" => issue.remaining_estimate_minutes.map(f64::from),
        "time_spent_minutes" => Some(f64::from(issue.time_spent_minutes)),
        other => {
            let map = issue.custom_fields.as_object()?;
            let val = map.get(other).or_else(|| {
                other
                    .strip_prefix("cf[")
                    .and_then(|s| s.strip_suffix(']'))
                    .and_then(|id| map.get(&format!("cf_{id}")))
            })?;
            json_to_formula_value(val).as_f64()
        }
    }
}

async fn evaluate_rollup_field(
    issue: &Issue,
    config: &Value,
    done_status_ids: &HashSet<u64>,
) -> laravel::Result<FormulaValue> {
    let relation = config
        .get("relation")
        .and_then(Value::as_str)
        .unwrap_or("children")
        .to_ascii_lowercase();
    let source_field = config
        .get("source_field")
        .and_then(Value::as_str)
        .unwrap_or("story_points");
    let aggregation = config
        .get("aggregation")
        .and_then(Value::as_str)
        .unwrap_or("sum")
        .to_ascii_lowercase();

    let iid = issue.id as i64;
    let org_id = issue.organization_id as i64;
    let related: Vec<Issue> = match relation.as_str() {
        "linked" => {
            db::query!(
                "SELECT i.* FROM issues i
                 WHERE i.organization_id = {org_id}
                   AND i.deleted_at IS NULL
                   AND i.id IN (
                       SELECT CASE WHEN il.source_issue_id = {iid} THEN il.target_issue_id ELSE il.source_issue_id END
                       FROM issue_links il
                       WHERE il.source_issue_id = {iid} OR il.target_issue_id = {iid}
                   )"
            )
            .select_as::<Issue>()
            .await?
        }
        "epic_children" => {
            db::query!(
                "SELECT * FROM issues
                 WHERE organization_id = {org_id}
                   AND deleted_at IS NULL
                   AND (epic_id = {iid} OR parent_id = {iid})"
            )
            .select_as::<Issue>()
            .await?
        }
        _ => {
            db::query!(
                "SELECT * FROM issues
                 WHERE organization_id = {org_id}
                   AND deleted_at IS NULL
                   AND parent_id = {iid}"
            )
            .select_as::<Issue>()
            .await?
        }
    };

    if related.is_empty() {
        return Ok(match aggregation.as_str() {
            "count" | "percent_done" => FormulaValue::Number(0.0),
            _ => FormulaValue::Null,
        });
    }

    match aggregation.as_str() {
        "count" => Ok(FormulaValue::Number(related.len() as f64)),
        "percent_done" => {
            let done = related
                .iter()
                .filter(|r| done_status_ids.contains(&r.status_id))
                .count();
            let pct = ((done as f64) / (related.len() as f64) * 100.0).round();
            Ok(FormulaValue::Number(pct))
        }
        agg => {
            let nums: Vec<f64> = related
                .iter()
                .filter_map(|r| extract_issue_field_num(r, source_field))
                .collect();
            if nums.is_empty() {
                return Ok(FormulaValue::Null);
            }
            let out = match agg {
                "avg" => nums.iter().sum::<f64>() / (nums.len() as f64),
                "min" => nums.into_iter().reduce(f64::min).unwrap_or(0.0),
                "max" => nums.into_iter().reduce(f64::max).unwrap_or(0.0),
                _ => nums.iter().sum::<f64>(),
            };
            Ok(FormulaValue::Number(out))
        }
    }
}

/// Evaluates and materializes all Formula and Rollup custom fields for a single
/// issue inside the current database connection/transaction.
/// Runs up to 3 passes so chained formulas (Formula B referencing Formula A)
/// converge deterministically while preventing infinite cycles.
pub async fn recalculate_issue_computed_fields(issue: &Issue) -> laravel::Result<Value> {
    let all_fields = CustomField::query()
        .filter(CustomField::organization_id.eq(issue.organization_id))
        .order_by(CustomField::id.asc())
        .get()
        .await?;

    let computed: Vec<&CustomField> = all_fields
        .iter()
        .filter(|cf| cf.is_computed || matches!(cf.field_type, CustomFieldType::Formula | CustomFieldType::Rollup))
        .collect();

    if computed.is_empty() {
        return Ok(issue.custom_fields.clone());
    }

    let (statuses, priorities) = tokio::try_join!(
        Status::query()
            .filter(Status::organization_id.eq(issue.organization_id))
            .get(),
        Priority::query()
            .filter(Priority::organization_id.eq(issue.organization_id))
            .get(),
    )?;

    let status_name = statuses
        .iter()
        .find(|s| s.id == issue.status_id)
        .map(|s| s.name.as_str());
    let done_status_ids: HashSet<u64> = statuses
        .iter()
        .filter(|s| s.category == StatusCategory::Done)
        .map(|s| s.id)
        .collect();
    let priority_name = priorities
        .iter()
        .find(|p| p.id == issue.priority_id)
        .map(|p| p.name.as_str());

    let mut working_map = issue.custom_fields.as_object().cloned().unwrap_or_default();
    let mut updates: HashMap<u64, NormalizedCustomValue> = HashMap::new();

    for _pass in 0..3 {
        let mut changed = false;
        for cf in &computed {
            let val = match cf.field_type {
                CustomFieldType::Rollup => evaluate_rollup_field(issue, &cf.formula_config, &done_status_ids).await?,
                _ => {
                    let expr = cf
                        .formula_config
                        .get("expression")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if expr.trim().is_empty() {
                        FormulaValue::Null
                    } else {
                        let vars = build_issue_vars(issue, status_name, priority_name, &all_fields, &working_map);
                        evaluate_formula(expr, &vars).unwrap_or(FormulaValue::Null)
                    }
                }
            };
            let norm = val.to_normalized();
            let cf_key = format!("cf_{}", cf.id);
            let next_v = if norm.is_empty() {
                None
            } else {
                Some(norm.value_json.clone())
            };
            if working_map.get(&cf_key).cloned() != next_v {
                changed = true;
                match next_v {
                    Some(v) => {
                        working_map.insert(cf_key, v);
                    }
                    None => {
                        working_map.remove(&cf_key);
                    }
                }
            }
            updates.insert(cf.id, norm);
        }
        if !changed {
            break;
        }
    }

    if updates.is_empty() {
        return Ok(issue.custom_fields.clone());
    }

    CustomFieldService::sync_values_in_tx(issue.id, &issue.custom_fields, &updates).await
}

/// Recalculates all computed Formula & Rollup fields across every active issue
/// in a project.
pub async fn recalculate_project_computed_fields(organization_id: u64, project_id: u64) -> laravel::Result<usize> {
    let issues = Issue::query()
        .filter(
            Issue::organization_id.eq(organization_id) & Issue::project_id.eq(project_id) & Issue::deleted_at.is_null(),
        )
        .get()
        .await?;

    let mut count = 0_usize;
    for issue in &issues {
        recalculate_issue_computed_fields(issue).await?;
        count += 1;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_arithmetic_conditionals_and_dates() {
        let mut vars = HashMap::new();
        vars.insert("story_points".into(), FormulaValue::Number(5.0));
        vars.insert("time_spent_minutes".into(), FormulaValue::Number(180.0));
        vars.insert("start_date".into(), FormulaValue::Date("2026-05-04".parse().unwrap()));
        vars.insert("due_date".into(), FormulaValue::Date("2026-05-08".parse().unwrap()));
        vars.insert("priority".into(), FormulaValue::Text("High".into()));

        assert_eq!(
            evaluate_formula("story_points * 2 + ROUND(time_spent_minutes / 60, 1)", &vars).unwrap(),
            FormulaValue::Number(13.0)
        );
        assert_eq!(
            evaluate_formula(r#"SWITCH(priority, "High", 100, "Low", 10, 50)"#, &vars).unwrap(),
            FormulaValue::Number(100.0)
        );
        assert_eq!(
            evaluate_formula("WORKDAYS(start_date, due_date)", &vars).unwrap(),
            FormulaValue::Number(5.0)
        );
        assert_eq!(
            evaluate_formula("DATE_ADD(start_date, 3)", &vars).unwrap(),
            FormulaValue::Date("2026-05-07".parse().unwrap())
        );
    }
}
