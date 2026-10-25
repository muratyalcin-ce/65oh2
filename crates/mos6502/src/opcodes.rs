//! The official MOS 6502 instruction set, described once and shared by the
//! CPU, the assembler and the disassembler.

/// A mnemonic from the official 6502 instruction set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Mnemonic {
    Adc,
    And,
    Asl,
    Bcc,
    Bcs,
    Beq,
    Bit,
    Bmi,
    Bne,
    Bpl,
    Brk,
    Bvc,
    Bvs,
    Clc,
    Cld,
    Cli,
    Clv,
    Cmp,
    Cpx,
    Cpy,
    Dec,
    Dex,
    Dey,
    Eor,
    Inc,
    Inx,
    Iny,
    Jmp,
    Jsr,
    Lda,
    Ldx,
    Ldy,
    Lsr,
    Nop,
    Ora,
    Pha,
    Php,
    Pla,
    Plp,
    Rol,
    Ror,
    Rti,
    Rts,
    Sbc,
    Sec,
    Sed,
    Sei,
    Sta,
    Stx,
    Sty,
    Tax,
    Tay,
    Tsx,
    Txa,
    Txs,
    Tya,
}

impl Mnemonic {
    pub const ALL: [Mnemonic; 56] = [
        Mnemonic::Adc,
        Mnemonic::And,
        Mnemonic::Asl,
        Mnemonic::Bcc,
        Mnemonic::Bcs,
        Mnemonic::Beq,
        Mnemonic::Bit,
        Mnemonic::Bmi,
        Mnemonic::Bne,
        Mnemonic::Bpl,
        Mnemonic::Brk,
        Mnemonic::Bvc,
        Mnemonic::Bvs,
        Mnemonic::Clc,
        Mnemonic::Cld,
        Mnemonic::Cli,
        Mnemonic::Clv,
        Mnemonic::Cmp,
        Mnemonic::Cpx,
        Mnemonic::Cpy,
        Mnemonic::Dec,
        Mnemonic::Dex,
        Mnemonic::Dey,
        Mnemonic::Eor,
        Mnemonic::Inc,
        Mnemonic::Inx,
        Mnemonic::Iny,
        Mnemonic::Jmp,
        Mnemonic::Jsr,
        Mnemonic::Lda,
        Mnemonic::Ldx,
        Mnemonic::Ldy,
        Mnemonic::Lsr,
        Mnemonic::Nop,
        Mnemonic::Ora,
        Mnemonic::Pha,
        Mnemonic::Php,
        Mnemonic::Pla,
        Mnemonic::Plp,
        Mnemonic::Rol,
        Mnemonic::Ror,
        Mnemonic::Rti,
        Mnemonic::Rts,
        Mnemonic::Sbc,
        Mnemonic::Sec,
        Mnemonic::Sed,
        Mnemonic::Sei,
        Mnemonic::Sta,
        Mnemonic::Stx,
        Mnemonic::Sty,
        Mnemonic::Tax,
        Mnemonic::Tay,
        Mnemonic::Tsx,
        Mnemonic::Txa,
        Mnemonic::Txs,
        Mnemonic::Tya,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Mnemonic::Adc => "ADC",
            Mnemonic::And => "AND",
            Mnemonic::Asl => "ASL",
            Mnemonic::Bcc => "BCC",
            Mnemonic::Bcs => "BCS",
            Mnemonic::Beq => "BEQ",
            Mnemonic::Bit => "BIT",
            Mnemonic::Bmi => "BMI",
            Mnemonic::Bne => "BNE",
            Mnemonic::Bpl => "BPL",
            Mnemonic::Brk => "BRK",
            Mnemonic::Bvc => "BVC",
            Mnemonic::Bvs => "BVS",
            Mnemonic::Clc => "CLC",
            Mnemonic::Cld => "CLD",
            Mnemonic::Cli => "CLI",
            Mnemonic::Clv => "CLV",
            Mnemonic::Cmp => "CMP",
            Mnemonic::Cpx => "CPX",
            Mnemonic::Cpy => "CPY",
            Mnemonic::Dec => "DEC",
            Mnemonic::Dex => "DEX",
            Mnemonic::Dey => "DEY",
            Mnemonic::Eor => "EOR",
            Mnemonic::Inc => "INC",
            Mnemonic::Inx => "INX",
            Mnemonic::Iny => "INY",
            Mnemonic::Jmp => "JMP",
            Mnemonic::Jsr => "JSR",
            Mnemonic::Lda => "LDA",
            Mnemonic::Ldx => "LDX",
            Mnemonic::Ldy => "LDY",
            Mnemonic::Lsr => "LSR",
            Mnemonic::Nop => "NOP",
            Mnemonic::Ora => "ORA",
            Mnemonic::Pha => "PHA",
            Mnemonic::Php => "PHP",
            Mnemonic::Pla => "PLA",
            Mnemonic::Plp => "PLP",
            Mnemonic::Rol => "ROL",
            Mnemonic::Ror => "ROR",
            Mnemonic::Rti => "RTI",
            Mnemonic::Rts => "RTS",
            Mnemonic::Sbc => "SBC",
            Mnemonic::Sec => "SEC",
            Mnemonic::Sed => "SED",
            Mnemonic::Sei => "SEI",
            Mnemonic::Sta => "STA",
            Mnemonic::Stx => "STX",
            Mnemonic::Sty => "STY",
            Mnemonic::Tax => "TAX",
            Mnemonic::Tay => "TAY",
            Mnemonic::Tsx => "TSX",
            Mnemonic::Txa => "TXA",
            Mnemonic::Txs => "TXS",
            Mnemonic::Tya => "TYA",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|mnemonic| mnemonic.as_str().eq_ignore_ascii_case(name))
    }

    /// True for instructions whose operand is a branch displacement.
    pub const fn is_branch(self) -> bool {
        matches!(
            self,
            Mnemonic::Bcc
                | Mnemonic::Bcs
                | Mnemonic::Beq
                | Mnemonic::Bmi
                | Mnemonic::Bne
                | Mnemonic::Bpl
                | Mnemonic::Bvc
                | Mnemonic::Bvs
        )
    }
}

/// How an instruction addresses its operand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AddressMode {
    Implied,
    Accumulator,
    Immediate,
    ZeroPage,
    ZeroPageX,
    ZeroPageY,
    Absolute,
    AbsoluteX,
    AbsoluteY,
    Indirect,
    IndirectX,
    IndirectY,
    Relative,
}

impl AddressMode {
    /// Total instruction length in bytes (opcode included).
    pub const fn size(self) -> u8 {
        match self {
            AddressMode::Implied | AddressMode::Accumulator => 1,
            AddressMode::Immediate
            | AddressMode::ZeroPage
            | AddressMode::ZeroPageX
            | AddressMode::ZeroPageY
            | AddressMode::IndirectX
            | AddressMode::IndirectY
            | AddressMode::Relative => 2,
            AddressMode::Absolute
            | AddressMode::AbsoluteX
            | AddressMode::AbsoluteY
            | AddressMode::Indirect => 3,
        }
    }

    /// The canonical assembler syntax for this mode, e.g. `($12),Y`.
    pub const fn syntax(self) -> &'static str {
        match self {
            AddressMode::Implied => "",
            AddressMode::Accumulator => "A",
            AddressMode::Immediate => "#$44",
            AddressMode::ZeroPage => "$44",
            AddressMode::ZeroPageX => "$44,X",
            AddressMode::ZeroPageY => "$44,Y",
            AddressMode::Absolute => "$4400",
            AddressMode::AbsoluteX => "$4400,X",
            AddressMode::AbsoluteY => "$4400,Y",
            AddressMode::Indirect => "($4400)",
            AddressMode::IndirectX => "($44,X)",
            AddressMode::IndirectY => "($44),Y",
            AddressMode::Relative => "$44",
        }
    }
}

/// Static information about one opcode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpInfo {
    pub mnemonic: Mnemonic,
    pub mode: AddressMode,
    /// Base cycle count. Page-crossing and branch penalties are applied by the CPU.
    pub cycles: u8,
}

const fn build_table() -> [Option<OpInfo>; 256] {
    let mut table = [None; 256];
    macro_rules! op {
        ($code:literal, $mnemonic:ident, $mode:ident, $cycles:literal) => {
            table[$code] = Some(OpInfo {
                mnemonic: Mnemonic::$mnemonic,
                mode: AddressMode::$mode,
                cycles: $cycles,
            });
        };
    }

    // Loads and stores
    op!(0xA9, Lda, Immediate, 2);
    op!(0xA5, Lda, ZeroPage, 3);
    op!(0xB5, Lda, ZeroPageX, 4);
    op!(0xAD, Lda, Absolute, 4);
    op!(0xBD, Lda, AbsoluteX, 4);
    op!(0xB9, Lda, AbsoluteY, 4);
    op!(0xA1, Lda, IndirectX, 6);
    op!(0xB1, Lda, IndirectY, 5);
    op!(0xA2, Ldx, Immediate, 2);
    op!(0xA6, Ldx, ZeroPage, 3);
    op!(0xB6, Ldx, ZeroPageY, 4);
    op!(0xAE, Ldx, Absolute, 4);
    op!(0xBE, Ldx, AbsoluteY, 4);
    op!(0xA0, Ldy, Immediate, 2);
    op!(0xA4, Ldy, ZeroPage, 3);
    op!(0xB4, Ldy, ZeroPageX, 4);
    op!(0xAC, Ldy, Absolute, 4);
    op!(0xBC, Ldy, AbsoluteX, 4);
    op!(0x85, Sta, ZeroPage, 3);
    op!(0x95, Sta, ZeroPageX, 4);
    op!(0x8D, Sta, Absolute, 4);
    op!(0x9D, Sta, AbsoluteX, 5);
    op!(0x99, Sta, AbsoluteY, 5);
    op!(0x81, Sta, IndirectX, 6);
    op!(0x91, Sta, IndirectY, 6);
    op!(0x86, Stx, ZeroPage, 3);
    op!(0x96, Stx, ZeroPageY, 4);
    op!(0x8E, Stx, Absolute, 4);
    op!(0x84, Sty, ZeroPage, 3);
    op!(0x94, Sty, ZeroPageX, 4);
    op!(0x8C, Sty, Absolute, 4);
    op!(0xAA, Tax, Implied, 2);
    op!(0xA8, Tay, Implied, 2);
    op!(0xBA, Tsx, Implied, 2);
    op!(0x8A, Txa, Implied, 2);
    op!(0x9A, Txs, Implied, 2);
    op!(0x98, Tya, Implied, 2);

    // Transfers / stack
    op!(0x48, Pha, Implied, 3);
    op!(0x08, Php, Implied, 3);
    op!(0x68, Pla, Implied, 4);
    op!(0x28, Plp, Implied, 4);

    // Arithmetic / logic
    op!(0x69, Adc, Immediate, 2);
    op!(0x65, Adc, ZeroPage, 3);
    op!(0x75, Adc, ZeroPageX, 4);
    op!(0x6D, Adc, Absolute, 4);
    op!(0x7D, Adc, AbsoluteX, 4);
    op!(0x79, Adc, AbsoluteY, 4);
    op!(0x61, Adc, IndirectX, 6);
    op!(0x71, Adc, IndirectY, 5);
    op!(0xE9, Sbc, Immediate, 2);
    op!(0xE5, Sbc, ZeroPage, 3);
    op!(0xF5, Sbc, ZeroPageX, 4);
    op!(0xED, Sbc, Absolute, 4);
    op!(0xFD, Sbc, AbsoluteX, 4);
    op!(0xF9, Sbc, AbsoluteY, 4);
    op!(0xE1, Sbc, IndirectX, 6);
    op!(0xF1, Sbc, IndirectY, 5);
    op!(0x29, And, Immediate, 2);
    op!(0x25, And, ZeroPage, 3);
    op!(0x35, And, ZeroPageX, 4);
    op!(0x2D, And, Absolute, 4);
    op!(0x3D, And, AbsoluteX, 4);
    op!(0x39, And, AbsoluteY, 4);
    op!(0x21, And, IndirectX, 6);
    op!(0x31, And, IndirectY, 5);
    op!(0x09, Ora, Immediate, 2);
    op!(0x05, Ora, ZeroPage, 3);
    op!(0x15, Ora, ZeroPageX, 4);
    op!(0x0D, Ora, Absolute, 4);
    op!(0x1D, Ora, AbsoluteX, 4);
    op!(0x19, Ora, AbsoluteY, 4);
    op!(0x01, Ora, IndirectX, 6);
    op!(0x11, Ora, IndirectY, 5);
    op!(0x49, Eor, Immediate, 2);
    op!(0x45, Eor, ZeroPage, 3);
    op!(0x55, Eor, ZeroPageX, 4);
    op!(0x4D, Eor, Absolute, 4);
    op!(0x5D, Eor, AbsoluteX, 4);
    op!(0x59, Eor, AbsoluteY, 4);
    op!(0x41, Eor, IndirectX, 6);
    op!(0x51, Eor, IndirectY, 5);

    // Comparisons
    op!(0xC9, Cmp, Immediate, 2);
    op!(0xC5, Cmp, ZeroPage, 3);
    op!(0xD5, Cmp, ZeroPageX, 4);
    op!(0xCD, Cmp, Absolute, 4);
    op!(0xDD, Cmp, AbsoluteX, 4);
    op!(0xD9, Cmp, AbsoluteY, 4);
    op!(0xC1, Cmp, IndirectX, 6);
    op!(0xD1, Cmp, IndirectY, 5);
    op!(0xE0, Cpx, Immediate, 2);
    op!(0xE4, Cpx, ZeroPage, 3);
    op!(0xEC, Cpx, Absolute, 4);
    op!(0xC0, Cpy, Immediate, 2);
    op!(0xC4, Cpy, ZeroPage, 3);
    op!(0xCC, Cpy, Absolute, 4);
    op!(0x24, Bit, ZeroPage, 3);
    op!(0x2C, Bit, Absolute, 4);

    // Shifts and rotates
    op!(0x0A, Asl, Accumulator, 2);
    op!(0x06, Asl, ZeroPage, 5);
    op!(0x16, Asl, ZeroPageX, 6);
    op!(0x0E, Asl, Absolute, 6);
    op!(0x1E, Asl, AbsoluteX, 7);
    op!(0x4A, Lsr, Accumulator, 2);
    op!(0x46, Lsr, ZeroPage, 5);
    op!(0x56, Lsr, ZeroPageX, 6);
    op!(0x4E, Lsr, Absolute, 6);
    op!(0x5E, Lsr, AbsoluteX, 7);
    op!(0x2A, Rol, Accumulator, 2);
    op!(0x26, Rol, ZeroPage, 5);
    op!(0x36, Rol, ZeroPageX, 6);
    op!(0x2E, Rol, Absolute, 6);
    op!(0x3E, Rol, AbsoluteX, 7);
    op!(0x6A, Ror, Accumulator, 2);
    op!(0x66, Ror, ZeroPage, 5);
    op!(0x76, Ror, ZeroPageX, 6);
    op!(0x6E, Ror, Absolute, 6);
    op!(0x7E, Ror, AbsoluteX, 7);

    // Increments / decrements
    op!(0xE6, Inc, ZeroPage, 5);
    op!(0xF6, Inc, ZeroPageX, 6);
    op!(0xEE, Inc, Absolute, 6);
    op!(0xFE, Inc, AbsoluteX, 7);
    op!(0xC6, Dec, ZeroPage, 5);
    op!(0xD6, Dec, ZeroPageX, 6);
    op!(0xCE, Dec, Absolute, 6);
    op!(0xDE, Dec, AbsoluteX, 7);
    op!(0xE8, Inx, Implied, 2);
    op!(0xC8, Iny, Implied, 2);
    op!(0xCA, Dex, Implied, 2);
    op!(0x88, Dey, Implied, 2);

    // Control flow
    op!(0x4C, Jmp, Absolute, 3);
    op!(0x6C, Jmp, Indirect, 5);
    op!(0x20, Jsr, Absolute, 6);
    op!(0x60, Rts, Implied, 6);
    op!(0x40, Rti, Implied, 6);
    op!(0x00, Brk, Implied, 7);
    op!(0x90, Bcc, Relative, 2);
    op!(0xB0, Bcs, Relative, 2);
    op!(0xF0, Beq, Relative, 2);
    op!(0x30, Bmi, Relative, 2);
    op!(0xD0, Bne, Relative, 2);
    op!(0x10, Bpl, Relative, 2);
    op!(0x50, Bvc, Relative, 2);
    op!(0x70, Bvs, Relative, 2);

    // Flags and no-ops
    op!(0x18, Clc, Implied, 2);
    op!(0x38, Sec, Implied, 2);
    op!(0x58, Cli, Implied, 2);
    op!(0x78, Sei, Implied, 2);
    op!(0xD8, Cld, Implied, 2);
    op!(0xF8, Sed, Implied, 2);
    op!(0xB8, Clv, Implied, 2);
    op!(0xEA, Nop, Implied, 2);

    table
}

/// Complete lookup table for the 256 possible opcode bytes.
pub const OPCODE_TABLE: [Option<OpInfo>; 256] = build_table();

pub fn opcode_info(opcode: u8) -> Option<OpInfo> {
    OPCODE_TABLE[opcode as usize]
}

/// Find the opcode byte implementing `mnemonic` with `mode`.
pub fn opcode_for(mnemonic: Mnemonic, mode: AddressMode) -> Option<u8> {
    OPCODE_TABLE.iter().enumerate().find_map(|(code, info)| {
        info.filter(|info| info.mnemonic == mnemonic && info.mode == mode)
            .map(|_| code as u8)
    })
}

/// Every addressing mode a mnemonic is available in, in a stable order.
pub fn modes_for(mnemonic: Mnemonic) -> Vec<AddressMode> {
    let mut modes = Vec::new();
    for info in OPCODE_TABLE.iter().flatten() {
        if info.mnemonic == mnemonic && !modes.contains(&info.mode) {
            modes.push(info.mode);
        }
    }
    modes
}
