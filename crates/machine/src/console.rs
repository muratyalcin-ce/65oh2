//! A tiny text console backed by a byte stream from the emulated machine.

const CAPACITY: usize = 32 * 1024;

/// Text output device. Programs write bytes to `$F000` to print.
#[derive(Clone, Debug, Default)]
pub struct Console {
    text: String,
}

impl Console {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn write_byte(&mut self, byte: u8) {
        match byte {
            b'\n' => self.text.push('\n'),
            b'\r' => {}
            b'\t' => self.text.push_str("    "),
            0x08 => {
                // Backspace erases one character, staying on the current line.
                if !self.text.ends_with('\n') {
                    self.text.pop();
                }
            }
            0x0C => self.text.clear(),
            0x20..=0x7E => self.text.push(byte as char),
            _ => self.text.push('\u{FFFD}'),
        }

        if self.text.len() > CAPACITY {
            let cut = self.text.len() - CAPACITY;
            let cut = self.text[cut..]
                .find('\n')
                .map(|offset| cut + offset + 1)
                .unwrap_or(cut);
            self.text.drain(..cut);
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The most recent `count` lines, oldest first.
    pub fn lines(&self, count: usize) -> Vec<String> {
        let mut lines: Vec<String> = self.text.lines().map(str::to_string).collect();
        if self.text.ends_with('\n') && lines.is_empty() {
            lines.push(String::new());
        }
        let start = lines.len().saturating_sub(count);
        lines.split_off(start)
    }

    pub fn clear(&mut self) {
        self.text.clear();
    }
}
