//! Expression parsing and evaluation for the assembler.

use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    Number(i64),
    Symbol(String),
    /// The current location counter.
    Current,
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Negate,
    Positive,
    LowByte,
    HighByte,
    Complement,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    And,
    Or,
    Xor,
    ShiftLeft,
    ShiftRight,
}

/// Evaluate an expression. `Ok(None)` means it references a symbol that is not
/// known yet, which happens during the first assembly pass.
pub fn eval(
    expr: &Expr,
    symbols: &BTreeMap<String, i64>,
    location: u16,
) -> Result<Option<i64>, String> {
    match expr {
        Expr::Number(value) => Ok(Some(*value)),
        Expr::Symbol(name) => Ok(symbols.get(name).copied()),
        Expr::Current => Ok(Some(location as i64)),
        Expr::Unary(op, operand) => {
            let Some(value) = eval(operand, symbols, location)? else {
                return Ok(None);
            };
            let value = match op {
                UnOp::Negate => -value,
                UnOp::Positive => value,
                UnOp::LowByte => value & 0xFF,
                UnOp::HighByte => (value >> 8) & 0xFF,
                UnOp::Complement => !value,
            };
            Ok(Some(value))
        }
        Expr::Binary(op, left, right) => {
            let Some(left) = eval(left, symbols, location)? else {
                return Ok(None);
            };
            let Some(right) = eval(right, symbols, location)? else {
                return Ok(None);
            };
            let value = match op {
                BinOp::Add => left + right,
                BinOp::Subtract => left - right,
                BinOp::Multiply => left * right,
                BinOp::Divide => {
                    if right == 0 {
                        return Err("division by zero".to_string());
                    }
                    left / right
                }
                BinOp::And => left & right,
                BinOp::Or => left | right,
                BinOp::Xor => left ^ right,
                BinOp::ShiftLeft => left << right,
                BinOp::ShiftRight => left >> right,
            };
            Ok(Some(value))
        }
    }
}

pub fn parse(source: &str) -> Result<Expr, String> {
    let mut parser = Parser::new(source)?;
    let expr = parser.parse_or()?;
    if !parser.at_end() {
        return Err("unexpected trailing characters in expression".to_string());
    }
    Ok(expr)
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Number(i64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Ampersand,
    Pipe,
    Caret,
    ShiftLeft,
    ShiftRight,
    Less,
    Greater,
    Tilde,
    LParen,
    RParen,
    Dot,
}

impl Token {
    fn describe(&self) -> String {
        match self {
            Token::Number(value) => format!("number {value}"),
            Token::Ident(name) => format!("symbol {name}"),
            Token::Plus => "'+'".to_string(),
            Token::Minus => "'-'".to_string(),
            Token::Star => "'*'".to_string(),
            Token::Slash => "'/'".to_string(),
            Token::Ampersand => "'&'".to_string(),
            Token::Pipe => "'|'".to_string(),
            Token::Caret => "'^'".to_string(),
            Token::ShiftLeft => "'<<'".to_string(),
            Token::ShiftRight => "'>>'".to_string(),
            Token::Less => "'<'".to_string(),
            Token::Greater => "'>'".to_string(),
            Token::Tilde => "'~'".to_string(),
            Token::LParen => "'('".to_string(),
            Token::RParen => "')'".to_string(),
            Token::Dot => "'.'".to_string(),
        }
    }
}

struct Parser {
    tokens: Vec<Token>,
    position: usize,
}

impl Parser {
    fn new(source: &str) -> Result<Self, String> {
        Ok(Self {
            tokens: tokenize(source)?,
            position: 0,
        })
    }

    fn at_end(&self) -> bool {
        self.position >= self.tokens.len()
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.position)
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.position).cloned();
        if token.is_some() {
            self.position += 1;
        }
        token
    }

    fn expect(&mut self, expected: Token) -> Result<(), String> {
        match self.next() {
            Some(token) if token == expected => Ok(()),
            Some(token) => Err(format!(
                "expected {}, found {}",
                expected.describe(),
                token.describe()
            )),
            None => Err(format!("expected {}", expected.describe())),
        }
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_xor()?;
        while matches!(self.peek(), Some(Token::Pipe)) {
            self.next();
            let right = self.parse_xor()?;
            left = Expr::Binary(BinOp::Or, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_xor(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_and()?;
        while matches!(self.peek(), Some(Token::Caret)) {
            self.next();
            let right = self.parse_and()?;
            left = Expr::Binary(BinOp::Xor, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_shift()?;
        while matches!(self.peek(), Some(Token::Ampersand)) {
            self.next();
            let right = self.parse_shift()?;
            left = Expr::Binary(BinOp::And, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_shift(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_additive()?;
        loop {
            let op = match self.peek() {
                Some(Token::ShiftLeft) => BinOp::ShiftLeft,
                Some(Token::ShiftRight) => BinOp::ShiftRight,
                _ => break,
            };
            self.next();
            let right = self.parse_additive()?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_additive(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_multiplicative()?;
        loop {
            let op = match self.peek() {
                Some(Token::Plus) => BinOp::Add,
                Some(Token::Minus) => BinOp::Subtract,
                _ => break,
            };
            self.next();
            let right = self.parse_multiplicative()?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_multiplicative(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Some(Token::Star) => BinOp::Multiply,
                Some(Token::Slash) => BinOp::Divide,
                _ => break,
            };
            self.next();
            let right = self.parse_unary()?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        let op = match self.peek() {
            Some(Token::Minus) => Some(UnOp::Negate),
            Some(Token::Plus) => Some(UnOp::Positive),
            Some(Token::Less) => Some(UnOp::LowByte),
            Some(Token::Greater) => Some(UnOp::HighByte),
            Some(Token::Tilde) => Some(UnOp::Complement),
            _ => None,
        };
        if let Some(op) = op {
            self.next();
            let operand = self.parse_unary()?;
            Ok(Expr::Unary(op, Box::new(operand)))
        } else {
            self.parse_primary()
        }
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        match self.next() {
            Some(Token::Number(value)) => Ok(Expr::Number(value)),
            Some(Token::Ident(name)) => Ok(Expr::Symbol(name)),
            Some(Token::Dot) => Ok(Expr::Current),
            Some(Token::LParen) => {
                let expr = self.parse_or()?;
                self.expect(Token::RParen)?;
                Ok(expr)
            }
            Some(Token::RParen) => Err("unexpected ')'".to_string()),
            Some(token) => Err(format!("unexpected {}", token.describe())),
            None => Err("expected an expression".to_string()),
        }
    }
}

fn tokenize(source: &str) -> Result<Vec<Token>, String> {
    let bytes = source.as_bytes();
    let mut tokens = Vec::new();
    let mut index = 0;

    while index < bytes.len() {
        let byte = bytes[index];
        match byte {
            b' ' | b'\t' | b'\r' | b'\n' => index += 1,
            b'+' => {
                tokens.push(Token::Plus);
                index += 1;
            }
            b'-' => {
                tokens.push(Token::Minus);
                index += 1;
            }
            b'*' => {
                tokens.push(Token::Star);
                index += 1;
            }
            b'/' => {
                tokens.push(Token::Slash);
                index += 1;
            }
            b'&' => {
                tokens.push(Token::Ampersand);
                index += 1;
            }
            b'|' => {
                tokens.push(Token::Pipe);
                index += 1;
            }
            b'^' => {
                tokens.push(Token::Caret);
                index += 1;
            }
            b'~' => {
                tokens.push(Token::Tilde);
                index += 1;
            }
            b'(' => {
                tokens.push(Token::LParen);
                index += 1;
            }
            b')' => {
                tokens.push(Token::RParen);
                index += 1;
            }
            b'.' => {
                tokens.push(Token::Dot);
                index += 1;
            }
            b'<' => {
                if bytes.get(index + 1) == Some(&b'<') {
                    tokens.push(Token::ShiftLeft);
                    index += 2;
                } else {
                    tokens.push(Token::Less);
                    index += 1;
                }
            }
            b'>' => {
                if bytes.get(index + 1) == Some(&b'>') {
                    tokens.push(Token::ShiftRight);
                    index += 2;
                } else {
                    tokens.push(Token::Greater);
                    index += 1;
                }
            }
            b'$' => {
                let start = index + 1;
                let end = scan_digits(bytes, start, 16);
                if end == start {
                    return Err("expected hexadecimal digits after '$'".to_string());
                }
                let value = i64::from_str_radix(&source[start..end], 16)
                    .map_err(|_| "invalid hexadecimal number".to_string())?;
                tokens.push(Token::Number(value));
                index = end;
            }
            b'%' => {
                let start = index + 1;
                let end = scan_digits(bytes, start, 2);
                if end == start {
                    return Err("expected binary digits after '%'".to_string());
                }
                let value = i64::from_str_radix(&source[start..end], 2)
                    .map_err(|_| "invalid binary number".to_string())?;
                tokens.push(Token::Number(value));
                index = end;
            }
            b'\'' => {
                let (value, end) = parse_char_literal(source, index)?;
                tokens.push(Token::Number(value as i64));
                index = end;
            }
            b'0'..=b'9' => {
                let (value, end) = parse_number(source, index)?;
                tokens.push(Token::Number(value));
                index = end;
            }
            _ if is_ident_start(byte) => {
                let start = index;
                index += 1;
                while index < bytes.len() && is_ident_continue(bytes[index]) {
                    index += 1;
                }
                tokens.push(Token::Ident(source[start..index].to_string()));
            }
            _ => {
                return Err(format!(
                    "unexpected character '{}' in expression",
                    source[index..].chars().next().unwrap_or('?')
                ));
            }
        }
    }

    Ok(tokens)
}

fn parse_number(source: &str, start: usize) -> Result<(i64, usize), String> {
    let bytes = source.as_bytes();
    if bytes.get(start) == Some(&b'0') {
        match bytes.get(start + 1) {
            Some(b'x') | Some(b'X') => {
                let digits_start = start + 2;
                let end = scan_digits(bytes, digits_start, 16);
                if end == digits_start {
                    return Err("expected hexadecimal digits after 0x".to_string());
                }
                let value = i64::from_str_radix(&source[digits_start..end], 16)
                    .map_err(|_| "invalid hexadecimal number".to_string())?;
                return Ok((value, end));
            }
            Some(b'b') | Some(b'B') => {
                let digits_start = start + 2;
                let end = scan_digits(bytes, digits_start, 2);
                if end == digits_start {
                    return Err("expected binary digits after 0b".to_string());
                }
                let value = i64::from_str_radix(&source[digits_start..end], 2)
                    .map_err(|_| "invalid binary number".to_string())?;
                return Ok((value, end));
            }
            _ => {}
        }
    }

    let end = scan_digits(bytes, start, 10);
    let value = source[start..end]
        .parse::<i64>()
        .map_err(|_| "invalid decimal number".to_string())?;
    Ok((value, end))
}

fn scan_digits(bytes: &[u8], start: usize, radix: u32) -> usize {
    let mut end = start;
    while end < bytes.len() && (bytes[end] as char).is_digit(radix) {
        end += 1;
    }
    end
}

fn parse_char_literal(source: &str, start: usize) -> Result<(u8, usize), String> {
    let bytes = source.as_bytes();
    let first = *bytes
        .get(start + 1)
        .ok_or_else(|| "unterminated character literal".to_string())?;

    let (value, close) = if first == b'\\' {
        let escaped = *bytes
            .get(start + 2)
            .ok_or_else(|| "unterminated character escape".to_string())?;
        let value = match escaped {
            b'n' => b'\n',
            b'r' => b'\r',
            b't' => b'\t',
            b'0' => 0,
            b'\\' => b'\\',
            b'\'' => b'\'',
            b'"' => b'"',
            other => {
                return Err(format!("unsupported escape '\\{}'", other as char));
            }
        };
        (value, start + 3)
    } else {
        (first, start + 2)
    };

    if bytes.get(close) != Some(&b'\'') {
        return Err("unterminated character literal".to_string());
    }
    Ok((value, close + 1))
}

pub fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

pub fn is_ident_continue(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

pub fn is_identifier(source: &str) -> bool {
    let bytes = source.as_bytes();
    !bytes.is_empty()
        && is_ident_start(bytes[0])
        && bytes[1..].iter().copied().all(is_ident_continue)
}

/// Parse a quoted string, returning its raw bytes. Supports the same escapes
/// as character literals.
pub fn parse_string(source: &str) -> Result<Vec<u8>, String> {
    let source = source.trim();
    if !source.starts_with('"') || !source.ends_with('"') || source.len() < 2 {
        return Err("expected a quoted string".to_string());
    }

    let inner = &source[1..source.len() - 1];
    let mut bytes = Vec::with_capacity(inner.len());
    let mut chars = inner.bytes();
    while let Some(byte) = chars.next() {
        if byte == b'\\' {
            let escaped = chars
                .next()
                .ok_or_else(|| "unterminated string escape".to_string())?;
            bytes.push(match escaped {
                b'n' => b'\n',
                b'r' => b'\r',
                b't' => b'\t',
                b'0' => 0,
                b'\\' => b'\\',
                b'\'' => b'\'',
                b'"' => b'"',
                other => return Err(format!("unsupported escape '\\{}'", other as char)),
            });
        } else {
            bytes.push(byte);
        }
    }
    Ok(bytes)
}
