//! A small, dependency-free MOS 6502 emulator core.
//!
//! ```
//! use mos6502::{Bus, Cpu, Memory};
//!
//! let mut memory = Memory::new();
//! // LDA #$42, STA $0200, BRK
//! memory.load(0x0600, &[0xA9, 0x42, 0x8D, 0x00, 0x02, 0x00]);
//! memory.set_reset_vector(0x0600);
//!
//! let mut cpu = Cpu::new();
//! cpu.reset(&mut memory);
//! cpu.step(&mut memory);
//! cpu.step(&mut memory);
//!
//! assert_eq!(cpu.a, 0x42);
//! assert_eq!(memory.peek(0x0200), 0x42);
//! ```

pub mod bus;
pub mod cpu;
pub mod disassembler;
pub mod opcodes;

pub use bus::{Bus, Memory};
pub use cpu::{BREAK, CARRY, Cpu, DECIMAL, INTERRUPT_DISABLE, NEGATIVE, OVERFLOW, UNUSED, ZERO};
pub use disassembler::{Instruction, disassemble};
pub use opcodes::{AddressMode, Mnemonic, OpInfo, opcode_for, opcode_info};
