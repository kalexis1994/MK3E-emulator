//! USB device pull-up only. No descriptor, USB transfer or persistent write.
use crate::{
    clock::{self, RCC, wait_for},
    registers::{modify, read, write},
};

const USB: usize = 0x4000_5c00;
const RESET: usize = RCC + 0x2c;
const ENABLE: usize = RCC + 0x3c;
const USB_CLOCK: usize = RCC + 0x58;
const USB_BIT: u32 = 1 << 13;
const HSI48: u32 = 1 << 22;
const PULLUP: usize = USB + 0x58;
const D_PLUS: u32 = 1 << 15;
const INTERVALS_MS: [u32; 9] = [30, 250, 60, 350, 30, 250, 30, 350, 60];

fn prepare_transceiver() -> bool {
    modify(RCC, 0, HSI48);
    if !wait_for(RCC, HSI48 * 3, HSI48 * 3) {
        return false;
    }
    modify(USB_CLOCK, 0x3000, 0);
    modify(ENABLE, 0, USB_BIT);
    if read(USB_CLOCK) & 0x3000 != 0 || read(ENABLE) & USB_BIT == 0 {
        return false;
    }
    modify(RESET, USB_BIT, 0);
    if read(RESET) & USB_BIT != 0 {
        return false;
    }
    write(USB + 0x40, 1);
    // Allow analog startup with the digital interface held in reset.
    if !clock::wait_ms(2) {
        return false;
    }
    write(USB + 0x40, 0);
    write(USB + 0x44, 0);
    read(PULLUP) & D_PLUS == 0
}

fn transmit() -> bool {
    if !clock::wait_ms(600) {
        return false;
    }
    for (index, duration) in INTERVALS_MS.into_iter().enumerate() {
        let level = if index % 2 == 0 { D_PLUS } else { 0 };
        modify(PULLUP, D_PLUS, level);
        if read(PULLUP) & D_PLUS != level || !clock::wait_ms(duration) {
            return false;
        }
    }
    true
}

pub fn run() -> u32 {
    modify(RESET, 0, USB_BIT);
    if read(RESET) & USB_BIT == 0 || !clock::prepare() {
        return 1;
    }
    clock::start();
    let status = if !prepare_transceiver() {
        2
    } else {
        let complete = transmit();
        modify(PULLUP, D_PLUS, 0);
        u32::from(!complete || read(PULLUP) & D_PLUS != 0) * 3
    };
    modify(RESET, 0, USB_BIT);
    clock::stop();
    status
}
