//! Only the timer clock, GPIOC and the LED DMA path are required.
use crate::registers::{modify, read, write};

const RCC: usize = 0x4002_1000;
const TIMER: usize = 0x4000_0400;
const DMA_STATUS: usize = 0x4002_0000;
const DMA_CHANNEL: usize = 0x4002_0044;

fn wait_for(address: usize, mask: u32, expected: u32, budget: usize) -> bool {
    (0..budget).any(|_| read(address) & mask == expected)
}

pub fn prepare_timer_clock() -> bool {
    write(0xe000_e010, 0);
    modify(RCC, 0x3800, 1 << 8);
    if !wait_for(RCC, 1 << 10, 1 << 10, 8192) {
        return false;
    }
    modify(RCC + 8, 7, 0);
    if !wait_for(RCC + 8, 0x38, 0, 8192) {
        return false;
    }
    modify(RCC + 8, 0x7f00, 0);
    modify(RCC + 0x34, 0, 4);
    modify(RCC + 0x38, 0, 1);
    modify(RCC + 0x3c, 0, 2);
    if !wait_for(RCC + 0x34, 4, 4, 8192)
        || !wait_for(RCC + 0x38, 1, 1, 8192)
        || !wait_for(RCC + 0x3c, 2, 2, 8192)
    {
        return false;
    }
    // Refuse a channel already owned by another transfer.
    if read(DMA_CHANNEL) & 1 != 0 {
        return false;
    }
    modify(RCC + 0x2c, 0, 2);
    modify(RCC + 0x2c, 2, 0);
    modify(0x5000_0804, 1 << 6, 0);
    modify(0x5000_080c, 3 << 12, 0);
    true
}

pub fn configure_led_output() {
    // PC6 AF1, PWM mode 1 with preload, CC1 DMA request.
    modify(0x5000_0820, 15 << 24, 1 << 24);
    modify(0x5000_0800, 3 << 12, 2 << 12);
    write(TIMER, 0);
    write(TIMER + 0x28, 0);
    write(TIMER + 0x2c, 19);
    write(TIMER + 0x18, 0x68);
    write(TIMER + 0x34, 0);
    write(TIMER + 0x14, 1);
    write(TIMER + 0x20, 1);
    write(0x4002_080c, 32);
    write(DMA_CHANNEL, 0x590);
    write(DMA_CHANNEL + 8, (TIMER + 0x34) as u32);
}

pub fn send_frame(pads: [[u8; 3]; 8]) -> bool {
    use crate::pad_frame::{PULSE_COUNT, encode};
    use core::sync::atomic::{Ordering, compiler_fence};

    static mut PULSES: [u16; PULSE_COUNT] = [0; PULSE_COUNT];
    // SAFETY: interrupts are masked. Only this loop owns the channel and
    // it waits for completion and disables DMA before reusing this buffer.
    unsafe { encode(&mut *(&raw mut PULSES), pads) };
    compiler_fence(Ordering::Release);
    write(DMA_STATUS + 4, 0xf000);
    write(DMA_CHANNEL + 12, (&raw const PULSES) as u32);
    write(DMA_CHANNEL + 4, PULSE_COUNT as u32);
    write(TIMER + 0x24, 0);
    write(TIMER + 0x0c, 0x200);
    write(DMA_CHANNEL, 0x591);
    write(TIMER, 1);
    let completed = wait_for(DMA_STATUS, 0xa000, 0x2000, 65_536);
    write(TIMER, 0);
    write(DMA_CHANNEL, 0x590);
    completed
}
