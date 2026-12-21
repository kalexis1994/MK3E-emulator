//! Exercise the build 746 delay loop with the original SysTick handler.
//! The injection cadence is synthetic. No wall-clock time is inferred.
use super::super::cortex_m::{Processor, invoke, read_word, run_until};
use crate::firmware::{memory_layout::*, routines::*};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use unicorn_engine::RegisterARM::{PC, PRIMASK, R0};

const DELAY_POLL: u64 = 0x0800_fe64;
const REPEAT_IF_EARLY: u64 = 0x0800_fe6c;
const DELAY_RETURN: u64 = 0x0800_fe6e;
const SYSTICK_VECTOR: u64 = APPLICATION_START + 15 * 4;

fn advance_tick(cpu: &mut Processor, handler: Routine) -> Result<()> {
    // Preserve the interrupted registers, but keep the handler's SRAM writes.
    let interrupted = cpu.context_init()?;
    invoke(cpu, handler, &[])?;
    cpu.context_restore(&interrupted)?;
    Ok(())
}

fn poll(cpu: &mut Processor) -> Result<u64> {
    run_until(cpu, DELAY_POLL, REPEAT_IF_EARLY)?;
    cpu.emu_start(REPEAT_IF_EARLY | 1, CALL_RETURN_SENTINEL, 0, 1)?;
    Ok(cpu.reg_read(PC)?)
}

fn run_delay(cpu: &mut Processor, handler: Routine, call: u64) -> Result<Value> {
    let argument = cpu.reg_read(R0)?;
    let reload = read_word(cpu, 0xe000_e014)?;
    let control = read_word(cpu, 0xe000_e010)?;
    ensure!(
        control & 3 == 3 && cpu.reg_read(PRIMASK)? == 0,
        "SysTick disabled during display reset"
    );
    let caller = call + 4;
    let start = read_word(cpu, TICK_COUNTER)?;
    run_until(cpu, call, DELAY_POLL)?;
    ensure!(
        poll(cpu)? == DELAY_POLL,
        "Delay exited with a stationary counter"
    );
    for ticks in 1..=32 {
        advance_tick(cpu, handler)?;
        let counter = read_word(cpu, TICK_COUNTER)?;
        ensure!(
            counter.wrapping_sub(start) == ticks,
            "Unexpected SysTick increment"
        );
        match poll(cpu)? {
            DELAY_POLL => continue,
            DELAY_RETURN => {
                run_until(cpu, DELAY_RETURN, caller)?;
                return Ok(json!({"kind":"delay","argument":argument,"ticks":ticks,
                    "systick_reload":reload,"systick_control":control,
                    "caller_return":format!("{caller:08X}"), "stationary_poll_repeated":true}));
            }
            _ => anyhow::bail!("Unexpected delay branch"),
        }
    }
    anyhow::bail!("Delay exceeded synthetic tick budget")
}

pub(super) fn run_startup(cpu: &mut Processor) -> Result<()> {
    let vector = read_word(cpu, SYSTICK_VECTOR)?;
    ensure!(vector & 1 == 1, "Missing SysTick handler");
    let handler = Routine {
        name: "SysTick",
        address: u64::from(vector & !1),
    };
    let mut start = MAIN.address;
    for call in [0x0800_9634, 0x0800_9644] {
        run_until(cpu, start, call)?;
        let event = run_delay(cpu, handler, call)?;
        cpu.get_data_mut().lcd.as_mut().unwrap().events.push(event);
        start = cpu.reg_read(PC)?;
    }
    run_until(cpu, start, START_SCHEDULER.address)
}
