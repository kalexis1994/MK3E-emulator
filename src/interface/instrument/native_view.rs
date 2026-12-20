//! Optional renderer for the ARM image with modeled USB and GPIO.
use super::{InputState, session::Session};
use anyhow::Result;
use keylab61_lab::emulation::{CableEndpoint, NativeTerminal, PanelButton::*};
use std::time::Instant;

pub(super) struct NativeView {
    pub terminal: NativeTerminal,
    pub last_midi: String,
    pub linked: bool,
    pub revision: u64,
    key: Option<u8>,
    pads: [u8; 8],
    clock: Instant,
    last_packet: Instant,
}

impl NativeView {
    pub fn new() -> Result<Self> {
        Ok(Self {
            terminal: NativeTerminal::power_on()?,
            last_midi: "Idle".into(),
            linked: false,
            revision: 1,
            key: None,
            pads: [0; 8],
            clock: Instant::now(),
            last_packet: Instant::now(),
        })
    }

    pub fn session(&self) -> Result<Session<'_>> {
        Ok(Session::Native(self, self.terminal.lights()?))
    }

    pub fn advance(&mut self, inputs: &InputState) -> Result<()> {
        let previous = self.terminal.display().clone();
        let elapsed = self.clock.elapsed().as_millis().min(100) as u16;
        self.clock = Instant::now();
        self.terminal.advance_ms(elapsed.saturating_sub(3))?;
        if self.linked && self.last_packet.elapsed().as_secs() >= 2 {
            self.detach()?;
        }
        let buttons: Vec<_> = inputs
            .down
            .iter()
            .copied()
            .filter(|key| matches!(key, Soft1 | Soft2 | Soft3 | Soft4 | Encoder))
            .collect();
        self.terminal.scan(&buttons, inputs.detents, 0)?;
        if self.terminal.display() != &previous {
            self.revision += 1;
        }
        let next = inputs.key.map(|(key, _)| key);
        if self.key != next {
            if let Some(old) = self.key {
                self.terminal.set_key(old, false, 0)?;
            }
            if let Some((key, travel)) = inputs.key {
                self.terminal
                    .set_key(key, true, travel.div_ceil(10) as u8)?;
            }
            self.key = next;
        }
        // The mouse acts as the host for the pad feedback demonstration.
        let mut changes = Vec::new();
        for (index, &pressure) in inputs.pad_pressure.iter().enumerate() {
            let velocity = (pressure >> 5).min(127) as u8;
            if self.pads[index] != velocity {
                changes.push([9, 0x99, 36 + (index as u8 ^ 4), velocity]);
                self.pads[index] = velocity;
            }
        }
        if !changes.is_empty() {
            self.terminal.midi_out(&changes)?;
        }
        for [_, status, note, velocity] in self.terminal.midi_in()? {
            self.last_midi = format!("{status:02X} {note:02X} {velocity:02X}");
        }
        Ok(())
    }
}

impl CableEndpoint for NativeView {
    fn exchange(&mut self, packet: &[u8]) -> Result<Vec<u8>> {
        let reply = self.terminal.exchange(packet)?;
        self.last_packet = Instant::now();
        self.linked = reply[3] != 255;
        if packet[3] == 3 || !self.linked {
            self.revision += 1;
        }
        Ok(reply)
    }
    fn detach(&mut self) -> Result<()> {
        self.terminal.detach()?;
        self.linked = false;
        self.revision += 1;
        Ok(())
    }
}
