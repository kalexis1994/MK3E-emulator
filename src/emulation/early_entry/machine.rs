//! This machine has no loader, board hooks or system register page.
use super::*;
use unicorn_engine::{Arch, ArmCpuModel, HookType, MemType, Mode, Prot, RegisterARM, Unicorn};

pub(super) type Cpu = Unicorn<'static, Trace>;

#[derive(Default)]
pub(super) struct Trace {
    pub instructions: Vec<u64>,
    pub writes: Vec<(u64, usize, u32)>,
    pub reads: Vec<(u64, usize)>,
    pub blocked_write: Option<(u64, usize, u32)>,
}

pub(super) const MAIN_STACK: u64 = SRAM.end - 256;
pub(super) const PROCESS_STACK: u64 = SRAM.end - 512;

#[derive(Clone, Copy, Default)]
pub(super) struct Handoff {
    pub control: u32,
    pub mask: u32,
    pub fill: u8,
}

pub(super) fn prepare(payload: &[u8], state: Handoff) -> Result<Cpu> {
    let mut cpu = Unicorn::new_with_data(Arch::ARM, Mode::MCLASS | Mode::THUMB, Trace::default())?;
    cpu.ctl_set_cpu_model(ArmCpuModel::CORTEX_M0 as i32)?;
    let base = FLASH_PAGES.start;
    cpu.mem_map(
        base,
        (APPLICATION_START - base + payload.len() as u64).next_multiple_of(4096),
        Prot::READ | Prot::EXEC,
    )?;
    cpu.mem_write(APPLICATION_START, payload)?;
    cpu.mem_map(SRAM.start, SRAM.end - SRAM.start, Prot::READ | Prot::WRITE)?;
    cpu.mem_write(
        SRAM.start,
        &vec![state.fill; (SRAM.end - SRAM.start) as usize],
    )?;
    cpu.reg_write(RegisterARM::MSP, MAIN_STACK)?;
    cpu.reg_write(RegisterARM::PSP, PROCESS_STACK)?;
    cpu.reg_write(RegisterARM::CONTROL, state.control.into())?;
    cpu.reg_write(RegisterARM::PRIMASK, state.mask.into())?;
    cpu.reg_write(RegisterARM::R6, 0xff)?;
    cpu.add_code_hook(1, 0, |cpu, pc, _| cpu.get_data_mut().instructions.push(pc))?;
    cpu.add_mem_hook(
        HookType::MEM_WRITE | HookType::MEM_READ,
        1,
        0,
        |cpu, kind, address, width, value| {
            let trace = cpu.get_data_mut();
            if kind == MemType::WRITE {
                trace.writes.push((address, width, value as u32));
            } else {
                trace.reads.push((address, width));
            }
            true
        },
    )?;
    cpu.add_mem_hook(
        HookType::MEM_WRITE_UNMAPPED,
        1,
        0,
        |cpu, _, address, width, value| {
            cpu.get_data_mut().blocked_write = Some((address, width, value as u32));
            false
        },
    )?;
    Ok(cpu)
}
