use crate::ast::{
    ComparisonOp, CqlError, CqlQuery, Expr, FieldRef, HistoryPredicate, Literal, OrderClause, OrderDirection, Span,
    Value, WasTarget,
};
use crate::lexer::{Keyword, Token, TokenKind, tokenize};

const MAX_DEPTH: usize = 128;

pub fn parse_cql(input: &str) -> Result<CqlQuery, CqlError> {
    let tokens = tokenize(input)?;
    let mut parser = Parser::new(tokens);
    parser.parse_query()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            pos: 0,
            depth: 0,
        }
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    fn peek_next(&self) -> Option<&Token> {
        self.tokens.get(self.pos + 1)
    }

    fn advance(&mut self) -> &Token {
        let idx = self.pos.min(self.tokens.len() - 1);
        if self.pos < self.tokens.len() - 1 {
            self.pos += 1;
        }
        &self.tokens[idx]
    }

    fn is_eof(&self) -> bool {
        matches!(self.peek().kind, TokenKind::Eof)
    }

    fn is_keyword(&self, kw: Keyword) -> bool {
        matches!(self.peek().kind, TokenKind::Keyword(k) if k == kw)
    }

    fn eat_keyword(&mut self, kw: Keyword) -> bool {
        if self.is_keyword(kw) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect_keyword(&mut self, kw: Keyword) -> Result<(), CqlError> {
        if self.eat_keyword(kw) {
            Ok(())
        } else {
            let tok = self.peek();
            Err(CqlError::Syntax {
                line: tok.span.line,
                column: tok.span.column,
                message: format!("Expected '{}'", kw.as_str()),
            })
        }
    }

    fn syntax_err<S: Into<String>>(&self, span: Span, msg: S) -> CqlError {
        CqlError::Syntax {
            line: span.line,
            column: span.column,
            message: msg.into(),
        }
    }

    fn parse_query(&mut self) -> Result<CqlQuery, CqlError> {
        if self.is_eof() {
            return Ok(CqlQuery {
                filter: None,
                order_by: Vec::new(),
            });
        }

        let filter = if self.is_keyword(Keyword::Order) {
            None
        } else {
            Some(self.parse_or()?)
        };

        let order_by = if self.eat_keyword(Keyword::Order) {
            self.expect_keyword(Keyword::By)?;
            self.parse_order_by_list()?
        } else {
            Vec::new()
        };

        if !self.is_eof() {
            let tok = self.peek();
            return Err(self.syntax_err(tok.span, format!("Unexpected token '{}'", describe_token(&tok.kind))));
        }

        Ok(CqlQuery { filter, order_by })
    }

    fn parse_or(&mut self) -> Result<Expr, CqlError> {
        let mut left = self.parse_and()?;
        while self.eat_keyword(Keyword::Or) {
            let right = self.parse_and()?;
            left = Expr::Or(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, CqlError> {
        let mut left = self.parse_not()?;
        while self.eat_keyword(Keyword::And) {
            let right = self.parse_not()?;
            left = Expr::And(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn enter_depth(&mut self, span: Span) -> Result<(), CqlError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.syntax_err(
                span,
                format!("CQL expression exceeds maximum nesting depth of {MAX_DEPTH}"),
            ));
        }
        Ok(())
    }

    fn parse_not(&mut self) -> Result<Expr, CqlError> {
        if self.is_keyword(Keyword::Not) {
            let span = self.peek().span;
            self.advance();
            self.enter_depth(span)?;
            let res = self.parse_not().map(|inner| Expr::Not(Box::new(inner)));
            self.depth -= 1;
            res
        } else {
            self.parse_primary()
        }
    }

    fn parse_primary(&mut self) -> Result<Expr, CqlError> {
        if matches!(self.peek().kind, TokenKind::LParen) {
            let open_span = self.peek().span;
            self.advance();
            if matches!(self.peek().kind, TokenKind::RParen) {
                return Err(self.syntax_err(open_span, "Empty parenthesized expression '()'"));
            }
            self.enter_depth(open_span)?;
            let res = self.parse_or();
            self.depth -= 1;
            let expr = res?;
            if !matches!(self.peek().kind, TokenKind::RParen) {
                let tok = self.peek();
                return Err(self.syntax_err(tok.span, "Expected closing ')'"));
            }
            self.advance();
            return Ok(expr);
        }

        self.parse_predicate()
    }

    fn parse_field(&mut self) -> Result<FieldRef, CqlError> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::CustomField(id) => {
                self.advance();
                Ok(FieldRef::CustomField(id))
            }
            TokenKind::Ident(name) | TokenKind::String(name) => {
                self.advance();
                Ok(FieldRef::Standard(name))
            }
            TokenKind::Eof => Err(self.syntax_err(tok.span, "Unexpected end of query; expected field name")),
            _ => Err(self.syntax_err(
                tok.span,
                format!("Expected field name, found '{}'", describe_token(&tok.kind)),
            )),
        }
    }

    fn parse_predicate(&mut self) -> Result<Expr, CqlError> {
        let field = self.parse_field()?;
        let op_tok = self.peek().clone();

        match op_tok.kind {
            TokenKind::Eq => {
                self.advance();
                let value = self.parse_value(true)?;
                Ok(Expr::Comparison {
                    field,
                    op: ComparisonOp::Eq,
                    value,
                })
            }
            TokenKind::Ne => {
                self.advance();
                let value = self.parse_value(true)?;
                Ok(Expr::Comparison {
                    field,
                    op: ComparisonOp::Ne,
                    value,
                })
            }
            TokenKind::Contains => {
                self.advance();
                let value = self.parse_value(false)?;
                Ok(Expr::Comparison {
                    field,
                    op: ComparisonOp::Contains,
                    value,
                })
            }
            TokenKind::NotContains => {
                self.advance();
                let value = self.parse_value(false)?;
                Ok(Expr::Comparison {
                    field,
                    op: ComparisonOp::NotContains,
                    value,
                })
            }
            TokenKind::Gt => {
                self.advance();
                let value = self.parse_value(false)?;
                Ok(Expr::Comparison {
                    field,
                    op: ComparisonOp::Gt,
                    value,
                })
            }
            TokenKind::Gte => {
                self.advance();
                let value = self.parse_value(false)?;
                Ok(Expr::Comparison {
                    field,
                    op: ComparisonOp::Gte,
                    value,
                })
            }
            TokenKind::Lt => {
                self.advance();
                let value = self.parse_value(false)?;
                Ok(Expr::Comparison {
                    field,
                    op: ComparisonOp::Lt,
                    value,
                })
            }
            TokenKind::Lte => {
                self.advance();
                let value = self.parse_value(false)?;
                Ok(Expr::Comparison {
                    field,
                    op: ComparisonOp::Lte,
                    value,
                })
            }
            TokenKind::Keyword(Keyword::Is) => {
                self.advance();
                let negated = self.eat_keyword(Keyword::Not);
                if self.eat_keyword(Keyword::Empty) || self.eat_keyword(Keyword::Null) {
                    Ok(Expr::IsEmpty { field, negated })
                } else {
                    let tok = self.peek();
                    Err(self.syntax_err(tok.span, "Expected 'EMPTY' or 'NULL' after 'IS'"))
                }
            }
            TokenKind::Keyword(Keyword::In) => {
                self.advance();
                let values = self.parse_value_list()?;
                Ok(Expr::InList {
                    field,
                    negated: false,
                    values,
                })
            }
            TokenKind::Keyword(Keyword::Not) => {
                self.advance();
                self.expect_keyword(Keyword::In)?;
                let values = self.parse_value_list()?;
                Ok(Expr::InList {
                    field,
                    negated: true,
                    values,
                })
            }
            TokenKind::Keyword(Keyword::Was) => {
                self.advance();
                let negated = self.eat_keyword(Keyword::Not);
                let target = if self.eat_keyword(Keyword::In) {
                    WasTarget::InList(self.parse_value_list()?)
                } else {
                    WasTarget::Value(self.parse_value(true)?)
                };
                let predicates = self.parse_history_predicates()?;
                Ok(Expr::Was {
                    field,
                    negated,
                    target,
                    predicates,
                })
            }
            TokenKind::Keyword(Keyword::Changed) => {
                self.advance();
                let predicates = self.parse_history_predicates()?;
                Ok(Expr::Changed { field, predicates })
            }
            _ => Err(self.syntax_err(
                op_tok.span,
                format!(
                    "Expected operator (=, !=, ~, !~, >, >=, <, <=, IN, NOT IN, IS, WAS, CHANGED) after field '{}', found '{}'",
                    field.display_name(),
                    describe_token(&op_tok.kind)
                ),
            )),
        }
    }

    fn parse_history_predicates(&mut self) -> Result<Vec<HistoryPredicate>, CqlError> {
        let mut predicates = Vec::new();
        loop {
            if self.eat_keyword(Keyword::From) {
                predicates.push(HistoryPredicate::From(self.parse_value(true)?));
            } else if self.eat_keyword(Keyword::To) {
                predicates.push(HistoryPredicate::To(self.parse_value(true)?));
            } else if self.eat_keyword(Keyword::By) {
                predicates.push(HistoryPredicate::By(self.parse_value(true)?));
            } else if self.eat_keyword(Keyword::On) {
                predicates.push(HistoryPredicate::On(self.parse_value(false)?));
            } else if self.eat_keyword(Keyword::Before) {
                predicates.push(HistoryPredicate::Before(self.parse_value(false)?));
            } else if self.eat_keyword(Keyword::After) {
                predicates.push(HistoryPredicate::After(self.parse_value(false)?));
            } else if self.eat_keyword(Keyword::During) {
                if !matches!(self.peek().kind, TokenKind::LParen) {
                    let tok = self.peek();
                    return Err(self.syntax_err(tok.span, "Expected '(' after 'DURING'"));
                }
                self.advance();
                let start = self.parse_value(false)?;
                if !matches!(self.peek().kind, TokenKind::Comma) {
                    let tok = self.peek();
                    return Err(self.syntax_err(tok.span, "Expected ',' inside 'DURING (start, end)'"));
                }
                self.advance();
                let end = self.parse_value(false)?;
                if !matches!(self.peek().kind, TokenKind::RParen) {
                    let tok = self.peek();
                    return Err(self.syntax_err(tok.span, "Expected ')' closing 'DURING'"));
                }
                self.advance();
                predicates.push(HistoryPredicate::During(start, end));
            } else {
                break;
            }
        }
        Ok(predicates)
    }

    fn parse_value_list(&mut self) -> Result<Vec<Value>, CqlError> {
        let open = self.peek().clone();
        if !matches!(open.kind, TokenKind::LParen) {
            if matches!(open.kind, TokenKind::Ident(_))
                && matches!(self.peek_next().map(|t| &t.kind), Some(TokenKind::LParen))
            {
                return Ok(vec![self.parse_value(false)?]);
            }
            return Err(self.syntax_err(open.span, "Expected '(' after 'IN'"));
        }
        self.advance();

        if matches!(self.peek().kind, TokenKind::RParen) {
            return Err(self.syntax_err(open.span, "Empty list 'IN ()' is not allowed"));
        }

        let mut values = Vec::new();
        loop {
            values.push(self.parse_value(true)?);
            if matches!(self.peek().kind, TokenKind::Comma) {
                self.advance();
                continue;
            }
            if matches!(self.peek().kind, TokenKind::RParen) {
                self.advance();
                break;
            }
            let tok = self.peek();
            return Err(self.syntax_err(
                tok.span,
                format!("Expected ',' or ')' in list, found '{}'", describe_token(&tok.kind)),
            ));
        }

        Ok(values)
    }

    fn parse_value(&mut self, allow_empty: bool) -> Result<Value, CqlError> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Ident(name) => {
                // Check for function call `name(...)`
                if matches!(self.peek_next().map(|t| &t.kind), Some(TokenKind::LParen)) {
                    self.advance(); // ident
                    self.advance(); // '('
                    let args = self.parse_function_args()?;
                    return Ok(Value::FunctionCall(name, args));
                }
                self.advance();
                Ok(Value::Literal(Literal::String(name)))
            }
            TokenKind::String(s) => {
                self.advance();
                Ok(Value::Literal(Literal::String(s)))
            }
            TokenKind::Int(n) => {
                self.advance();
                Ok(Value::Literal(Literal::Int(n)))
            }
            TokenKind::Float(f) => {
                self.advance();
                Ok(Value::Literal(Literal::Float(f)))
            }
            TokenKind::Duration(d) => {
                self.advance();
                Ok(Value::Literal(Literal::Duration(d)))
            }
            TokenKind::Keyword(Keyword::Empty | Keyword::Null) if allow_empty => {
                self.advance();
                Ok(Value::Literal(Literal::Empty))
            }
            _ => Err(self.syntax_err(
                tok.span,
                format!("Expected value, found '{}'", describe_token(&tok.kind)),
            )),
        }
    }

    fn parse_function_args(&mut self) -> Result<Vec<String>, CqlError> {
        let mut args = Vec::new();
        if matches!(self.peek().kind, TokenKind::RParen) {
            self.advance();
            return Ok(args);
        }

        loop {
            let tok = self.peek().clone();
            let arg = match tok.kind {
                TokenKind::String(s) | TokenKind::Ident(s) | TokenKind::Duration(s) => {
                    self.advance();
                    s
                }
                TokenKind::Int(n) => {
                    self.advance();
                    n.to_string()
                }
                TokenKind::Float(f) => {
                    self.advance();
                    f.to_string()
                }
                _ => {
                    return Err(self.syntax_err(
                        tok.span,
                        format!("Expected function argument, found '{}'", describe_token(&tok.kind)),
                    ));
                }
            };
            args.push(arg);

            if matches!(self.peek().kind, TokenKind::Comma) {
                self.advance();
                continue;
            }
            if matches!(self.peek().kind, TokenKind::RParen) {
                self.advance();
                break;
            }
            let next = self.peek();
            return Err(self.syntax_err(
                next.span,
                format!(
                    "Expected ',' or ')' in function call, found '{}'",
                    describe_token(&next.kind)
                ),
            ));
        }

        Ok(args)
    }

    fn parse_order_by_list(&mut self) -> Result<Vec<OrderClause>, CqlError> {
        let mut clauses = Vec::new();
        loop {
            let field = self.parse_field()?;
            let direction = if self.eat_keyword(Keyword::Asc) {
                OrderDirection::Asc
            } else if self.eat_keyword(Keyword::Desc) {
                OrderDirection::Desc
            } else {
                OrderDirection::Asc
            };
            clauses.push(OrderClause { field, direction });

            if matches!(self.peek().kind, TokenKind::Comma) {
                self.advance();
                continue;
            }
            break;
        }
        Ok(clauses)
    }
}

fn describe_token(kind: &TokenKind) -> String {
    match kind {
        TokenKind::Ident(s) => s.clone(),
        TokenKind::CustomField(id) => format!("cf[{id}]"),
        TokenKind::String(s) => format!("\"{s}\""),
        TokenKind::Int(n) => n.to_string(),
        TokenKind::Float(f) => f.to_string(),
        TokenKind::Duration(d) => d.clone(),
        TokenKind::Keyword(k) => k.as_str().to_string(),
        TokenKind::Eq => "=".into(),
        TokenKind::Ne => "!=".into(),
        TokenKind::Contains => "~".into(),
        TokenKind::NotContains => "!~".into(),
        TokenKind::Gt => ">".into(),
        TokenKind::Gte => ">=".into(),
        TokenKind::Lt => "<".into(),
        TokenKind::Lte => "<=".into(),
        TokenKind::LParen => "(".into(),
        TokenKind::RParen => ")".into(),
        TokenKind::Comma => ",".into(),
        TokenKind::Eof => "<EOF>".into(),
    }
}
