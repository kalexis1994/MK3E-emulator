//! Inputs are electrical samples. The guest handles switch debounce, press
//! duration, quadrature decoding, focus and parameter changes.
use super::{
    cortex_m::{Processor, read_word},
    execution_trace::MachineState,
};
use crate::firmware::memory_layout::{SWITCH_DESCRIPTORS, SWITCH_STRIDE};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use unicorn_engine::Unicorn;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum PanelButton {
    MidiChannel = 0x24,
    Bank = 0x25,
    TransposeDown = 0x26,
    TransposeUp = 0x27,
    OctaveDown = 0x28,
    OctaveUp = 0x29,
    Program = 0x2A,
    Part = 0x2B,
    Arp = 0x2C,
    Chord = 0x2D,
    Scale = 0x2E,
    Hold = 0x2F,
    Save = 0x30,
    Quantize = 0x31,
    Undo = 0x32,
    Redo = 0x33,
    Loop = 0x34,
    Rewind = 0x35,
    Forward = 0x36,
    Metronome = 0x37,
    Stop = 0x38,
    Play = 0x39,
    Record = 0x3A,
    Tap = 0x3B,
    Soft1 = 0x3C,
    Soft2 = 0x3D,
    Soft3 = 0x3E,
    Soft4 = 0x3F,
    Encoder = 0x40,
}

const PORT_A_INPUT: u64 = 0x5000_0010;
const PORT_B_INPUT: u64 = 0x5000_0410;
const PORT_C_INPUT: u64 = 0x5000_0810;
const PORT_D_INPUT: u64 = 0x5000_0C10;
const COLUMN_PORTS: [u64; 3] = [PORT_A_INPUT, PORT_B_INPUT, PORT_D_INPUT];
const SCAN_ROWS: u32 = 0xF800;
const MAIN_ENCODER_ROW: u32 = 1 << 11;
const MAIN_ENCODER_PINS: u32 = (1 << 9) | (1 << 10);
const ENCODER_PHASES: [u32; 4] = [0, 1 << 10, MAIN_ENCODER_PINS, 1 << 9];
const RESTING_PHASE: u8 = 2;
const FIRST_BUTTON: u8 = PanelButton::MidiChannel as u8;
const BUTTON_COUNT: usize = (PanelButton::Encoder as u8 - FIRST_BUTTON + 1) as usize;

#[derive(Default, Copy, Clone)]
struct SwitchContact {
    row_mask: u32,
    input_port: u64,
    column_mask: u32,
}

#[derive(Default)]
pub(super) struct PanelInputs {
    contacts: [SwitchContact; BUTTON_COUNT],
    held: u32,
    phase: u8,
    edges: VecDeque<i8>,
}

fn read_pin_descriptor(cpu: &Processor, address: u64) -> Result<(u64, u32)> {
    let descriptor = u64::from(read_word(cpu, address)?);
    Ok((
        u64::from(read_word(cpu, descriptor)?) + 0x10,
        read_word(cpu, descriptor + 4)?,
    ))
}

impl PanelInputs {
    pub(super) fn connect(cpu: &mut Processor) -> Result<Self> {
        let mut inputs = Self {
            phase: RESTING_PHASE,
            ..Self::default()
        };
        // The board initializes 29 descriptors in scan order. Recover the
        // wiring by ID rather than duplicating a second row/column table.
        for index in 0..BUTTON_COUNT {
            let entry = SWITCH_DESCRIPTORS + index as u64 * SWITCH_STRIDE;
            let listener = u64::from(read_word(cpu, entry + 4)?);
            let id = read_word(cpu, listener + 4)?;
            ensure!(
                (u32::from(FIRST_BUTTON)..=PanelButton::Encoder as u32).contains(&id),
                "Unknown switch ID {id}"
            );
            let (input_port, column_mask) = read_pin_descriptor(cpu, entry + 8)?;
            let (row_port, row_mask) = read_pin_descriptor(cpu, entry + 12)?;
            let contact = &mut inputs.contacts[id as usize - FIRST_BUTTON as usize];
            ensure!(
                row_port == PORT_B_INPUT
                    && COLUMN_PORTS.contains(&input_port)
                    && row_mask.is_power_of_two()
                    && column_mask.is_power_of_two()
                    && contact.row_mask == 0,
                "Invalid switch {id}"
            );
            *contact = SwitchContact {
                row_mask,
                input_port,
                column_mask,
            };
            update_input(cpu, input_port, column_mask, true)?;
        }
        // Two quadrature pairs share the five encoder scan rows.
        update_input(cpu, PORT_C_INPUT, 0x780, true)?;
        Ok(inputs)
    }

    pub(super) fn set_button(&mut self, button: PanelButton, down: bool) {
        let mask = 1 << (button as u8 - FIRST_BUTTON);
        if down {
            self.held |= mask;
        } else {
            self.held &= !mask;
        }
    }

    pub(super) fn turn(&mut self, detents: i8) {
        // Two transitions move the firmware cursor by one item.
        let available_detents = (128 - self.edges.len()) / 2;
        let count = usize::from(detents.unsigned_abs()).min(available_detents);
        self.edges
            .extend(std::iter::repeat_n(detents.signum(), count * 2));
    }
}

fn update_input(cpu: &mut Unicorn<MachineState>, input: u64, mask: u32, high: bool) -> Result<()> {
    let pins = read_word(cpu, input)?;
    let level = if high { pins | mask } else { pins & !mask };
    if level != pins {
        cpu.mem_write(input, &level.to_le_bytes())?;
    }
    Ok(())
}

pub(super) fn scan_selected_row(
    cpu: &mut Unicorn<MachineState>,
    port: u64,
    row: u32,
) -> Result<()> {
    if port == PORT_B_INPUT && row & SCAN_ROWS != 0 {
        let panel = cpu.get_data().panel.as_ref().expect("connected panel");
        if panel.held == 0 {
            return Ok(());
        }
        // Two held switches can share a column. Only contacts on the
        // selected row pull it low, regardless of descriptor order.
        let mut selected_columns = [0_u32; 3];
        let mut held_columns = [0_u32; 3];
        let mut remaining = panel.held;
        while remaining != 0 {
            let index = remaining.trailing_zeros() as usize;
            remaining &= remaining - 1;
            let contact = panel.contacts[index];
            let bank = COLUMN_PORTS
                .iter()
                .position(|&port| port == contact.input_port)
                .expect("validated switch port");
            held_columns[bank] |= contact.column_mask;
            if contact.row_mask & row != 0 {
                selected_columns[bank] |= contact.column_mask;
            }
        }
        for (bank, input) in COLUMN_PORTS.into_iter().enumerate() {
            if held_columns[bank] != 0 {
                let pins = read_word(cpu, input)?;
                let levels = (pins | held_columns[bank]) & !selected_columns[bank];
                if pins != levels {
                    cpu.mem_write(input, &levels.to_le_bytes())?;
                }
            }
        }
    }
    if port == PORT_C_INPUT && row & SCAN_ROWS != 0 {
        let panel = cpu.get_data_mut().panel.as_mut().expect("connected panel");
        let phase = if row == MAIN_ENCODER_ROW {
            if let Some(edge) = panel.edges.pop_front() {
                panel.phase = (panel.phase as i8 - edge).rem_euclid(4) as u8;
            }
            panel.phase
        } else {
            RESTING_PHASE
        };
        let levels = ENCODER_PHASES[phase as usize];
        let pins = read_word(cpu, PORT_C_INPUT)?;
        let updated = (pins & !MAIN_ENCODER_PINS) | levels;
        if updated != pins {
            cpu.mem_write(PORT_C_INPUT, &updated.to_le_bytes())?;
        }
    }
    Ok(())
}

pub(super) fn release_contact(cpu: &mut Processor, button: PanelButton) -> Result<()> {
    let contact =
        cpu.get_data().panel.as_ref().unwrap().contacts[(button as u8 - FIRST_BUTTON) as usize];
    update_input(cpu, contact.input_port, contact.column_mask, true)
}
