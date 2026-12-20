use super::{
    cortex_m::{Processor, read_word, run_until},
    display_harness::initialize_display,
    execution_trace::ExecutionTrace,
    peripheral_registers,
    reset_sequence::boot_to_main,
    scheduler,
};
use crate::{
    display::startup_frame,
    firmware::{ApplicationImage, memory_layout::*, routines::*},
};
use anyhow::{Result, ensure};
use serde::Serialize;

#[derive(Serialize)]
pub struct BoardReport {
    pub stopped_at: u64,
    pub ui_buffer_selected: bool,
    pub initialization_matches: bool,
    pub execution: ExecutionTrace,
}

pub(super) fn initialize_board(image: &ApplicationImage) -> Result<Processor> {
    let mut cpu = boot_to_main(image)?;
    peripheral_registers::install(&mut cpu)?;
    run_until(&mut cpu, MAIN.address, START_SCHEDULER.address)?;
    cpu.get_data_mut().trace.finish_initialization();
    Ok(cpu)
}

pub fn simulate_board(image: &ApplicationImage, ticks: u32) -> Result<BoardReport> {
    ensure!(ticks <= 256, "Use up to 256 synthetic ticks");
    let mut cpu = initialize_board(image)?;
    let isolated = initialize_display(image)?;
    let initialization = &cpu.get_data().trace.initialization;
    ensure!(
        initialization == &isolated.get_data().trace.initialization,
        "Startup transfers differ between board and isolated display"
    );
    startup_frame(initialization)?;
    if ticks > 0 {
        scheduler::attach_clock(&mut cpu, 1)?;
        scheduler::advance(&mut cpu, ticks)?;
    }
    Ok(BoardReport {
        stopped_at: cpu.reg_read(unicorn_engine::RegisterARM::PC)?,
        ui_buffer_selected: read_word(&cpu, ACTIVE_BUFFER_POINTER)? == FRAMEBUFFER,
        initialization_matches: true,
        execution: std::mem::take(&mut cpu.get_data_mut().trace),
    })
}

pub fn probe_unmodeled_hardware(image: &ApplicationImage) -> Result<String> {
    let mut cpu = boot_to_main(image)?;
    match run_until(&mut cpu, MAIN.address, MAIN_LOOP.address) {
        Err(error) if cpu.get_data().unmapped_read.is_some() => Ok(error.to_string()),
        Err(error) => Err(error),
        Ok(()) => anyhow::bail!("Main loop reached without peripheral modeling"),
    }
}
