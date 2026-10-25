//! Simple 6502 disassembler used by the memory viewer.

use crate::opcodes::{AddressMode, opcode_info};

/// One decoded instruction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instruction {
    pub address: u16,
    pub bytes: Vec<u8>,
    pub text: String,
}

impl Instruction {
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
}

/// Decode the instruction at `address`, reading bytes through `peek`.
pub fn disassemble(peek: impl Fn(u16) -> u8, address: u16) -> Instruction {
    let opcode = peek(address);
    let Some(info) = opcode_info(opcode) else {
        return Instruction {
            address,
            bytes: vec![opcode],
            text: format!("{opcode:02X}      ???"),
        };
    };

    let size = info.mode.size() as usize;
    let mut bytes = Vec::with_capacity(size);
    for offset in 0..size {
        bytes.push(peek(address.wrapping_add(offset as u16)));
    }

    let operand = format_operand(info.mode, &bytes, address);
    let text = if operand.is_empty() {
        info.mnemonic.as_str().to_string()
    } else {
        format!("{} {}", info.mnemonic.as_str(), operand)
    };

    let bytes_text = bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ");

    Instruction {
        address,
        bytes,
        text: format!("{bytes_text:<9} {text}"),
    }
}

fn format_operand(mode: AddressMode, bytes: &[u8], address: u16) -> String {
    let byte = |index: usize| bytes.get(index).copied().unwrap_or(0);
    let word = || u16::from_le_bytes([byte(1), byte(2)]);

    match mode {
        AddressMode::Implied => String::new(),
        AddressMode::Accumulator => "A".to_string(),
        AddressMode::Immediate => format!("#${:02X}", byte(1)),
        AddressMode::ZeroPage => format!("${:02X}", byte(1)),
        AddressMode::ZeroPageX => format!("${:02X},X", byte(1)),
        AddressMode::ZeroPageY => format!("${:02X},Y", byte(1)),
        AddressMode::Absolute => format!("${:04X}", word()),
        AddressMode::AbsoluteX => format!("${:04X},X", word()),
        AddressMode::AbsoluteY => format!("${:04X},Y", word()),
        AddressMode::Indirect => format!("(${:04X})", word()),
        AddressMode::IndirectX => format!("(${:02X},X)", byte(1)),
        AddressMode::IndirectY => format!("(${:02X}),Y", byte(1)),
        AddressMode::Relative => {
            let target = address
                .wrapping_add(2)
                .wrapping_add(byte(1) as i8 as i16 as u16);
            format!("${target:04X}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::Memory;

    #[test]
    fn disassembles_common_modes() {
        let mut memory = Memory::new();
        memory.load(0x0600, &[0xA9, 0x42, 0x8D, 0x00, 0x02, 0xD0, 0xFE]);

        let instruction = disassemble(|address| memory.peek(address), 0x0600);
        assert_eq!(instruction.bytes, vec![0xA9, 0x42]);
        assert!(instruction.text.contains("LDA #$42"));

        let instruction = disassemble(|address| memory.peek(address), 0x0602);
        assert_eq!(instruction.bytes.len(), 3);
        assert!(instruction.text.contains("STA $0200"));

        let instruction = disassemble(|address| memory.peek(address), 0x0605);
        assert!(instruction.text.contains("BNE $0605"));
    }

    #[test]
    fn disassembles_illegal_opcodes() {
        let mut memory = Memory::new();
        memory.poke(0x0600, 0x02);
        let instruction = disassemble(|address| memory.peek(address), 0x0600);
        assert_eq!(instruction.bytes, vec![0x02]);
        assert!(instruction.text.contains("???"));
    }
}
