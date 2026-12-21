//! STM32G0 ADC1, PA0..7 on bank zero. Poll one short sequence per active scan.
//! No ADC interrupt or DMA channel competes with the panel or LCD.
use crate::panel::{modify, read, write};

const PORT_A: usize = 0x5000_0000;
const PORT_B: usize = 0x5000_0400;
const BANK: u32 = 1 << 10;
const CLOCK: usize = 0x4002_1040;
const RESET: usize = 0x4002_1030;
const ADC_ENABLE: u32 = 1 << 20;
const STATUS: usize = 0x4001_2400;
const CONTROL: usize = STATUS + 8;
const REGULATOR: u32 = 1 << 28;
const CALIBRATE: u32 = 1 << 31;
const ENABLE: u32 = 1;
const START: u32 = 4;
const EOC: u32 = 4;
const OVERRUN: u32 = 16;
const CHANNEL_READY: u32 = 1 << 13;

fn wait(register: usize, mask: u32, target: u32, attempts: u16) -> bool {
    (0..attempts).any(|_| read(register) & mask == target)
}

pub(super) fn initialize() -> bool {
    // The build 746 DMA/timer trace drives PB10 low for samples from bank 0.
    write(PORT_B + 0x28, BANK);
    modify(PORT_B + 4, BANK, 0);
    modify(PORT_B, 3 << 20, 1 << 20);
    modify(PORT_A + 12, 0xffff, 0);
    modify(PORT_A, 0xffff, 0xffff);
    modify(CLOCK, 0, ADC_ENABLE);
    let _ = read(CLOCK);
    modify(RESET, 0, ADC_ENABLE);
    modify(RESET, ADC_ENABLE, 0);
    write(STATUS + 0x10, 1 << 30); // Synchronous PCLK/2.
    write(CONTROL, REGULATOR);
    // SAFETY: no memory or stack access. At 16 MHz this takes at least 32 us.
    for _ in 0..512 {
        unsafe { core::arch::asm!("nop", options(nostack, preserves_flags)) }
    }
    write(CONTROL, REGULATOR | CALIBRATE);
    if !wait(CONTROL, CALIBRATE, 0, 4096) {
        return false;
    }
    write(STATUS + 0x0c, 1 << 14); // WAIT for DR before converting the next channel.
    write(STATUS + 0x14, 4);
    write(STATUS, CHANNEL_READY | ENABLE | EOC | OVERRUN);
    write(STATUS + 0x28, 0xff);
    if !wait(STATUS, CHANNEL_READY, CHANNEL_READY, 1024) {
        return false;
    }
    write(CONTROL, REGULATOR | ENABLE);
    wait(STATUS, ENABLE, ENABLE, 4096)
}

pub(super) fn sample() -> Option<[u16; 8]> {
    if read(CONTROL) & (ENABLE | START) != ENABLE {
        return None;
    }
    write(CONTROL, REGULATOR | ENABLE | START);
    let mut values = [0; 8];
    for value in &mut values {
        if !wait(STATUS, EOC | OVERRUN, EOC, 96) {
            return None;
        }
        *value = (read(STATUS + 0x40) & 0xfff) as u16;
    }
    Some(values)
}
