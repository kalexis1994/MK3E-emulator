//! The virtual board is the only source of volatile I/O in this build.
use crate::{board_layout::*, lcd::Lcd};
use core::ptr::{read_volatile, write_volatile};

pub fn present(display: &Lcd, editing: bool) {
    let mint = [10, 63, 47];
    let white = [28, 34, 40];
    let amber = [63, 32, 5];
    let colors = [if editing { amber } else { white }, white, white, mint];
    // SAFETY: The virtual board maps 4 KiB at PORT. Both ranges fit this page.
    unsafe {
        for (index, byte) in display.bytes.iter().enumerate() {
            write_volatile((LCD as *mut u8).add(index), *byte);
        }
        for (index, byte) in colors.as_flattened().iter().enumerate() {
            write_volatile((SOFT_KEY_RGB as *mut u8).add(index), *byte);
        }
    }
}

pub fn wait_for_input() -> (u32, i32) {
    // SAFETY: SVC yields to the lab, which resumes with two aligned input words.
    unsafe {
        core::arch::asm!("svc #0");
        (
            read_volatile(PRESSED_BUTTONS as *const u32),
            read_volatile(ENCODER_DELTA as *const i32),
        )
    }
}
