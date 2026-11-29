//! Trace recording over a cloned machine.

use std::collections::{BTreeMap, BTreeSet};

use mos6502::{Cpu, opcode_info};
use mos6502_asm::Program;
use mos6502_machine::System;

use crate::export::ExportFormat;

pub const MAX_TRACE_INSTRUCTIONS: u64 = 1_000_000;
pub const MAX_TRACE_RECORDS: usize = 100_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TraceField {
    Line,
    Address,
    Bytes,
    Source,
    A,
    X,
    Y,
    Sp,
    P,
    Flags,
    Cycles,
    InstructionCycles,
}

impl TraceField {
    pub const ALL: [TraceField; 12] = [
        TraceField::Line,
        TraceField::Address,
        TraceField::Bytes,
        TraceField::Source,
        TraceField::A,
        TraceField::X,
        TraceField::Y,
        TraceField::Sp,
        TraceField::P,
        TraceField::Flags,
        TraceField::Cycles,
        TraceField::InstructionCycles,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            TraceField::Line => "line",
            TraceField::Address => "address",
            TraceField::Bytes => "bytes",
            TraceField::Source => "source",
            TraceField::A => "a",
            TraceField::X => "x",
            TraceField::Y => "y",
            TraceField::Sp => "sp",
            TraceField::P => "p",
            TraceField::Flags => "flags",
            TraceField::Cycles => "cycles",
            TraceField::InstructionCycles => "instruction_cycles",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            TraceField::Line => "LINE",
            TraceField::Address => "PC",
            TraceField::Bytes => "BYTES",
            TraceField::Source => "SOURCE",
            TraceField::A => "A",
            TraceField::X => "X",
            TraceField::Y => "Y",
            TraceField::Sp => "SP",
            TraceField::P => "P",
            TraceField::Flags => "FLAGS",
            TraceField::Cycles => "CYCLES",
            TraceField::InstructionCycles => "INST CYCLES",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceTiming {
    Before,
    After,
}

impl TraceTiming {
    pub const fn label(self) -> &'static str {
        match self {
            TraceTiming::Before => "BEFORE",
            TraceTiming::After => "AFTER",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TraceSettings {
    pub format: ExportFormat,
    /// Selected fields in export-column order.
    pub fields: Vec<TraceField>,
    pub separator: String,
    pub all_instructions: bool,
    pub timing: TraceTiming,
}

impl Default for TraceSettings {
    fn default() -> Self {
        Self {
            format: ExportFormat::Json,
            fields: vec![
                TraceField::Address,
                TraceField::Bytes,
                TraceField::Source,
                TraceField::A,
                TraceField::X,
                TraceField::Y,
                TraceField::Sp,
                TraceField::P,
                TraceField::Cycles,
            ],
            separator: "\t".to_string(),
            all_instructions: false,
            timing: TraceTiming::Before,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TraceRecord {
    pub line: Option<usize>,
    pub address: u16,
    pub bytes: Vec<u8>,
    pub source: String,
    pub a: u8,
    pub x: u8,
    pub y: u8,
    pub sp: u8,
    pub p: u8,
    pub flags: String,
    pub cycles: u64,
    pub instruction_cycles: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceStop {
    Brk,
    InstructionLimit,
    RecordLimit,
}

impl TraceStop {
    pub const fn label(self) -> &'static str {
        match self {
            TraceStop::Brk => "BRK",
            TraceStop::InstructionLimit => "instruction limit",
            TraceStop::RecordLimit => "record limit",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TraceResult {
    pub records: Vec<TraceRecord>,
    pub instructions: u64,
    pub stop: TraceStop,
}

/// Run a fresh copy of the program and collect state for selected trace lines.
///
/// The caller's visible CPU, memory, console and display are never touched.
pub fn collect_trace(
    program: &Program,
    source: &str,
    trace_lines: &BTreeSet<usize>,
    all_instructions: bool,
    timing: TraceTiming,
    max_instructions: u64,
    max_records: usize,
) -> TraceResult {
    let source_lines: Vec<&str> = source.lines().collect();
    let mut line_at = BTreeMap::new();
    for mapping in &program.source_map {
        for offset in 0..mapping.len {
            line_at.insert(mapping.address.wrapping_add(offset), mapping.line);
        }
    }

    let mut system = System::new();
    for segment in &program.segments {
        system.load(segment.address, &segment.bytes);
    }
    system.set_reset_vector(program.entry);

    let mut cpu = Cpu::new();
    cpu.reset(&mut system);

    let mut records = Vec::new();
    let mut instructions = 0u64;
    let stop;

    loop {
        if instructions >= max_instructions {
            stop = TraceStop::InstructionLimit;
            break;
        }
        if system.peek(cpu.pc) == 0x00 {
            stop = TraceStop::Brk;
            break;
        }

        let line = line_at.get(&cpu.pc).copied();
        let selected = all_instructions || line.is_some_and(|line| trace_lines.contains(&line));

        if selected && records.len() >= max_records {
            stop = TraceStop::RecordLimit;
            break;
        }

        if selected {
            let instruction_address = cpu.pc;
            let bytes = instruction_bytes(&system, instruction_address);
            let source = line
                .and_then(|line| source_lines.get(line.saturating_sub(1)))
                .copied()
                .unwrap_or("")
                .to_string();

            let (address, a, x, y, sp, p, flags, cycles, instruction_cycles) = match timing {
                TraceTiming::Before => {
                    let state = (
                        cpu.a,
                        cpu.x,
                        cpu.y,
                        cpu.sp,
                        cpu.p,
                        cpu.flags_string(),
                        cpu.cycles,
                    );
                    let cycles = cpu.step(&mut system);
                    (
                        instruction_address,
                        state.0,
                        state.1,
                        state.2,
                        state.3,
                        state.4,
                        state.5,
                        state.6,
                        cycles,
                    )
                }
                TraceTiming::After => {
                    let cycles = cpu.step(&mut system);
                    (
                        cpu.pc,
                        cpu.a,
                        cpu.x,
                        cpu.y,
                        cpu.sp,
                        cpu.p,
                        cpu.flags_string(),
                        cpu.cycles,
                        cycles,
                    )
                }
            };

            records.push(TraceRecord {
                line,
                address,
                bytes,
                source,
                a,
                x,
                y,
                sp,
                p,
                flags,
                cycles,
                instruction_cycles,
            });
        } else {
            cpu.step(&mut system);
        }
        instructions += 1;
    }

    TraceResult {
        records,
        instructions,
        stop,
    }
}

fn instruction_bytes(system: &System, address: u16) -> Vec<u8> {
    let opcode = system.peek(address);
    let size = opcode_info(opcode)
        .map(|info| info.mode.size() as u16)
        .unwrap_or(1);
    (0..size)
        .map(|offset| system.peek(address.wrapping_add(offset)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mos6502_asm::assemble;

    fn program(source: &str) -> (Program, String) {
        (
            assemble(source).expect("test program should assemble"),
            source.to_string(),
        )
    }

    #[test]
    fn records_selected_lines_only() {
        let source = ".org $0600\nstart:\n  lda #$01\n  sta $0200\n  brk\n";
        let (program, source) = program(source);
        let trace = collect_trace(
            &program,
            &source,
            &BTreeSet::from([3, 4]),
            false,
            TraceTiming::Before,
            MAX_TRACE_INSTRUCTIONS,
            MAX_TRACE_RECORDS,
        );

        assert_eq!(trace.records.len(), 2);
        assert_eq!(trace.instructions, 2);
        assert_eq!(trace.stop, TraceStop::Brk);
        assert_eq!(trace.records[0].address, 0x0600);
        assert_eq!(trace.records[0].bytes, vec![0xA9, 0x01]);
        assert_eq!(trace.records[0].a, 0);
        assert_eq!(trace.records[0].cycles, 0);
        assert_eq!(trace.records[1].address, 0x0602);
        assert_eq!(trace.records[1].a, 1);
        assert!(trace.records[1].cycles > 0);
    }

    #[test]
    fn all_instructions_records_unselected_code() {
        let source = ".org $0600\n  lda #1\n  sta $0200\n  brk\n";
        let (program, source) = program(source);
        let trace = collect_trace(
            &program,
            &source,
            &BTreeSet::new(),
            true,
            TraceTiming::Before,
            MAX_TRACE_INSTRUCTIONS,
            MAX_TRACE_RECORDS,
        );
        assert_eq!(trace.records.len(), 2);
        assert!(trace.records.iter().all(|record| record.line.is_some()));
    }

    #[test]
    fn stops_at_instruction_limit() {
        let source = ".org $0600\nloop:\n  inx\n  bne loop\n";
        let (program, source) = program(source);
        let trace = collect_trace(
            &program,
            &source,
            &BTreeSet::from([3]),
            false,
            TraceTiming::Before,
            10,
            MAX_TRACE_RECORDS,
        );
        assert_eq!(trace.instructions, 10);
        assert_eq!(trace.stop, TraceStop::InstructionLimit);
        assert_eq!(trace.records.len(), 5);
    }

    #[test]
    fn after_records_post_instruction_registers() {
        let source = ".org $0600\n  lda #$01\n  sta $0200\n  brk\n";
        let (program, source) = program(source);
        let trace = collect_trace(
            &program,
            &source,
            &BTreeSet::from([2]),
            false,
            TraceTiming::After,
            MAX_TRACE_INSTRUCTIONS,
            MAX_TRACE_RECORDS,
        );

        assert_eq!(trace.records.len(), 1);
        let record = &trace.records[0];
        assert_eq!(record.address, 0x0602);
        assert_eq!(record.bytes, vec![0xA9, 0x01]);
        assert_eq!(record.a, 1);
        assert_eq!(record.cycles, 2);
        assert_eq!(record.instruction_cycles, 2);
    }

    #[test]
    fn after_records_pc_at_branch_target() {
        let source = ".org $0600\n  lda #0\n  beq target\n  nop\ntarget:\n  brk\n";
        let (program, source) = program(source);
        let trace = collect_trace(
            &program,
            &source,
            &BTreeSet::new(),
            true,
            TraceTiming::After,
            MAX_TRACE_INSTRUCTIONS,
            MAX_TRACE_RECORDS,
        );

        assert_eq!(trace.records.len(), 2);
        let branch = &trace.records[1];
        assert_eq!(branch.bytes, vec![0xF0, 0x01]);
        assert_eq!(branch.address, 0x0605);
    }

    #[test]
    fn stops_at_record_limit() {
        let source = ".org $0600\nloop:\n  inx\n  bne loop\n";
        let (program, source) = program(source);
        let trace = collect_trace(
            &program,
            &source,
            &BTreeSet::from([3]),
            false,
            TraceTiming::Before,
            1000,
            3,
        );
        assert_eq!(trace.records.len(), 3);
        assert_eq!(trace.stop, TraceStop::RecordLimit);
    }
}
