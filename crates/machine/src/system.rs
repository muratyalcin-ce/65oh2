//! The system bus that connects the CPU to RAM and the peripherals.

use mos6502::{Bus, Memory};

use crate::console::Console;
use crate::display::{DISPLAY_SIZE, Display};

pub const CONSOLE_DATA: u16 = 0xF000;
pub const CONSOLE_STATUS: u16 = 0xF001;
pub const KEYBOARD_DATA: u16 = 0xF002;
pub const DISPLAY_BASE: u16 = 0xF100;
pub const DISPLAY_END: u16 = DISPLAY_BASE + DISPLAY_SIZE as u16 - 1;

/// RAM plus a handful of memory-mapped devices.
#[derive(Clone, Debug)]
pub struct System {
    memory: Memory,
    console: Console,
    display: Display,
    key: Option<u8>,
}

impl Default for System {
    fn default() -> Self {
        Self::new()
    }
}

impl System {
    pub fn new() -> Self {
        Self {
            memory: Memory::new(),
            console: Console::new(),
            display: Display::new(),
            key: None,
        }
    }

    /// Copy bytes into RAM.
    pub fn load(&mut self, address: u16, data: &[u8]) {
        self.memory.load(address, data);
    }

    /// Install a reset vector pointing at `address`.
    pub fn set_reset_vector(&mut self, address: u16) {
        self.memory.set_reset_vector(address);
    }

    /// Read RAM without touching any device.
    pub fn peek(&self, address: u16) -> u8 {
        self.memory.peek(address)
    }

    /// Write RAM without touching any device.
    pub fn poke(&mut self, address: u16, value: u8) {
        self.memory.poke(address, value);
    }

    pub fn ram(&self) -> &[u8] {
        self.memory.as_slice()
    }

    pub fn console(&self) -> &Console {
        &self.console
    }

    pub fn display(&self) -> &Display {
        &self.display
    }

    pub fn reset_devices(&mut self) {
        self.console.clear();
        self.display.clear();
        self.key = None;
    }

    pub fn clear_console(&mut self) {
        self.console.clear();
    }

    pub fn clear_display(&mut self) {
        self.display.clear();
    }

    /// Latch a key for the emulated program to read at `$F002`.
    pub fn press_key(&mut self, byte: u8) {
        self.key = Some(byte);
    }

    pub fn key_pending(&self) -> bool {
        self.key.is_some()
    }

    pub fn clear(&mut self) {
        self.memory = Memory::new();
        self.reset_devices();
    }
}

impl Bus for System {
    fn read(&mut self, address: u16) -> u8 {
        match address {
            CONSOLE_DATA => 0,
            CONSOLE_STATUS => u8::from(self.key.is_some()),
            KEYBOARD_DATA => self.key.take().unwrap_or(0),
            DISPLAY_BASE..=DISPLAY_END => self.display.get((address - DISPLAY_BASE) as usize),
            _ => self.memory.read(address),
        }
    }

    fn write(&mut self, address: u16, value: u8) {
        match address {
            CONSOLE_DATA => self.console.write_byte(value),
            DISPLAY_BASE..=DISPLAY_END => {
                self.display.set((address - DISPLAY_BASE) as usize, value)
            }
            _ => self.memory.write(address, value),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mos6502::Cpu;
    use mos6502_asm::SAMPLE_PROGRAM;

    #[test]
    fn maps_peripherals_and_ram() {
        let mut system = System::new();
        system.write(CONSOLE_DATA, b'H');
        system.write(CONSOLE_DATA, b'i');
        assert_eq!(system.console().text(), "Hi");

        system.write(0x0200, 0x42);
        assert_eq!(system.read(0x0200), 0x42);

        system.press_key(b'A');
        assert_eq!(system.read(CONSOLE_STATUS), 1);
        assert_eq!(system.read(KEYBOARD_DATA), b'A');
        assert_eq!(system.read(CONSOLE_STATUS), 0);

        system.write(DISPLAY_BASE, 1);
        assert_eq!(system.display().pixel(0, 0), 1);
        assert_eq!(system.read(DISPLAY_BASE), 1);
    }

    #[test]
    fn sample_program_draws_and_prints() {
        let program = mos6502_asm::assemble(SAMPLE_PROGRAM).expect("sample should assemble");
        let mut system = System::new();
        for segment in &program.segments {
            system.load(segment.address, &segment.bytes);
        }
        system.set_reset_vector(program.entry);

        let mut cpu = Cpu::new();
        cpu.reset(&mut system);

        for _ in 0..1_000_000 {
            if system.peek(cpu.pc) == 0x00 {
                break;
            }
            cpu.step(&mut system);
        }

        assert_eq!(system.console().text(), "Hello, 6502!");
        assert!(
            system.display().pixels().iter().any(|pixel| *pixel != 0),
            "the demo should draw something on the display"
        );
    }
}
