//! Candidate STM32G0B1 USB clock, reset and pull-up. Polling keeps IRQs masked.
use crate::registers::{modify, read, write};

pub const USB: usize = 0x4000_5c00;
const RCC: usize = 0x4002_1000;
const CRS: usize = 0x4000_6c00;
const USB_BIT: u32 = 1 << 13;

pub fn attach() -> bool {
    modify(RCC + 0x2c, 0, USB_BIT);
    if read(RCC + 0x2c) & USB_BIT == 0 {
        return false;
    }
    modify(RCC, 0, 1 << 22);
    if !(0..8192).any(|_| read(RCC) & 0xc00000 == 0xc00000) {
        return false;
    }
    modify(RCC + 0x58, 0x3000, 0);
    modify(RCC + 0x3c, 0, USB_BIT | (1 << 16));
    if read(RCC + 0x58) & 0x3000 != 0 || read(RCC + 0x3c) & 0x12000 != 0x12000 {
        return false;
    }
    // Trim HSI48 against SOF once host traffic starts.
    write(CRS, 64 << 8);
    write(CRS + 4, (2 << 28) | (0x22 << 16) | 47_999);
    write(CRS + 12, 15);
    write(CRS, (64 << 8) | 0x60);
    modify(RCC + 0x2c, USB_BIT, 0);
    if read(RCC + 0x2c) & USB_BIT != 0 {
        return false;
    }
    enable_transceiver()
}

// Separate the fixed delay from the Thumb-1 conditional timeout branches.
#[inline(never)]
fn enable_transceiver() -> bool {
    write(USB + 0x40, 1);
    let _ = read(USB + 0x40);
    // SAFETY: fixed, register-independent delay with USB reset asserted.
    unsafe {
        core::arch::asm!(
            ".rept 96",
            "nop",
            ".endr",
            options(nostack, preserves_flags)
        )
    }
    write(USB + 0x40, 0);
    write(USB + 0x44, 0);
    modify(USB + 0x58, 0, 1 << 15);
    read(USB + 0x58) & (1 << 15) != 0
}
