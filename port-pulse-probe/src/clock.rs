//! Select HSI16 and poll the core timer without interrupts.
use crate::registers::{modify, read, write};

pub const RCC: usize = 0x4002_1000;
const CONTROL: usize = 0xe000_e010;
const RELOAD: usize = CONTROL + 4;
const CURRENT: usize = CONTROL + 8;
const COUNT_FLAG: u32 = 1 << 16;

pub fn wait_for(address: usize, mask: u32, target: u32) -> bool {
    (0..8192).any(|_| read(address) & mask == target)
}

pub fn prepare() -> bool {
    stop();
    modify(RCC, 0, 1 << 8);
    if !wait_for(RCC, 1 << 10, 1 << 10) {
        return false;
    }
    modify(RCC + 8, 7, 0);
    if !wait_for(RCC + 8, 0x38, 0) {
        return false;
    }
    modify(RCC, 0x3800, 0);
    modify(RCC + 8, 0x7f00, 0);
    read(RCC) & 0x3800 == 0 && read(RCC + 8) & 0x7f3f == 0
}

pub fn start() {
    write(RELOAD, 15_999);
    write(CURRENT, 0);
    write(CONTROL, 5);
}

pub fn wait_ms(duration: u32) -> bool {
    (0..duration).all(|_| wait_for(CONTROL, COUNT_FLAG, COUNT_FLAG))
}

pub fn stop() {
    write(CONTROL, 0);
}
