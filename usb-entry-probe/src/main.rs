//! RF 05. No mutable globals, constructors, display, timers or USB interrupts.
#![no_std]
#![no_main]

use core::{arch::global_asm, panic::PanicInfo};
mod controller;
mod descriptors;
mod endpoint;
#[path = "../../entry-probe/src/registers.rs"]
mod registers;

global_asm!(include_str!("reset.s"));

unsafe extern "C" {
    fn poll_forever(endpoint: *mut core::ffi::c_void) -> !;
    fn entry_failed() -> !;
}

#[used]
#[unsafe(link_section = ".external_interrupts")]
static INTERRUPTS: [extern "C" fn() -> !; 31] = [unexpected_interrupt; 31];

#[unsafe(link_section = ".ready")]
#[unsafe(no_mangle)]
pub extern "C" fn startup_complete(mask: u32, control: u32, exception: u32) -> ! {
    let mut endpoint = endpoint::Endpoint::new([mask as u8, control as u8, exception as u8]);
    registers::write(0xe000_e010, 0);
    if !controller::attach() {
        unexpected_interrupt();
    }
    // SAFETY: this stack frame lives forever. The poll loop is the sole owner.
    unsafe { poll_forever((&raw mut endpoint).cast()) }
}

#[unsafe(no_mangle)]
extern "C" fn poll_once(endpoint: &mut endpoint::Endpoint) {
    endpoint.poll();
}

#[unsafe(no_mangle)]
pub extern "C" fn unexpected_interrupt() -> ! {
    // SAFETY: this leaf sleeps without returning or accessing memory.
    unsafe { entry_failed() }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unexpected_interrupt()
}
