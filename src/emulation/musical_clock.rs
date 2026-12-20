//! TIM15 supplies the pulse period. TIM2 counts pulses and schedules
//! compares. The original handlers choose the next deadlines and notes.
use super::{
    SCAN_INTERVAL_MS,
    cortex_m::{Processor, invoke, read_word},
};
use crate::firmware::{
    memory_layout::{MUSICAL_COUNTER, TEMPO_TIMER},
    routines::*,
};
use anyhow::{Result, ensure};

const INPUT_CYCLES_PER_MS: u32 = 64_000;
const ENABLE: u32 = 1;
const INTERRUPTS: u64 = 0x0c;
const TRIGGER_INTERRUPT: u32 = 0x40;
const COUNT: u64 = 0x24;
const PRESCALER: u64 = 0x28;
const RELOAD: u64 = 0x2c;
const COMPARE_1: u64 = 0x34;
const COMPARE_CALLBACKS: [Routine; 4] = [
    MUSICAL_COMPARE_ONE,
    MUSICAL_COMPARE_TWO,
    MUSICAL_COMPARE_THREE,
    ARPEGGIATOR_COMPARE,
];

pub(super) fn connect(cpu: &mut Processor) -> Result<()> {
    // The MIDI clock handler requests extra update events to catch up
    // when an incoming pulse arrives before the previous period ended.
    let generate_event = TEMPO_TIMER + 0x14;
    cpu.add_mem_hook(
        unicorn_engine::HookType::MEM_WRITE,
        generate_event,
        generate_event,
        |cpu, _, _, _, value| {
            if value & 1 != 0 {
                let updates = &mut cpu.get_data_mut().pending_clock_updates;
                *updates = updates.saturating_add(1);
            }
            true
        },
    )?;
    Ok(())
}

pub(super) fn advance_scan(cpu: &mut Processor) -> Result<()> {
    if read_word(cpu, MUSICAL_COUNTER)? & ENABLE == 0 {
        return Ok(());
    }
    let saved = cpu.context_init()?;
    let result = advance_timers(cpu);
    cpu.context_restore(&saved)?;
    result
}

fn advance_timers(cpu: &mut Processor) -> Result<()> {
    let updates = std::mem::take(&mut cpu.get_data_mut().pending_clock_updates);
    ensure!(updates <= 128, "Too many forced timer events in one scan");
    for _ in 0..updates {
        pulse(cpu)?;
    }
    if read_word(cpu, TEMPO_TIMER)? & ENABLE == 0 {
        return Ok(());
    }
    let divider = (read_word(cpu, TEMPO_TIMER + PRESCALER)? & 0xffff) + 1;
    let period = (read_word(cpu, TEMPO_TIMER + RELOAD)? & 0xffff) + 1;
    let mut elapsed = (read_word(cpu, TEMPO_TIMER + COUNT)? & 0xffff)
        + INPUT_CYCLES_PER_MS * SCAN_INTERVAL_MS / divider;
    ensure!(elapsed / period <= 128, "Unexpected tempo timer setting");
    while elapsed >= period {
        elapsed -= period;
        pulse(cpu)?;
        // The guest suspends TIM15 after consuming the subdivisions
        // of one external MIDI pulse. Recheck it after every trigger.
        if read_word(cpu, TEMPO_TIMER)? & ENABLE == 0 {
            elapsed = 0;
            break;
        }
    }
    cpu.mem_write(TEMPO_TIMER + COUNT, &elapsed.to_le_bytes())?;
    Ok(())
}

fn pulse(cpu: &mut Processor) -> Result<()> {
    let now = read_word(cpu, MUSICAL_COUNTER + COUNT)?.wrapping_add(1);
    cpu.mem_write(MUSICAL_COUNTER + COUNT, &now.to_le_bytes())?;
    let enabled = read_word(cpu, MUSICAL_COUNTER + INTERRUPTS)?;
    if enabled & TRIGGER_INTERRUPT != 0 {
        invoke(cpu, MUSICAL_TRIGGER, &[])?;
    }
    // Match the order of dispatch at 0800841C. The third and fourth
    // callbacks are not adjacent in channel order in the application.
    for (channel, callback) in COMPARE_CALLBACKS.into_iter().enumerate() {
        if enabled & (2 << channel) != 0
            && read_word(cpu, MUSICAL_COUNTER + COMPARE_1 + 4 * channel as u64)? == now
        {
            invoke(cpu, callback, &[now])?;
        }
    }
    Ok(())
}
