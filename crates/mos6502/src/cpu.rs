//! Core MOS 6502 CPU.

use crate::bus::Bus;
use crate::opcodes::{AddressMode, Mnemonic, OpInfo, opcode_info};

pub const CARRY: u8 = 0x01;
pub const ZERO: u8 = 0x02;
pub const INTERRUPT_DISABLE: u8 = 0x04;
pub const DECIMAL: u8 = 0x08;
pub const BREAK: u8 = 0x10;
pub const UNUSED: u8 = 0x20;
pub const OVERFLOW: u8 = 0x40;
pub const NEGATIVE: u8 = 0x80;

const STACK_BASE: u16 = 0x0100;
const RESET_VECTOR: u16 = 0xFFFC;
const IRQ_VECTOR: u16 = 0xFFFE;
const NMI_VECTOR: u16 = 0xFFFA;

/// A 6502 processor.
///
/// All registers are public so debuggers can display them directly. Use
/// [`Cpu::step`] to execute one instruction.
#[derive(Clone, Debug)]
pub struct Cpu {
    pub a: u8,
    pub x: u8,
    pub y: u8,
    /// Stack pointer (offset into page 1).
    pub sp: u8,
    pub pc: u16,
    /// Processor status register.
    pub p: u8,
    /// Total cycles executed since construction/reset.
    pub cycles: u64,
    /// The opcode most recently executed (useful for breakpoint-style UIs).
    pub last_opcode: u8,
}

impl Default for Cpu {
    fn default() -> Self {
        Self::new()
    }
}

impl Cpu {
    pub fn new() -> Self {
        Self {
            a: 0,
            x: 0,
            y: 0,
            sp: 0xFD,
            pc: 0,
            p: UNUSED | INTERRUPT_DISABLE,
            cycles: 0,
            last_opcode: 0,
        }
    }

    /// Perform a hardware reset: clear registers, load PC from `$FFFC`.
    pub fn reset(&mut self, bus: &mut impl Bus) {
        self.a = 0;
        self.x = 0;
        self.y = 0;
        self.sp = 0xFD;
        self.p = UNUSED | INTERRUPT_DISABLE;
        self.cycles = 0;
        self.pc = bus.read_word(RESET_VECTOR);
        self.last_opcode = 0;
    }

    /// Execute a single instruction and return the number of cycles it took.
    ///
    /// Unofficial opcodes are treated as two-cycle no-ops.
    pub fn step(&mut self, bus: &mut impl Bus) -> u64 {
        let opcode = bus.read(self.pc);
        self.pc = self.pc.wrapping_add(1);
        self.last_opcode = opcode;

        let Some(info) = opcode_info(opcode) else {
            self.cycles = self.cycles.wrapping_add(2);
            return 2;
        };

        let cycles = self.execute(info, bus);
        self.cycles = self.cycles.wrapping_add(cycles);
        cycles
    }

    /// Trigger a maskable interrupt. Returns the cycle cost, or `None` if
    /// interrupts are disabled.
    pub fn irq(&mut self, bus: &mut impl Bus) -> Option<u64> {
        if self.flag(INTERRUPT_DISABLE) {
            None
        } else {
            Some(self.interrupt(bus, IRQ_VECTOR))
        }
    }

    /// Trigger a non-maskable interrupt.
    pub fn nmi(&mut self, bus: &mut impl Bus) -> u64 {
        self.interrupt(bus, NMI_VECTOR)
    }

    fn interrupt(&mut self, bus: &mut impl Bus, vector: u16) -> u64 {
        let pc = self.pc;
        self.push(bus, (pc >> 8) as u8);
        self.push(bus, pc as u8);
        self.push(bus, (self.p & !BREAK) | UNUSED);
        self.set_flag(INTERRUPT_DISABLE, true);
        self.pc = bus.read_word(vector);
        self.cycles = self.cycles.wrapping_add(7);
        7
    }

    // ------------------------------------------------------------------
    // Registers and flags
    // ------------------------------------------------------------------

    pub fn flag(&self, flag: u8) -> bool {
        self.p & flag != 0
    }

    pub fn set_flag(&mut self, flag: u8, on: bool) {
        if on {
            self.p |= flag;
        } else {
            self.p &= !flag;
        }
        self.p |= UNUSED;
    }

    pub fn status(&self) -> u8 {
        self.p | UNUSED
    }

    /// The eight flags in N V - B D I Z C order, for compact display.
    pub fn flags_string(&self) -> String {
        let mut out = String::with_capacity(8);
        for (flag, letter) in [
            (NEGATIVE, 'N'),
            (OVERFLOW, 'V'),
            (UNUSED, '-'),
            (BREAK, 'B'),
            (DECIMAL, 'D'),
            (INTERRUPT_DISABLE, 'I'),
            (ZERO, 'Z'),
            (CARRY, 'C'),
        ] {
            out.push(if self.flag(flag) {
                letter
            } else {
                letter.to_ascii_lowercase()
            });
        }
        out
    }

    fn set_nz(&mut self, value: u8) {
        self.set_flag(ZERO, value == 0);
        self.set_flag(NEGATIVE, value & 0x80 != 0);
    }

    // ------------------------------------------------------------------
    // Stack
    // ------------------------------------------------------------------

    pub fn push(&mut self, bus: &mut impl Bus, value: u8) {
        bus.write(STACK_BASE | self.sp as u16, value);
        self.sp = self.sp.wrapping_sub(1);
    }

    pub fn pull(&mut self, bus: &mut impl Bus) -> u8 {
        self.sp = self.sp.wrapping_add(1);
        bus.read(STACK_BASE | self.sp as u16)
    }

    // ------------------------------------------------------------------
    // Effective addresses
    // ------------------------------------------------------------------

    fn read_word_pc(&mut self, bus: &mut impl Bus) -> u16 {
        let low = bus.read(self.pc) as u16;
        let high = bus.read(self.pc.wrapping_add(1)) as u16;
        self.pc = self.pc.wrapping_add(2);
        low | (high << 8)
    }

    /// Resolve an operand into an address, advancing PC as needed.
    /// Returns `(address, page_crossed)`.
    fn effective_address(&mut self, mode: AddressMode, bus: &mut impl Bus) -> (u16, bool) {
        match mode {
            AddressMode::Immediate => {
                let address = self.pc;
                self.pc = self.pc.wrapping_add(1);
                (address, false)
            }
            AddressMode::ZeroPage => {
                let address = bus.read(self.pc) as u16;
                self.pc = self.pc.wrapping_add(1);
                (address, false)
            }
            AddressMode::ZeroPageX => {
                let base = bus.read(self.pc);
                self.pc = self.pc.wrapping_add(1);
                (base.wrapping_add(self.x) as u16, false)
            }
            AddressMode::ZeroPageY => {
                let base = bus.read(self.pc);
                self.pc = self.pc.wrapping_add(1);
                (base.wrapping_add(self.y) as u16, false)
            }
            AddressMode::Absolute => (self.read_word_pc(bus), false),
            AddressMode::AbsoluteX => {
                let base = self.read_word_pc(bus);
                let address = base.wrapping_add(self.x as u16);
                (address, page_crossed(base, address))
            }
            AddressMode::AbsoluteY => {
                let base = self.read_word_pc(bus);
                let address = base.wrapping_add(self.y as u16);
                (address, page_crossed(base, address))
            }
            AddressMode::Indirect => {
                let pointer = self.read_word_pc(bus);
                // The original 6502 fails to carry from $xxFF to $xx00.
                let high_address = if pointer & 0x00FF == 0x00FF {
                    pointer & 0xFF00
                } else {
                    pointer.wrapping_add(1)
                };
                let low = bus.read(pointer) as u16;
                let high = bus.read(high_address) as u16;
                (low | (high << 8), false)
            }
            AddressMode::IndirectX => {
                let zero_page = bus.read(self.pc);
                self.pc = self.pc.wrapping_add(1);
                let pointer = zero_page.wrapping_add(self.x);
                let low = bus.read(pointer as u16) as u16;
                let high = bus.read(pointer.wrapping_add(1) as u16) as u16;
                (low | (high << 8), false)
            }
            AddressMode::IndirectY => {
                let zero_page = bus.read(self.pc);
                self.pc = self.pc.wrapping_add(1);
                let low = bus.read(zero_page as u16) as u16;
                let high = bus.read(zero_page.wrapping_add(1) as u16) as u16;
                let base = low | (high << 8);
                let address = base.wrapping_add(self.y as u16);
                (address, page_crossed(base, address))
            }
            AddressMode::Implied | AddressMode::Accumulator | AddressMode::Relative => {
                unreachable!("address mode has no effective address")
            }
        }
    }

    // ------------------------------------------------------------------
    // Instruction execution
    // ------------------------------------------------------------------

    fn execute(&mut self, info: OpInfo, bus: &mut impl Bus) -> u64 {
        let base = info.cycles as u64;
        match info.mnemonic {
            Mnemonic::Lda => {
                let (address, crossed) = self.effective_address(info.mode, bus);
                self.a = bus.read(address);
                self.set_nz(self.a);
                base + read_penalty(info.mode, crossed)
            }
            Mnemonic::Ldx => {
                let (address, crossed) = self.effective_address(info.mode, bus);
                self.x = bus.read(address);
                self.set_nz(self.x);
                base + read_penalty(info.mode, crossed)
            }
            Mnemonic::Ldy => {
                let (address, crossed) = self.effective_address(info.mode, bus);
                self.y = bus.read(address);
                self.set_nz(self.y);
                base + read_penalty(info.mode, crossed)
            }
            Mnemonic::Sta => {
                let (address, _) = self.effective_address(info.mode, bus);
                bus.write(address, self.a);
                base
            }
            Mnemonic::Stx => {
                let (address, _) = self.effective_address(info.mode, bus);
                bus.write(address, self.x);
                base
            }
            Mnemonic::Sty => {
                let (address, _) = self.effective_address(info.mode, bus);
                bus.write(address, self.y);
                base
            }
            Mnemonic::Adc => {
                let (address, crossed) = self.effective_address(info.mode, bus);
                let value = bus.read(address);
                self.adc(value);
                base + read_penalty(info.mode, crossed)
            }
            Mnemonic::Sbc => {
                let (address, crossed) = self.effective_address(info.mode, bus);
                let value = bus.read(address);
                self.sbc(value);
                base + read_penalty(info.mode, crossed)
            }
            Mnemonic::And => {
                let (address, crossed) = self.effective_address(info.mode, bus);
                self.a &= bus.read(address);
                self.set_nz(self.a);
                base + read_penalty(info.mode, crossed)
            }
            Mnemonic::Ora => {
                let (address, crossed) = self.effective_address(info.mode, bus);
                self.a |= bus.read(address);
                self.set_nz(self.a);
                base + read_penalty(info.mode, crossed)
            }
            Mnemonic::Eor => {
                let (address, crossed) = self.effective_address(info.mode, bus);
                self.a ^= bus.read(address);
                self.set_nz(self.a);
                base + read_penalty(info.mode, crossed)
            }
            Mnemonic::Cmp => {
                let (address, crossed) = self.effective_address(info.mode, bus);
                self.compare(self.a, bus.read(address));
                base + read_penalty(info.mode, crossed)
            }
            Mnemonic::Cpx => {
                let (address, crossed) = self.effective_address(info.mode, bus);
                self.compare(self.x, bus.read(address));
                base + read_penalty(info.mode, crossed)
            }
            Mnemonic::Cpy => {
                let (address, crossed) = self.effective_address(info.mode, bus);
                self.compare(self.y, bus.read(address));
                base + read_penalty(info.mode, crossed)
            }
            Mnemonic::Bit => {
                let (address, crossed) = self.effective_address(info.mode, bus);
                let value = bus.read(address);
                self.set_flag(ZERO, self.a & value == 0);
                self.set_flag(NEGATIVE, value & NEGATIVE != 0);
                self.set_flag(OVERFLOW, value & OVERFLOW != 0);
                base + read_penalty(info.mode, crossed)
            }
            Mnemonic::Asl => {
                if info.mode == AddressMode::Accumulator {
                    self.a = self.asl(self.a);
                } else {
                    let (address, _) = self.effective_address(info.mode, bus);
                    let value = bus.read(address);
                    bus.write(address, self.asl(value));
                }
                base
            }
            Mnemonic::Lsr => {
                if info.mode == AddressMode::Accumulator {
                    self.a = self.lsr(self.a);
                } else {
                    let (address, _) = self.effective_address(info.mode, bus);
                    let value = bus.read(address);
                    bus.write(address, self.lsr(value));
                }
                base
            }
            Mnemonic::Rol => {
                if info.mode == AddressMode::Accumulator {
                    self.a = self.rol(self.a);
                } else {
                    let (address, _) = self.effective_address(info.mode, bus);
                    let value = bus.read(address);
                    bus.write(address, self.rol(value));
                }
                base
            }
            Mnemonic::Ror => {
                if info.mode == AddressMode::Accumulator {
                    self.a = self.ror(self.a);
                } else {
                    let (address, _) = self.effective_address(info.mode, bus);
                    let value = bus.read(address);
                    bus.write(address, self.ror(value));
                }
                base
            }
            Mnemonic::Inc => {
                let (address, _) = self.effective_address(info.mode, bus);
                let value = bus.read(address).wrapping_add(1);
                bus.write(address, value);
                self.set_nz(value);
                base
            }
            Mnemonic::Dec => {
                let (address, _) = self.effective_address(info.mode, bus);
                let value = bus.read(address).wrapping_sub(1);
                bus.write(address, value);
                self.set_nz(value);
                base
            }
            Mnemonic::Inx => {
                self.x = self.x.wrapping_add(1);
                self.set_nz(self.x);
                base
            }
            Mnemonic::Iny => {
                self.y = self.y.wrapping_add(1);
                self.set_nz(self.y);
                base
            }
            Mnemonic::Dex => {
                self.x = self.x.wrapping_sub(1);
                self.set_nz(self.x);
                base
            }
            Mnemonic::Dey => {
                self.y = self.y.wrapping_sub(1);
                self.set_nz(self.y);
                base
            }
            Mnemonic::Tax => {
                self.x = self.a;
                self.set_nz(self.x);
                base
            }
            Mnemonic::Tay => {
                self.y = self.a;
                self.set_nz(self.y);
                base
            }
            Mnemonic::Tsx => {
                self.x = self.sp;
                self.set_nz(self.x);
                base
            }
            Mnemonic::Txa => {
                self.a = self.x;
                self.set_nz(self.a);
                base
            }
            Mnemonic::Txs => {
                self.sp = self.x;
                base
            }
            Mnemonic::Tya => {
                self.a = self.y;
                self.set_nz(self.a);
                base
            }
            Mnemonic::Pha => {
                self.push(bus, self.a);
                base
            }
            Mnemonic::Php => {
                self.push(bus, self.status() | BREAK);
                base
            }
            Mnemonic::Pla => {
                self.a = self.pull(bus);
                self.set_nz(self.a);
                base
            }
            Mnemonic::Plp => {
                self.p = (self.pull(bus) & !BREAK) | UNUSED;
                base
            }
            Mnemonic::Jmp => {
                self.pc = match info.mode {
                    AddressMode::Indirect => {
                        let (address, _) = self.effective_address(info.mode, bus);
                        address
                    }
                    _ => self.read_word_pc(bus),
                };
                base
            }
            Mnemonic::Jsr => {
                let address = self.read_word_pc(bus);
                let return_address = self.pc.wrapping_sub(1);
                self.push(bus, (return_address >> 8) as u8);
                self.push(bus, return_address as u8);
                self.pc = address;
                base
            }
            Mnemonic::Rts => {
                let low = self.pull(bus) as u16;
                let high = self.pull(bus) as u16;
                self.pc = (low | (high << 8)).wrapping_add(1);
                base
            }
            Mnemonic::Rti => {
                self.p = (self.pull(bus) & !BREAK) | UNUSED;
                let low = self.pull(bus) as u16;
                let high = self.pull(bus) as u16;
                self.pc = low | (high << 8);
                base
            }
            Mnemonic::Brk => {
                let return_address = self.pc.wrapping_add(1);
                self.push(bus, (return_address >> 8) as u8);
                self.push(bus, return_address as u8);
                self.push(bus, self.status() | BREAK);
                self.set_flag(INTERRUPT_DISABLE, true);
                self.pc = bus.read_word(IRQ_VECTOR);
                base
            }
            Mnemonic::Bcc
            | Mnemonic::Bcs
            | Mnemonic::Beq
            | Mnemonic::Bmi
            | Mnemonic::Bne
            | Mnemonic::Bpl
            | Mnemonic::Bvc
            | Mnemonic::Bvs => {
                let offset = bus.read(self.pc) as i8;
                self.pc = self.pc.wrapping_add(1);
                let taken = match info.mnemonic {
                    Mnemonic::Bcc => !self.flag(CARRY),
                    Mnemonic::Bcs => self.flag(CARRY),
                    Mnemonic::Beq => self.flag(ZERO),
                    Mnemonic::Bmi => self.flag(NEGATIVE),
                    Mnemonic::Bne => !self.flag(ZERO),
                    Mnemonic::Bpl => !self.flag(NEGATIVE),
                    Mnemonic::Bvc => !self.flag(OVERFLOW),
                    Mnemonic::Bvs => self.flag(OVERFLOW),
                    _ => unreachable!(),
                };
                let mut cycles = base;
                if taken {
                    let from = self.pc;
                    self.pc = self.pc.wrapping_add(offset as i16 as u16);
                    cycles += 1;
                    if page_crossed(from, self.pc) {
                        cycles += 1;
                    }
                }
                cycles
            }
            Mnemonic::Clc => {
                self.set_flag(CARRY, false);
                base
            }
            Mnemonic::Sec => {
                self.set_flag(CARRY, true);
                base
            }
            Mnemonic::Cli => {
                self.set_flag(INTERRUPT_DISABLE, false);
                base
            }
            Mnemonic::Sei => {
                self.set_flag(INTERRUPT_DISABLE, true);
                base
            }
            Mnemonic::Cld => {
                self.set_flag(DECIMAL, false);
                base
            }
            Mnemonic::Sed => {
                self.set_flag(DECIMAL, true);
                base
            }
            Mnemonic::Clv => {
                self.set_flag(OVERFLOW, false);
                base
            }
            Mnemonic::Nop => base,
        }
    }

    fn compare(&mut self, register: u8, value: u8) {
        self.set_flag(CARRY, register >= value);
        self.set_nz(register.wrapping_sub(value));
    }

    fn asl(&mut self, value: u8) -> u8 {
        self.set_flag(CARRY, value & 0x80 != 0);
        let result = value << 1;
        self.set_nz(result);
        result
    }

    fn lsr(&mut self, value: u8) -> u8 {
        self.set_flag(CARRY, value & 0x01 != 0);
        let result = value >> 1;
        self.set_nz(result);
        result
    }

    fn rol(&mut self, value: u8) -> u8 {
        let carry = self.flag(CARRY) as u8;
        self.set_flag(CARRY, value & 0x80 != 0);
        let result = (value << 1) | carry;
        self.set_nz(result);
        result
    }

    fn ror(&mut self, value: u8) -> u8 {
        let carry = self.flag(CARRY) as u8;
        self.set_flag(CARRY, value & 0x01 != 0);
        let result = (value >> 1) | (carry << 7);
        self.set_nz(result);
        result
    }

    fn adc(&mut self, value: u8) {
        let a = self.a;
        let carry = self.flag(CARRY) as u16;
        let binary_sum = a as u16 + value as u16 + carry;
        let binary = binary_sum as u8;

        self.set_flag(OVERFLOW, (a ^ binary) & (value ^ binary) & NEGATIVE != 0);
        self.set_flag(ZERO, binary == 0);
        self.set_flag(NEGATIVE, binary & NEGATIVE != 0);

        if self.flag(DECIMAL) {
            let ones = (a & 0x0F) as u16 + (value & 0x0F) as u16 + carry;
            let tens = (a >> 4) as u16 + (value >> 4) as u16 + ones / 10;
            self.set_flag(CARRY, tens > 9);
            self.a = (((tens % 10) as u8) << 4) | ((ones % 10) as u8);
        } else {
            self.set_flag(CARRY, binary_sum > 0xFF);
            self.a = binary;
        }
    }

    fn sbc(&mut self, value: u8) {
        let a = self.a;
        let borrow = if self.flag(CARRY) { 0 } else { 1 };
        let binary = a.wrapping_sub(value).wrapping_sub(borrow);

        self.set_flag(OVERFLOW, (a ^ binary) & (a ^ value) & NEGATIVE != 0);
        self.set_flag(CARRY, a as u16 >= value as u16 + borrow as u16);
        self.set_flag(ZERO, binary == 0);
        self.set_flag(NEGATIVE, binary & NEGATIVE != 0);

        if self.flag(DECIMAL) {
            let mut ones = (a & 0x0F) as i16 - (value & 0x0F) as i16 - borrow as i16;
            let mut borrow_mid = 0;
            if ones < 0 {
                ones += 10;
                borrow_mid = 1;
            }
            let tens = (a >> 4) as i16 - (value >> 4) as i16 - borrow_mid;
            let mut total = tens * 10 + ones;
            if total < 0 {
                total += 100;
            }
            let total = total as u8;
            self.a = ((total / 10) << 4) | (total % 10);
        } else {
            self.a = binary;
        }
    }
}

fn page_crossed(from: u16, to: u16) -> bool {
    from & 0xFF00 != to & 0xFF00
}

fn read_penalty(mode: AddressMode, crossed: bool) -> u64 {
    u64::from(
        crossed
            && matches!(
                mode,
                AddressMode::AbsoluteX | AddressMode::AbsoluteY | AddressMode::IndirectY
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::Memory;

    fn setup(program: &[u8]) -> (Cpu, Memory) {
        let mut memory = Memory::new();
        memory.load(0x0600, program);
        let mut cpu = Cpu::new();
        cpu.pc = 0x0600;
        (cpu, memory)
    }

    fn run(program: &[u8], steps: usize) -> (Cpu, Memory) {
        let (mut cpu, mut memory) = setup(program);
        for _ in 0..steps {
            cpu.step(&mut memory);
        }
        (cpu, memory)
    }

    #[test]
    fn adc_binary_flags() {
        let (cpu, _) = run(&[0x18, 0xA9, 0x7F, 0x69, 0x01], 3);
        assert_eq!(cpu.a, 0x80);
        assert!(cpu.flag(NEGATIVE));
        assert!(cpu.flag(OVERFLOW));
        assert!(!cpu.flag(CARRY));
        assert!(!cpu.flag(ZERO));

        let (cpu, _) = run(&[0x18, 0xA9, 0xFF, 0x69, 0x01], 3);
        assert_eq!(cpu.a, 0x00);
        assert!(cpu.flag(CARRY));
        assert!(cpu.flag(ZERO));
    }

    #[test]
    fn sbc_binary_flags() {
        let (cpu, _) = run(&[0x38, 0xA9, 0x00, 0xE9, 0x01], 3);
        assert_eq!(cpu.a, 0xFF);
        assert!(!cpu.flag(CARRY));
        assert!(cpu.flag(NEGATIVE));
    }

    #[test]
    fn decimal_arithmetic() {
        let (cpu, _) = run(&[0xF8, 0x18, 0xA9, 0x09, 0x69, 0x01], 4);
        assert_eq!(cpu.a, 0x10);
        assert!(!cpu.flag(CARRY));

        let (cpu, _) = run(&[0xF8, 0x18, 0xA9, 0x99, 0x69, 0x01], 4);
        assert_eq!(cpu.a, 0x00);
        assert!(cpu.flag(CARRY));

        let (cpu, _) = run(&[0xF8, 0x38, 0xA9, 0x42, 0xE9, 0x15], 4);
        assert_eq!(cpu.a, 0x27);
        assert!(cpu.flag(CARRY));
    }

    #[test]
    fn jsr_and_rts_use_the_stack() {
        let (cpu, _) = run(
            &[
                0x20, 0x06, 0x06, // JSR $0606
                0xA9, 0x99, // LDA #$99
                0x00, // BRK
                0xA9, 0x42, // LDA #$42
                0x60, // RTS
            ],
            4,
        );
        assert_eq!(cpu.a, 0x99);
        assert_eq!(cpu.sp, 0xFD);
    }

    #[test]
    fn stack_push_and_pull() {
        let (cpu, _) = run(&[0xA9, 0x42, 0x48, 0xA9, 0x00, 0x68], 4);
        assert_eq!(cpu.a, 0x42);
        assert_eq!(cpu.sp, 0xFD);
    }

    #[test]
    fn branch_cycle_penalties() {
        let (mut cpu, mut memory) = setup(&[0xD0, 0x0C]);
        memory.poke(0x06F2, 0xD0);
        memory.poke(0x06F3, 0x0C);
        cpu.pc = 0x06F2;
        cpu.set_flag(ZERO, false);
        cpu.step(&mut memory);
        assert_eq!(cpu.pc, 0x0700);
        assert_eq!(cpu.cycles, 4);

        let (mut cpu, mut memory) = setup(&[0xF0, 0x0C]);
        memory.poke(0x06F2, 0xF0);
        memory.poke(0x06F3, 0x0C);
        cpu.pc = 0x06F2;
        cpu.set_flag(ZERO, false);
        cpu.step(&mut memory);
        assert_eq!(cpu.pc, 0x06F4);
        assert_eq!(cpu.cycles, 2);
    }

    #[test]
    fn jmp_indirect_has_the_page_wrap_bug() {
        let (mut cpu, mut memory) = setup(&[0x6C, 0xFF, 0x02]);
        memory.poke(0x02FF, 0x34);
        memory.poke(0x0200, 0x12);
        memory.poke(0x0201, 0x99);
        cpu.step(&mut memory);
        assert_eq!(cpu.pc, 0x1234);
    }

    #[test]
    fn indirect_indexed_addressing() {
        // LDA ($20,X): pointer at $0023 -> $0700
        let (mut cpu, mut memory) = setup(&[0xA1, 0x20]);
        cpu.x = 0x03;
        memory.poke(0x0023, 0x00);
        memory.poke(0x0024, 0x07);
        memory.poke(0x0700, 0xAB);
        cpu.step(&mut memory);
        assert_eq!(cpu.a, 0xAB);

        // STA ($20),Y: pointer at $0020 -> $0700, Y=1 -> $0701
        let (mut cpu, mut memory) = setup(&[0x91, 0x20]);
        cpu.a = 0x5A;
        cpu.y = 0x01;
        memory.poke(0x0020, 0x00);
        memory.poke(0x0021, 0x07);
        cpu.step(&mut memory);
        assert_eq!(memory.peek(0x0701), 0x5A);
    }

    #[test]
    fn shifts_and_rotates() {
        let (cpu, _) = run(&[0xA9, 0x81, 0x0A], 2);
        assert_eq!(cpu.a, 0x02);
        assert!(cpu.flag(CARRY));

        let (cpu, _) = run(&[0xA9, 0x01, 0x4A], 2);
        assert_eq!(cpu.a, 0x00);
        assert!(cpu.flag(CARRY));
        assert!(cpu.flag(ZERO));

        let (cpu, _) = run(&[0x38, 0xA9, 0x80, 0x2A], 3);
        assert_eq!(cpu.a, 0x01);
        assert!(cpu.flag(CARRY));

        let (cpu, _) = run(&[0x38, 0xA9, 0x01, 0x6A], 3);
        assert_eq!(cpu.a, 0x80);
        assert!(cpu.flag(CARRY));
    }

    #[test]
    fn brk_pushes_return_address_and_flags() {
        let (mut cpu, mut memory) = setup(&[0x00]);
        memory.poke(0xFFFE, 0x00);
        memory.poke(0xFFFF, 0x07);
        cpu.step(&mut memory);

        assert_eq!(cpu.pc, 0x0700);
        assert_eq!(cpu.sp, 0xFA);
        assert_eq!(memory.peek(0x01FD), 0x06);
        assert_eq!(memory.peek(0x01FC), 0x02);
        assert!(memory.peek(0x01FB) & BREAK != 0);
        assert!(cpu.flag(INTERRUPT_DISABLE));
    }

    #[test]
    fn reset_reads_the_vector() {
        let mut memory = Memory::new();
        memory.set_reset_vector(0x1234);
        let mut cpu = Cpu::new();
        cpu.a = 0x55;
        cpu.sp = 0x00;
        cpu.reset(&mut memory);
        assert_eq!(cpu.pc, 0x1234);
        assert_eq!(cpu.sp, 0xFD);
        assert_eq!(cpu.a, 0);
        assert!(cpu.flag(INTERRUPT_DISABLE));
    }

    #[test]
    fn flags_string_is_compact() {
        let cpu = Cpu::new();
        assert_eq!(cpu.flags_string(), "nv-bdIzc");
    }
}
