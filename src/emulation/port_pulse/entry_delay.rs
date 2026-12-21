//! Execute the unmodified RF 08 countdown with only read-only flash mapped.
use super::{Cpu, Probe};
use anyhow::{Result, ensure};
use unicorn_engine::RegisterARM;

include!(concat!(env!("OUT_DIR"), "/entry-delay-probe.rs"));
pub(super) const DELAYED: Probe = Probe {
    number: 8,
    bytes: include_bytes!(concat!(env!("OUT_DIR"), "/entry-delay-probe.bin")),
    commit: ENTRY_COMMITTED,
    record: ENTRY_RECORD,
    stop: PULSE_STOP,
};
pub(super) const ITERATIONS: u64 = 1 << 26;
pub(super) const MAX_CORE_MHZ: u64 = 64;

pub(super) fn execute(cpu: &mut Cpu, reset: u64) -> Result<u64> {
    let start = reset & !1;
    // CPSID I, MOVS R6,#8, MOVS R4,#1, LSLS R4,#26, SUBS R4,#1, BNE -6.
    let expected = [
        0x72, 0xb6, 8, 0x26, 1, 0x24, 0xa4, 0x06, 1, 0x3c, 0xfd, 0xd1,
    ];
    ensure!(
        DELAY_LOOP == start + 8
            && DELAY_DONE == start + 12
            && cpu.mem_read_as_vec(start, 12)? == expected,
        "Unexpected RF 08 reset prefix"
    );
    cpu.emu_start(reset, DELAY_LOOP, 500_000, 0)?;
    ensure!(
        cpu.reg_read(RegisterARM::PC)? == DELAY_LOOP
            && cpu.reg_read(RegisterARM::R4)? == ITERATIONS
            && cpu.reg_read(RegisterARM::PRIMASK)? == 1,
        "Invalid countdown setup"
    );
    // With no instruction count hook Unicorn can execute the full loop in translated blocks.
    cpu.emu_start(DELAY_LOOP | 1, DELAY_DONE, 10_000_000, 0)?;
    ensure!(
        cpu.reg_read(RegisterARM::PC)? == DELAY_DONE
            && cpu.reg_read(RegisterARM::R4)? == 0
            && cpu.reg_read(RegisterARM::R6)? == 8,
        "Countdown did not reach the pre-RAM checkpoint"
    );
    Ok(DELAY_DONE | 1)
}
