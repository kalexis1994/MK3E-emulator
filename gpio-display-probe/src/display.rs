//! Software mode 3 serial output. Keep the inherited core clock and use PB3..7 only.
use crate::registers::{modify, read, write};

const GPIO_CLOCK: usize = 0x4002_1034;
const PORT: usize = 0x5000_0400;
const SET_RESET: usize = PORT + 0x18;
const CLOCK: u32 = 1 << 3;
const DATA_MODE: u32 = 1 << 4;
const DATA: u32 = 1 << 5;
const RESET: u32 = 1 << 6;
const SELECT: u32 = 1 << 7;
const PINS: u32 = CLOCK | DATA_MODE | DATA | RESET | SELECT;

pub fn prepare_pins() -> bool {
    modify(GPIO_CLOCK, 0, 2);
    if !(0..1024).any(|_| read(GPIO_CLOCK) & 2 != 0) {
        return false;
    }
    write(
        SET_RESET,
        CLOCK | SELECT | ((RESET | DATA_MODE | DATA) << 16),
    );
    modify(PORT + 4, PINS, 0);
    modify(PORT + 8, 0xffc0, 0);
    modify(PORT + 12, 0xffc0, 0);
    modify(PORT, 0xffc0, 0x5540);
    true
}

fn settle() {
    // SAFETY: only a local register and flags change. Duration is not calibrated.
    unsafe {
        core::arch::asm!("2:", "subs {n}, #1", "bne 2b",
            n=inout(reg) 160_000u32 => _, options(nostack,nomem))
    }
}

#[inline(always)]
fn edge_delay() {
    // SAFETY: eight explicit Thumb NOPs, without touching registers or memory.
    unsafe {
        core::arch::asm!(
            ".rept 8",
            "nop",
            ".endr",
            options(nostack, nomem, preserves_flags)
        )
    }
}

pub(crate) fn send(data: bool, bytes: &[u8]) {
    write(SET_RESET, if data { DATA_MODE } else { DATA_MODE << 16 });
    write(SET_RESET, SELECT << 16);
    for byte in bytes {
        for bit in (0..8).rev() {
            let level = if byte & (1 << bit) != 0 {
                DATA
            } else {
                DATA << 16
            };
            write(SET_RESET, (CLOCK << 16) | level);
            // Leave setup and hold time on either side of the rising edge.
            edge_delay();
            write(SET_RESET, CLOCK);
            edge_delay();
        }
    }
    write(SET_RESET, SELECT);
    write(SET_RESET, DATA_MODE << 16);
}

fn frame(pixels: &[u8; 1024]) {
    for (page, bytes) in pixels.chunks_exact(128).enumerate() {
        send(false, &[0xb0 + page as u8]);
        send(false, &[0x10, 4]);
        send(true, bytes);
    }
}

pub fn show(marker: &[u8; 1024]) {
    for level in [RESET, RESET << 16, RESET] {
        write(SET_RESET, level);
        settle();
    }
    for command in [0xe2, 0xa2, 0xa1, 0xc0, 0x24] {
        send(false, &[command]);
    }
    send(false, &[0x81, 0x28]);
    send(false, &[0x2f]);
    settle();
    frame(&[0; 1024]);
    for command in [0xa6, 0xaf, 0x40] {
        send(false, &[command]);
    }
    frame(marker);
}
