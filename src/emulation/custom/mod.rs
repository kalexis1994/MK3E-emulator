//! Keep the custom firmware's processor, controls and display independent of the stock image.
#[path = "../../../custom-firmware/src/board_layout.rs"]
mod board_layout;
mod processor;

use super::{PanelButton, PanelLights, Rgb};
use crate::display::Framebuffer;
use anyhow::Result;
use board_layout::*;

pub struct CustomFirmware {
    processor: processor::Processor,
    display: Framebuffer,
    lights: PanelLights,
    frame_number: u64,
}

impl CustomFirmware {
    pub fn power_on() -> Result<Self> {
        let mut guest = Self {
            processor: processor::Processor::power_on()?,
            display: Framebuffer::from_pages([0; DISPLAY_BYTES]),
            lights: PanelLights::default(),
            frame_number: 0,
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

    /// The virtual input port accepts press edges and signed rotary detents.
    pub fn input(
        &mut self,
        pressed: impl IntoIterator<Item = PanelButton>,
        detents: i8,
    ) -> Result<()> {
        let mut mask = 0;
        for button in pressed {
            mask |= match button {
                PanelButton::Program => HOME,
                PanelButton::Soft1 => BACK,
                PanelButton::Soft2 => PREVIOUS,
                PanelButton::Soft3 => NEXT,
                PanelButton::Soft4 | PanelButton::Encoder => ACCEPT,
                _ => continue,
            };
        }
        if mask != 0 || detents != 0 {
            self.processor.write_word(PRESSED_BUTTONS, mask)?;
            self.processor
                .write_word(ENCODER_DELTA, i32::from(detents) as u32)?;
            self.refresh()?;
        }
        Ok(())
    }

    fn refresh(&mut self) -> Result<()> {
        self.processor.run_to_input_wait()?;
        self.display = Framebuffer::from_pages(self.processor.read::<DISPLAY_BYTES>(LCD)?);
        let rgb = self.processor.read::<12>(SOFT_KEY_RGB)?;
        self.lights = PanelLights::with_soft_keys(std::array::from_fn(|i| {
            Rgb(rgb[3 * i], rgb[3 * i + 1], rgb[3 * i + 2])
        }));
        self.frame_number += 1;
        Ok(())
    }
}
