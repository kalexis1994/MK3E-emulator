//! RF 07 / RF 08. Emit one finite D+ signature after recording entry. No endpoint stack.
#![no_std]
#![no_main]

use core::{arch::global_asm, panic::PanicInfo};

mod clock;
#[path = "../../entry-probe/src/registers.rs"]
mod registers;
mod signal;

global_asm!(
    ".set PULSE_PROBE, 1",
    ".set ENTRY_DELAY, {delayed}",
    include_str!("../../early-entry-probe/src/reset.s"),
    r#"
    .global pulse_stop
    .thumb_func
pulse_stop:
    wfi
    b pulse_stop
"#,
    delayed = const cfg!(entry_delay) as u8,
);

unsafe extern "C" {
    fn unexpected_interrupt() -> !;
    fn pulse_stop(result: u32) -> !;
}

#[used]
#[unsafe(no_mangle)]
static mut entry_record: [u32; 8] = [0; 8];

#[used]
#[unsafe(link_section = ".external_interrupts")]
static INTERRUPTS: [unsafe extern "C" fn() -> !; 31] = [unexpected_interrupt; 31];

#[unsafe(no_mangle)]
pub extern "C" fn emit_marker() -> ! {
    let status = signal::run();
    // SAFETY: the terminal leaf preserves R0 for the emulator and never returns.
    unsafe { pulse_stop(status) }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    // SAFETY: fixed non-returning trap with no memory accesses.
    unsafe { unexpected_interrupt() }
}
