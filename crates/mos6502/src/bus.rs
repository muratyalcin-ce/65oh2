//! Memory bus abstraction and a plain 64 KiB RAM implementation.

/// Anything the CPU can read from and write to.
pub trait Bus {
    fn read(&mut self, address: u16) -> u8;
    fn write(&mut self, address: u16, value: u8);

    /// Read a little-endian 16-bit word.
    fn read_word(&mut self, address: u16) -> u16 {
        let low = self.read(address) as u16;
        let high = self.read(address.wrapping_add(1)) as u16;
        low | (high << 8)
    }
}

/// 64 KiB of flat RAM, useful for tests and simple programs.
#[derive(Clone, Debug)]
pub struct Memory {
    bytes: Box<[u8; 65536]>,
}

impl Default for Memory {
    fn default() -> Self {
        Self::new()
    }
}

impl Memory {
    pub fn new() -> Self {
        Self {
            bytes: Box::new([0; 65536]),
        }
    }

    /// Copy `data` into memory starting at `address`.
    pub fn load(&mut self, address: u16, data: &[u8]) {
        let start = address as usize;
        let end = (start + data.len()).min(65536);
        self.bytes[start..end].copy_from_slice(&data[..end - start]);
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.bytes[..]
    }

    pub fn as_mut_slice(&mut self) -> &mut [u8] {
        &mut self.bytes[..]
    }

    pub fn peek(&self, address: u16) -> u8 {
        self.bytes[address as usize]
    }

    pub fn poke(&mut self, address: u16, value: u8) {
        self.bytes[address as usize] = value;
    }

    /// Install a reset vector pointing at `address`.
    pub fn set_reset_vector(&mut self, address: u16) {
        let [lo, hi] = address.to_le_bytes();
        self.bytes[0xFFFC] = lo;
        self.bytes[0xFFFD] = hi;
    }
}

impl Bus for Memory {
    fn read(&mut self, address: u16) -> u8 {
        self.bytes[address as usize]
    }

    fn write(&mut self, address: u16, value: u8) {
        self.bytes[address as usize] = value;
    }
}
