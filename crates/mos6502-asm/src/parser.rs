//! Line-level parsing into labels, instructions and assembler directives.

use crate::AsmError;
use crate::expr::{self, Expr};

#[derive(Clone, Debug)]
pub(crate) struct ParsedLine {
    pub line: usize,
    pub label: Option<String>,
    pub item: ParsedItem,
}

#[derive(Clone, Debug)]
pub(crate) enum ParsedItem {
    Empty,
    Instruction { mnemonic: String, operand: String },
    Org(Expr),
    Align(Expr),
    Entry(Expr),
    Byte(Vec<DataValue>),
    Word(Vec<Expr>),
    Text { bytes: Vec<u8>, nul: bool },
    Fill { count: Expr, value: Option<Expr> },
    Equ { name: String, value: Expr },
}

#[derive(Clone, Debug)]
pub(crate) enum DataValue {
    Expr(Expr),
    Bytes(Vec<u8>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Index {
    X,
    Y,
}

#[derive(Clone, Debug)]
pub(crate) enum Operand {
    None,
    Accumulator,
    Immediate(Expr),
    Direct {
        expr: Expr,
        index: Option<Index>,
    },
    Indirect {
        expr: Expr,
        inner_index: Option<Index>,
        outer_y: bool,
    },
}

pub(crate) fn parse_source(source: &str) -> Result<Vec<ParsedLine>, Vec<AsmError>> {
    let mut lines = Vec::new();
    let mut errors = Vec::new();

    for (index, raw) in source.lines().enumerate() {
        let line_number = index + 1;
        match parse_line(raw, line_number) {
            Ok(parsed) => lines.push(parsed),
            Err(error) => errors.push(error),
        }
    }

    if errors.is_empty() {
        Ok(lines)
    } else {
        Err(errors)
    }
}

fn parse_line(raw: &str, line: usize) -> Result<ParsedLine, AsmError> {
    let stripped = strip_comment(raw);
    let mut rest = stripped.trim();

    if rest.starts_with('*') {
        return Ok(ParsedLine {
            line,
            label: None,
            item: ParsedItem::Empty,
        });
    }

    let mut label = None;
    if let Some(colon) = rest.find(':') {
        let candidate = rest[..colon].trim();
        if expr::is_identifier(candidate) {
            label = Some(candidate.to_string());
            rest = rest[colon + 1..].trim();
        }
    }

    if rest.is_empty() {
        return Ok(ParsedLine {
            line,
            label,
            item: ParsedItem::Empty,
        });
    }

    let item = if let Some(directive) = rest.strip_prefix('.') {
        parse_directive(directive, line)?
    } else if let Some((name, value)) = parse_assignment(rest) {
        ParsedItem::Equ {
            name,
            value: parse_expr(value, line)?,
        }
    } else {
        parse_instruction(rest, line)?
    };

    Ok(ParsedLine { line, label, item })
}

fn parse_instruction(rest: &str, line: usize) -> Result<ParsedItem, AsmError> {
    let mut parts = rest.splitn(2, char::is_whitespace);
    let mnemonic = parts.next().unwrap_or_default();
    let operand = parts.next().unwrap_or("").trim();

    if mnemonic.is_empty() {
        return Err(AsmError::new(line, "expected an instruction"));
    }
    if crate::Mnemonic::parse(mnemonic).is_none() {
        return Err(AsmError::new(
            line,
            format!("unknown instruction '{mnemonic}'"),
        ));
    }

    Ok(ParsedItem::Instruction {
        mnemonic: mnemonic.to_string(),
        operand: operand.to_string(),
    })
}

fn parse_directive(directive: &str, line: usize) -> Result<ParsedItem, AsmError> {
    let mut parts = directive.splitn(2, char::is_whitespace);
    let name = parts.next().unwrap_or_default();
    let args = parts.next().unwrap_or("").trim();

    match name.to_ascii_lowercase().as_str() {
        "org" => Ok(ParsedItem::Org(parse_expr(args, line)?)),
        "align" => Ok(ParsedItem::Align(parse_expr(args, line)?)),
        "entry" | "run" => Ok(ParsedItem::Entry(parse_expr(args, line)?)),
        "byte" | "db" => {
            let values = parse_data_values(args, line)?;
            if values.is_empty() {
                return Err(AsmError::new(line, ".byte requires at least one value"));
            }
            Ok(ParsedItem::Byte(values))
        }
        "word" | "dw" => {
            let values = parse_expr_list(args, line)?;
            if values.is_empty() {
                return Err(AsmError::new(line, ".word requires at least one value"));
            }
            Ok(ParsedItem::Word(values))
        }
        "ascii" => Ok(ParsedItem::Text {
            bytes: parse_string_list(args, line)?,
            nul: false,
        }),
        "asciiz" | "text" => Ok(ParsedItem::Text {
            bytes: parse_string_list(args, line)?,
            nul: true,
        }),
        "fill" => {
            let args = split_args(args).map_err(|message| AsmError::new(line, message))?;
            if args.is_empty() || args.len() > 2 {
                return Err(AsmError::new(
                    line,
                    ".fill expects a count and an optional byte value",
                ));
            }
            let count = parse_expr(&args[0], line)?;
            let value = args
                .get(1)
                .map(|value| parse_expr(value, line))
                .transpose()?;
            Ok(ParsedItem::Fill { count, value })
        }
        "equ" => {
            let args = split_args(args).map_err(|message| AsmError::new(line, message))?;
            if args.is_empty() || args.len() > 2 {
                return Err(AsmError::new(line, ".equ expects a name and a value"));
            }
            let name = args[0].trim().trim_end_matches('=').trim();
            if !expr::is_identifier(name) {
                return Err(AsmError::new(
                    line,
                    format!("'{name}' is not a valid constant name"),
                ));
            }
            let value = if args.len() == 2 {
                args[1].as_str()
            } else {
                ""
            };
            if value.trim().is_empty() {
                return Err(AsmError::new(line, ".equ expects a value"));
            }
            Ok(ParsedItem::Equ {
                name: name.to_string(),
                value: parse_expr(value, line)?,
            })
        }
        other => Err(AsmError::new(line, format!("unknown directive '.{other}'"))),
    }
}

fn parse_assignment(rest: &str) -> Option<(String, &str)> {
    let (name, value) = rest.split_once('=')?;
    let name = name.trim();
    if expr::is_identifier(name) {
        Some((name.to_string(), value.trim()))
    } else {
        None
    }
}

pub(crate) fn parse_expr(source: &str, line: usize) -> Result<Expr, AsmError> {
    expr::parse(source).map_err(|message| AsmError::new(line, message))
}

fn parse_expr_list(source: &str, line: usize) -> Result<Vec<Expr>, AsmError> {
    let args = split_args(source).map_err(|message| AsmError::new(line, message))?;
    args.iter()
        .map(|value| {
            if value.is_empty() {
                Err(AsmError::new(line, "missing value in list"))
            } else {
                parse_expr(value, line)
            }
        })
        .collect()
}

fn parse_data_values(source: &str, line: usize) -> Result<Vec<DataValue>, AsmError> {
    let args = split_args(source).map_err(|message| AsmError::new(line, message))?;
    let mut values = Vec::new();
    for arg in &args {
        if arg.is_empty() {
            return Err(AsmError::new(line, "missing value in list"));
        }
        if arg.starts_with('"') {
            let bytes = expr::parse_string(arg).map_err(|message| AsmError::new(line, message))?;
            values.push(DataValue::Bytes(bytes));
        } else {
            values.push(DataValue::Expr(parse_expr(arg, line)?));
        }
    }
    Ok(values)
}

fn parse_string_list(source: &str, line: usize) -> Result<Vec<u8>, AsmError> {
    let args = split_args(source).map_err(|message| AsmError::new(line, message))?;
    if args.is_empty() {
        return Err(AsmError::new(line, "expected a quoted string"));
    }
    let mut bytes = Vec::new();
    for arg in &args {
        let mut string = expr::parse_string(arg).map_err(|message| AsmError::new(line, message))?;
        bytes.append(&mut string);
    }
    Ok(bytes)
}

pub(crate) fn parse_operand(source: &str, line: usize) -> Result<Operand, AsmError> {
    let source = source.trim();
    if source.is_empty() {
        return Ok(Operand::None);
    }
    if source.eq_ignore_ascii_case("a") {
        return Ok(Operand::Accumulator);
    }
    if let Some(immediate) = source.strip_prefix('#') {
        return Ok(Operand::Immediate(parse_expr(immediate, line)?));
    }
    if source.starts_with('(') {
        let (inner, after) =
            split_parenthesized(source).map_err(|message| AsmError::new(line, message))?;
        let parts = split_args(inner).map_err(|message| AsmError::new(line, message))?;
        if parts.is_empty() {
            return Err(AsmError::new(line, "empty indirect operand"));
        }
        if parts.len() > 2 {
            return Err(AsmError::new(line, "malformed indirect operand"));
        }
        let value = parse_expr(&parts[0], line)?;
        let inner_index = match parts.get(1) {
            Some(index) => Some(parse_index(index, line)?),
            None => None,
        };

        let after = after.trim();
        let outer_y = if after.is_empty() {
            false
        } else if let Some(suffix) = after.strip_prefix(',') {
            if !suffix.trim().eq_ignore_ascii_case("y") {
                return Err(AsmError::new(
                    line,
                    "only ,Y may follow an indirect operand",
                ));
            }
            true
        } else {
            return Err(AsmError::new(
                line,
                "unexpected text after indirect operand",
            ));
        };

        if inner_index == Some(Index::Y) {
            return Err(AsmError::new(
                line,
                "(operand,Y) is not a 6502 addressing mode",
            ));
        }
        if inner_index.is_some() && outer_y {
            return Err(AsmError::new(
                line,
                "cannot combine ,X inside and ,Y outside parentheses",
            ));
        }

        return Ok(Operand::Indirect {
            expr: value,
            inner_index,
            outer_y,
        });
    }

    let parts = split_args(source).map_err(|message| AsmError::new(line, message))?;
    if parts.len() > 2 {
        return Err(AsmError::new(line, "malformed operand"));
    }
    let value = parse_expr(parts.first().map(String::as_str).unwrap_or(""), line)?;
    let index = match parts.get(1) {
        Some(index) => Some(parse_index(index, line)?),
        None => None,
    };
    Ok(Operand::Direct { expr: value, index })
}

fn parse_index(source: &str, line: usize) -> Result<Index, AsmError> {
    if source.trim().eq_ignore_ascii_case("x") {
        Ok(Index::X)
    } else if source.trim().eq_ignore_ascii_case("y") {
        Ok(Index::Y)
    } else {
        Err(AsmError::new(
            line,
            format!("expected X or Y, found '{}'", source.trim()),
        ))
    }
}

/// Split `source` at top-level commas.
fn split_args(source: &str) -> Result<Vec<String>, String> {
    if source.trim().is_empty() {
        return Ok(Vec::new());
    }

    let mut args = Vec::new();
    let mut start = 0;
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;

    for (index, ch) in source.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '(' | '[' => depth += 1,
            ')' | ']' => {
                depth = depth.checked_sub(1).ok_or("unbalanced ')'")?;
            }
            ',' if depth == 0 => {
                args.push(source[start..index].trim().to_string());
                start = index + 1;
            }
            _ => {}
        }
    }

    if in_string {
        return Err("unterminated string".to_string());
    }
    if depth != 0 {
        return Err("unbalanced ')'".to_string());
    }
    args.push(source[start..].trim().to_string());
    Ok(args)
}

/// Split `(inner)rest` and return `(inner, rest)`.
fn split_parenthesized(source: &str) -> Result<(&str, &str), String> {
    let mut depth = 0usize;
    for (index, ch) in source.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Ok((&source[1..index], &source[index + 1..]));
                }
            }
            _ => {}
        }
    }
    Err("unterminated '(' in operand".to_string())
}

fn strip_comment(source: &str) -> &str {
    let mut in_string = false;
    let mut escaped = false;
    for (index, ch) in source.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
        } else if ch == '"' {
            in_string = true;
        } else if ch == ';' {
            return &source[..index];
        }
    }
    source
}
