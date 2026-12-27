use crate::ast::{CqlError, Span};

/// CQL keywords (matched case-insensitively).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keyword {
    And,
    Or,
    Not,
    In,
    Is,
    Empty,
    Null,
    Was,
    Changed,
    From,
    To,
    By,
    On,
    Before,
    After,
    During,
    Order,
    Asc,
    Desc,
}

impl Keyword {
    pub fn from_ident(s: &str) -> Option<Self> {
        match s.to_ascii_uppercase().as_str() {
            "AND" => Some(Self::And),
            "OR" => Some(Self::Or),
            "NOT" => Some(Self::Not),
            "IN" => Some(Self::In),
            "IS" => Some(Self::Is),
            "EMPTY" => Some(Self::Empty),
            "NULL" => Some(Self::Null),
            "WAS" => Some(Self::Was),
            "CHANGED" => Some(Self::Changed),
            "FROM" => Some(Self::From),
            "TO" => Some(Self::To),
            "BY" => Some(Self::By),
            "ON" => Some(Self::On),
            "BEFORE" => Some(Self::Before),
            "AFTER" => Some(Self::After),
            "DURING" => Some(Self::During),
            "ORDER" => Some(Self::Order),
            "ASC" => Some(Self::Asc),
            "DESC" => Some(Self::Desc),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::And => "AND",
            Self::Or => "OR",
            Self::Not => "NOT",
            Self::In => "IN",
            Self::Is => "IS",
            Self::Empty => "EMPTY",
            Self::Null => "NULL",
            Self::Was => "WAS",
            Self::Changed => "CHANGED",
            Self::From => "FROM",
            Self::To => "TO",
            Self::By => "BY",
            Self::On => "ON",
            Self::Before => "BEFORE",
            Self::After => "AFTER",
            Self::During => "DURING",
            Self::Order => "ORDER",
            Self::Asc => "ASC",
            Self::Desc => "DESC",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Ident(String),
    CustomField(u64),
    String(String),
    Int(i64),
    Float(f64),
    Duration(String),
    Keyword(Keyword),
    Eq,
    Ne,
    Contains,
    NotContains,
    Gt,
    Gte,
    Lt,
    Lte,
    LParen,
    RParen,
    Comma,
    Eof,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

pub fn tokenize(input: &str) -> Result<Vec<Token>, CqlError> {
    let mut lexer = Lexer::new(input);
    lexer.tokenize_all()
}

struct Lexer<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    line: usize,
    column: usize,
}

impl<'a> Lexer<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            line: 1,
            column: 1,
        }
    }

    fn peek_char(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn peek_byte_at(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.pos + offset).copied()
    }

    fn advance_char(&mut self) -> Option<char> {
        let ch = self.peek_char()?;
        self.pos += ch.len_utf8();
        if ch == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        Some(ch)
    }

    fn skip_whitespace(&mut self) {
        while let Some(ch) = self.peek_char() {
            if ch.is_whitespace() {
                self.advance_char();
            } else {
                break;
            }
        }
    }

    fn tokenize_all(&mut self) -> Result<Vec<Token>, CqlError> {
        let mut tokens = Vec::new();
        loop {
            self.skip_whitespace();
            let start = self.pos;
            let line = self.line;
            let column = self.column;

            let Some(ch) = self.peek_char() else {
                tokens.push(Token {
                    kind: TokenKind::Eof,
                    span: Span::new(line, column, start, start),
                });
                break;
            };

            let kind = match ch {
                '(' => {
                    self.advance_char();
                    TokenKind::LParen
                }
                ')' => {
                    self.advance_char();
                    TokenKind::RParen
                }
                ',' => {
                    self.advance_char();
                    TokenKind::Comma
                }
                '=' => {
                    self.advance_char();
                    TokenKind::Eq
                }
                '~' => {
                    self.advance_char();
                    TokenKind::Contains
                }
                '!' => {
                    self.advance_char();
                    match self.peek_char() {
                        Some('=') => {
                            self.advance_char();
                            TokenKind::Ne
                        }
                        Some('~') => {
                            self.advance_char();
                            TokenKind::NotContains
                        }
                        _ => {
                            return Err(CqlError::Syntax {
                                line,
                                column,
                                message: "Unexpected '!'; expected '!=', '!~', or 'NOT'".into(),
                            });
                        }
                    }
                }
                '>' => {
                    self.advance_char();
                    if self.peek_char() == Some('=') {
                        self.advance_char();
                        TokenKind::Gte
                    } else {
                        TokenKind::Gt
                    }
                }
                '<' => {
                    self.advance_char();
                    if self.peek_char() == Some('=') {
                        self.advance_char();
                        TokenKind::Lte
                    } else {
                        TokenKind::Lt
                    }
                }
                '"' | '\'' => self.lex_string(ch, line, column)?,
                '+' | '-' => self.lex_signed_number_or_duration(line, column)?,
                c if c.is_ascii_digit() => self.lex_number_duration_or_iso_date(line, column)?,
                c if is_ident_start(c) => self.lex_ident_keyword_or_cf(line, column)?,
                other => {
                    return Err(CqlError::Syntax {
                        line,
                        column,
                        message: format!("Unexpected character '{other}'"),
                    });
                }
            };

            tokens.push(Token {
                kind,
                span: Span::new(line, column, start, self.pos),
            });
        }
        Ok(tokens)
    }

    fn lex_string(&mut self, quote: char, start_line: usize, start_col: usize) -> Result<TokenKind, CqlError> {
        self.advance_char(); // opening quote
        let mut out = String::new();
        loop {
            let Some(ch) = self.advance_char() else {
                return Err(CqlError::Syntax {
                    line: start_line,
                    column: start_col,
                    message: "Unterminated string literal".into(),
                });
            };
            if ch == quote {
                return Ok(TokenKind::String(out));
            }
            if ch == '\\' {
                let Some(esc) = self.advance_char() else {
                    return Err(CqlError::Syntax {
                        line: start_line,
                        column: start_col,
                        message: "Unterminated escape sequence in string literal".into(),
                    });
                };
                match esc {
                    '\\' => out.push('\\'),
                    '"' => out.push('"'),
                    '\'' => out.push('\''),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    other => out.push(other),
                }
            } else {
                out.push(ch);
            }
        }
    }

    fn lex_signed_number_or_duration(&mut self, line: usize, column: usize) -> Result<TokenKind, CqlError> {
        let start = self.pos;
        let sign = self.advance_char().expect("sign char checked");
        if !matches!(self.peek_char(), Some(c) if c.is_ascii_digit()) {
            return Err(CqlError::Syntax {
                line,
                column,
                message: format!("Unexpected '{sign}'; expected a number or relative duration"),
            });
        }
        self.lex_unsigned_number_or_duration(start, line, column, true)
    }

    fn lex_number_duration_or_iso_date(&mut self, line: usize, column: usize) -> Result<TokenKind, CqlError> {
        let start = self.pos;
        // Check for unquoted ISO-8601 date YYYY-MM-DD (optionally YYYY-MM-DDTHH:MM:SSZ)
        if self.looks_like_iso_date() {
            while let Some(c) = self.peek_char() {
                if c.is_ascii_alphanumeric() || matches!(c, '-' | ':' | '+' | '.') {
                    self.advance_char();
                } else {
                    break;
                }
            }
            return Ok(TokenKind::Ident(self.src[start..self.pos].to_string()));
        }
        self.lex_unsigned_number_or_duration(start, line, column, false)
    }

    fn looks_like_iso_date(&self) -> bool {
        let rest = &self.src[self.pos..];
        let b = rest.as_bytes();
        if b.len() < 10 {
            return false;
        }
        b[0..4].iter().all(u8::is_ascii_digit)
            && b[4] == b'-'
            && b[5..7].iter().all(u8::is_ascii_digit)
            && b[7] == b'-'
            && b[8..10].iter().all(u8::is_ascii_digit)
            && !matches!(b.get(10), Some(c) if c.is_ascii_alphanumeric() && *c != b'T' && *c != b't')
    }

    fn lex_unsigned_number_or_duration(
        &mut self,
        start: usize,
        line: usize,
        column: usize,
        has_sign: bool,
    ) -> Result<TokenKind, CqlError> {
        // Consume leading digits
        while matches!(self.peek_char(), Some(c) if c.is_ascii_digit()) {
            self.advance_char();
        }

        // Check if followed by duration unit(s) like -7d, +2w, 30m, -1w2d
        if matches!(self.peek_char(), Some(c) if is_duration_unit(c)) {
            while let Some(unit) = self.peek_char() {
                if !is_duration_unit(unit) {
                    break;
                }
                self.advance_char();
                // Allow compound duration segments such as 1w2d or 2h30m
                if matches!(self.peek_char(), Some(c) if c.is_ascii_digit()) {
                    while matches!(self.peek_char(), Some(c) if c.is_ascii_digit()) {
                        self.advance_char();
                    }
                    if !matches!(self.peek_char(), Some(c) if is_duration_unit(c)) {
                        return Err(CqlError::Syntax {
                            line,
                            column,
                            message: format!("Invalid duration literal '{}'", &self.src[start..self.pos]),
                        });
                    }
                } else {
                    break;
                }
            }
            if matches!(self.peek_char(), Some(c) if c.is_ascii_alphabetic() || c == '_') {
                return Err(CqlError::Syntax {
                    line,
                    column,
                    message: format!("Invalid duration literal starting at '{}'", &self.src[start..self.pos]),
                });
            }
            return Ok(TokenKind::Duration(self.src[start..self.pos].to_string()));
        }

        // Check optional fractional part
        let mut is_float = false;
        if self.peek_char() == Some('.') && self.peek_byte_at(1).is_some_and(|b| b.is_ascii_digit()) {
            is_float = true;
            self.advance_char(); // '.'
            while matches!(self.peek_char(), Some(c) if c.is_ascii_digit()) {
                self.advance_char();
            }
        }

        if matches!(self.peek_char(), Some(c) if c.is_ascii_alphabetic() || c == '_') {
            let prefix = if has_sign { "signed number" } else { "number" };
            return Err(CqlError::Syntax {
                line,
                column,
                message: format!("Invalid {prefix} literal '{}'", &self.src[start..self.pos]),
            });
        }

        let raw = &self.src[start..self.pos];
        if is_float {
            let val = raw.parse::<f64>().map_err(|_| CqlError::Syntax {
                line,
                column,
                message: format!("Invalid float literal '{raw}'"),
            })?;
            Ok(TokenKind::Float(val))
        } else {
            let val = raw.parse::<i64>().map_err(|_| CqlError::Syntax {
                line,
                column,
                message: format!("Invalid integer literal '{raw}'"),
            })?;
            Ok(TokenKind::Int(val))
        }
    }

    fn lex_ident_keyword_or_cf(&mut self, line: usize, column: usize) -> Result<TokenKind, CqlError> {
        let start = self.pos;

        // Check cf[123] custom field syntax (case-insensitive `cf` followed by `[`)
        if self.src[self.pos..].len() >= 3
            && self.src[self.pos..self.pos + 2].eq_ignore_ascii_case("cf")
            && self.bytes.get(self.pos + 2) == Some(&b'[')
        {
            self.advance_char(); // c
            self.advance_char(); // f
            self.advance_char(); // [
            while matches!(self.peek_char(), Some(c) if c.is_whitespace() && c != '\n') {
                self.advance_char();
            }
            let num_start = self.pos;
            while matches!(self.peek_char(), Some(c) if c.is_ascii_digit()) {
                self.advance_char();
            }
            let num_end = self.pos;
            while matches!(self.peek_char(), Some(c) if c.is_whitespace() && c != '\n') {
                self.advance_char();
            }
            if self.peek_char() != Some(']') || num_start == num_end {
                return Err(CqlError::Syntax {
                    line,
                    column,
                    message: "Invalid custom field reference; expected cf[<numeric_id>]".into(),
                });
            }
            self.advance_char(); // ]
            let id_str = &self.src[num_start..num_end];
            let id = id_str.parse::<u64>().map_err(|_| CqlError::Syntax {
                line,
                column,
                message: format!("Invalid custom field ID '{id_str}'"),
            })?;
            return Ok(TokenKind::CustomField(id));
        }

        while let Some(c) = self.peek_char() {
            if is_ident_continue(c) {
                self.advance_char();
            } else {
                break;
            }
        }

        let word = &self.src[start..self.pos];
        if let Some(kw) = Keyword::from_ident(word) {
            Ok(TokenKind::Keyword(kw))
        } else {
            Ok(TokenKind::Ident(word.to_string()))
        }
    }
}

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '@'
}

fn is_ident_continue(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '@')
}

fn is_duration_unit(c: char) -> bool {
    matches!(c, 'm' | 'h' | 'd' | 'w' | 'M' | 'y')
}
