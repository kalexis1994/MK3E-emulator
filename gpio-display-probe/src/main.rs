//! A fixed entry marker using the LCD pins alone. No application USB stack.
#![no_std]
#![no_main]

use core::{arch::global_asm, panic::PanicInfo};

mod display;
mod marker;
#[path = "../../entry-probe/src/registers.rs"]
mod registers;

global_asm!(include_str!("../../firmware/startup-probe/src/reset.s"));
global_asm!(
    r#"
    .syntax unified
    .thumb
    .section .text.gpio_stop,"ax",%progbits
    .global gpio_stop
    .thumb_func
gpio_stop:
    wfi
    b gpio_stop
"#
);

unsafe extern "C" {
    fn gpio_stop(status: u32) -> !;
}

#[used]
#[unsafe(link_section = ".external_interrupts")]
static INTERRUPTS: [extern "C" fn() -> !; 31] = [unexpected_interrupt; 31];

fn stop(status: u32) -> ! {
    // SAFETY: the leaf never returns. R0 is observed only by the emulator.
    unsafe { gpio_stop(status) }
}

#[unsafe(link_section = ".ready")]
#[unsafe(no_mangle)]
pub extern "C" fn startup_complete() -> ! {
    registers::write(0xe000_e010, 0);
    if !display::prepare_pins() {
        stop(1);
    }
    display::show(&marker::RF_04);
    stop(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn unexpected_interrupt() -> ! {
    stop(2)
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    stop(3)
}
