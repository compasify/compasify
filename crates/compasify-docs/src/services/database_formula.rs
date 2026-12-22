//! Values a docs database works out from other cells: formulas and rollups.

use serde_json::{Value, json};

pub const MAX_EXPRESSION_CHARS: usize = 500;
pub const AGGREGATES: &[&str] = &["count", "sum", "avg", "min", "max", "list"];

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64),
    Text(String),
    Column(String),
    Name(String),
    Symbol(&'static str),
}

const SYMBOLS: &[&str] = &["<=", ">=", "!=", "+", "-", "*", "/", "(", ")", ",", "=", "<", ">"];

fn tokenize(source: &str) -> Result<Vec<Token>, String> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let until = |end: char| -> Result<(String, usize), String> {
            let close = chars[i + 1..]
                .iter()
                .position(|&x| x == end)
                .ok_or_else(|| format!("Missing closing {end}."))?;
            Ok((chars[i + 1..i + 1 + close].iter().collect(), i + close + 2))
        };
        if c.is_whitespace() {
            i += 1;
        } else if c == '"' {
            let (text, next) = until('"')?;
            tokens.push(Token::Text(text));
            i = next;
        } else if c == '{' {
            let (name, next) = until('}')?;
            tokens.push(Token::Column(name.trim().to_owned()));
            i = next;
        } else if c.is_ascii_digit() || c == '.' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let raw: String = chars[start..i].iter().collect();
            tokens.push(Token::Number(raw.parse().map_err(|_| format!("Bad number {raw}."))?));
        } else if c.is_ascii_alphabetic() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                i += 1;
            }
            tokens.push(Token::Name(
                chars[start..i].iter().collect::<String>().to_ascii_lowercase(),
            ));
        } else {
            let rest: String = chars[i..chars.len().min(i + 2)].iter().collect();
            let symbol = SYMBOLS
                .iter()
                .find(|s| rest.starts_with(**s))
                .ok_or_else(|| format!("Unexpected character {c}."))?;
            tokens.push(Token::Symbol(symbol));
            i += symbol.len();
        }
    }
    Ok(tokens)
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        _ => None,
    }
}

fn text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{f:.0}"),
            _ => n.to_string(),
        },
        other => other.to_string(),
    }
}

fn finite(value: f64) -> Value {
    if value.is_finite() { json!(value) } else { Value::Null }
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

struct Parser<'a> {
    tokens: Vec<Token>,
    at: usize,
    column: &'a dyn Fn(&str) -> Value,
}

impl Parser<'_> {
    fn take(&mut self, symbols: &[&str]) -> Option<&'static str> {
        let Some(Token::Symbol(found)) = self.tokens.get(self.at) else {
            return None;
        };
        let found = *found;
        symbols.contains(&found).then(|| {
            self.at += 1;
            found
        })
    }

    fn comparison(&mut self) -> Result<Value, String> {
        let left = self.sum()?;
        let Some(op) = self.take(&["=", "!=", "<", "<=", ">", ">="]) else {
            return Ok(left);
        };
        let right = self.sum()?;
        let order = match (number(&left), number(&right)) {
            (Some(a), Some(b)) => a.partial_cmp(&b),
            _ => Some(text(&left).cmp(&text(&right))),
        };
        Ok(Value::Bool(order.is_some_and(|order| match op {
            "=" => order.is_eq(),
            "!=" => order.is_ne(),
            "<" => order.is_lt(),
            "<=" => order.is_le(),
            ">" => order.is_gt(),
            _ => order.is_ge(),
        })))
    }

    fn sum(&mut self) -> Result<Value, String> {
        let mut left = self.product()?;
        while let Some(op) = self.take(&["+", "-"]) {
            let right = self.product()?;
            left = match (number(&left), number(&right)) {
                (Some(a), Some(b)) => finite(if op == "+" { a + b } else { a - b }),
                _ if left.is_null() || right.is_null() => Value::Null,
                _ if op == "+" => Value::String(text(&left) + &text(&right)),
                _ => Value::Null,
            };
        }
        Ok(left)
    }

    fn product(&mut self) -> Result<Value, String> {
        let mut left = self.value()?;
        while let Some(op) = self.take(&["*", "/"]) {
            let right = self.value()?;
            left = match (number(&left), number(&right)) {
                (Some(a), Some(b)) => finite(if op == "*" { a * b } else { a / b }),
                _ => Value::Null,
            };
        }
        Ok(left)
    }

    fn value(&mut self) -> Result<Value, String> {
        if self.take(&["-"]).is_some() {
            return Ok(number(&self.value()?).map_or(Value::Null, |n| finite(-n)));
        }
        if self.take(&["("]).is_some() {
            let inner = self.comparison()?;
            self.take(&[")"]).ok_or("Missing ).")?;
            return Ok(inner);
        }
        let token = self.tokens.get(self.at).cloned().ok_or("The formula ends too early.")?;
        self.at += 1;
        match token {
            Token::Number(n) => Ok(finite(n)),
            Token::Text(s) => Ok(Value::String(s)),
            Token::Column(name) => Ok((self.column)(&name)),
            Token::Name(name) => self.call(&name),
            Token::Symbol(s) => Err(format!("Unexpected {s}.")),
        }
    }

    fn call(&mut self, name: &str) -> Result<Value, String> {
        self.take(&["("]).ok_or_else(|| format!("Write {name}(…)."))?;
        let mut args = vec![self.comparison()?];
        while self.take(&[","]).is_some() {
            args.push(self.comparison()?);
        }
        self.take(&[")"]).ok_or("Missing ).")?;
        let numbers = || args.iter().filter_map(number);
        match (name, args.len()) {
            ("if", 3) => Ok(args.swap_remove(if truthy(&args[0]) { 1 } else { 2 })),
            ("round", 1) => Ok(number(&args[0]).map_or(Value::Null, |n| finite(n.round()))),
            ("abs", 1) => Ok(number(&args[0]).map_or(Value::Null, |n| finite(n.abs()))),
            ("min", _) => Ok(numbers().reduce(f64::min).map_or(Value::Null, finite)),
            ("max", _) => Ok(numbers().reduce(f64::max).map_or(Value::Null, finite)),
            ("concat", _) => Ok(Value::String(args.iter().map(text).collect())),
            _ => Err(format!("Unknown function {name} or wrong number of values.")),
        }
    }
}

/// Evaluates a formula; `column` gives the value of `{Column name}` in the current row.
pub fn evaluate(expression: &str, column: &dyn Fn(&str) -> Value) -> Result<Value, String> {
    if expression.chars().count() > MAX_EXPRESSION_CHARS {
        return Err("The formula is too long.".to_owned());
    }
    let mut parser = Parser {
        tokens: tokenize(expression)?,
        at: 0,
        column,
    };
    let value = parser.comparison()?;
    if parser.at < parser.tokens.len() {
        return Err("Unexpected text after the formula.".to_owned());
    }
    Ok(value)
}

/// Combines the values a rollup collected from related rows.
pub fn aggregate(kind: &str, values: &[Value]) -> Value {
    let present = || values.iter().filter(|v| !v.is_null());
    let numbers: Vec<f64> = present().filter_map(number).collect();
    match kind {
        "count" => json!(values.len()),
        "sum" => finite(numbers.iter().sum()),
        "avg" if !numbers.is_empty() => finite(numbers.iter().sum::<f64>() / numbers.len() as f64),
        "min" => numbers.into_iter().reduce(f64::min).map_or(Value::Null, finite),
        "max" => numbers.into_iter().reduce(f64::max).map_or(Value::Null, finite),
        "list" => Value::String(present().map(text).collect::<Vec<_>>().join(", ")),
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(expression: &str) -> Result<Value, String> {
        evaluate(expression, &|name| match name {
            "Price" => json!(4),
            "Qty" => json!("3"),
            "Name" => json!("Tea"),
            _ => Value::Null,
        })
    }

    #[test]
    fn formulas_follow_precedence_and_read_cells() {
        assert_eq!(run("{Price} * {Qty} + 1").unwrap(), json!(13.0));
        assert_eq!(run("-(2 + 3) * 2").unwrap(), json!(-10.0));
        assert_eq!(
            run("if({Qty} > 2, concat({Name}, \" x\", {Qty}), \"-\")").unwrap(),
            json!("Tea x3")
        );
        assert_eq!(run("{Missing} + 1").unwrap(), Value::Null);
        assert_eq!(run("1 / 0").unwrap(), Value::Null);
        assert_eq!(run("max({Price}, 9, {Missing})").unwrap(), json!(9.0));
    }

    #[test]
    fn broken_formulas_are_refused() {
        for bad in ["", "1 +", "{Price", "(1", "1 2", "drop(1)", "1; 2"] {
            assert!(run(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rollups_ignore_empty_values() {
        let values = [json!(2), Value::Null, json!("4")];
        assert_eq!(aggregate("count", &values), json!(3));
        assert_eq!(aggregate("sum", &values), json!(6.0));
        assert_eq!(aggregate("avg", &values), json!(3.0));
        assert_eq!(aggregate("list", &values), json!("2, 4"));
        assert_eq!(aggregate("max", &[]), Value::Null);
    }
}
