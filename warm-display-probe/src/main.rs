//! Offline warm-panel experiment. Only the inherited display bus and stack are needed.
#![no_std]
#![no_main]

use core::{arch::global_asm, panic::PanicInfo};

#[allow(dead_code)]
#[path = "../../gpio-display-probe/src/display.rs"]
mod display;
#[path = "../../entry-probe/src/registers.rs"]
mod registers;
mod stripe;

global_asm!(include_str!("reset.s"));

#[used]
#[unsafe(link_section = ".external_interrupts")]
static INTERRUPTS: [extern "C" fn() -> !; 31] = [unexpected_interrupt; 31];

unsafe extern "C" {
    fn marker_stop(status: u32) -> !;
}

fn stop(status: u32) -> ! {
    // SAFETY: terminal leaf, observed in the emulator before it enters its loop.
    unsafe { marker_stop(status) }
}

fn take_idle_bus() -> bool {
    use registers::{modify, read, write};
    const PORT: usize = 0x5000_0400;
    const GPIO_CLOCK: usize = 0x4002_1034;
    const CLOCK: u32 = 1 << 3;
    const RESET_AND_SELECT: u32 = (1 << 6) | (1 << 7);
    const SERIAL_MODES: u32 = (3 << 6) | (3 << 10);
    // Match build 746's LCD pin modes. PB4/6/7 are outputs, PB3/5 alternate.
    if read(GPIO_CLOCK) & 2 == 0
        || read(PORT) & 0xffc0 != 0x5980
        || read(PORT + 4) & 0xf8 != 0
        || read(PORT + 0x10) & RESET_AND_SELECT != RESET_AND_SELECT
    {
        return false;
    }
    // Preload SCK high before switching only PB3 and PB5. Never drive reset.
    write(PORT + 0x18, CLOCK);
    modify(PORT, SERIAL_MODES, (1 << 6) | (1 << 10));
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn draw_entry(mask: u32, control: u32) -> ! {
    if !take_idle_bus() {
        stop(1);
    }
    display::send(false, &[0xb0]);
    display::send(false, &[0x10, 4]);
    display::send(true, &stripe::render(mask, control));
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
