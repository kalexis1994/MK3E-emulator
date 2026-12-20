mod backlight;
mod controls;
mod encoder;
mod input_state;
mod keybed;
#[cfg(test)]
mod navigation_tests;
mod panel;
mod performance;
mod session;
mod surface;

use anyhow::Result;
use eframe::egui;
use input_state::{InputState, SwitchLatch};
use keylab61_lab::{
    emulation::{Gesture, Instrument, SCAN_INTERVAL_MS},
    firmware::ApplicationImage,
};
use std::time::{Duration, Instant};

pub(super) struct InstrumentView {
    instrument: Instrument,
    panel: panel::Panel,
    switches: SwitchLatch,
    held_key: Option<u8>,
    pad_release_after: [u64; 8],
    last_scan: Instant,
    error: Option<String>,
}

impl InstrumentView {
    pub fn new(image: &ApplicationImage, gestures: &[Gesture]) -> Result<Self> {
        let mut instrument = Instrument::power_on(image)?;
        for gesture in gestures {
            instrument.perform(gesture.clone())?;
        }
        Ok(Self::from_instrument(instrument))
    }

    fn from_instrument(instrument: Instrument) -> Self {
        Self {
            instrument,
            panel: Default::default(),
            switches: Default::default(),
            held_key: None,
            pad_release_after: [0; 8],
            last_scan: Instant::now(),
            error: None,
        }
    }

    pub fn resume(&mut self) {
        self.last_scan = Instant::now();
    }

    pub fn show(&mut self, context: &egui::Context, image: &ApplicationImage) {
        if let Err(error) = self.draw(context, image) {
            self.error = Some(format!("{error:#}"));
        }
    }

    fn draw(&mut self, context: &egui::Context, image: &ApplicationImage) -> Result<()> {
        let mut inputs = InputState::read(context);
        let actions = egui::CentralPanel::default()
            .show(context, |ui| {
                if let Some(error) = &self.error {
                    ui.colored_label(egui::Color32::LIGHT_RED, error);
                }
                self.panel.show(ui, &self.instrument, &mut inputs)
            })
            .inner;
        if actions.power_cycle {
            self.instrument.power_cycle()?;
            self.panel = Default::default();
            self.switches = Default::default();
            self.held_key = None;
            self.pad_release_after.fill(0);
            self.error = None;
            self.resume();
            context.request_repaint();
            return Ok(());
        }
        if actions.restart {
            *self = Self::new(image, &[])?;
            context.request_repaint();
            return Ok(());
        }
        if actions.export {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("LCD snapshot", &["png"])
                .set_file_name("display.png")
                .save_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
            {
                self.instrument.display().save_preview(&path)?;
            }
            self.resume();
        }
        if self.error.is_none() {
            self.advance(inputs)?;
            context.request_repaint_after(Duration::from_millis(15));
        }
        Ok(())
    }

    fn advance(&mut self, inputs: InputState) -> Result<()> {
        let next_key = inputs.key.map(|(key, _)| key);
        if self.held_key != next_key {
            if let Some(key) = self.held_key {
                self.instrument.set_key(key, false, 0)?;
            }
            if let Some((key, ticks)) = inputs.key {
                self.instrument.set_key(key, true, ticks)?;
            }
            self.held_key = next_key;
        }
        for (control, value) in inputs.analog {
            self.instrument.set_analog(control, value)?;
        }
        let now = self.instrument.elapsed_ms();
        for (index, pressure) in inputs.pad_pressure.into_iter().enumerate() {
            if pressure > 0 {
                self.pad_release_after[index] = now + 40;
            }
            if pressure > 0 || now >= self.pad_release_after[index] {
                self.instrument.set_analog(
                    keylab61_lab::emulation::AnalogControl::Pad(index as u8 + 1),
                    pressure,
                )?;
            }
        }
        self.switches.sync(&mut self.instrument, &inputs.down)?;
        self.instrument.turn_encoder(inputs.detents);
        for (index, steps) in inputs.knob_steps.into_iter().enumerate() {
            if steps != 0 {
                self.instrument.turn_knob(index as u8 + 1, steps)?;
            }
        }
        let interval = Duration::from_millis(SCAN_INTERVAL_MS.into());
        let elapsed = self.last_scan.elapsed();
        let scans = (elapsed.as_millis() / interval.as_millis()).min(10) as u32;
        if scans != 0 {
            // Never run an unbounded backlog after a suspended window.
            if scans == 10 {
                self.resume();
            } else {
                self.last_scan += interval * scans;
            }
            self.instrument.advance_scans(scans)?;
        }
        Ok(())
    }
}
