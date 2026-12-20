//! A persistent processor drives the stock user interface. All pixels come
//! from the guest's SPI transfers, including all menus and transient messages.
use super::{
    cortex_m::{Processor, map_writable, run_until},
    panel_inputs::{self, PanelButton, PanelInputs},
    peripheral_registers,
    reset_sequence::boot_to_main,
    scheduler,
};
use crate::{
    display::{Framebuffer, TRANSFERS_PER_FRAME, decode_frame, startup_frame},
    firmware::{ApplicationImage, memory_layout::*, routines::*},
};
use anyhow::{Result, ensure};
use unicorn_engine::Prot;

pub const SCAN_INTERVAL_MS: u32 = 10;

pub struct Instrument {
    cpu: Processor,
    frame: Framebuffer,
    revision: u64,
}

impl Instrument {
    pub fn power_on(image: &ApplicationImage) -> Result<Self> {
        let mut cpu = boot_to_main(image)?;
        peripheral_registers::install(&mut cpu)?;
        // The update excludes the settings pages. Model an erased unit and
        // an anonymous factory information page, local to this CPU.
        cpu.mem_map(FLASH_PAGES.end, FLASH_END - FLASH_PAGES.end, Prot::READ)?;
        let end = APPLICATION_START + image.bytes().len() as u64;
        cpu.mem_write(end, &vec![0xFF; (FLASH_END - end) as usize])?;
        cpu.mem_map(FACTORY_INFORMATION_PAGE, 4096, Prot::READ)?;
        map_writable(&mut cpu, AUXILIARY_REGISTERS)?;
        run_until(&mut cpu, MAIN.address, START_SCHEDULER.address)?;
        cpu.get_data_mut().trace.finish_initialization();
        let frame = startup_frame(&cpu.get_data().trace.initialization)?;
        let inputs = PanelInputs::connect(&mut cpu)?;
        cpu.get_data_mut().panel = Some(inputs);
        scheduler::attach_clock(&mut cpu, SCAN_INTERVAL_MS)?;
        Ok(Self {
            cpu,
            frame,
            revision: 1,
        })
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

    pub fn set_button(&mut self, button: PanelButton, down: bool) -> Result<()> {
        self.inputs().set_button(button, down);
        if !down {
            panel_inputs::release_contact(&mut self.cpu, button)?;
        }
        Ok(())
    }

    pub fn turn_encoder(&mut self, detents: i8) {
        self.inputs().turn(detents);
    }

    fn inputs(&mut self) -> &mut PanelInputs {
        self.cpu
            .get_data_mut()
            .panel
            .as_mut()
            .expect("powered instrument")
    }

    pub fn advance_scans(&mut self, mut scans: u32) -> Result<()> {
        while scans > 0 {
            let batch = scans.min(100);
            scheduler::advance(&mut self.cpu, batch)?;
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
            scans -= batch;
        }
        Ok(())
    }
}
