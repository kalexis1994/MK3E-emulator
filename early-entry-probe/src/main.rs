//! RF 06. The entire reset path is a single stackless Thumb routine.
#![no_std]
#![no_main]

use core::{arch::global_asm, panic::PanicInfo};

global_asm!(include_str!("reset.s"));

unsafe extern "C" {
    fn unexpected_interrupt() -> !;
}

#[used]
#[unsafe(link_section = ".external_interrupts")]
static INTERRUPTS: [unsafe extern "C" fn() -> !; 31] = [unexpected_interrupt; 31];

// The linker reserves this space. Reset never assumes that BSS was cleared.
#[used]
#[unsafe(no_mangle)]
static mut entry_record: [u32; 8] = [0; 8];

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    // SAFETY: the exception sink is a non-returning branch to itself.
    unsafe { unexpected_interrupt() }
}
