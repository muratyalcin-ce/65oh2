//! A 64 x 32 monochrome framebuffer, one byte per pixel.

pub const DISPLAY_WIDTH: usize = 64;
pub const DISPLAY_HEIGHT: usize = 32;
pub const DISPLAY_SIZE: usize = DISPLAY_WIDTH * DISPLAY_HEIGHT;

#[derive(Clone, Debug)]
pub struct Display {
    pixels: Box<[u8; DISPLAY_SIZE]>,
}

impl Default for Display {
    fn default() -> Self {
        Self::new()
    }
}

impl Display {
    pub fn new() -> Self {
        Self {
            pixels: Box::new([0; DISPLAY_SIZE]),
        }
    }

    pub fn pixels(&self) -> &[u8; DISPLAY_SIZE] {
        &self.pixels
    }

    pub fn clear(&mut self) {
        self.pixels.fill(0);
    }

    pub fn get(&self, index: usize) -> u8 {
        self.pixels[index % DISPLAY_SIZE]
    }

    pub fn set(&mut self, index: usize, value: u8) {
        self.pixels[index % DISPLAY_SIZE] = value;
    }

    pub fn pixel(&self, x: usize, y: usize) -> u8 {
        self.get(y * DISPLAY_WIDTH + x)
    }
}
