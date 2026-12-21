//! Execute the unmodified RF 08 countdown with only read-only flash mapped.
use super::{Cpu, Probe};
use anyhow::{Result, ensure};
use unicorn_engine::RegisterARM;

mod capture_windows;
const PREFIX: u64 = 4;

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

// Stop an independent replay in the loop. Discarding it models an interruption,
// without asserting that the keyboard reset or that the loader entered it.
pub(in crate::emulation) fn timeline(
    image: &crate::firmware::ApplicationImage,
) -> Result<serde_json::Value> {
    use super::{Fault, flash_cpu, inspect_vectors, peripherals, recorded_entry};
    use sha2::{Digest, Sha256};
    let reset = inspect_vectors(DELAYED.bytes, image.bytes())?.reset;
    let mut interrupted = flash_cpu(DELAYED, Fault::None)?;
    const PAIRS: u64 = 2048;
    interrupted.emu_start(reset, DELAY_DONE, 500_000, (PREFIX + PAIRS * 2) as usize)?;
    let remaining = interrupted.reg_read(RegisterARM::R4)?;
    ensure!(
        interrupted.reg_read(RegisterARM::PC)? == DELAY_LOOP
            && remaining == ITERATIONS - PAIRS
            && interrupted.reg_read(RegisterARM::PRIMASK)? == 1,
        "RF 08 did not stop in the register-only loop"
    );

    let mut cpu = recorded_entry(DELAYED, reset, false, 0, 0, Fault::None)?;
    peripherals::install(&mut cpu, false)?;
    cpu.emu_start(DELAYED.commit | 1, DELAYED.stop, 3_000_000, 500_000)?;
    let state = cpu.get_data();
    ensure!(
        !state.invalid
            && cpu.reg_read(RegisterARM::PC)? == DELAYED.stop
            && state.edges == super::EXPECTED_MS,
        "Unexpected RF 08 trace"
    );
    Ok(serde_json::json!({
        "capture_windows":capture_windows::replay(reset)?,
        "payload_sha256":format!("{:x}",Sha256::digest(DELAYED.bytes)),
        "prefix_instructions": PREFIX,
        "verified_loop_instructions": ITERATIONS*2,
        "after_loop_through_first_pullup": state.after_countdown_instructions,
        "total_through_first_pullup": PREFIX+ITERATIONS*2+state.after_countdown_instructions,
        "loop_minimum_us_at_assumed_max_clock": ITERATIONS*2/MAX_CORE_MHZ,
        "assumed_max_core_mhz": MAX_CORE_MHZ,
        "first_pullup_from_synthetic_timer_ms": state.edges[0],
        "primask_at_stop":cpu.reg_read(RegisterARM::PRIMASK)?,
        "interrupted_replay":{"instructions":PREFIX+2*PAIRS,"iterations_remaining":remaining,
            "ram_mapped":false,"peripherals_mapped":false,"host_visible_marker":false}
    }))
}
