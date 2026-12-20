use super::{
    cortex_m::{Processor, read_word, run_until},
    hardware_hooks::stop_on_error,
};
use crate::firmware::{memory_layout::TICK_COUNTER, routines::*};
use anyhow::{Result, ensure};
use unicorn_engine::RegisterARM;

pub(super) fn attach_clock(cpu: &mut Processor, tick_increment: u32) -> Result<()> {
    cpu.get_data_mut().running_scheduler = true;
    let poll = POLL_TIMED_TASKS.address;
    cpu.add_code_hook(poll, poll, move |cpu, _, _| {
        let result = read_word(cpu, TICK_COUNTER).and_then(|counter| {
            cpu.mem_write(
                TICK_COUNTER,
                &counter.wrapping_add(tick_increment).to_le_bytes(),
            )?;
            cpu.get_data_mut().trace.synthetic_ticks += 1;
            Ok(())
        });
        stop_on_error(cpu, result);
    })?;
    let repeat = REPEAT_SCHEDULER_PASS.address;
    cpu.add_code_hook(repeat, repeat, |cpu, _, _| {
        if cpu.get_data().serial.pending
            || cpu.get_data().trace.synthetic_ticks >= cpu.get_data().pause_at
        {
            let _ = cpu.emu_stop();
        }
    })?;
    Ok(())
}

pub(super) fn advance(cpu: &mut Processor, passes: u32) -> Result<()> {
    if passes == 0 {
        return Ok(());
    }
    let target = cpu
        .get_data()
        .trace
        .synthetic_ticks
        .checked_add(passes)
        .ok_or_else(|| anyhow::anyhow!("Scheduler counter exhausted"))?;
    cpu.get_data_mut().pause_at = target;
    while cpu.get_data().trace.synthetic_ticks < target {
        let start = cpu.reg_read(RegisterARM::PC)?;
        run_until(cpu, start, REPEAT_SCHEDULER_PASS.address)?;
        if cpu.get_data().serial.pending {
            super::midi_output::finish_pending(cpu)?;
        } else {
            break;
        }
    }
    ensure!(
        cpu.get_data().trace.synthetic_ticks == target,
        "Scheduler count mismatch"
    );
    Ok(())
}
