//! The scan selects five rows twice each. Advance the phase once per
//! complete scan, keeping both quadrature pairs stable across the two reads.
use super::{
    cortex_m::{Processor, read_word},
    panel_inputs::read_pin_descriptor,
};
use crate::firmware::memory_layout::ENCODER_DESCRIPTORS;
use anyhow::{Result, ensure};
use std::collections::VecDeque;

pub(super) const INPUT_PORT: u64 = 0x5000_0810;
pub(super) const PAIR_MASK: u32 = 0x0780;
const ENCODERS: usize = 10;
const FIRST_ROW: u32 = 11;
const FIRST_ENCODER_ID: u32 = 0x41;
const PHASES: [u32; 4] = [0, 2, 3, 1];

#[derive(Default)]
struct Rotor {
    pending: VecDeque<i8>,
    phase: u8,
}

#[derive(Default)]
pub(super) struct EncoderMatrix {
    rotors: [Rotor; ENCODERS],
}

impl EncoderMatrix {
    pub fn connect(cpu: &Processor) -> Result<Self> {
        let mut matrix = Self::default();
        ensure!(
            read_word(cpu, ENCODER_DESCRIPTORS)? & 0xff == ENCODERS as u32,
            "Unexpected encoder count"
        );
        for (index, rotor) in matrix.rotors.iter_mut().enumerate() {
            let entry = ENCODER_DESCRIPTORS + index as u64 * 28;
            let listener = u64::from(read_word(cpu, entry + 8)?);
            let row = FIRST_ROW + index as u32 / 2;
            let pair = if index % 2 == 0 { 9 } else { 7 };
            ensure!(
                read_word(cpu, listener + 4)? == FIRST_ENCODER_ID + index as u32
                    && read_pin_descriptor(cpu, entry + 16)? == (INPUT_PORT, 1 << row)
                    && read_pin_descriptor(cpu, entry + 20)? == (INPUT_PORT, 1 << pair)
                    && read_pin_descriptor(cpu, entry + 24)? == (INPUT_PORT, 1 << (pair + 1)),
                "Unexpected wiring for encoder {index}"
            );
            rotor.phase = 2;
        }
        Ok(matrix)
    }

    pub fn turn(&mut self, index: usize, steps: i8) {
        let pending = &mut self.rotors[index].pending;
        let count = usize::from(steps.unsigned_abs()).min((128 - pending.len()) / 2);
        pending.extend(std::iter::repeat_n(steps.signum(), 2 * count));
    }

    pub fn advance(&mut self) {
        for rotor in &mut self.rotors {
            if let Some(direction) = rotor.pending.pop_front() {
                rotor.phase = (rotor.phase as i8 - direction).rem_euclid(4) as u8;
            }
        }
    }

    pub fn levels(&self, row: u32) -> u32 {
        let first = (row.trailing_zeros() - FIRST_ROW) as usize * 2;
        let pair = |index: usize| PHASES[self.rotors[index].phase as usize];
        (pair(first) << 9) | (pair(first + 1) << 7)
    }
}
