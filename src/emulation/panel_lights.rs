//! Observe the final RGB values in the firmware's physical LED objects.
use super::{
    PanelButton,
    cortex_m::{Processor, read_word},
};
use crate::firmware::memory_layout::*;
use anyhow::{Result, ensure};
use serde::Serialize;

pub const LIGHT_COUNT: usize = 36;
const FIRST_PAD: usize = 28;
const OBJECT_COLOR_OFFSET: u64 = 24;
// A 12-byte routing object separates the two LED arrays.
const COLOR_SPAN: usize = 28 * (LIGHT_COUNT - 1) + 12 + 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Rgb(pub u8, pub u8, pub u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelLights([Rgb; LIGHT_COUNT]);

impl Default for PanelLights {
    fn default() -> Self {
        Self([Rgb::default(); LIGHT_COUNT])
    }
}

impl PanelLights {
    pub(super) fn with_native_lamps(colors: [Rgb; 12]) -> Self {
        let mut lights = Self::default();
        lights.0[FIRST_PAD - 4..].copy_from_slice(&colors);
        lights
    }

    pub(super) fn with_soft_keys(colors: [Rgb; 4]) -> Self {
        let mut lights = Self::default();
        let first = (PanelButton::Soft1 as u8 - PanelButton::MidiChannel as u8) as usize;
        lights.0[first..first + 4].copy_from_slice(&colors);
        lights
    }

    pub fn button(&self, button: PanelButton) -> Option<Rgb> {
        let index = (button as u8 - PanelButton::MidiChannel as u8) as usize;
        self.0[..FIRST_PAD].get(index).copied()
    }

    pub fn pads(&self) -> &[Rgb] {
        &self.0[FIRST_PAD..]
    }

    pub fn colors(&self) -> &[Rgb] {
        &self.0
    }
}

pub(super) struct LightWiring {
    base: u64,
    offsets: [usize; LIGHT_COUNT],
}

impl LightWiring {
    pub fn read(cpu: &Processor) -> Result<Self> {
        let mut addresses = [0; LIGHT_COUNT];
        for index in 0..LIGHT_COUNT {
            let entry = LIGHT_ROUTING_TABLE + index as u64 * 8;
            let id = (read_word(cpu, entry + 4)? >> 16) as usize;
            ensure!(
                id < LIGHT_COUNT && addresses[id] == 0,
                "Invalid LED mapping at {entry:#x}"
            );
            let object = u64::from(read_word(cpu, entry)?);
            ensure!(SRAM.contains(&object), "Unexpected LED object {object:#x}");
            addresses[id] = object + OBJECT_COLOR_OFFSET;
        }
        let base = *addresses.iter().min().unwrap();
        let offsets = addresses.map(|address| (address - base) as usize);
        let mut sorted = offsets;
        sorted.sort_unstable();
        ensure!(
            sorted.windows(2).all(|pair| pair[0] + 3 <= pair[1])
                && sorted[LIGHT_COUNT - 1] + 3 == COLOR_SPAN,
            "Unexpected LED object layout"
        );
        Ok(Self { base, offsets })
    }

    pub fn sample(&self, cpu: &Processor) -> Result<PanelLights> {
        let mut objects = [0; COLOR_SPAN];
        cpu.mem_read(self.base, &mut objects)?;
        Ok(PanelLights(self.offsets.map(|start| {
            Rgb(objects[start], objects[start + 1], objects[start + 2])
        })))
    }
}
