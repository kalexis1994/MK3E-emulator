//! Counterfactual only. Give the RF08 reset handler the entire host observation
//! window, including time spent transferring the file and enumerating USB.
use super::super::{Fault, flash_cpu};
use super::{DELAY_DONE, DELAY_LOOP, DELAYED, ITERATIONS, MAX_CORE_MHZ, PREFIX};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use unicorn_engine::RegisterARM;

fn replay_window(reset: u64, capture: &Value) -> Result<Value> {
    let elapsed = capture["initial_state_request_to_profile_us"]
        .as_u64()
        .context("Missing initial GETSTATE to profile interval")?;
    let manifest_window = capture["manifest_to_profile_us"]
        .as_u64()
        .context("Missing manifestation to profile interval")?;
    ensure!(
        capture["timing"]["stage"] == "update"
            && capture["version"] == "0.0.8"
            && elapsed > manifest_window
            && manifest_window > 0,
        "Unexpected RF08 capture"
    );
    let budget = elapsed
        .checked_mul(MAX_CORE_MHZ)
        .context("Instruction budget overflow")?;
    ensure!(
        budget > PREFIX && budget < PREFIX + ITERATIONS * 2 && (budget - PREFIX).is_multiple_of(2),
        "Window no longer ends at a complete countdown iteration"
    );

    let mut cpu = flash_cpu(DELAYED, Fault::None)?;
    cpu.emu_start(reset, DELAY_DONE, 15_000_000, usize::try_from(budget)?)?;
    let remaining = cpu.reg_read(RegisterARM::R4)?;
    ensure!(
        cpu.reg_read(RegisterARM::PC)? == DELAY_LOOP
            && cpu.reg_read(RegisterARM::R6)? == 8
            && remaining == ITERATIONS - (budget - PREFIX) / 2,
        "Emulator failed to reach the expected RF08 instruction boundary"
    );
    Ok(json!({
        "initial_request_to_profile_us":elapsed,
        "manifest_to_profile_us":manifest_window,
        "instruction_budget":budget,
        "iterations_remaining":remaining,
        "minimum_remaining_us":(remaining*2).div_ceil(MAX_CORE_MHZ),
        "model_stop":"register_only_loop",
        "uninterrupted_completion_before_profile":false,
        "physical_application_entry":null
    }))
}

pub(super) fn replay(reset: u64) -> Result<Value> {
    let first: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/entry-delay-trial.json"
    ))?;
    let repeat: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/entry-delay-activity.json"
    ))?;
    ensure!(
        first["package"]["payload_sha256"] == format!("{:x}", Sha256::digest(DELAYED.bytes)),
        "Local RF08 guest differs from the recorded diagnostic"
    );
    Ok(json!({
        "first":replay_window(reset,&first["diagnostic"])?,
        "repeat":replay_window(reset,&repeat["diagnostic"]["transfer"])?,
    }))
}
