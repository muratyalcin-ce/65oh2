//! A tiny memory-mapped computer built around the 6502 core.
//!
//! The address map is deliberately simple:
//!
//! | Address range     | Device                                  |
//! |-------------------|-----------------------------------------|
//! | `$0000-$EFFF`     | RAM (zero page, stack and program)      |
//! | `$F000`           | Console data (write a byte to print)    |
//! | `$F001`           | Console status (bit 0: key available)   |
//! | `$F002`           | Keyboard data (read clears the latched key) |
//! | `$F100-$F8FF`     | 64 x 32 monochrome display (1 byte/pixel) |
//! | `$FFFA-$FFFF`     | 6502 vectors, backed by RAM             |

pub mod console;
pub mod display;
pub mod system;

pub use console::Console;
pub use display::{DISPLAY_HEIGHT, DISPLAY_SIZE, DISPLAY_WIDTH, Display};
pub use system::{CONSOLE_DATA, CONSOLE_STATUS, DISPLAY_BASE, KEYBOARD_DATA, System};
