//! Offline application entry experiment. No board drivers or host services.
#![no_std]
#![no_main]

use core::{arch::global_asm, panic::PanicInfo};

global_asm!(include_str!("../../firmware/startup-probe/src/reset.s"));

#[used]
#[unsafe(link_section = ".external_interrupts")]
static INTERRUPTS: [extern "C" fn() -> !; 31] = [unexpected_interrupt; 31];

// Different values at both ends expose partial copies and off-by-one errors.
#[used]
static mut INITIALIZED_WORDS: [u32; 2] = [0x1234_5678, 0x90ab_cdef];
#[used]
static mut ZEROED_WORDS: [u32; 8] = [0; 8];

#[unsafe(link_section = ".ready")]
#[unsafe(no_mangle)]
pub extern "C" fn startup_complete() -> ! {
    loop {
        // SAFETY: idle only, with configurable interrupts still masked.
        unsafe { core::arch::asm!("wfi", options(nomem, nostack)) }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn unexpected_interrupt() -> ! {
    loop {
        core::hint::spin_loop();
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unexpected_interrupt()
}
