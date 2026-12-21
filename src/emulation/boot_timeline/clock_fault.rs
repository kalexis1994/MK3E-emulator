//! Withhold PLLRDY only at the guest's lock poll. Leave both clock selections to the guest.
use super::{
    super::{
        cortex_m::{Processor, create_processor, read_word, run_until},
        hardware_hooks::stop_on_error,
        lcd_trace::{self, startup_clock::advance_tick},
        reset_sequence::boot_on,
    },
    observer,
};
use crate::firmware::{ApplicationImage, memory_layout::*, routines::*};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use unicorn_engine::{HookType, RegisterARM::*};

const LOCK_POLL: u64 = 0x0801_2370;
const LOCK_BRANCH: u64 = 0x0801_2380;
const CLOCK_CONTROL: u64 = 0x4002_1000;
const PLL_READY: u32 = 1 << 25;
const FIRST_RETURN: u64 = 0x0800_7f28;
const SECOND_RETURN: u64 = 0x0800_7f5c;
const ERROR_LOOP: u64 = 0x0800_81d0;

fn timeout(cpu: &mut Processor, start: u64, caller: u64) -> Result<()> {
    run_until(cpu, start, LOCK_POLL)?;
    ensure!(
        cpu.reg_read(R5)? == CLOCK_CONTROL
            && cpu.reg_read(R6)? == u64::from(PLL_READY)
            && cpu.reg_read(PRIMASK)? == 0
            && read_word(cpu, 0xe000_e010)? & 7 == 7,
        "Unexpected clock wait"
    );
    let hook = cpu.add_mem_hook(
        HookType::MEM_READ,
        CLOCK_CONTROL,
        CLOCK_CONTROL,
        |cpu, _, addr, _, _| {
            let result = (|| -> Result<()> {
                let control = read_word(cpu, addr)?;
                cpu.mem_write(addr, &(control & !PLL_READY).to_le_bytes())?;
                Ok(())
            })();
            stop_on_error(cpu, result);
            true
        },
    )?;
    for elapsed in 0..=3 {
        if elapsed > 0 {
            advance_tick(cpu)?;
        }
        run_until(cpu, LOCK_POLL, LOCK_BRANCH)?;
        ensure!(
            cpu.reg_read(R0)? == elapsed,
            "Unexpected lock poll tick count"
        );
        cpu.emu_start(LOCK_BRANCH | 1, CALL_RETURN_SENTINEL, 0, 1)?;
        let expected = if elapsed < 3 {
            LOCK_POLL
        } else {
            LOCK_BRANCH + 2
        };
        ensure!(
            cpu.reg_read(PC)? == expected,
            "Unexpected clock timeout branch"
        );
    }
    cpu.remove_hook(hook)?;
    run_until(cpu, LOCK_BRANCH + 2, caller)?;
    ensure!(cpu.reg_read(R0)? == 3, "Unexpected clock timeout status");
    Ok(())
}

pub(super) fn replay(image: &ApplicationImage, fail_retry: bool) -> Result<Value> {
    let mut cpu = create_processor(image)?;
    let observed = observer::install(&mut cpu)?;
    let mut cpu = boot_on(cpu, image, false)?;
    lcd_trace::prepare(&mut cpu, false)?;
    timeout(&mut cpu, MAIN.address, FIRST_RETURN)?;
    if fail_retry {
        timeout(&mut cpu, FIRST_RETURN, SECOND_RETURN)?;
        run_until(&mut cpu, SECOND_RETURN, ERROR_LOOP)?;
        cpu.emu_start(ERROR_LOOP | 1, CALL_RETURN_SENTINEL, 0, 8)?;
        ensure!(
            cpu.reg_read(PC)? == ERROR_LOOP && cpu.reg_read(PRIMASK)? == 1,
            "Expected masked error loop"
        );
    } else {
        run_until(&mut cpu, FIRST_RETURN, SECOND_RETURN)?;
        ensure!(cpu.reg_read(R0)? == 0, "Alternate clock setup failed");
        lcd_trace::finish(cpu, SECOND_RETURN, false)?;
    }
    let data = observed.borrow();
    let configs: Vec<_> = data
        .events
        .iter()
        .filter(|e| e.name == "pll_config" && e.pc == "08012368")
        .map(|e| format!("{:08X}", e.value))
        .collect();
    ensure!(
        data.attached != fail_retry && configs == ["32021003", "32020802"],
        "Unexpected clock fallback {configs:?}, retry failure {fail_retry}, attached {}",
        data.attached
    );
    Ok(
        json!({"pll_configurations":configs,"instructions":data.instructions,
        "timer_entries":data.timer_entries,"lcd_bytes":data.lcd_bytes,"attached":data.attached,
        "timeout_ticks_per_failure":3,"masked_error_loop":fail_retry.then_some(format!("{ERROR_LOOP:08X}"))}),
    )
}
