//! A small two-pass assembler for the official 6502 instruction set.
//!
//! Supported syntax:
//!
//! ```text
//! ; comment
//! label:
//!         .org $0600
//!         lda #$42
//!         sta $0200
//!         bne label
//! message:
//!         .asciiz "Hello"
//!         .byte $01, $02, %1010
//!         .word message
//!         .fill 8, $EA
//! ```
//!
//! Expressions support `$FF`/`0xFF` hex, `%1010`/`0b1010` binary, decimal,
//! character literals, labels, `<`/`>` lo/hi byte operators, parentheses and
//! the usual arithmetic and bitwise operators. `.` is the location counter.

mod expr;
mod parser;

use std::collections::BTreeMap;
use std::fmt;

use mos6502::opcodes::opcode_for as lookup_opcode;
pub use mos6502::{AddressMode, Mnemonic, opcode_for};

use expr::Expr;
use parser::{DataValue, Index, Operand, ParsedItem};

/// The address the assembler starts at when no `.org` is given.
pub const DEFAULT_ORIGIN: u16 = 0x0600;

/// A problem found while assembling, with a 1-based source line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AsmError {
    pub line: usize,
    pub message: String,
}

impl AsmError {
    pub fn new(line: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            message: message.into(),
        }
    }
}

impl fmt::Display for AsmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for AsmError {}

/// A contiguous block of output bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub address: u16,
    pub bytes: Vec<u8>,
}

impl Segment {
    pub fn end(&self) -> u32 {
        self.address as u32 + self.bytes.len() as u32
    }
}

/// Maps an emitted address range back to a source line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceMapping {
    pub line: usize,
    pub address: u16,
    pub len: u16,
}

/// The result of a successful assembly.
#[derive(Clone, Debug)]
pub struct Program {
    pub segments: Vec<Segment>,
    /// Labels and constants. Addresses are stored as values, so constants can
    /// be arbitrary integers.
    pub symbols: BTreeMap<String, i64>,
    pub source_map: Vec<SourceMapping>,
    /// Where execution should begin.
    pub entry: u16,
    /// Address of the first emitted byte.
    pub origin: u16,
}

impl Program {
    /// The source line responsible for `address`, if any.
    pub fn line_for_address(&self, address: u16) -> Option<usize> {
        self.source_map
            .iter()
            .rev()
            .find(|mapping| {
                address >= mapping.address
                    && (address as u32) < mapping.address as u32 + mapping.len as u32
            })
            .map(|mapping| mapping.line)
    }

    pub fn symbol(&self, name: &str) -> Option<i64> {
        self.symbols.get(name).copied()
    }

    pub fn total_bytes(&self) -> usize {
        self.segments
            .iter()
            .map(|segment| segment.bytes.len())
            .sum()
    }
}

#[derive(Clone, Debug)]
struct Plan {
    line: usize,
    address: u32,
    item: PlannedItem,
}

#[derive(Clone, Debug)]
enum PlannedItem {
    Instruction {
        mnemonic: Mnemonic,
        mode: AddressMode,
        operand: Option<Expr>,
    },
    Byte(Vec<DataValue>),
    Word(Vec<Expr>),
    Fill {
        count: usize,
        value: Option<Expr>,
    },
}

pub fn assemble(source: &str) -> Result<Program, Vec<AsmError>> {
    assemble_with_origin(source, DEFAULT_ORIGIN)
}

pub fn assemble_with_origin(source: &str, origin: u16) -> Result<Program, Vec<AsmError>> {
    let parsed = parser::parse_source(source)?;
    let mut errors = Vec::new();
    let mut symbols: BTreeMap<String, i64> = BTreeMap::new();
    let mut plans: Vec<Plan> = Vec::new();
    let mut pc = origin as u32;
    let mut first_emitted = None;
    let mut entry: Option<(Expr, usize)> = None;

    for parsed_line in parsed {
        if let Some(label) = &parsed_line.label
            && let Err(message) = define_label(&mut symbols, label, pc)
        {
            errors.push(AsmError::new(parsed_line.line, message));
        }

        let line = parsed_line.line;
        match parsed_line.item {
            ParsedItem::Empty => {}
            ParsedItem::Instruction { mnemonic, operand } => {
                let mnemonic = Mnemonic::parse(&mnemonic).expect("validated by parser");
                let operand = match parser::parse_operand(&operand, line) {
                    Ok(operand) => operand,
                    Err(error) => {
                        errors.push(error);
                        continue;
                    }
                };

                let value = match operand_value(&operand, &symbols, pc, line) {
                    Ok(value) => value,
                    Err(error) => {
                        errors.push(error);
                        None
                    }
                };

                let mode = match select_mode(mnemonic, &operand, value, line) {
                    Ok(mode) => mode,
                    Err(error) => {
                        errors.push(error);
                        continue;
                    }
                };

                let size = mode.size() as u32;
                if pc + size > 0x1_0000 {
                    errors.push(AsmError::new(line, "instruction does not fit in 64 KiB"));
                    continue;
                }
                if let Err(error) = validate_operand_range(mode, value, line) {
                    errors.push(error);
                }

                plans.push(Plan {
                    line,
                    address: pc,
                    item: PlannedItem::Instruction {
                        mnemonic,
                        mode,
                        operand: operand_expr(&operand),
                    },
                });
                first_emitted.get_or_insert(pc);
                pc += size;
            }
            ParsedItem::Org(expression) => {
                let value = match known(&expression, &symbols, pc, line) {
                    Ok(value) => value,
                    Err(error) => {
                        errors.push(error);
                        continue;
                    }
                };
                if !(0..=0xFFFF).contains(&value) {
                    errors.push(AsmError::new(
                        line,
                        format!(".org address ${value:X} is outside 64 KiB"),
                    ));
                    continue;
                }
                pc = value as u32;
            }
            ParsedItem::Align(expression) => {
                let value = match known(&expression, &symbols, pc, line) {
                    Ok(value) => value,
                    Err(error) => {
                        errors.push(error);
                        continue;
                    }
                };
                if value <= 0 || value > 0x1_0000 {
                    errors.push(AsmError::new(line, format!("invalid alignment {value}")));
                    continue;
                }
                let alignment = value as u32;
                pc = pc.div_ceil(alignment) * alignment;
                if pc > 0x1_0000 {
                    errors.push(AsmError::new(line, "alignment runs past 64 KiB"));
                    pc = 0x1_0000;
                }
            }
            ParsedItem::Entry(expression) => {
                entry = Some((expression, line));
            }
            ParsedItem::Byte(values) => {
                let size: u32 = values
                    .iter()
                    .map(|value| match value {
                        DataValue::Expr(_) => 1,
                        DataValue::Bytes(bytes) => bytes.len() as u32,
                    })
                    .sum();
                if pc + size > 0x1_0000 {
                    errors.push(AsmError::new(line, "data does not fit in 64 KiB"));
                    continue;
                }
                plans.push(Plan {
                    line,
                    address: pc,
                    item: PlannedItem::Byte(values),
                });
                if size > 0 {
                    first_emitted.get_or_insert(pc);
                }
                pc += size;
            }
            ParsedItem::Word(values) => {
                let size = (values.len() * 2) as u32;
                if pc + size > 0x1_0000 {
                    errors.push(AsmError::new(line, "data does not fit in 64 KiB"));
                    continue;
                }
                plans.push(Plan {
                    line,
                    address: pc,
                    item: PlannedItem::Word(values),
                });
                if size > 0 {
                    first_emitted.get_or_insert(pc);
                }
                pc += size;
            }
            ParsedItem::Text { mut bytes, nul } => {
                if nul {
                    bytes.push(0);
                }
                let size = bytes.len() as u32;
                if pc + size > 0x1_0000 {
                    errors.push(AsmError::new(line, "text does not fit in 64 KiB"));
                    continue;
                }
                plans.push(Plan {
                    line,
                    address: pc,
                    item: PlannedItem::Byte(vec![DataValue::Bytes(bytes)]),
                });
                if size > 0 {
                    first_emitted.get_or_insert(pc);
                }
                pc += size;
            }
            ParsedItem::Fill { count, value } => {
                let count_value = match known(&count, &symbols, pc, line) {
                    Ok(value) => value,
                    Err(error) => {
                        errors.push(error);
                        continue;
                    }
                };
                if !(0..=0x1_0000).contains(&count_value) {
                    errors.push(AsmError::new(
                        line,
                        format!("invalid fill count {count_value}"),
                    ));
                    continue;
                }
                let count = count_value as u32;
                if pc + count > 0x1_0000 {
                    errors.push(AsmError::new(line, "fill does not fit in 64 KiB"));
                    continue;
                }
                plans.push(Plan {
                    line,
                    address: pc,
                    item: PlannedItem::Fill {
                        count: count as usize,
                        value,
                    },
                });
                if count > 0 {
                    first_emitted.get_or_insert(pc);
                }
                pc += count;
            }
            ParsedItem::Equ { name, value } => {
                let value = match known(&value, &symbols, pc, line) {
                    Ok(value) => value,
                    Err(error) => {
                        errors.push(error);
                        continue;
                    }
                };
                match symbols.entry(name.clone()) {
                    std::collections::btree_map::Entry::Occupied(_) => {
                        errors.push(AsmError::new(
                            line,
                            format!("symbol '{name}' is defined more than once"),
                        ));
                    }
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        entry.insert(value);
                    }
                }
            }
        }
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    let mut segments = Vec::new();
    let mut source_map = Vec::new();
    let mut errors = Vec::new();

    for plan in &plans {
        let location = plan.address as u16;
        match &plan.item {
            PlannedItem::Instruction {
                mnemonic,
                mode,
                operand,
            } => match encode_instruction(*mnemonic, *mode, operand, &symbols, plan, location) {
                Ok(bytes) => {
                    emit(&mut segments, plan.address, &bytes);
                    source_map.push(SourceMapping {
                        line: plan.line,
                        address: location,
                        len: bytes.len() as u16,
                    });
                }
                Err(error) => errors.push(error),
            },
            PlannedItem::Byte(values) => {
                let mut bytes = Vec::new();
                for value in values {
                    match value {
                        DataValue::Expr(expression) => {
                            match byte_value(expression, &symbols, location, plan.line) {
                                Ok(value) => bytes.push(value),
                                Err(error) => errors.push(error),
                            }
                        }
                        DataValue::Bytes(data) => bytes.extend_from_slice(data),
                    }
                }
                if !bytes.is_empty() {
                    emit(&mut segments, plan.address, &bytes);
                    source_map.push(SourceMapping {
                        line: plan.line,
                        address: location,
                        len: bytes.len() as u16,
                    });
                }
            }
            PlannedItem::Word(values) => {
                let mut bytes = Vec::new();
                for expression in values {
                    match word_value(expression, &symbols, location, plan.line) {
                        Ok(value) => bytes.extend_from_slice(&value.to_le_bytes()),
                        Err(error) => errors.push(error),
                    }
                }
                if !bytes.is_empty() {
                    emit(&mut segments, plan.address, &bytes);
                    source_map.push(SourceMapping {
                        line: plan.line,
                        address: location,
                        len: bytes.len() as u16,
                    });
                }
            }
            PlannedItem::Fill { count, value } => {
                let fill = match value {
                    Some(expression) => {
                        match byte_value(expression, &symbols, location, plan.line) {
                            Ok(value) => value,
                            Err(error) => {
                                errors.push(error);
                                continue;
                            }
                        }
                    }
                    None => 0,
                };
                let bytes = vec![fill; *count];
                if !bytes.is_empty() {
                    emit(&mut segments, plan.address, &bytes);
                    source_map.push(SourceMapping {
                        line: plan.line,
                        address: location,
                        len: bytes.len() as u16,
                    });
                }
            }
        }
    }

    let entry = match entry {
        Some((expression, line)) => match known(&expression, &symbols, origin as u32, line) {
            Ok(value) if (0..=0xFFFF).contains(&value) => value as u16,
            Ok(value) => {
                errors.push(AsmError::new(
                    line,
                    format!("entry address ${value:X} is outside 64 KiB"),
                ));
                origin
            }
            Err(error) => {
                errors.push(error);
                origin
            }
        },
        None => symbols
            .get("start")
            .or_else(|| symbols.get("main"))
            .filter(|&&value| (0..=0xFFFF).contains(&value))
            .map(|&value| value as u16)
            .or_else(|| first_emitted.map(|value| value as u16))
            .unwrap_or(origin),
    };

    if !errors.is_empty() {
        return Err(errors);
    }

    let program_origin = segments
        .first()
        .map(|segment| segment.address)
        .unwrap_or(origin);

    Ok(Program {
        segments,
        symbols,
        source_map,
        entry,
        origin: program_origin,
    })
}

fn define_label(symbols: &mut BTreeMap<String, i64>, name: &str, pc: u32) -> Result<(), String> {
    if symbols.contains_key(name) {
        return Err(format!("symbol '{name}' is defined more than once"));
    }
    if pc > 0xFFFF {
        return Err(format!("label '{name}' is outside 64 KiB"));
    }
    symbols.insert(name.to_string(), pc as i64);
    Ok(())
}

fn operand_expr(operand: &Operand) -> Option<Expr> {
    match operand {
        Operand::None | Operand::Accumulator => None,
        Operand::Immediate(expression)
        | Operand::Direct {
            expr: expression, ..
        }
        | Operand::Indirect {
            expr: expression, ..
        } => Some(expression.clone()),
    }
}

fn operand_value(
    operand: &Operand,
    symbols: &BTreeMap<String, i64>,
    pc: u32,
    line: usize,
) -> Result<Option<i64>, AsmError> {
    let location = pc.min(0xFFFF) as u16;
    match operand {
        Operand::None | Operand::Accumulator => Ok(None),
        Operand::Immediate(expression)
        | Operand::Direct {
            expr: expression, ..
        }
        | Operand::Indirect {
            expr: expression, ..
        } => expr::eval(expression, symbols, location)
            .map_err(|message| AsmError::new(line, message)),
    }
}

fn select_mode(
    mnemonic: Mnemonic,
    operand: &Operand,
    value: Option<i64>,
    line: usize,
) -> Result<AddressMode, AsmError> {
    let available = |mode| lookup_opcode(mnemonic, mode).is_some();
    let fits_zero_page = matches!(value, Some(value) if (0..=0xFF).contains(&value));

    let mode = match operand {
        Operand::None => {
            if available(AddressMode::Implied) {
                AddressMode::Implied
            } else if available(AddressMode::Accumulator) {
                AddressMode::Accumulator
            } else {
                return Err(AsmError::new(
                    line,
                    format!("{} requires an operand", mnemonic.as_str()),
                ));
            }
        }
        Operand::Accumulator => AddressMode::Accumulator,
        Operand::Immediate(_) => AddressMode::Immediate,
        Operand::Direct { index, .. } => {
            if mnemonic.is_branch() {
                if index.is_some() {
                    return Err(AsmError::new(
                        line,
                        "branches do not take an index register",
                    ));
                }
                AddressMode::Relative
            } else {
                match index {
                    Some(Index::X) => {
                        if fits_zero_page && available(AddressMode::ZeroPageX) {
                            AddressMode::ZeroPageX
                        } else if available(AddressMode::AbsoluteX) {
                            AddressMode::AbsoluteX
                        } else if available(AddressMode::ZeroPageX) {
                            AddressMode::ZeroPageX
                        } else {
                            return Err(AsmError::new(
                                line,
                                format!(
                                    "{} does not support X-indexed addressing",
                                    mnemonic.as_str()
                                ),
                            ));
                        }
                    }
                    Some(Index::Y) => {
                        if fits_zero_page && available(AddressMode::ZeroPageY) {
                            AddressMode::ZeroPageY
                        } else if available(AddressMode::AbsoluteY) {
                            AddressMode::AbsoluteY
                        } else if available(AddressMode::ZeroPageY) {
                            AddressMode::ZeroPageY
                        } else {
                            return Err(AsmError::new(
                                line,
                                format!(
                                    "{} does not support Y-indexed addressing",
                                    mnemonic.as_str()
                                ),
                            ));
                        }
                    }
                    None => {
                        if fits_zero_page && available(AddressMode::ZeroPage) {
                            AddressMode::ZeroPage
                        } else if available(AddressMode::Absolute) {
                            AddressMode::Absolute
                        } else if available(AddressMode::ZeroPage) {
                            AddressMode::ZeroPage
                        } else {
                            return Err(AsmError::new(
                                line,
                                format!("{} does not support this operand", mnemonic.as_str()),
                            ));
                        }
                    }
                }
            }
        }
        Operand::Indirect {
            inner_index,
            outer_y,
            ..
        } => match inner_index {
            Some(Index::X) => {
                if !available(AddressMode::IndirectX) {
                    return Err(AsmError::new(
                        line,
                        format!(
                            "{} does not support (operand,X) addressing",
                            mnemonic.as_str()
                        ),
                    ));
                }
                AddressMode::IndirectX
            }
            Some(Index::Y) => unreachable!("rejected by the operand parser"),
            None if *outer_y => {
                if !available(AddressMode::IndirectY) {
                    return Err(AsmError::new(
                        line,
                        format!(
                            "{} does not support (operand),Y addressing",
                            mnemonic.as_str()
                        ),
                    ));
                }
                AddressMode::IndirectY
            }
            None => {
                if !available(AddressMode::Indirect) {
                    return Err(AsmError::new(
                        line,
                        format!("{} does not support indirect addressing", mnemonic.as_str()),
                    ));
                }
                AddressMode::Indirect
            }
        },
    };

    Ok(mode)
}

fn validate_operand_range(
    mode: AddressMode,
    value: Option<i64>,
    line: usize,
) -> Result<(), AsmError> {
    let Some(value) = value else {
        return Ok(());
    };
    match mode {
        AddressMode::Immediate if !(-128..=255).contains(&value) => Err(AsmError::new(
            line,
            format!("immediate value {value} does not fit in a byte"),
        )),
        AddressMode::ZeroPage
        | AddressMode::ZeroPageX
        | AddressMode::ZeroPageY
        | AddressMode::IndirectX
        | AddressMode::IndirectY
            if !(0..=0xFF).contains(&value) =>
        {
            Err(AsmError::new(
                line,
                format!("address ${value:X} must be in zero page"),
            ))
        }
        AddressMode::Absolute
        | AddressMode::AbsoluteX
        | AddressMode::AbsoluteY
        | AddressMode::Indirect
            if !(0..=0xFFFF).contains(&value) =>
        {
            Err(AsmError::new(
                line,
                format!("address {value} is outside 64 KiB"),
            ))
        }
        _ => Ok(()),
    }
}

fn encode_instruction(
    mnemonic: Mnemonic,
    mode: AddressMode,
    operand: &Option<Expr>,
    symbols: &BTreeMap<String, i64>,
    plan: &Plan,
    location: u16,
) -> Result<Vec<u8>, AsmError> {
    let opcode = lookup_opcode(mnemonic, mode).ok_or_else(|| {
        AsmError::new(
            plan.line,
            format!(
                "no opcode for {} with {} addressing",
                mnemonic.as_str(),
                mode.syntax()
            ),
        )
    })?;
    let mut bytes = vec![opcode];

    let require_expression = || {
        operand
            .as_ref()
            .ok_or_else(|| AsmError::new(plan.line, "missing operand"))
    };

    match mode {
        AddressMode::Implied | AddressMode::Accumulator => {}
        AddressMode::Immediate => {
            bytes.push(byte_value(
                require_expression()?,
                symbols,
                location,
                plan.line,
            )?);
        }
        AddressMode::ZeroPage
        | AddressMode::ZeroPageX
        | AddressMode::ZeroPageY
        | AddressMode::IndirectX
        | AddressMode::IndirectY => {
            let value = required(require_expression()?, symbols, location, plan.line)?;
            if !(0..=0xFF).contains(&value) {
                return Err(AsmError::new(
                    plan.line,
                    format!("address ${value:X} must be in zero page"),
                ));
            }
            bytes.push(value as u8);
        }
        AddressMode::Absolute
        | AddressMode::AbsoluteX
        | AddressMode::AbsoluteY
        | AddressMode::Indirect => {
            let value = required(require_expression()?, symbols, location, plan.line)?;
            if !(0..=0xFFFF).contains(&value) {
                return Err(AsmError::new(
                    plan.line,
                    format!("address {value} is outside 64 KiB"),
                ));
            }
            bytes.extend_from_slice(&(value as u16).to_le_bytes());
        }
        AddressMode::Relative => {
            let target = required(require_expression()?, symbols, location, plan.line)?;
            if !(0..=0xFFFF).contains(&target) {
                return Err(AsmError::new(
                    plan.line,
                    format!("branch target {target} is outside 64 KiB"),
                ));
            }
            let displacement = target - (location as i64 + 2);
            if !(-128..=127).contains(&displacement) {
                return Err(AsmError::new(
                    plan.line,
                    format!("branch target ${target:04X} is out of range (needs {displacement:+})"),
                ));
            }
            bytes.push(displacement as i8 as u8);
        }
    }

    Ok(bytes)
}

fn known(
    expression: &Expr,
    symbols: &BTreeMap<String, i64>,
    pc: u32,
    line: usize,
) -> Result<i64, AsmError> {
    let location = pc.min(0xFFFF) as u16;
    expr::eval(expression, symbols, location)
        .map_err(|message| AsmError::new(line, message))?
        .ok_or_else(|| {
            AsmError::new(
                line,
                "expression must be known in the first pass (define symbols before use here)",
            )
        })
}

fn required(
    expression: &Expr,
    symbols: &BTreeMap<String, i64>,
    location: u16,
    line: usize,
) -> Result<i64, AsmError> {
    expr::eval(expression, symbols, location)
        .map_err(|message| AsmError::new(line, message))?
        .ok_or_else(|| AsmError::new(line, "undefined symbol in expression"))
}

fn byte_value(
    expression: &Expr,
    symbols: &BTreeMap<String, i64>,
    location: u16,
    line: usize,
) -> Result<u8, AsmError> {
    let value = required(expression, symbols, location, line)?;
    if !(-128..=255).contains(&value) {
        return Err(AsmError::new(
            line,
            format!("value {value} does not fit in a byte"),
        ));
    }
    Ok(value as u8)
}

fn word_value(
    expression: &Expr,
    symbols: &BTreeMap<String, i64>,
    location: u16,
    line: usize,
) -> Result<u16, AsmError> {
    let value = required(expression, symbols, location, line)?;
    if !(-32768..=0xFFFF).contains(&value) {
        return Err(AsmError::new(
            line,
            format!("value {value} does not fit in a word"),
        ));
    }
    Ok(value as u16)
}

fn emit(segments: &mut Vec<Segment>, address: u32, bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    let address = address as u16;
    if let Some(last) = segments.last_mut()
        && last.end() == address as u32
    {
        last.bytes.extend_from_slice(bytes);
        return;
    }
    segments.push(Segment {
        address,
        bytes: bytes.to_vec(),
    });
}

/// A small demo program used by the editor on first launch.
pub const SAMPLE_PROGRAM: &str = r#"; 6502 Studio demo
; Assemble with Ctrl+B, then press Run.

        .org $0600

start:
        ; Point a zero-page pointer at the display ($F100)
        lda #$00
        sta $10
        lda #$F1
        sta $11

        ; Fill all 64x32 pixels with a simple pattern
        ldx #$08
page:
        ldy #$00
fill:
        tya
        and #$03
        sta ($10),y
        iny
        bne fill
        inc $11
        dex
        bne page

        ; Print a greeting on the console
        ldx #$00
print:
        lda message,x
        beq done
        sta $F000
        inx
        bne print

done:
        brk

message:
        .asciiz "Hello, 6502!"
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn assemble_ok(source: &str) -> Program {
        match assemble(source) {
            Ok(program) => program,
            Err(errors) => panic!(
                "assembly failed:\n{}",
                errors
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
        }
    }

    fn flat(program: &Program) -> Vec<u8> {
        let mut bytes = Vec::new();
        for segment in &program.segments {
            bytes.extend_from_slice(&segment.bytes);
        }
        bytes
    }

    #[test]
    fn assembles_basic_instructions() {
        let program = assemble_ok(
            r#"
            .org $0600
            start:
                lda #$42
                sta $0200
                brk
            "#,
        );
        assert_eq!(flat(&program), vec![0xA9, 0x42, 0x8D, 0x00, 0x02, 0x00]);
        assert_eq!(program.symbol("start"), Some(0x0600));
        assert_eq!(program.entry, 0x0600);
    }

    #[test]
    fn selects_zero_page_and_absolute() {
        let program = assemble_ok(
            r#"
            .org $0600
            zp = $20
            lda zp
            lda $1234
            lda zp,x
            lda $1234,y
            "#,
        );
        assert_eq!(
            flat(&program),
            vec![0xA5, 0x20, 0xAD, 0x34, 0x12, 0xB5, 0x20, 0xB9, 0x34, 0x12]
        );
    }

    #[test]
    fn forward_labels_are_absolute_but_branches_work() {
        let program = assemble_ok(
            r#"
            .org $0600
                bne next
                lda next
            next:
                brk
            "#,
        );
        assert_eq!(flat(&program), vec![0xD0, 0x03, 0xAD, 0x05, 0x06, 0x00]);
    }

    #[test]
    fn supports_data_directives() {
        let program = assemble_ok(
            r#"
            .org $0600
            message:
                .asciiz "Hi"
                .byte $01, %10, 'A'
                .word message
                .fill 3, $EA
            "#,
        );
        assert_eq!(
            flat(&program),
            vec![b'H', b'i', 0, 1, 2, b'A', 0x00, 0x06, 0xEA, 0xEA, 0xEA]
        );
        assert_eq!(program.symbol("message"), Some(0x0600));
    }

    #[test]
    fn indirect_modes() {
        let program = assemble_ok(
            r#"
            .org $0600
                lda ($20,x)
                lda ($20),y
                jmp ($1234)
            "#,
        );
        assert_eq!(
            flat(&program),
            vec![0xA1, 0x20, 0xB1, 0x20, 0x6C, 0x34, 0x12]
        );
    }

    #[test]
    fn reports_out_of_range_branch() {
        let source = r#"
            .org $0600
            loop:
                .fill 200, $EA
                bne loop
        "#;
        let errors = assemble(source).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|error| error.message.contains("out of range"))
        );
    }

    #[test]
    fn sample_program_assembles() {
        let program = assemble(SAMPLE_PROGRAM).expect("sample program should assemble");
        assert_eq!(program.entry, 0x0600);
        assert!(program.total_bytes() > 20);
    }
}

#[cfg(test)]
mod extra_tests {
    use super::*;

    #[test]
    fn expressions_and_aliases() {
        let program = assemble_ok2(
            r#"
            .org $1000
            base = $20
            .byte base + 1, <$1234, >$1234
            .word $1234 + 1
            .fill 2, %1010
            "#,
        );
        assert_eq!(
            program.segments[0].bytes,
            vec![0x21, 0x34, 0x12, 0x35, 0x12, 0x0A, 0x0A]
        );
    }

    #[test]
    fn reports_undefined_symbols() {
        let errors = assemble(".org $0600\nlda missing\n").unwrap_err();
        assert!(
            errors
                .iter()
                .any(|error| error.message.contains("undefined"))
        );
    }

    #[test]
    fn entry_directive_wins_over_start_label() {
        let program = assemble_ok2(
            r#"
            .org $0600
            start:
                nop
            other:
                nop
            .entry other
            "#,
        );
        assert_eq!(program.entry, 0x0601);
    }

    #[test]
    fn line_map_tracks_instructions() {
        let program = assemble_ok2(".org $0600\nstart:\n  lda #1\n  sta $0200\n");
        assert_eq!(program.line_for_address(0x0600), Some(3));
        assert_eq!(program.line_for_address(0x0602), Some(4));
        assert_eq!(program.line_for_address(0x0605), None);
    }

    fn assemble_ok2(source: &str) -> Program {
        assemble(source).unwrap_or_else(|errors| {
            panic!(
                "assembly failed:\n{}",
                errors
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("\n")
            )
        })
    }
}
