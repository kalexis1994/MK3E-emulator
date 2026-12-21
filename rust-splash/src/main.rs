//! Only the first LCD presentation in KeyLab Essential 61 mk3 build 746.
#![no_std]
#![no_main]
mod band;

use core::{arch::global_asm, panic::PanicInfo, ptr};

global_asm!(
    ".section .startup_display_call,\"ax\",%progbits",
    ".thumb",
    ".thumb_func",
    ".global present_startup",
    "present_startup:",
    "bl show_rust_band",
);

const SPLASH_PAGE: *mut [u8; 128] = 0x2000_0734 as _;
const SYSTEM_TICKS: *const u32 = 0x2000_d1f4 as _;

#[unsafe(no_mangle)]
pub extern "C" fn show_rust_band(panel: u32, pixels: u32) -> u32 {
    // SAFETY: the stock page presenter accepts the panel and its eight-page buffer.
    // The startup call owns the initialized first page until the synchronous send returns.
    unsafe {
        let present: extern "C" fn(u32, u32) -> u32 = core::mem::transmute(0x0800_95b9usize);
        if pixels != SPLASH_PAGE as u32 || panel != 0x2000_2130 {
            return present(panel, pixels);
        }
        band::render(&mut *SPLASH_PAGE, ptr::read_volatile(SYSTEM_TICKS) as u16);
        let result = present(panel, pixels);
        // The complete first page of the pinned original is white.
        for byte in &mut *SPLASH_PAGE {
            ptr::write_volatile(byte, 255);
        }
        result
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
