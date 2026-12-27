use std::collections::HashSet;
use std::fmt;

use laravel::auth::Access;
use laravel::db::{self, AssertSqlSafe, Value as DbValue};
use laravel::time::Timestamp;
use serde::Serialize;

use crate::models::{OrganizationMember, Page, PagePolicy, PageSpace, User};
use crate::services::page_search::{
    DocsVisibility, PageSearchHit, SearchCandidate, escape_like, fold_vietnamese_ascii, hydrate_search_hits,
    join_i64_csv, log_zero_result_query,
};

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct CqlError {
    pub message: String,
    pub position: usize,
}

impl fmt::Display for CqlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (at position {})", self.message, self.position)
    }
}

impl std::error::Error for CqlError {}

#[derive(Debug)]
pub enum CqlExecError {
    Cql(CqlError),
    Framework(laravel::Error),
}

impl From<CqlError> for CqlExecError {
    fn from(value: CqlError) -> Self {
        Self::Cql(value)
    }
}

impl From<laravel::Error> for CqlExecError {
    fn from(value: laravel::Error) -> Self {
        Self::Framework(value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CqlField {
    Space,
    Label,
    Creator,
    Author,
    Owner,
    Created,
    Updated,
    Ancestor,
    Parent,
    Type,
    Status,
    Verified,
    Access,
    Title,
    Text,
}

impl CqlField {
    fn parse(raw: &str, pos: usize) -> Result<Self, CqlError> {
        match raw.to_ascii_lowercase().as_str() {
            "project" | "space" => Ok(Self::Space),
            "label" => Ok(Self::Label),
            "creator" => Ok(Self::Creator),
            "author" => Ok(Self::Author),
            "owner" => Ok(Self::Owner),
            "created" => Ok(Self::Created),
            "updated" => Ok(Self::Updated),
            "ancestor" => Ok(Self::Ancestor),
            "parent" => Ok(Self::Parent),
            "type" => Ok(Self::Type),
            "status" | "approval" => Ok(Self::Status),
            "verified" => Ok(Self::Verified),
            "access" => Ok(Self::Access),
            "title" => Ok(Self::Title),
            "text" => Ok(Self::Text),
            _ => Err(CqlError {
                message: format!("Unknown CQL field '{raw}'."),
                position: pos,
            }),
        }
    }

    fn as_str(&self) -> &'static str {
        match self {
            Self::Space => "project",
            Self::Label => "label",
            Self::Creator => "creator",
            Self::Author => "author",
            Self::Owner => "owner",
            Self::Created => "created",
            Self::Updated => "updated",
            Self::Ancestor => "ancestor",
            Self::Parent => "parent",
            Self::Type => "type",
            Self::Status => "status",
            Self::Verified => "verified",
            Self::Access => "access",
            Self::Title => "title",
            Self::Text => "text",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CqlOp {
    Eq,
    Neq,
    Contains,
    NotContains,
    Gt,
    Ge,
    Lt,
    Le,
    In,
    NotIn,
}

impl CqlOp {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Eq => "=",
            Self::Neq => "!=",
            Self::Contains => "~",
            Self::NotContains => "!~",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::In => "IN",
            Self::NotIn => "NOT IN",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CqlValue {
    Single(String),
    List(Vec<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CqlExpr {
    And(Box<CqlExpr>, Box<CqlExpr>),
    Or(Box<CqlExpr>, Box<CqlExpr>),
    Not(Box<CqlExpr>),
    Predicate {
        field: CqlField,
        op: CqlOp,
        value: CqlValue,
        position: usize,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CqlOrderField {
    Updated,
    Created,
    Title,
    Relevance,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CqlOrderItem {
    pub field: CqlOrderField,
    pub desc: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CqlQuery {
    pub expr: Option<CqlExpr>,
    pub order_by: Vec<CqlOrderItem>,
}

#[derive(Clone, Debug, Default)]
pub struct StructuredSearchFilter {
    pub q: Option<String>,
    pub space: Option<String>,
    pub label: Option<String>,
    pub author: Option<String>,
    pub updated_after: Option<String>,
    pub status: Option<String>,
    pub verified: Option<String>,
    pub access: Option<String>,
    pub content_type: Option<String>,
}

impl StructuredSearchFilter {
    pub fn has_filters(&self) -> bool {
        [
            self.space.as_deref(),
            self.label.as_deref(),
            self.author.as_deref(),
            self.updated_after.as_deref(),
            self.status.as_deref(),
            self.verified.as_deref(),
            self.access.as_deref(),
            self.content_type.as_deref(),
        ]
        .into_iter()
        .any(|opt| opt.is_some_and(|s| !s.trim().is_empty()))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum TokenKind {
    Ident(String),
    String(String),
    LParen,
    RParen,
    Comma,
    Eq,
    Neq,
    Tilde,
    NotTilde,
    Gt,
    Ge,
    Lt,
    Le,
}

#[derive(Clone, Debug)]
struct Token {
    kind: TokenKind,
    pos: usize,
}

fn tokenize(input: &str) -> Result<Vec<Token>, CqlError> {
    let mut tokens = Vec::new();
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len {
        let ch = input[i..].chars().next().unwrap();
        if ch.is_whitespace() {
            i += ch.len_utf8();
            continue;
        }

        let start = i;
        match ch {
            '(' => {
                tokens.push(Token {
                    kind: TokenKind::LParen,
                    pos: start,
                });
                i += 1;
            }
            ')' => {
                tokens.push(Token {
                    kind: TokenKind::RParen,
                    pos: start,
                });
                i += 1;
            }
            ',' => {
                tokens.push(Token {
                    kind: TokenKind::Comma,
                    pos: start,
                });
                i += 1;
            }
            '=' => {
                tokens.push(Token {
                    kind: TokenKind::Eq,
                    pos: start,
                });
                i += 1;
            }
            '~' => {
                tokens.push(Token {
                    kind: TokenKind::Tilde,
                    pos: start,
                });
                i += 1;
            }
            '!' => {
                if i + 1 < len && bytes[i + 1] == b'=' {
                    tokens.push(Token {
                        kind: TokenKind::Neq,
                        pos: start,
                    });
                    i += 2;
                } else if i + 1 < len && bytes[i + 1] == b'~' {
                    tokens.push(Token {
                        kind: TokenKind::NotTilde,
                        pos: start,
                    });
                    i += 2;
                } else {
                    return Err(CqlError {
                        message: "Unexpected '!' (use '!=' or '!~' or 'NOT').".to_owned(),
                        position: start,
                    });
                }
            }
            '>' => {
                if i + 1 < len && bytes[i + 1] == b'=' {
                    tokens.push(Token {
                        kind: TokenKind::Ge,
                        pos: start,
                    });
                    i += 2;
                } else {
                    tokens.push(Token {
                        kind: TokenKind::Gt,
                        pos: start,
                    });
                    i += 1;
                }
            }
            '<' => {
                if i + 1 < len && bytes[i + 1] == b'=' {
                    tokens.push(Token {
                        kind: TokenKind::Le,
                        pos: start,
                    });
                    i += 2;
                } else {
                    tokens.push(Token {
                        kind: TokenKind::Lt,
                        pos: start,
                    });
                    i += 1;
                }
            }
            '"' | '\'' => {
                let quote = ch;
                i += 1;
                let mut val = String::new();
                let mut closed = false;
                while i < len {
                    let c = input[i..].chars().next().unwrap();
                    if c == '\\' {
                        i += 1;
                        if i >= len {
                            break;
                        }
                        let escaped = input[i..].chars().next().unwrap();
                        match escaped {
                            'n' => val.push('\n'),
                            't' => val.push('\t'),
                            'r' => val.push('\r'),
                            other => val.push(other),
                        }
                        i += escaped.len_utf8();
                    } else if c == quote {
                        i += 1;
                        closed = true;
                        break;
                    } else {
                        val.push(c);
                        i += c.len_utf8();
                    }
                }
                if !closed {
                    return Err(CqlError {
                        message: "Unterminated quoted string.".to_owned(),
                        position: start,
                    });
                }
                tokens.push(Token {
                    kind: TokenKind::String(val),
                    pos: start,
                });
            }
            _ => {
                let mut word = String::new();
                while i < len {
                    let c = input[i..].chars().next().unwrap();
                    if c.is_whitespace() || matches!(c, '(' | ')' | ',' | '=' | '~' | '!' | '>' | '<' | '"' | '\'') {
                        break;
                    }
                    word.push(c);
                    i += c.len_utf8();
                }
                if word.is_empty() {
                    return Err(CqlError {
                        message: format!("Unexpected character '{ch}'."),
                        position: start,
                    });
                }
                // Support `currentUser()` as a single value token when followed immediately by `()`
                if word.eq_ignore_ascii_case("currentUser") && input[i..].starts_with("()") {
                    word.push_str("()");
                    i += 2;
                }
                tokens.push(Token {
                    kind: TokenKind::Ident(word),
                    pos: start,
                });
            }
        }
    }

    Ok(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    cursor: usize,
    input_len: usize,
}

impl Parser {
    fn new(tokens: Vec<Token>, input_len: usize) -> Self {
        Self {
            tokens,
            cursor: 0,
            input_len,
        }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.cursor)
    }

    fn peek_ident_eq(&self, kw: &str) -> bool {
        matches!(self.peek(), Some(Token { kind: TokenKind::Ident(s), .. }) if s.eq_ignore_ascii_case(kw))
    }

    fn peek_nth_ident_eq(&self, offset: usize, kw: &str) -> bool {
        matches!(self.tokens.get(self.cursor + offset), Some(Token { kind: TokenKind::Ident(s), .. }) if s.eq_ignore_ascii_case(kw))
    }

    fn current_pos(&self) -> usize {
        self.peek().map_or(self.input_len, |t| t.pos)
    }

    fn next(&mut self) -> Option<Token> {
        let tok = self.tokens.get(self.cursor).cloned();
        if tok.is_some() {
            self.cursor += 1;
        }
        tok
    }

    fn parse_query(&mut self) -> Result<CqlQuery, CqlError> {
        if self.tokens.is_empty() {
            return Err(CqlError {
                message: "CQL query cannot be empty.".to_owned(),
                position: 0,
            });
        }

        let expr = if self.peek_ident_eq("ORDER") {
            None
        } else {
            Some(self.parse_or()?)
        };

        let mut order_by = Vec::new();
        if self.peek_ident_eq("ORDER") {
            let order_pos = self.current_pos();
            self.next();
            if !self.peek_ident_eq("BY") {
                return Err(CqlError {
                    message: "Expected 'BY' after 'ORDER'.".to_owned(),
                    position: self.current_pos().max(order_pos),
                });
            }
            self.next();
            order_by = self.parse_order_by()?;
        }

        if let Some(extra) = self.peek() {
            return Err(CqlError {
                message: format!("Unexpected token '{}'.", token_label(&extra.kind)),
                position: extra.pos,
            });
        }

        Ok(CqlQuery { expr, order_by })
    }

    fn parse_or(&mut self) -> Result<CqlExpr, CqlError> {
        let mut left = self.parse_and()?;
        while self.peek_ident_eq("OR") {
            self.next();
            let right = self.parse_and()?;
            left = CqlExpr::Or(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<CqlExpr, CqlError> {
        let mut left = self.parse_not()?;
        while self.peek_ident_eq("AND") {
            self.next();
            let right = self.parse_not()?;
            left = CqlExpr::And(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_not(&mut self) -> Result<CqlExpr, CqlError> {
        if self.peek_ident_eq("NOT") {
            self.next();
            let inner = self.parse_not()?;
            return Ok(CqlExpr::Not(Box::new(inner)));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<CqlExpr, CqlError> {
        let Some(tok) = self.peek().cloned() else {
            return Err(CqlError {
                message: "Unexpected end of CQL expression.".to_owned(),
                position: self.input_len,
            });
        };

        if tok.kind == TokenKind::LParen {
            self.next();
            let inner = self.parse_or()?;
            match self.next() {
                Some(Token {
                    kind: TokenKind::RParen,
                    ..
                }) => return Ok(inner),
                Some(other) => {
                    return Err(CqlError {
                        message: format!("Expected ')' but found '{}'.", token_label(&other.kind)),
                        position: other.pos,
                    });
                }
                None => {
                    return Err(CqlError {
                        message: "Expected closing ')'.".to_owned(),
                        position: tok.pos,
                    });
                }
            }
        }

        self.parse_predicate()
    }

    fn parse_predicate(&mut self) -> Result<CqlExpr, CqlError> {
        let Some(field_tok) = self.next() else {
            return Err(CqlError {
                message: "Expected field name.".to_owned(),
                position: self.input_len,
            });
        };
        let field_name = match &field_tok.kind {
            TokenKind::Ident(s) => s.clone(),
            other => {
                return Err(CqlError {
                    message: format!("Expected field name, found '{}'.", token_label(other)),
                    position: field_tok.pos,
                });
            }
        };
        if matches!(
            field_name.to_ascii_uppercase().as_str(),
            "AND" | "OR" | "NOT" | "ORDER" | "BY" | "IN"
        ) {
            return Err(CqlError {
                message: format!("Unexpected keyword '{field_name}' where a field name was expected."),
                position: field_tok.pos,
            });
        }
        let field = CqlField::parse(&field_name, field_tok.pos)?;

        let op_pos = self.current_pos();
        let op = if self.peek_ident_eq("IN") {
            self.next();
            CqlOp::In
        } else if self.peek_ident_eq("NOT") && self.peek_nth_ident_eq(1, "IN") {
            self.next();
            self.next();
            CqlOp::NotIn
        } else {
            let Some(op_tok) = self.next() else {
                return Err(CqlError {
                    message: format!("Expected operator after field '{}'.", field.as_str()),
                    position: self.input_len,
                });
            };
            match op_tok.kind {
                TokenKind::Eq => CqlOp::Eq,
                TokenKind::Neq => CqlOp::Neq,
                TokenKind::Tilde => CqlOp::Contains,
                TokenKind::NotTilde => CqlOp::NotContains,
                TokenKind::Gt => CqlOp::Gt,
                TokenKind::Ge => CqlOp::Ge,
                TokenKind::Lt => CqlOp::Lt,
                TokenKind::Le => CqlOp::Le,
                other => {
                    return Err(CqlError {
                        message: format!(
                            "Expected operator after '{}', found '{}'.",
                            field.as_str(),
                            token_label(&other)
                        ),
                        position: op_tok.pos,
                    });
                }
            }
        };

        validate_field_op(field, op, op_pos)?;

        let val_pos = self.current_pos();
        let value = match op {
            CqlOp::In | CqlOp::NotIn => CqlValue::List(self.parse_value_list()?),
            _ => CqlValue::Single(self.parse_single_value()?),
        };

        Ok(CqlExpr::Predicate {
            field,
            op,
            value,
            position: val_pos,
        })
    }

    fn parse_single_value(&mut self) -> Result<String, CqlError> {
        let Some(tok) = self.next() else {
            return Err(CqlError {
                message: "Expected value after operator.".to_owned(),
                position: self.input_len,
            });
        };
        match tok.kind {
            TokenKind::String(s) => Ok(s),
            TokenKind::Ident(s) => {
                if matches!(s.to_ascii_uppercase().as_str(), "AND" | "OR" | "ORDER") {
                    return Err(CqlError {
                        message: format!("Expected value, found keyword '{s}'."),
                        position: tok.pos,
                    });
                }
                Ok(s)
            }
            other => Err(CqlError {
                message: format!("Expected value, found '{}'.", token_label(&other)),
                position: tok.pos,
            }),
        }
    }

    fn parse_value_list(&mut self) -> Result<Vec<String>, CqlError> {
        let Some(lparen) = self.next() else {
            return Err(CqlError {
                message: "Expected '(' after IN operator.".to_owned(),
                position: self.input_len,
            });
        };
        if lparen.kind != TokenKind::LParen {
            return Err(CqlError {
                message: format!("Expected '(' after IN, found '{}'.", token_label(&lparen.kind)),
                position: lparen.pos,
            });
        }

        if matches!(
            self.peek(),
            Some(Token {
                kind: TokenKind::RParen,
                ..
            })
        ) {
            return Err(CqlError {
                message: "IN list cannot be empty.".to_owned(),
                position: self.current_pos(),
            });
        }

        let mut values = Vec::new();
        loop {
            values.push(self.parse_single_value()?);
            match self.peek().cloned() {
                Some(Token {
                    kind: TokenKind::Comma, ..
                }) => {
                    self.next();
                }
                Some(Token {
                    kind: TokenKind::RParen,
                    ..
                }) => {
                    self.next();
                    break;
                }
                Some(other) => {
                    return Err(CqlError {
                        message: format!("Expected ',' or ')' in list, found '{}'.", token_label(&other.kind)),
                        position: other.pos,
                    });
                }
                None => {
                    return Err(CqlError {
                        message: "Expected closing ')' in IN list.".to_owned(),
                        position: lparen.pos,
                    });
                }
            }
        }
        Ok(values)
    }

    fn parse_order_by(&mut self) -> Result<Vec<CqlOrderItem>, CqlError> {
        let mut items = Vec::new();
        loop {
            let Some(tok) = self.next() else {
                return Err(CqlError {
                    message: "Expected field name in ORDER BY clause.".to_owned(),
                    position: self.input_len,
                });
            };
            let raw_field = match tok.kind {
                TokenKind::Ident(s) => s,
                other => {
                    return Err(CqlError {
                        message: format!("Expected ORDER BY field name, found '{}'.", token_label(&other)),
                        position: tok.pos,
                    });
                }
            };
            let field = match raw_field.to_ascii_lowercase().as_str() {
                "updated" | "updated_at" => CqlOrderField::Updated,
                "created" | "created_at" => CqlOrderField::Created,
                "title" => CqlOrderField::Title,
                "relevance" => CqlOrderField::Relevance,
                _ => {
                    return Err(CqlError {
                        message: format!(
                            "Unsupported ORDER BY field '{raw_field}'. Allowed fields: updated, created, title, relevance."
                        ),
                        position: tok.pos,
                    });
                }
            };
            let default_desc = !matches!(field, CqlOrderField::Title);
            let desc = if self.peek_ident_eq("ASC") {
                self.next();
                false
            } else if self.peek_ident_eq("DESC") {
                self.next();
                true
            } else {
                default_desc
            };
            items.push(CqlOrderItem { field, desc });

            if matches!(
                self.peek(),
                Some(Token {
                    kind: TokenKind::Comma,
                    ..
                })
            ) {
                self.next();
            } else {
                break;
            }
        }
        Ok(items)
    }
}

fn token_label(kind: &TokenKind) -> &str {
    match kind {
        TokenKind::Ident(s) | TokenKind::String(s) => s.as_str(),
        TokenKind::LParen => "(",
        TokenKind::RParen => ")",
        TokenKind::Comma => ",",
        TokenKind::Eq => "=",
        TokenKind::Neq => "!=",
        TokenKind::Tilde => "~",
        TokenKind::NotTilde => "!~",
        TokenKind::Gt => ">",
        TokenKind::Ge => ">=",
        TokenKind::Lt => "<",
        TokenKind::Le => "<=",
    }
}

fn validate_field_op(field: CqlField, op: CqlOp, pos: usize) -> Result<(), CqlError> {
    let ok = match field {
        CqlField::Space | CqlField::Label | CqlField::Creator | CqlField::Author | CqlField::Owner => {
            matches!(op, CqlOp::Eq | CqlOp::Neq | CqlOp::In | CqlOp::NotIn)
        }
        CqlField::Parent | CqlField::Type | CqlField::Status => {
            matches!(op, CqlOp::Eq | CqlOp::Neq | CqlOp::In | CqlOp::NotIn)
        }
        CqlField::Ancestor => matches!(op, CqlOp::Eq | CqlOp::In),
        CqlField::Created | CqlField::Updated => {
            matches!(
                op,
                CqlOp::Eq | CqlOp::Neq | CqlOp::Gt | CqlOp::Ge | CqlOp::Lt | CqlOp::Le
            )
        }
        CqlField::Verified | CqlField::Access => matches!(op, CqlOp::Eq | CqlOp::Neq),
        CqlField::Title | CqlField::Text => {
            matches!(op, CqlOp::Eq | CqlOp::Neq | CqlOp::Contains | CqlOp::NotContains)
        }
    };
    if !ok {
        return Err(CqlError {
            message: format!(
                "Operator '{}' is not supported for field '{}'.",
                op.as_str(),
                field.as_str()
            ),
            position: pos,
        });
    }
    Ok(())
}

pub fn parse_cql(input: &str) -> Result<CqlQuery, CqlError> {
    let tokens = tokenize(input)?;
    let mut parser = Parser::new(tokens, input.len());
    parser.parse_query()
}

pub async fn validate_cql(user: &User, organization_id: u64, cql: &str) -> Result<(), CqlExecError> {
    let parsed = parse_cql(cql)?;
    let visibility = DocsVisibility::for_user(user, organization_id).await?;
    let mut compiler = CqlCompiler::new(user, &visibility);
    if let Some(ref expr) = parsed.expr {
        compiler.compile_expr(expr).await?;
    }
    Ok(())
}

pub async fn search(
    user: &User,
    organization_id: u64,
    cql: &str,
    limit: usize,
    include_archived: bool,
) -> Result<Vec<PageSearchHit>, CqlExecError> {
    search_in_scope(user, organization_id, None, cql, limit, include_archived).await
}

pub async fn search_in_scope(
    user: &User,
    organization_id: u64,
    space: Option<&PageSpace>,
    cql: &str,
    limit: usize,
    include_archived: bool,
) -> Result<Vec<PageSearchHit>, CqlExecError> {
    let parsed = parse_cql(cql)?;
    let visibility = DocsVisibility::for_user_org_or_space(user, organization_id, space).await?;
    execute_parsed(
        user,
        &visibility,
        &parsed,
        space.map(|s| s.id),
        cql,
        limit,
        include_archived,
    )
    .await
}

pub async fn search_matching_page_ids(
    user: &User,
    visibility: &DocsVisibility,
    cql: &str,
    limit: usize,
    include_archived: bool,
) -> Result<Vec<u64>, CqlExecError> {
    let parsed = parse_cql(cql)?;
    let hits = execute_parsed(user, visibility, &parsed, None, cql, limit, include_archived).await?;
    Ok(hits.into_iter().map(|h| h.id).collect())
}

pub async fn search_structured(
    user: &User,
    organization_id: u64,
    filter: &StructuredSearchFilter,
    limit: usize,
    include_archived: bool,
) -> Result<Vec<PageSearchHit>, CqlExecError> {
    let mut clauses: Vec<CqlExpr> = Vec::new();
    let mut raw_parts: Vec<String> = Vec::new();

    if let Some(q) = filter.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        clauses.push(CqlExpr::Predicate {
            field: CqlField::Text,
            op: CqlOp::Contains,
            value: CqlValue::Single(q.to_owned()),
            position: 0,
        });
        raw_parts.push(q.to_owned());
    }
    if let Some(space) = filter.space.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        clauses.push(CqlExpr::Predicate {
            field: CqlField::Space,
            op: CqlOp::Eq,
            value: CqlValue::Single(space.to_owned()),
            position: 0,
        });
    }
    if let Some(label) = filter.label.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        clauses.push(CqlExpr::Predicate {
            field: CqlField::Label,
            op: CqlOp::Eq,
            value: CqlValue::Single(label.to_owned()),
            position: 0,
        });
    }
    if let Some(author) = filter.author.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        clauses.push(CqlExpr::Predicate {
            field: CqlField::Author,
            op: CqlOp::Eq,
            value: CqlValue::Single(author.to_owned()),
            position: 0,
        });
    }
    if let Some(updated_after) = filter.updated_after.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        clauses.push(CqlExpr::Predicate {
            field: CqlField::Updated,
            op: CqlOp::Ge,
            value: CqlValue::Single(updated_after.to_owned()),
            position: 0,
        });
    }
    if let Some(status) = filter.status.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        clauses.push(CqlExpr::Predicate {
            field: CqlField::Status,
            op: CqlOp::Eq,
            value: CqlValue::Single(status.to_owned()),
            position: 0,
        });
    }
    if let Some(verified) = filter.verified.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        clauses.push(CqlExpr::Predicate {
            field: CqlField::Verified,
            op: CqlOp::Eq,
            value: CqlValue::Single(verified.to_owned()),
            position: 0,
        });
    }
    if let Some(access) = filter.access.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        clauses.push(CqlExpr::Predicate {
            field: CqlField::Access,
            op: CqlOp::Eq,
            value: CqlValue::Single(access.to_owned()),
            position: 0,
        });
    }
    if let Some(content_type) = filter.content_type.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        clauses.push(CqlExpr::Predicate {
            field: CqlField::Type,
            op: CqlOp::Eq,
            value: CqlValue::Single(content_type.to_owned()),
            position: 0,
        });
    }

    let expr = clauses
        .into_iter()
        .reduce(|acc, item| CqlExpr::And(Box::new(acc), Box::new(item)));

    let query = CqlQuery {
        expr,
        order_by: Vec::new(),
    };
    let visibility = DocsVisibility::for_user(user, organization_id).await?;
    let zero_log_query = raw_parts.join(" ");
    execute_parsed(
        user,
        &visibility,
        &query,
        None,
        &zero_log_query,
        limit,
        include_archived,
    )
    .await
}

#[derive(db::FromRow)]
struct CqlSearchRow {
    id: i64,
    rank_score: Option<f32>,
    title_hit: Option<bool>,
    body_hit: Option<bool>,
    attachment_hit: Option<bool>,
    comment_hit: Option<bool>,
}

async fn execute_parsed(
    user: &User,
    visibility: &DocsVisibility,
    query: &CqlQuery,
    space_id_for_log: Option<u64>,
    raw_query_for_log: &str,
    limit: usize,
    include_archived: bool,
) -> Result<Vec<PageSearchHit>, CqlExecError> {
    let limit = limit.clamp(1, 100);
    if !visibility.is_member {
        return Ok(Vec::new());
    }

    let mut compiler = CqlCompiler::new(user, visibility);
    let where_expr_sql = match &query.expr {
        Some(expr) => compiler.compile_expr(expr).await?,
        None => "TRUE".to_owned(),
    };

    if visibility.visible_page_ids.is_empty() {
        log_zero_result_query(
            visibility.organization_id,
            space_id_for_log,
            Some(user.id),
            raw_query_for_log,
        )
        .await;
        return Ok(Vec::new());
    }

    let visible_csv = visibility.visible_ids_csv();
    let visible_param = compiler.bind_str(visible_csv);
    let org_param = compiler.bind_i64(visibility.organization_id as i64);
    let archived_param = compiler.bind_bool(include_archived);

    let highlight_term = compiler.primary_text_term.clone();
    let (rank_select, title_hit_select, body_hit_select, attachment_hit_select, comment_hit_select) = if let Some(
        ref term,
    ) =
        highlight_term
    {
        let term_p = compiler.bind_str(term.clone());
        let like_p = compiler.bind_str(escape_like(term));
        let folded_like_p = compiler.bind_str(escape_like(&fold_vietnamese_ascii(term)));
        (
                format!(
                    "(
                        GREATEST(ts_rank(p.search_tsv, websearch_to_tsquery('compasify_search', {term_p}::text)), 0)::real
                        + COALESCE((SELECT MAX(ts_rank(pc.search_tsv, websearch_to_tsquery('compasify_search', {term_p}::text))) * 0.6::real
                                    FROM page_comments pc WHERE pc.page_id = p.id AND pc.organization_id = {org_param}), 0)::real
                        + COALESCE((SELECT MAX(ts_rank(ast.search_tsv, websearch_to_tsquery('compasify_search', {term_p}::text))) * 0.6::real
                                    FROM page_asset_search_texts ast WHERE ast.page_id = p.id AND ast.organization_id = {org_param} AND ast.extraction_status = 'completed'), 0)::real
                        + COALESCE(similarity(p.title, {term_p}::text), 0)::real * 0.5::real
                        + CASE
                            WHEN to_tsvector('compasify_search', coalesce(p.title, '')) @@ websearch_to_tsquery('compasify_search', {term_p}::text)
                              OR p.title ILIKE concat('%', {like_p}::text, '%')
                              OR p.title ILIKE concat('%', {folded_like_p}::text, '%')
                            THEN 1.0::real
                            WHEN to_tsvector('compasify_search', coalesce(p.content_stripped, '')) @@ websearch_to_tsquery('compasify_search', {term_p}::text)
                              OR coalesce(p.content_stripped, '') ILIKE concat('%', {like_p}::text, '%')
                              OR coalesce(p.content_stripped, '') ILIKE concat('%', {folded_like_p}::text, '%')
                            THEN 0.4::real
                            ELSE 0.0::real
                          END
                    )::real"
                ),
                format!(
                    "(to_tsvector('compasify_search', coalesce(p.title, '')) @@ websearch_to_tsquery('compasify_search', {term_p}::text)
                      OR p.title ILIKE concat('%', {like_p}::text, '%')
                      OR p.title ILIKE concat('%', {folded_like_p}::text, '%')
                      OR p.title % {term_p}::text)"
                ),
                format!(
                    "(to_tsvector('compasify_search', coalesce(p.content_stripped, '')) @@ websearch_to_tsquery('compasify_search', {term_p}::text)
                      OR coalesce(p.content_stripped, '') ILIKE concat('%', {like_p}::text, '%')
                      OR coalesce(p.content_stripped, '') ILIKE concat('%', {folded_like_p}::text, '%'))"
                ),
                format!(
                    "EXISTS (
                        SELECT 1 FROM page_asset_search_texts ast
                        WHERE ast.page_id = p.id AND ast.organization_id = {org_param}
                          AND ast.extraction_status = 'completed'
                          AND (
                              ast.search_tsv @@ websearch_to_tsquery('compasify_search', {term_p}::text)
                              OR ast.extracted_text ILIKE concat('%', {like_p}::text, '%')
                              OR ast.extracted_text ILIKE concat('%', {folded_like_p}::text, '%')
                          )
                    )"
                ),
                format!(
                    "EXISTS (
                        SELECT 1 FROM page_comments pc
                        WHERE pc.page_id = p.id AND pc.organization_id = {org_param}
                          AND (
                              pc.search_tsv @@ websearch_to_tsquery('compasify_search', {term_p}::text)
                              OR pc.body_text ILIKE concat('%', {like_p}::text, '%')
                              OR pc.body_text ILIKE concat('%', {folded_like_p}::text, '%')
                          )
                    )"
                ),
            )
    } else {
        (
            "0.0::real".to_owned(),
            "FALSE".to_owned(),
            "FALSE".to_owned(),
            "FALSE".to_owned(),
            "FALSE".to_owned(),
        )
    };

    let order_sql = if query.order_by.is_empty() {
        if highlight_term.is_some() {
            "rank_score DESC, p.updated_at DESC, p.id DESC".to_owned()
        } else {
            "p.updated_at DESC, p.id DESC".to_owned()
        }
    } else {
        let mut parts = Vec::with_capacity(query.order_by.len() + 1);
        for item in &query.order_by {
            let dir = if item.desc { "DESC" } else { "ASC" };
            let col = match item.field {
                CqlOrderField::Updated => "p.updated_at",
                CqlOrderField::Created => "p.created_at",
                CqlOrderField::Title => "p.title",
                CqlOrderField::Relevance => {
                    if highlight_term.is_some() {
                        "rank_score"
                    } else {
                        "p.updated_at"
                    }
                }
            };
            parts.push(format!("{col} {dir}"));
        }
        parts.push("p.id DESC".to_owned());
        parts.join(", ")
    };

    let fetch_limit_param = compiler.bind_i64((limit * 4) as i64);

    let sql = format!(
        "SELECT p.id,
                {rank_select} AS rank_score,
                {title_hit_select} AS title_hit,
                {body_hit_select} AS body_hit,
                {attachment_hit_select} AS attachment_hit,
                {comment_hit_select} AS comment_hit
         FROM pages p
         WHERE p.organization_id = {org_param}
           AND p.deleted_at IS NULL
           AND p.moved_to_page_id IS NULL
           AND ({archived_param} OR p.archived_at IS NULL)
           AND p.id = ANY(string_to_array({visible_param}, ',')::bigint[])
           AND ({where_expr_sql})
         ORDER BY {order_sql}
         LIMIT {fetch_limit_param}"
    );

    let conn = db::default_connection()?;
    let mut db_query = conn.query(AssertSqlSafe(sql));
    for binding in compiler.binds {
        db_query = db_query.bind(binding);
    }
    let rows = db_query.select_as::<CqlSearchRow>().await?;

    let candidates: Vec<SearchCandidate> = rows
        .into_iter()
        .map(|r| SearchCandidate {
            id: r.id as u64,
            rank: r.rank_score.unwrap_or(0.0),
            title_hit: r.title_hit.unwrap_or(false),
            body_hit: r.body_hit.unwrap_or(false),
            attachment_hit: r.attachment_hit.unwrap_or(false),
            comment_hit: r.comment_hit.unwrap_or(false),
        })
        .collect();

    let hits = hydrate_search_hits(user, visibility, candidates, highlight_term.as_deref(), limit).await?;
    if hits.is_empty() {
        log_zero_result_query(
            visibility.organization_id,
            space_id_for_log,
            Some(user.id),
            raw_query_for_log,
        )
        .await;
    }
    Ok(hits)
}

#[derive(db::FromRow)]
struct IdRow {
    id: i64,
}

struct CqlCompiler<'a> {
    user: &'a User,
    visibility: &'a DocsVisibility,
    binds: Vec<DbValue<'static>>,
    org_members_cache: Option<Vec<User>>,
    primary_text_term: Option<String>,
}

impl<'a> CqlCompiler<'a> {
    fn new(user: &'a User, visibility: &'a DocsVisibility) -> Self {
        Self {
            user,
            visibility,
            binds: Vec::new(),
            org_members_cache: None,
            primary_text_term: None,
        }
    }

    fn push_bind(&mut self, val: DbValue<'static>) -> String {
        self.binds.push(val);
        format!("${}", self.binds.len())
    }

    fn bind_str(&mut self, s: String) -> String {
        self.push_bind(DbValue::Text(Some(std::borrow::Cow::Owned(s))))
    }

    fn bind_i64(&mut self, n: i64) -> String {
        self.push_bind(DbValue::BigInteger(Some(n)))
    }

    fn bind_bool(&mut self, b: bool) -> String {
        self.push_bind(DbValue::Boolean(Some(b)))
    }

    fn bind_timestamp(&mut self, ts: Timestamp) -> String {
        self.push_bind(DbValue::Timestamp(Some(ts)))
    }

    fn compile_expr<'b>(
        &'b mut self,
        expr: &'b CqlExpr,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, CqlExecError>> + Send + 'b>> {
        Box::pin(async move {
            match expr {
                CqlExpr::And(l, r) => {
                    let ls = self.compile_expr(l).await?;
                    let rs = self.compile_expr(r).await?;
                    Ok(format!("({ls} AND {rs})"))
                }
                CqlExpr::Or(l, r) => {
                    let ls = self.compile_expr(l).await?;
                    let rs = self.compile_expr(r).await?;
                    Ok(format!("({ls} OR {rs})"))
                }
                CqlExpr::Not(inner) => {
                    let s = self.compile_expr(inner).await?;
                    Ok(format!("(NOT COALESCE(({s}), FALSE))"))
                }
                CqlExpr::Predicate {
                    field,
                    op,
                    value,
                    position,
                } => self.compile_predicate(*field, *op, value, *position).await,
            }
        })
    }

    async fn compile_predicate(
        &mut self,
        field: CqlField,
        op: CqlOp,
        value: &CqlValue,
        position: usize,
    ) -> Result<String, CqlExecError> {
        let values: Vec<String> = match value {
            CqlValue::Single(s) => vec![s.clone()],
            CqlValue::List(list) => list.clone(),
        };

        match field {
            CqlField::Space => {
                let mut space_ids = Vec::new();
                for v in &values {
                    let trimmed = v.trim();
                    if let Ok(id) = trimmed.parse::<u64>()
                        && self.visibility.viewable_spaces.contains_key(&id)
                    {
                        space_ids.push(id as i64);
                    }
                    for sp in self.visibility.viewable_spaces.values() {
                        if sp.key.eq_ignore_ascii_case(trimmed) || sp.name.eq_ignore_ascii_case(trimmed) {
                            space_ids.push(sp.id as i64);
                        }
                    }
                }
                let negated = matches!(op, CqlOp::Neq | CqlOp::NotIn);
                if space_ids.is_empty() {
                    return Ok(if negated { "TRUE" } else { "FALSE" }.to_owned());
                }
                let csv = self.bind_str(join_i64_csv(&space_ids));
                if negated {
                    Ok(format!(
                        "(p.space_id IS NULL OR NOT (p.space_id = ANY(string_to_array({csv}, ',')::bigint[])))"
                    ))
                } else {
                    Ok(format!("(p.space_id = ANY(string_to_array({csv}, ',')::bigint[]))"))
                }
            }
            CqlField::Label => {
                let lower_vals: Vec<String> = values
                    .iter()
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect();
                let negated = matches!(op, CqlOp::Neq | CqlOp::NotIn);
                if lower_vals.is_empty() {
                    return Ok(if negated { "TRUE" } else { "FALSE" }.to_owned());
                }
                let oid_p = self.bind_i64(self.visibility.organization_id as i64);
                let mut placeholders = Vec::with_capacity(lower_vals.len());
                for lv in lower_vals {
                    placeholders.push(self.bind_str(lv));
                }
                let list_sql = placeholders.join(", ");
                let exists_sql = format!(
                    "EXISTS (
                        SELECT 1 FROM page_label_assignments pla
                        INNER JOIN page_labels pl ON pl.id = pla.page_label_id
                        WHERE pla.page_id = p.id
                          AND pla.organization_id = {oid_p}
                          AND lower(pl.name) IN ({list_sql})
                    )"
                );
                if negated {
                    Ok(format!("(NOT {exists_sql})"))
                } else {
                    Ok(exists_sql)
                }
            }
            CqlField::Creator | CqlField::Author | CqlField::Owner => {
                let user_ids = self.resolve_user_ids(&values).await?;
                let negated = matches!(op, CqlOp::Neq | CqlOp::NotIn);
                if user_ids.is_empty() {
                    return Ok(if negated { "TRUE" } else { "FALSE" }.to_owned());
                }
                let csv = self.bind_str(join_i64_csv(&user_ids));
                let cond = match field {
                    CqlField::Creator => format!("p.created_by_id = ANY(string_to_array({csv}, ',')::bigint[])"),
                    CqlField::Owner => format!("p.owned_by_id = ANY(string_to_array({csv}, ',')::bigint[])"),
                    _ => format!(
                        "(p.created_by_id = ANY(string_to_array({csv}, ',')::bigint[]) OR p.owned_by_id = ANY(string_to_array({csv}, ',')::bigint[]))"
                    ),
                };
                if negated {
                    Ok(format!("(NOT {cond})"))
                } else {
                    Ok(format!("({cond})"))
                }
            }
            CqlField::Created | CqlField::Updated => {
                let col = if field == CqlField::Created {
                    "p.created_at"
                } else {
                    "p.updated_at"
                };
                let raw = values.first().map(String::as_str).unwrap_or("");
                let now: Timestamp = laravel::now().into();
                let parsed = parse_cql_time(raw, position, now)?;
                match parsed {
                    ParsedCqlTime::DayRange { start, end } => match op {
                        CqlOp::Eq => {
                            let s = self.bind_timestamp(start);
                            let e = self.bind_timestamp(end);
                            Ok(format!("({col} >= {s} AND {col} < {e})"))
                        }
                        CqlOp::Neq => {
                            let s = self.bind_timestamp(start);
                            let e = self.bind_timestamp(end);
                            Ok(format!("({col} < {s} OR {col} >= {e})"))
                        }
                        CqlOp::Ge => {
                            let s = self.bind_timestamp(start);
                            Ok(format!("({col} >= {s})"))
                        }
                        CqlOp::Lt => {
                            let s = self.bind_timestamp(start);
                            Ok(format!("({col} < {s})"))
                        }
                        CqlOp::Gt => {
                            let e = self.bind_timestamp(end);
                            Ok(format!("({col} >= {e})"))
                        }
                        CqlOp::Le => {
                            let e = self.bind_timestamp(end);
                            Ok(format!("({col} < {e})"))
                        }
                        _ => unreachable!(),
                    },
                    ParsedCqlTime::Instant(ts) => {
                        let p = self.bind_timestamp(ts);
                        let sql_op = match op {
                            CqlOp::Eq => "=",
                            CqlOp::Neq => "<>",
                            CqlOp::Gt => ">",
                            CqlOp::Ge => ">=",
                            CqlOp::Lt => "<",
                            CqlOp::Le => "<=",
                            _ => unreachable!(),
                        };
                        Ok(format!("({col} {sql_op} {p})"))
                    }
                }
            }
            CqlField::Ancestor => {
                let mut ancestor_ids: Vec<u64> = Vec::with_capacity(values.len());
                for v in &values {
                    let id = v.trim().parse::<u64>().map_err(|_| CqlError {
                        message: format!("Invalid ancestor page ID '{v}'."),
                        position,
                    })?;
                    ancestor_ids.push(id);
                }

                // Viewer must have view permission on the ancestor itself; otherwise return 0 rows.
                let mut authorized_ancestors = Vec::new();
                for aid in ancestor_ids {
                    if !self.visibility.visible_page_ids.contains(&aid) {
                        continue;
                    }
                    if let Some(page) = Page::find(aid).await?
                        && page.organization_id == self.visibility.organization_id
                        && !page.is_deleted()
                        && PagePolicy::view(self.user, &page).await? == Access::allow()
                    {
                        authorized_ancestors.push(aid as i64);
                    }
                }
                if authorized_ancestors.is_empty() {
                    return Ok("FALSE".to_owned());
                }

                let anc_csv = join_i64_csv(&authorized_ancestors);
                let oid = self.visibility.organization_id as i64;
                let desc_rows = db::query!(
                    "WITH RECURSIVE tree AS (
                         SELECT p.id, 0 AS depth, ARRAY[p.id] AS path
                         FROM pages p
                         WHERE p.parent_id = ANY(string_to_array({anc_csv}::text, ',')::bigint[])
                           AND p.organization_id = {oid}
                           AND p.deleted_at IS NULL
                         UNION ALL
                         SELECT c.id, t.depth + 1, t.path || c.id
                         FROM pages c
                         INNER JOIN tree t ON c.parent_id = t.id
                         WHERE c.organization_id = {oid}
                           AND c.deleted_at IS NULL
                           AND t.depth < 64
                           AND NOT (c.id = ANY(t.path))
                     )
                     SELECT DISTINCT id FROM tree"
                )
                .select_as::<IdRow>()
                .await?;

                let desc_ids: Vec<i64> = desc_rows
                    .into_iter()
                    .map(|r| r.id)
                    .filter(|id| !authorized_ancestors.contains(id))
                    .collect();
                if desc_ids.is_empty() {
                    return Ok("FALSE".to_owned());
                }
                let csv = self.bind_str(join_i64_csv(&desc_ids));
                Ok(format!("(p.id = ANY(string_to_array({csv}, ',')::bigint[]))"))
            }
            CqlField::Parent => {
                let mut parent_ids: Vec<i64> = Vec::with_capacity(values.len());
                for v in &values {
                    let id = v.trim().parse::<u64>().map_err(|_| CqlError {
                        message: format!("Invalid parent page ID '{v}'."),
                        position,
                    })?;
                    parent_ids.push(id as i64);
                }
                let csv = self.bind_str(join_i64_csv(&parent_ids));
                let negated = matches!(op, CqlOp::Neq | CqlOp::NotIn);
                if negated {
                    Ok(format!(
                        "(p.parent_id IS NULL OR NOT (p.parent_id = ANY(string_to_array({csv}, ',')::bigint[])))"
                    ))
                } else {
                    Ok(format!("(p.parent_id = ANY(string_to_array({csv}, ',')::bigint[]))"))
                }
            }
            CqlField::Type => {
                let mut clean = Vec::with_capacity(values.len());
                for v in &values {
                    let norm = v.trim().to_ascii_lowercase();
                    if !matches!(
                        norm.as_str(),
                        "page"
                            | "blog_post"
                            | "folder"
                            | "database"
                            | "smart_link"
                            | "whiteboard"
                            | "spreadsheet"
                            | "design"
                            | "presentation"
                    ) {
                        return Err(CqlError {
                            message: format!(
                                "Invalid content type '{v}'. Expected 'page', 'blog_post', 'folder', 'database', 'smart_link', 'whiteboard', 'spreadsheet', 'design', or 'presentation'."
                            ),
                            position,
                        }
                        .into());
                    }
                    clean.push(norm);
                }
                let mut placeholders = Vec::with_capacity(clean.len());
                for c in clean {
                    placeholders.push(self.bind_str(c));
                }
                let list_sql = placeholders.join(", ");
                if matches!(op, CqlOp::Neq | CqlOp::NotIn) {
                    Ok(format!("(p.content_type NOT IN ({list_sql}))"))
                } else {
                    Ok(format!("(p.content_type IN ({list_sql}))"))
                }
            }
            CqlField::Status => {
                let mut clean = Vec::with_capacity(values.len());
                for v in &values {
                    let norm = v.trim().to_ascii_lowercase();
                    if !matches!(norm.as_str(), "draft" | "in_review" | "approved" | "changes_requested") {
                        return Err(CqlError {
                            message: format!(
                                "Invalid approval status '{v}'. Expected draft, in_review, approved, or changes_requested."
                            ),
                            position,
                        }
                        .into());
                    }
                    clean.push(norm);
                }
                let mut placeholders = Vec::with_capacity(clean.len());
                for c in clean {
                    placeholders.push(self.bind_str(c));
                }
                let list_sql = placeholders.join(", ");
                if matches!(op, CqlOp::Neq | CqlOp::NotIn) {
                    Ok(format!("(p.approval_status NOT IN ({list_sql}))"))
                } else {
                    Ok(format!("(p.approval_status IN ({list_sql}))"))
                }
            }
            CqlField::Verified => {
                let raw = values
                    .first()
                    .map(|s| s.trim().to_ascii_lowercase())
                    .unwrap_or_default();
                let negated = op == CqlOp::Neq;
                match raw.as_str() {
                    "true" | "verified" => {
                        let p = self.bind_str("verified".to_owned());
                        Ok(if negated {
                            format!("(p.verification_status <> {p})")
                        } else {
                            format!("(p.verification_status = {p})")
                        })
                    }
                    "false" => {
                        let p = self.bind_str("verified".to_owned());
                        Ok(if negated {
                            format!("(p.verification_status = {p})")
                        } else {
                            format!("(p.verification_status <> {p})")
                        })
                    }
                    "needs_review" | "unverified" => {
                        let p = self.bind_str(raw);
                        Ok(if negated {
                            format!("(p.verification_status <> {p})")
                        } else {
                            format!("(p.verification_status = {p})")
                        })
                    }
                    _ => Err(CqlError {
                        message: format!(
                            "Invalid verified value '{raw}'. Expected verified, needs_review, unverified, true, or false."
                        ),
                        position,
                    }
                    .into()),
                }
            }
            CqlField::Access => {
                let raw = values
                    .first()
                    .map(|s| s.trim().to_ascii_lowercase())
                    .unwrap_or_default();
                if !matches!(raw.as_str(), "public" | "private") {
                    return Err(CqlError {
                        message: format!("Invalid access value '{raw}'. Expected 'public' or 'private'."),
                        position,
                    }
                    .into());
                }
                let p = self.bind_str(raw);
                if op == CqlOp::Neq {
                    Ok(format!("(p.access <> {p})"))
                } else {
                    Ok(format!("(p.access = {p})"))
                }
            }
            CqlField::Title => {
                let term = values.first().map(|s| s.trim()).unwrap_or("");
                if term.is_empty() {
                    return Err(CqlError {
                        message: "Title search term cannot be empty.".to_owned(),
                        position,
                    }
                    .into());
                }
                if matches!(op, CqlOp::Eq | CqlOp::Neq) {
                    let p = self.bind_str(term.to_ascii_lowercase());
                    return Ok(if op == CqlOp::Neq {
                        format!("(COALESCE(lower(p.title), '') <> {p}::text)")
                    } else {
                        format!("(lower(p.title) = {p}::text)")
                    });
                }
                if op == CqlOp::Contains && self.primary_text_term.is_none() {
                    self.primary_text_term = Some(term.to_owned());
                }
                let term_p = self.bind_str(term.to_owned());
                let like_p = self.bind_str(escape_like(term));
                let folded_like_p = self.bind_str(escape_like(&fold_vietnamese_ascii(term)));
                let cond = format!(
                    "(
                        to_tsvector('compasify_search', coalesce(p.title, '')) @@ websearch_to_tsquery('compasify_search', {term_p}::text)
                        OR p.title ILIKE concat('%', {like_p}::text, '%')
                        OR p.title ILIKE concat('%', {folded_like_p}::text, '%')
                        OR p.title % {term_p}::text
                    )"
                );
                if op == CqlOp::NotContains {
                    Ok(format!("(NOT COALESCE({cond}, FALSE))"))
                } else {
                    Ok(cond)
                }
            }
            CqlField::Text => {
                let term = values.first().map(|s| s.trim()).unwrap_or("");
                if term.is_empty() {
                    return Err(CqlError {
                        message: "Text search term cannot be empty.".to_owned(),
                        position,
                    }
                    .into());
                }
                let negated = matches!(op, CqlOp::Neq | CqlOp::NotContains);
                if !negated && self.primary_text_term.is_none() {
                    self.primary_text_term = Some(term.to_owned());
                }
                let oid_p = self.bind_i64(self.visibility.organization_id as i64);
                let term_p = self.bind_str(term.to_owned());
                let like_p = self.bind_str(escape_like(term));
                let folded_like_p = self.bind_str(escape_like(&fold_vietnamese_ascii(term)));
                let cond = format!(
                    "(
                        p.search_tsv @@ websearch_to_tsquery('compasify_search', {term_p}::text)
                        OR p.title ILIKE concat('%', {like_p}::text, '%')
                        OR p.title ILIKE concat('%', {folded_like_p}::text, '%')
                        OR coalesce(p.content_stripped, '') ILIKE concat('%', {like_p}::text, '%')
                        OR coalesce(p.content_stripped, '') ILIKE concat('%', {folded_like_p}::text, '%')
                        OR p.title % {term_p}::text
                        OR EXISTS (
                            SELECT 1 FROM page_comments pc
                            WHERE pc.page_id = p.id AND pc.organization_id = {oid_p}
                              AND (
                                  pc.search_tsv @@ websearch_to_tsquery('compasify_search', {term_p}::text)
                                  OR pc.body_text ILIKE concat('%', {like_p}::text, '%')
                                  OR pc.body_text ILIKE concat('%', {folded_like_p}::text, '%')
                              )
                        )
                        OR EXISTS (
                            SELECT 1 FROM page_asset_search_texts ast
                            WHERE ast.page_id = p.id AND ast.organization_id = {oid_p}
                              AND ast.extraction_status = 'completed'
                              AND (
                                  ast.search_tsv @@ websearch_to_tsquery('compasify_search', {term_p}::text)
                                  OR ast.extracted_text ILIKE concat('%', {like_p}::text, '%')
                                  OR ast.extracted_text ILIKE concat('%', {folded_like_p}::text, '%')
                              )
                        )
                    )"
                );
                if negated {
                    Ok(format!("(NOT COALESCE({cond}, FALSE))"))
                } else {
                    Ok(cond)
                }
            }
        }
    }

    async fn resolve_user_ids(&mut self, values: &[String]) -> laravel::Result<Vec<i64>> {
        let mut ids = HashSet::new();
        let mut need_lookup = Vec::new();

        for raw in values {
            let trimmed = raw.trim();
            if trimmed.eq_ignore_ascii_case("@me") || trimmed.eq_ignore_ascii_case("currentUser()") {
                ids.insert(self.user.id as i64);
            } else if let Ok(uid) = trimmed.parse::<u64>() {
                if !self.visibility.is_guest || uid == self.user.id {
                    ids.insert(uid as i64);
                }
            } else if !self.visibility.is_guest && !trimmed.is_empty() {
                need_lookup.push(trimmed.to_owned());
            }
        }

        if !need_lookup.is_empty() {
            if self.org_members_cache.is_none() {
                let members = OrganizationMember::query()
                    .filter(OrganizationMember::organization_id.eq(self.visibility.organization_id))
                    .with(OrganizationMember::user)
                    .get()
                    .await?;
                self.org_members_cache = Some(members.into_iter().map(|m| (*m.user).clone()).collect());
            }
            if let Some(ref users) = self.org_members_cache {
                for target in need_lookup {
                    for u in users {
                        if u.name.eq_ignore_ascii_case(&target) || u.email.eq_ignore_ascii_case(&target) {
                            ids.insert(u.id as i64);
                        }
                    }
                }
            }
        }

        Ok(ids.into_iter().collect())
    }
}

enum ParsedCqlTime {
    DayRange { start: Timestamp, end: Timestamp },
    Instant(Timestamp),
}

fn parse_cql_time(raw: &str, position: usize, now: Timestamp) -> Result<ParsedCqlTime, CqlError> {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix('-')
        && let Some((idx, unit)) = rest.char_indices().next_back()
        && idx > 0
    {
        let num_str = &rest[..idx];
        if let Ok(amount) = num_str.parse::<i64>()
            && amount >= 0
        {
            let secs = match unit.to_ascii_lowercase() {
                'm' => Some(amount.saturating_mul(60)),
                'h' => Some(amount.saturating_mul(3600)),
                'd' => Some(amount.saturating_mul(86_400)),
                'w' => Some(amount.saturating_mul(7 * 86_400)),
                _ => None,
            };
            if let Some(delta) = secs {
                let target = Timestamp::from_second(now.as_second() - delta).map_err(|_| CqlError {
                    message: format!("Relative time '{trimmed}' is out of range."),
                    position,
                })?;
                return Ok(ParsedCqlTime::Instant(target));
            }
        }
    }

    if trimmed.len() == 10 && trimmed.as_bytes()[4] == b'-' && trimmed.as_bytes()[7] == b'-' {
        let start_str = format!("{trimmed}T00:00:00Z");
        if let Ok(start) = start_str.parse::<Timestamp>() {
            let end = Timestamp::from_second(start.as_second() + 86_400).map_err(|_| CqlError {
                message: format!("Date '{trimmed}' is out of range."),
                position,
            })?;
            return Ok(ParsedCqlTime::DayRange { start, end });
        }
    }

    if let Ok(ts) = trimmed.parse::<Timestamp>() {
        return Ok(ParsedCqlTime::Instant(ts));
    }

    Err(CqlError {
        message: format!(
            "Invalid date or relative time '{trimmed}'. Expected YYYY-MM-DD, RFC3339 timestamp, or -30d/-7d/-24h/-2w."
        ),
        position,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_compound_cql_with_vietnamese_and_order_by() {
        let input = r#"space = ENG AND label IN ("rfc", "security") AND creator = @me AND updated >= -30d AND ancestor = 123 AND text ~ "kiến trúc" ORDER BY updated DESC, title ASC"#;
        let query = parse_cql(input).expect("valid CQL");
        assert!(query.expr.is_some());
        assert_eq!(
            query.order_by,
            vec![
                CqlOrderItem {
                    field: CqlOrderField::Updated,
                    desc: true
                },
                CqlOrderItem {
                    field: CqlOrderField::Title,
                    desc: false
                },
            ]
        );
    }

    #[test]
    fn rejects_invalid_fields_operators_and_order_by() {
        assert!(parse_cql("unknown_field = 1").is_err());
        assert!(parse_cql("space ~ ENG").is_err());
        assert!(parse_cql("space = ENG ORDER BY password ASC").is_err());
        assert!(parse_cql("space = \"unclosed").is_err());
        assert!(parse_cql("label IN ()").is_err());
        assert!(parse_cql("ancestor != 5").is_err());
    }

    #[test]
    fn parses_relative_and_iso_dates() {
        let now: Timestamp = "2026-12-15T12:00:00Z".parse().unwrap();
        assert!(matches!(parse_cql_time("-30d", 0, now), Ok(ParsedCqlTime::Instant(_))));
        assert!(matches!(parse_cql_time("-24h", 0, now), Ok(ParsedCqlTime::Instant(_))));
        assert!(matches!(parse_cql_time("-2w", 0, now), Ok(ParsedCqlTime::Instant(_))));
        assert!(matches!(
            parse_cql_time("2026-12-15", 0, now),
            Ok(ParsedCqlTime::DayRange { .. })
        ));
        assert!(parse_cql_time("not-a-date", 0, now).is_err());
        assert!(parse_cql_time("-30đ", 0, now).is_err());
    }

    #[test]
    fn parses_not_parent_expression() {
        let query = parse_cql("NOT (parent = 10)").expect("valid NOT expression");
        assert!(matches!(query.expr, Some(CqlExpr::Not(_))));
    }
}
