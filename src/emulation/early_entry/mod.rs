//! RF 06 records CPU state before any peripheral access, offline.
mod comparison;
pub(super) mod first_instruction;
mod machine;
mod record;
#[cfg(test)]
mod tests;

use crate::firmware::{
    ApplicationImage,
    memory_layout::{APPLICATION_START, FLASH_PAGES, SRAM},
    package_audit::startup::inspect_vectors,
};
use anyhow::{Result, ensure};
use machine::Handoff;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use unicorn_engine::RegisterARM;

include!(concat!(env!("OUT_DIR"), "/early-entry-probe.rs"));
const PROBE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/early-entry-probe.bin"));

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn hex(address: u64) -> String {
    format!("{address:#010x}")
}

fn checked_reset(payload: &[u8], reference: &[u8]) -> Result<u64> {
    let vectors = inspect_vectors(payload, reference)?;
    ensure!(
        vectors.incompatible_slots.is_empty()
            && vectors.stack == SRAM.end
            && vectors.end <= FLASH_PAGES.end,
        "Unexpected application layout"
    );
    Ok(vectors.reset)
}

fn run_to(state: Handoff, stale: bool, stop: u64) -> Result<machine::Cpu> {
    let mut cpu = machine::prepare(PROBE, state)?;
    if stale {
        cpu.mem_write(ENTRY_RECORD, &record::bytes(state))?;
    }
    if stop != RESET {
        cpu.emu_start(RESET | 1, stop, 500_000, 128)?;
        ensure!(
            cpu.reg_read(RegisterARM::PC)? == stop,
            "Missed checkpoint {}",
            hex(stop)
        );
    }
    Ok(cpu)
}

fn check_stale_record() -> Result<Vec<Value>> {
    let state = Handoff::default();
    let mut results = Vec::new();
    for (stop, expected, unchanged) in [
        (RESET, "unobserved", true),
        (FIRST_STEP, "first_instruction", true),
        (RECORD_STARTED, "record_started", false),
        (ENTRY_COMMITTED, "committed", true),
    ] {
        let cpu = run_to(state, true, stop)?;
        let observed = record::classify(&cpu, state)?;
        let same = cpu.mem_read_as_vec(ENTRY_RECORD, record::SIZE)? == record::bytes(state);
        ensure!(
            observed == expected && same == unchanged,
            "Incorrect stale record classification at {}",
            hex(stop)
        );
        results.push(json!({"observed": observed, "same_bytes_as_previous_run": same}));
    }
    Ok(results)
}

pub fn check_early_entry(image: &ApplicationImage) -> Result<Value> {
    let reference = image.bytes();
    ensure!(
        checked_reset(PROBE, reference)? == RESET | 1 && ENTRY_RECORD == SRAM.start + 4,
        "Unexpected RF 06 layout"
    );
    let mut runs = Vec::new();
    let mut first_trace = None;
    for fill in [0xa5, 0x5a] {
        for control in [0, 2] {
            for mask in [0, 1] {
                let state = Handoff {
                    control,
                    mask,
                    fill,
                };
                let cpu = run_to(state, false, ENTRY_COMMITTED)?;
                record::verify(&cpu, state)?;
                first_trace.get_or_insert_with(|| record::trace(&cpu));
                runs.push(record::snapshot(&cpu, fill)?);
            }
        }
    }
    Ok(json!({
        "version": "0.0.6", "image_bytes": PROBE.len(), "payload_sha256": digest(PROBE),
        "checkpoints": {
            "reset_pc": hex(RESET), "after_first_instruction": hex(FIRST_STEP),
            "record_started": hex(RECORD_STARTED), "committed": hex(ENTRY_COMMITTED),
            "exception_sink": hex(UNEXPECTED_INTERRUPT), "record_address": hex(ENTRY_RECORD),
            "record_bytes": record::SIZE,
        },
        "successful_runs": runs.len(), "runs": runs, "first_run_trace": first_trace,
        "stale_record_controls": check_stale_record()?,
        "previous_builds": comparison::previous_probes(reference)?,
        "loader_present": false, "physical_handoff_confirmed": false,
        "physical_execution": null, "flash_ready": false
    }))
}
