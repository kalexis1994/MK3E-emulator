//! Endpoint zero only. No vendor commands, bulk endpoints, flash or MIDI operations.
use crate::{
    controller::USB,
    descriptors::{CONFIG, DEVICE, Entry},
    registers::{read, write},
};
const STATUS: usize = USB + 0x44;
const ADDRESS: usize = USB + 0x4c;
const PMA: usize = 0x4000_9800;
const RESET: u32 = 0x400;
const COMPLETE: u32 = 0x8000;
const SETUP: u32 = 0x800;
const TX_DONE: u32 = 0x80;
const RX_DONE: u32 = 0x8000;
const RX_BUFFER: u32 = 0x8400_0080;
const NAK: u32 = 0x20;
const VALID: u32 = 0x30;
const STALL: u32 = 0x10;

pub struct Endpoint {
    entry: Entry,
    pending_address: Option<u8>,
    configuration: u8,
}

fn arm(state: u32, tx: u32) {
    write(PMA + 4, RX_BUFFER);
    write(USB, 0x200 | ((state ^ (0x3000 | tx)) & 0x3030));
}

fn transmit(bytes: &[u8]) -> u32 {
    for (i, chunk) in bytes.chunks(4).enumerate() {
        let mut word = [0; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        write(PMA + 64 + 4 * i, u32::from_le_bytes(word));
    }
    write(PMA, 64 | ((bytes.len() as u32) << 16));
    VALID
}

impl Endpoint {
    pub fn new(registers: [u8; 3]) -> Self {
        Self {
            entry: Entry::new(registers),
            pending_address: None,
            configuration: 0,
        }
    }

    fn request(&mut self, packet: [u8; 8]) -> u32 {
        let addressed = read(ADDRESS) & 127 != 0;
        let limit = u16::from_le_bytes([packet[6], packet[7]]) as usize;
        match packet {
            [128, 6, 0, kind @ (1 | 2), 0, 0, _, _] if limit > 0 => {
                let descriptor = if kind == 1 { &DEVICE } else { &CONFIG };
                transmit(&descriptor[..limit.min(descriptor.len())])
            }
            [128, 6, index, 3, lo, hi, _, _] if limit > 0 => {
                let mut output = [0; 64];
                match self
                    .entry
                    .string(index, u16::from_le_bytes([lo, hi]), &mut output)
                {
                    Some(size) => transmit(&output[..limit.min(size)]),
                    None => STALL,
                }
            }
            [0, 5, address @ 0..=127, 0, 0, 0, 0, 0] if self.configuration == 0 => {
                self.pending_address = Some(address);
                transmit(&[])
            }
            [0, 9, value @ 0..=1, 0, 0, 0, 0, 0] if addressed => {
                self.configuration = value;
                transmit(&[])
            }
            [128, 8, 0, 0, 0, 0, 1, 0] if addressed => transmit(&[self.configuration]),
            [128, 0, 0, 0, 0, 0, 2, 0] if addressed => transmit(&[0, 0]),
            [129, 0, 0, 0, 0, 0, 2, 0] if self.configuration == 1 => transmit(&[0, 0]),
            [129, 10, 0, 0, 0, 0, 1, 0] if self.configuration == 1 => transmit(&[0]),
            [1, 11, 0, 0, 0, 0, 0, 0] if self.configuration == 1 => transmit(&[]),
            _ => STALL,
        }
    }

    pub fn poll(&mut self) {
        let flags = read(STATUS);
        if flags & RESET != 0 {
            self.pending_address = None;
            self.configuration = 0;
            write(STATUS, 0xffff ^ RESET);
            write(PMA, 64);
            arm(read(USB), NAK);
            write(ADDRESS, 128);
        } else if flags & (COMPLETE | 15) == COMPLETE {
            let state = read(USB);
            if state & (RX_DONE | SETUP) == RX_DONE | SETUP {
                self.pending_address = None;
                write(PMA, 64);
                let tx = if read(PMA + 4) & 0x03ff_ffff == 0x0008_0080 {
                    let mut packet = [0; 8];
                    packet[..4].copy_from_slice(&read(PMA + 128).to_le_bytes());
                    packet[4..].copy_from_slice(&read(PMA + 132).to_le_bytes());
                    self.request(packet)
                } else {
                    STALL
                };
                arm(state, tx);
            } else if state & (RX_DONE | TX_DONE) != 0 {
                if state & TX_DONE != 0
                    && let Some(address) = self.pending_address.take()
                {
                    write(ADDRESS, 128 | u32::from(address));
                }
                arm(state, NAK);
            }
        }
    }
}
