//! Shared colors and typography for the workbench.
//!
//! The visual language is intentionally flat: no rounded corners, white
//! borders, a pitch-black background and a limited high-saturation palette.

/// Bundled pixel terminal font (SIL Open Font License, see `assets/fonts/OFL.txt`).
///
/// VT323 advances exactly 0.4 em. Sizes that are multiples of 5 give integer
/// six-pixel advances at 15 px, which keeps the outline rasterizer sharp.
pub const MONO_FONT: &str = "VT323";

pub const BG: u32 = 0x000000;
pub const PANEL: u32 = 0x000000;
pub const PANEL_ALT: u32 = 0x0a0a0a;
pub const BORDER: u32 = 0xf2f2f2;
pub const TEXT: u32 = 0xffffff;
pub const MUTED: u32 = 0xc0c0c0;
pub const MUTED_DIM: u32 = 0x707070;
pub const ACCENT: u32 = 0x00f0ff;
pub const ACCENT_DIM: u32 = 0x003b44;
pub const GREEN: u32 = 0x00f000;
pub const RED: u32 = 0xf00000;
pub const YELLOW: u32 = 0xf0f000;
pub const EDITOR_BG: u32 = 0x000000;
pub const EDITOR_CURRENT_LINE: u32 = 0x0d0d0d;
pub const CONSOLE_BG: u32 = 0x000000;
pub const DISPLAY_OFF: u32 = 0x000000;
pub const DISPLAY_ON: u32 = 0x00f000;
pub const DISPLAY_DIM: u32 = 0x00a000;
pub const DISPLAY_BRIGHT: u32 = 0x90ff90;
pub const ERROR_BG: u32 = 0x200000;

pub const SELECTION: u32 = 0x00505a;
pub const DEBUG_LINE: u32 = 0x002000;

pub const SYNTAX_COMMENT: u32 = 0x6f8f7a;
pub const SYNTAX_MNEMONIC: u32 = 0x74ccff;
pub const SYNTAX_DIRECTIVE: u32 = 0xffd75e;
pub const SYNTAX_NUMBER: u32 = 0xff8ad8;
pub const SYNTAX_LABEL: u32 = 0x63f28f;
pub const SYNTAX_SYMBOL: u32 = 0xd6dee9;
pub const SYNTAX_REGISTER: u32 = 0xffb86c;
pub const SYNTAX_STRING: u32 = 0x9dffb0;
pub const SYNTAX_PUNCT: u32 = 0xf4f7fa;
pub const SYNTAX_ERROR: u32 = 0xf00000;

pub const UI_FONT_SIZE: f32 = 15.0;
pub const CODE_FONT_SIZE: f32 = 20.0;
