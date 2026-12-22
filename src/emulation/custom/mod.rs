//! Keep the custom firmware's processor, controls and display independent of the stock image.
#[path = "../../../firmware/custom-firmware/src/board_layout.rs"]
mod board_layout;
mod processor;
mod transport;
pub use transport::{CableEndpoint, VirtualCable};

use super::{PanelButton, PanelLights, Rgb};
use crate::display::Framebuffer;
use anyhow::{Result, ensure};
use board_layout::*;

pub struct CustomFirmware {
    processor: processor::Processor,
    display: Framebuffer,
    lights: PanelLights,
    frame_number: u64,
    mode: u32,
}

impl CustomFirmware {
    pub fn power_on() -> Result<Self> {
        let mut guest = Self {
            processor: processor::Processor::power_on()?,
            display: Framebuffer::from_pages([0; DISPLAY_BYTES]),
            lights: PanelLights::default(),
            frame_number: 0,
            mode: WAITING,
        };
        guest.refresh()?;
        Ok(guest)
    }

    pub fn display(&self) -> &Framebuffer {
        &self.display
    }

    pub fn lights(&self) -> &PanelLights {
        &self.lights
    }

    pub fn frame_number(&self) -> u64 {
        self.frame_number
    }

    pub fn linked(&self) -> bool {
        self.mode == LINKED
    }
    pub fn standalone(&self) -> bool {
        self.mode == STANDALONE
    }

    pub fn input(
        &mut self,
        pressed: impl IntoIterator<Item = PanelButton>,
        detents: i8,
    ) -> Result<()> {
        self.scan(pressed, detents, 0)?;
        self.scan([], 0, 1)
    }

    /// Latch electrical levels and a wrapping monotonic clock. All gesture
    /// interpretation, including long presses, runs inside the ARM guest.
    pub fn scan(
        &mut self,
        down: impl IntoIterator<Item = PanelButton>,
        detents: i8,
        now: u32,
    ) -> Result<()> {
        let mut mask = 0;
        for button in down {
            mask |= match button {
                PanelButton::Bank => LOCAL,
                PanelButton::Program => HOME,
                PanelButton::Soft1 => BACK,
                PanelButton::Soft2 => PREVIOUS,
                PanelButton::Soft3 => NEXT,
                PanelButton::Soft4 => ACCEPT,
                PanelButton::Encoder => PUSH,
                _ => continue,
            };
        }
        self.processor.write_word(PRESSED_BUTTONS, mask)?;
        self.processor
            .write_word(ENCODER_DELTA, i32::from(detents) as u32)?;
        self.processor.write_word(TIME_MS, now)?;
        self.wake(PANEL)
    }

    pub fn exchange(&mut self, packet: &[u8]) -> Result<Vec<u8>> {
        ensure!(packet.len() <= MAX_PACKET, "Oversized request");
        self.processor.write(RX, packet)?;
        self.processor.write_word(RX_SIZE, packet.len() as u32)?;
        self.wake(RECEIVE)?;
        let size = u32::from_le_bytes(self.processor.read(TX_SIZE)?) as usize;
        ensure!((6..=MAX_REPLY).contains(&size), "Invalid guest reply size");
        Ok(self.processor.read::<MAX_REPLY>(TX)?[..size].to_vec())
    }

    pub fn detach(&mut self) -> Result<()> {
        self.wake(DETACH)
    }

    fn wake(&mut self, reason: u32) -> Result<()> {
        self.processor.write_word(WAKE, reason)?;
        self.refresh()
    }

    fn refresh(&mut self) -> Result<()> {
        self.processor.run_to_input_wait()?;
        self.mode = u32::from_le_bytes(self.processor.read(MODE)?);
        let next = Framebuffer::from_pages(self.processor.read::<DISPLAY_BYTES>(LCD)?);
        if self.frame_number == 0 || self.display != next {
            self.frame_number += 1;
        }
        self.display = next;
        let rgb = self.processor.read::<12>(SOFT_KEY_RGB)?;
        self.lights = PanelLights::with_soft_keys(std::array::from_fn(|i| {
            Rgb(rgb[3 * i], rgb[3 * i + 1], rgb[3 * i + 2])
        }));
        Ok(())
    }
}
