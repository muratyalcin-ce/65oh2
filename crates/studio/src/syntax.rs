//! Lightweight syntax highlighting for 6502 assembly.
//!
//! The highlighter returns contiguous spans covering the whole line, so each
//! span can be turned directly into a GPUI text run.

use std::ops::Range;

use mos6502::Mnemonic;

use crate::theme;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    pub color: u32,
}

pub fn highlight_line(line: &str) -> Vec<Span> {
    if line.trim_start().starts_with('*') {
        return if line.is_empty() {
            Vec::new()
        } else {
            vec![Span {
                range: 0..line.len(),
                color: theme::SYNTAX_COMMENT,
            }]
        };
    }

    let bytes = line.as_bytes();
    let mut spans = Vec::new();
    let mut index = 0;
    let mut first_token = true;

    while index < bytes.len() {
        let byte = bytes[index];
        match byte {
            b' ' | b'\t' | b'\r' => {
                let start = index;
                while index < bytes.len() && matches!(bytes[index], b' ' | b'\t' | b'\r') {
                    index += 1;
                }
                push(&mut spans, start, index, theme::SYNTAX_PUNCT);
            }
            b';' => {
                push(&mut spans, index, line.len(), theme::SYNTAX_COMMENT);
                index = line.len();
            }
            b'"' | b'\'' => {
                let start = index;
                index = scan_quoted(line, index, byte);
                push(&mut spans, start, index, theme::SYNTAX_STRING);
            }
            b'$' => {
                let start = index;
                index += 1;
                while index < bytes.len() && bytes[index].is_ascii_hexdigit() {
                    index += 1;
                }
                push(&mut spans, start, index, theme::SYNTAX_NUMBER);
            }
            b'%' => {
                let start = index;
                index += 1;
                while index < bytes.len() && matches!(bytes[index], b'0' | b'1') {
                    index += 1;
                }
                push(&mut spans, start, index, theme::SYNTAX_NUMBER);
            }
            b'0'..=b'9' => {
                let start = index;
                index = scan_number(line, index);
                push(&mut spans, start, index, theme::SYNTAX_NUMBER);
            }
            b'.' if index + 1 < bytes.len() && is_ident_start(bytes[index + 1]) => {
                let start = index;
                index += 1;
                while index < bytes.len() && is_ident_continue(bytes[index]) {
                    index += 1;
                }
                push(&mut spans, start, index, theme::SYNTAX_DIRECTIVE);
                first_token = false;
            }
            _ if is_ident_start(byte) => {
                let start = index;
                index += 1;
                while index < bytes.len() && is_ident_continue(bytes[index]) {
                    index += 1;
                }
                let word = &line[start..index];

                if index < bytes.len() && bytes[index] == b':' {
                    push(&mut spans, start, index, theme::SYNTAX_LABEL);
                    push(&mut spans, index, index + 1, theme::SYNTAX_PUNCT);
                    index += 1;
                    continue;
                }

                if first_token {
                    first_token = false;
                    let assignment = line[index..]
                        .chars()
                        .find(|character| !character.is_whitespace())
                        == Some('=');
                    if assignment {
                        push(&mut spans, start, index, theme::SYNTAX_LABEL);
                    } else if Mnemonic::parse(word).is_some() {
                        push(&mut spans, start, index, theme::SYNTAX_MNEMONIC);
                    } else {
                        push(&mut spans, start, index, theme::SYNTAX_ERROR);
                    }
                } else if word.len() == 1
                    && matches!(word.as_bytes()[0].to_ascii_uppercase(), b'A' | b'X' | b'Y')
                {
                    push(&mut spans, start, index, theme::SYNTAX_REGISTER);
                } else {
                    push(&mut spans, start, index, theme::SYNTAX_SYMBOL);
                }
            }
            _ => {
                let start = index;
                index += char_len(line, index);
                push(&mut spans, start, index, theme::SYNTAX_PUNCT);
            }
        }
    }

    spans
}

fn push(spans: &mut Vec<Span>, start: usize, end: usize, color: u32) {
    if start >= end {
        return;
    }
    if let Some(last) = spans.last_mut()
        && last.color == color
        && last.range.end == start
    {
        last.range.end = end;
        return;
    }
    spans.push(Span {
        range: start..end,
        color,
    });
}

fn scan_quoted(line: &str, start: usize, quote: u8) -> usize {
    let bytes = line.as_bytes();
    let mut index = start + 1;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index = (index + 2).min(bytes.len()),
            byte if byte == quote => return index + 1,
            _ => index += char_len(line, index),
        }
    }
    bytes.len()
}

fn scan_number(line: &str, start: usize) -> usize {
    let bytes = line.as_bytes();
    if bytes[start] == b'0' && start + 1 < bytes.len() && matches!(bytes[start + 1], b'x' | b'X') {
        let mut index = start + 2;
        while index < bytes.len() && bytes[index].is_ascii_hexdigit() {
            index += 1;
        }
        return index;
    }

    let mut index = start;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    index
}

fn char_len(line: &str, index: usize) -> usize {
    line[index..]
        .chars()
        .next()
        .map(char::len_utf8)
        .unwrap_or(1)
}

fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn is_ident_continue(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_covered(line: &str) {
        let spans = highlight_line(line);
        if line.is_empty() {
            assert!(spans.is_empty());
            return;
        }
        assert_eq!(spans.first().unwrap().range.start, 0);
        assert_eq!(spans.last().unwrap().range.end, line.len());
        for pair in spans.windows(2) {
            assert_eq!(pair[0].range.end, pair[1].range.start);
        }
    }

    fn color_at(line: &str, needle: &str) -> u32 {
        let index = line.find(needle).expect("needle exists");
        highlight_line(line)
            .into_iter()
            .find(|span| span.range.start <= index && index < span.range.end)
            .expect("needle is covered")
            .color
    }

    #[test]
    fn spans_cover_supported_lines() {
        for line in [
            "",
            "; comment",
            "start:",
            "  lda #$10",
            ".byte \"Hi\", 'A'",
            "base = $20",
            "* whole-line comment",
            "  lda message,x ; trailing",
            "  lda unicode_é ; comment with é",
        ] {
            assert_covered(line);
        }
    }

    #[test]
    fn colors_instructions_and_operands() {
        let line = "  lda message,x ; load";
        assert_eq!(color_at(line, "lda"), theme::SYNTAX_MNEMONIC);
        assert_eq!(color_at(line, "message"), theme::SYNTAX_SYMBOL);
        assert_eq!(color_at(line, "x"), theme::SYNTAX_REGISTER);
        assert_eq!(color_at(line, "; load"), theme::SYNTAX_COMMENT);
        assert_eq!(color_at("  lda #$10", "$10"), theme::SYNTAX_NUMBER);
    }

    #[test]
    fn colors_directives_labels_and_strings() {
        let line = ".byte \"Hi\", 'A'";
        assert_eq!(color_at(line, ".byte"), theme::SYNTAX_DIRECTIVE);
        assert_eq!(color_at(line, "\"Hi\""), theme::SYNTAX_STRING);
        assert_eq!(color_at(line, "'A'"), theme::SYNTAX_STRING);

        let line = "start: lda #$10";
        assert_eq!(color_at(line, "start"), theme::SYNTAX_LABEL);

        let line = "base = $20";
        assert_eq!(color_at(line, "base"), theme::SYNTAX_LABEL);
    }

    #[test]
    fn flags_unknown_mnemonics() {
        let line = "  loda #1";
        assert_eq!(color_at(line, "loda"), theme::SYNTAX_ERROR);
        assert_eq!(color_at("  lda #$FF", "$FF"), theme::SYNTAX_NUMBER);
    }
}
