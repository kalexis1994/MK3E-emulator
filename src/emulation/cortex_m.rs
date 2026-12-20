use super::{execution_trace::MachineState, hardware_hooks};
use crate::firmware::{ApplicationImage, memory_layout::*, routines::Routine};
use anyhow::{Context, Result, ensure};
use std::ops::Range;
use unicorn_engine::{Arch, ArmCpuModel, Mode, Prot, RegisterARM, Unicorn};

pub(super) type Processor = Unicorn<'static, MachineState>;
pub(super) const ARGUMENTS: [RegisterARM; 4] = [
    RegisterARM::R0,
    RegisterARM::R1,
    RegisterARM::R2,
    RegisterARM::R3,
];

pub(super) fn create_processor(image: &ApplicationImage) -> Result<Processor> {
    let mut cpu = Unicorn::new_with_data(
        Arch::ARM,
        Mode::MCLASS | Mode::THUMB,
        MachineState::default(),
    )?;
    cpu.ctl_set_cpu_model(ArmCpuModel::CORTEX_M0 as i32)?;
    cpu.mem_map(
        FLASH_PAGES.start,
        FLASH_PAGES.end - FLASH_PAGES.start,
        Prot::READ | Prot::EXEC,
    )?;
    cpu.mem_write(APPLICATION_START, image.bytes())?;
    map_writable(&mut cpu, SRAM)?;
    map_writable(&mut cpu, 0xE000_E000..0xE000_F000)?;
    map_writable(&mut cpu, 0x5000_0000..0x5000_1000)?;
    cpu.reg_write(RegisterARM::SP, image.initial_stack())?;
    hardware_hooks::install(&mut cpu)?;
    Ok(cpu)
}

pub(super) fn map_writable(cpu: &mut Processor, region: Range<u64>) -> Result<()> {
    cpu.mem_map(
        region.start,
        region.end - region.start,
        Prot::READ | Prot::WRITE,
    )?;
    Ok(())
}

pub(super) fn read_word(cpu: &Unicorn<MachineState>, address: u64) -> Result<u32> {
    let mut bytes = [0; 4];
    cpu.mem_read(address, &mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

pub(super) fn run_until(cpu: &mut Processor, start: u64, stop: u64) -> Result<()> {
    let running_scheduler = cpu.get_data().running_scheduler;
    let (endpoint, timeout_us, instructions) = if running_scheduler && stop == CALL_RETURN_SENTINEL
    {
        // A data save reads, erases and programs a complete 2 KiB page.
        let budget = if start == crate::firmware::routines::SAVE_SETTINGS.address {
            300_000
        } else {
            100_000
        };
        (stop, 0, budget)
    } else if running_scheduler {
        // The scheduler hook stops after the requested number of loop passes.
        (CALL_RETURN_SENTINEL, 0, 4_000_000)
    } else {
        (stop, 2_000_000, 1_000_000)
    };
    let result = cpu.emu_start(start | 1, endpoint, timeout_us, instructions);
    let actual = cpu.reg_read(RegisterARM::PC)?;
    if let Some(reason) = cpu.get_data_mut().stop_reason.take() {
        anyhow::bail!("PC 0x{actual:08X}: {reason}");
    }
    result.with_context(|| format!("Execution failed at PC 0x{actual:08X}"))?;
    ensure!(
        actual == stop,
        "Execution budget reached at 0x{actual:08X}, expected 0x{stop:08X}"
    );
    Ok(())
}

pub(super) fn invoke(cpu: &mut Processor, routine: Routine, arguments: &[u32]) -> Result<()> {
    ensure!(
        arguments.len() <= ARGUMENTS.len(),
        "Too many register arguments"
    );
    let stack_before = cpu.reg_read(RegisterARM::SP)?;
    for (register, value) in ARGUMENTS.iter().zip(arguments) {
        cpu.reg_write(*register, u64::from(*value))?;
    }
    cpu.reg_write(RegisterARM::LR, CALL_RETURN_SENTINEL | 1)?;
    run_until(cpu, routine.address, CALL_RETURN_SENTINEL).context(routine.name)?;
    ensure!(
        cpu.reg_read(RegisterARM::SP)? == stack_before,
        "Unbalanced stack after {}",
        routine.name
    );
    Ok(())
}
