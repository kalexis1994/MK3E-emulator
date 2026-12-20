use eframe::egui::{self, Key};
use keylab61_lab::emulation::{Instrument, PanelButton, PanelButton::*};
use std::collections::{HashMap, HashSet};

/// Mouse and keyboard are sampled together. Latch short clicks long enough
/// for the firmware's 20 ms debounce, while preserving real holds.
#[derive(Default)]
pub(super) struct InputState {
    pub down: HashSet<PanelButton>,
    pub detents: i8,
    pub preview_banks: bool,
    pub key: Option<(u8, u16)>,
    pub pad_pressure: [u16; 8],
    pub analog: Vec<(keylab61_lab::emulation::AnalogControl, u16)>,
    pub knob_steps: [i8; 9],
    pub lights: keylab61_lab::emulation::PanelLights,
}

impl InputState {
    pub fn read(context: &egui::Context) -> Self {
        let mut inputs = Self::default();
        context.input(|input| {
            if !input.focused || input.modifiers.command {
                return;
            }
            for (key, button) in [
                (Key::Num1, Soft1),
                (Key::Num2, Soft2),
                (Key::Num3, Soft3),
                (Key::Num4, Soft4),
                (Key::Enter, Encoder),
                (Key::Escape, Soft1),
                (Key::A, Arp),
                (Key::S, Scale),
                (Key::C, Chord),
                (Key::H, Hold),
                (Key::P, Program),
                (Key::B, Bank),
                (Key::T, Tap),
                (Key::M, MidiChannel),
            ] {
                if input.key_down(key) || input.key_pressed(key) {
                    inputs.down.insert(button);
                }
            }
            inputs.detents = i8::from(input.key_pressed(Key::ArrowRight))
                - i8::from(input.key_pressed(Key::ArrowLeft));
        });
        inputs
    }
}

#[derive(Default)]
pub(super) struct SwitchLatch {
    release_after: HashMap<PanelButton, u64>,
}

impl SwitchLatch {
    pub fn sync(
        &mut self,
        instrument: &mut Instrument,
        down: &HashSet<PanelButton>,
    ) -> anyhow::Result<()> {
        let now = instrument.elapsed_ms();
        for &button in down {
            if let std::collections::hash_map::Entry::Vacant(entry) =
                self.release_after.entry(button)
            {
                entry.insert(now + 60);
                instrument.set_button(button, true)?;
            }
        }
        for (&button, &deadline) in &self.release_after {
            if !down.contains(&button) && now >= deadline {
                instrument.set_button(button, false)?;
            }
        }
        self.release_after
            .retain(|button, deadline| down.contains(button) || now < *deadline);
        Ok(())
    }
}
