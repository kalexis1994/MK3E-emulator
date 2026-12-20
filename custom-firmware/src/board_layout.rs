//! Virtual board contract shared by the ARM guest and the desktop emulator.
//! These registers exist only in the lab.
pub const PORT: u32 = 0x4000_0000;
pub const PRESSED_BUTTONS: u32 = PORT;
pub const ENCODER_DELTA: u32 = PORT + 4;
pub const SOFT_KEY_RGB: u32 = PORT + 8;
pub const LCD: u32 = PORT + 0x400;
pub const WIDTH: usize = 128;
pub const HEIGHT: usize = 64;
pub const DISPLAY_BYTES: usize = WIDTH * HEIGHT / 8;

pub const HOME: u32 = 1;
pub const BACK: u32 = 2;
pub const PREVIOUS: u32 = 4;
pub const NEXT: u32 = 8;
pub const ACCEPT: u32 = 16;
