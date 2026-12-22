//! Standalone emulator experiment. No USB, SPI, MIDI, bank reads or host mailbox.
#![no_std]
#![no_main]

use core::{arch::global_asm, panic::PanicInfo};
mod pad_frame;
mod pattern;
mod registers;
mod startup;

global_asm!(include_str!("../../firmware/startup-probe/src/reset.s"));
global_asm!(
    r#"
    .syntax unified
    .thumb
    .section .text.marker,"ax",%progbits
    .global hold_frame, hold_loop, marker_stop
    .thumb_func
hold_frame:
    nop
    .thumb_func
hold_loop:
    subs r0, #1
    bne hold_loop
    bx lr
    .thumb_func
marker_stop:
    wfi
    b marker_stop
"#
);

unsafe extern "C" {
    fn hold_frame(iterations: u32);
    fn marker_stop(status: u32) -> !;
}

#[used]
#[unsafe(link_section = ".external_interrupts")]
static INTERRUPTS: [extern "C" fn() -> !; 31] = [unexpected_interrupt; 31];

fn stop(status: u32) -> ! {
    // SAFETY: non-returning leaf. The emulator records R0 before sleep.
    unsafe { marker_stop(status) }
}

#[unsafe(link_section = ".ready")]
#[unsafe(no_mangle)]
pub extern "C" fn startup_complete() -> ! {
    if !startup::prepare_timer_clock() {
        stop(1);
    }
    startup::configure_led_output();
    for _ in 0..2 {
        for step in 0..pattern::STEPS.len() {
            if !startup::send_frame(pattern::colors(step)) {
                stop(2);
            }
            // SAFETY: fixed integer delay. Wall-clock duration is uncalibrated.
            unsafe { hold_frame(6_000_000) }
        }
    }
    stop(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn unexpected_interrupt() -> ! {
    stop(3)
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    stop(4)
}
