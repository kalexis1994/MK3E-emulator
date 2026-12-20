//! A persistent processor drives the stock user interface. All pixels come
//! from the guest's SPI transfers, including all menus and transient messages.
use super::{
    cortex_m::{Processor, map_writable, run_until},
    panel_inputs::{self, PanelButton, PanelInputs},
    panel_lights::{LightWiring, PanelLights},
    peripheral_registers,
    reset_sequence::boot_with_survey,
    scheduler,
};
use crate::{
    display::{Framebuffer, TRANSFERS_PER_FRAME, decode_frame, startup_frame},
    firmware::{ApplicationImage, memory_layout::*, routines::*},
};
use anyhow::{Result, ensure};

pub const SCAN_INTERVAL_MS: u32 = 10;

pub struct Instrument {
    image: ApplicationImage,
    cpu: Processor,
    frame: Framebuffer,
    revision: u64,
    light_wiring: LightWiring,
    lights: PanelLights,
    keys: super::key_matrix::KeyMatrix,
    analog: super::analog_inputs::AnalogInputs,
    usb: super::virtual_usb::VirtualUsb,
}

impl Instrument {
    pub fn power_on(image: &ApplicationImage) -> Result<Self> {
        Self::boot(image, false, None)
    }

    pub fn power_on_with_survey(image: &ApplicationImage) -> Result<Self> {
        Self::boot(image, true, None)
    }

    pub fn take_block_entries(&mut self) -> Vec<u64> {
        self.cpu
            .get_data_mut()
            .visited_blocks
            .iter_mut()
            .enumerate()
            .filter_map(|(index, seen)| {
                std::mem::take(seen).then_some(APPLICATION_START + index as u64 * 2)
            })
            .collect()
    }

    /// Restore only the data flash. GPIO, RAM, timers and USB start fresh.
    pub fn power_cycle(&mut self) -> Result<()> {
        let data = super::settings_flash::snapshot(&self.cpu)?;
        let survey = !self.cpu.get_data().visited_blocks.is_empty();
        *self = Self::boot(&self.image, survey, Some(&data))?;
        Ok(())
    }

    pub fn store_user_program(&mut self, program: &super::UserProgram) -> Result<()> {
        super::user_program::store(&mut self.cpu, program)
    }

    pub fn take_encoder_rejections(&mut self) -> Vec<super::EncoderRejection> {
        self.cpu
            .get_data_mut()
            .encoder_rejections
            .drain(..)
            .collect()
    }

    pub fn take_erased_pages(&mut self) -> Vec<u32> {
        self.cpu.get_data_mut().erased_pages.drain(..).collect()
    }

    fn boot(image: &ApplicationImage, survey: bool, previous: Option<&[u8]>) -> Result<Self> {
        let mut cpu = boot_with_survey(image, survey)?;
        peripheral_registers::install(&mut cpu)?;
        super::settings_flash::install(
            &mut cpu,
            APPLICATION_START + image.bytes().len() as u64,
            previous,
        )?;
        map_writable(&mut cpu, AUXILIARY_REGISTERS)?;
        run_until(&mut cpu, MAIN.address, START_SCHEDULER.address)?;
        cpu.get_data_mut().trace.finish_initialization();
        let frame = startup_frame(&cpu.get_data().trace.initialization)?;
        let inputs = PanelInputs::connect(&mut cpu)?;
        cpu.get_data_mut().panel = Some(inputs);
        super::midi_output::connect(&mut cpu)?;
        super::musical_clock::connect(&mut cpu)?;
        scheduler::attach_clock(&mut cpu, SCAN_INTERVAL_MS)?;
        let light_wiring = LightWiring::read(&cpu)?;
        let lights = light_wiring.sample(&cpu)?;
        let keys = super::key_matrix::KeyMatrix::connect(&cpu)?;
        Ok(Self {
            image: image.clone(),
            keys,
            analog: Default::default(),
            usb: Default::default(),
            light_wiring,
            lights,
            cpu,
            frame,
            revision: 1,
        })
    }

    pub fn take_serial_output(&mut self) -> Vec<super::SerialTransfer> {
        self.cpu.get_data_mut().serial.recent.drain(..).collect()
    }
    pub fn last_serial_output(&self) -> Option<&super::SerialTransfer> {
        self.cpu.get_data().serial.recent.back()
    }

    pub fn lights(&self) -> &PanelLights {
        &self.lights
    }

    pub fn display(&self) -> &Framebuffer {
        &self.frame
    }

    pub fn frame_number(&self) -> u64 {
        self.revision
    }

    pub fn elapsed_ms(&self) -> u64 {
        u64::from(self.cpu.get_data().trace.synthetic_ticks) * u64::from(SCAN_INTERVAL_MS)
    }

    pub fn last_panel_event(&self) -> Option<&super::PanelEvent> {
        self.cpu.get_data().panel_events.back()
    }

    /// Drain the latest 256 firmware events, in dispatch order.
    pub fn take_panel_events(&mut self) -> Vec<super::PanelEvent> {
        self.cpu.get_data_mut().panel_events.drain(..).collect()
    }

    pub fn connect_usb(&mut self) -> Result<()> {
        self.usb.enumerate(&mut self.cpu)
    }
    pub fn usb_descriptor(&self) -> Option<[u8; 18]> {
        self.usb.descriptor
    }
    pub fn usb_configuration(&self) -> &[u8] {
        &self.usb.configuration
    }

    pub fn midi_ports(&self) -> &[super::MidiPort] {
        &self.usb.ports
    }

    pub fn send_usb(
        &mut self,
        cable: super::MidiCable,
        message: &super::HostMessage,
    ) -> Result<()> {
        self.usb.send(&mut self.cpu, cable, message)
    }
    pub fn take_usb_transfers(&mut self) -> Vec<super::UsbTransfer> {
        self.usb.transfers.drain(..).collect()
    }

    pub fn set_analog(&mut self, control: super::AnalogControl, value: u16) -> Result<()> {
        self.analog.set(control, value)
    }

    pub fn set_key(&mut self, index: u8, down: bool, travel_ticks: u16) -> Result<()> {
        self.keys
            .set_contact(&mut self.cpu, index, down, travel_ticks)
    }

    pub fn set_button(&mut self, button: PanelButton, down: bool) -> Result<()> {
        self.inputs().set_button(button, down);
        if !down {
            panel_inputs::release_contact(&mut self.cpu, button)?;
        }
        Ok(())
    }

    pub fn turn_encoder(&mut self, detents: i8) {
        self.inputs().encoders.turn(0, detents);
    }

    pub fn turn_knob(&mut self, number: u8, steps: i8) -> Result<()> {
        ensure!((1..=9).contains(&number), "Knob number must be 1 through 9");
        self.inputs().encoders.turn(number as usize, steps);
        Ok(())
    }

    fn inputs(&mut self) -> &mut PanelInputs {
        self.cpu
            .get_data_mut()
            .panel
            .as_mut()
            .expect("powered instrument")
    }

    pub fn advance_scans(&mut self, scans: u32) -> Result<()> {
        for _ in 0..scans {
            self.analog.advance_scan(&mut self.cpu)?;
            super::musical_clock::advance_scan(&mut self.cpu)?;
            scheduler::advance(&mut self.cpu, 1)?;
            super::performance_timer::advance_scan(&mut self.cpu)?;
            if self.usb.descriptor.is_some() {
                self.usb.poll(&mut self.cpu)?;
            }
            let transfers = &mut self.cpu.get_data_mut().trace.transfers;
            ensure!(
                transfers.len().is_multiple_of(TRANSFERS_PER_FRAME),
                "Incomplete firmware frame"
            );
            for frame in transfers.chunks_exact(TRANSFERS_PER_FRAME) {
                self.frame = decode_frame(frame)?;
                self.revision += 1;
            }
            transfers.clear();
            self.lights = self.light_wiring.sample(&self.cpu)?;
        }
        Ok(())
    }
}
