//! The key contacts and USB poller read the same free-running 16-bit counter.
use super::{
    SCAN_INTERVAL_MS,
    cortex_m::{Processor, read_word},
};
use crate::firmware::memory_layout::PERFORMANCE_TIMER;
use anyhow::Result;

pub(super) fn advance_scan(cpu: &mut Processor) -> Result<()> {
    // 64 MHz divided by the guest's prescaler (6399 + 1).
    advance(cpu, (SCAN_INTERVAL_MS * 10) as u16)
}

pub(super) fn advance(cpu: &mut Processor, ticks: u16) -> Result<()> {
    let current = read_word(cpu, PERFORMANCE_TIMER)? as u16;
    let next = u32::from(current.wrapping_add(ticks));
    cpu.mem_write(PERFORMANCE_TIMER, &next.to_le_bytes())?;
    Ok(())
}
