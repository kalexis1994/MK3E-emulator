//! Execute exactly one instruction of each locally available physical trial.
use super::{ApplicationImage, Handoff, checked_reset, digest, hex, machine};
use crate::firmware::memory_layout::APPLICATION_START;
use anyhow::{Context, Result, ensure};
use capstone::prelude::*;
use serde_json::{Value, json};
use unicorn_engine::RegisterARM;

fn registers(cpu: &machine::Cpu) -> Result<Value> {
    Ok(json!({"r0":cpu.reg_read(RegisterARM::R0)?, "r6":cpu.reg_read(RegisterARM::R6)?}))
}

fn step(payload: &[u8], entry: u64, mask: u32) -> Result<Value> {
    let mut cpu = machine::prepare(
        payload,
        Handoff {
            mask,
            fill: 0xa5,
            control: 0,
        },
    )?;
    let pc = entry & !1;
    let offset = usize::try_from(
        pc.checked_sub(APPLICATION_START)
            .context("Reset outside image")?,
    )?;
    let decoder = Capstone::new()
        .arm()
        .mode(arch::arm::ArchMode::Thumb)
        .extra_mode([arch::arm::ArchExtraMode::MClass].into_iter())
        .build()?;
    let decoded =
        decoder.disasm_count(payload.get(offset..).context("Missing reset bytes")?, pc, 1)?;
    let instruction = decoded.iter().next().context("Unknown reset instruction")?;
    cpu.reg_write(RegisterARM::R0, 0xa5a5_a5a5)?;
    let before = registers(&cpu)?;
    cpu.emu_start(entry, 0, 500_000, 1)?;
    let trace = cpu.get_data();
    let next = cpu.reg_read(RegisterARM::PC)?;
    ensure!(
        trace.instructions == [pc]
            && trace.blocked_write.is_none()
            && next == pc + instruction.bytes().len() as u64,
        "Failed to complete one instruction"
    );
    let flash = APPLICATION_START..APPLICATION_START + payload.len() as u64;
    let flash_reads = trace
        .reads
        .iter()
        .filter(|&&(address, width)| {
            flash.contains(&address) && address + width as u64 <= flash.end
        })
        .count();
    ensure!(
        trace.reads.len() == flash_reads,
        "Unexpected first data read"
    );
    ensure!(trace.writes.is_empty(), "First instruction modified memory");
    Ok(
        json!({"initial_primask":mask,"final_primask":cpu.reg_read(RegisterARM::PRIMASK)?,
        "instruction":instruction.to_string(),"entry_pc":hex(pc),"next_pc":hex(next),
        "before":before,"after":registers(&cpu)?,
        "flash_data_reads":flash_reads,"data_writes":trace.writes.len(),
        "non_flash_data_accesses":trace.reads.len()-flash_reads+trace.writes.len()}),
    )
}

pub(in crate::emulation) fn compare(image: &ApplicationImage) -> Result<Value> {
    macro_rules! probe {
        ($version:literal,$file:literal,$fixture:literal) => {
            (
                $version,
                include_bytes!(concat!(env!("OUT_DIR"), "/", $file, ".bin")).as_slice(),
                include_str!(concat!("../../../tests/fixtures/", $fixture, "-trial.json")),
            )
        };
    }
    let mut trials = Vec::new();
    for (version, payload, fixture) in [
        probe!("0.0.3", "entry-probe", "entry-signal"),
        probe!("0.0.4", "gpio-display-probe", "gpio-display"),
        probe!("0.0.5", "usb-entry-probe", "usb-entry"),
        probe!("0.0.7", "port-pulse-probe", "port-pulse"),
        probe!("0.0.8", "entry-delay-probe", "entry-delay"),
    ] {
        let evidence: Value = serde_json::from_str(fixture)?;
        let archived = &evidence.get("package").unwrap_or(&evidence)["payload_sha256"];
        let reset = checked_reset(payload, image.bytes())?;
        trials.push(
            json!({"version":version,"matches_trial_payload":archived==&digest(payload),
            "runs":[step(payload,reset,0)?,step(payload,reset,1)?]}),
        );
    }
    Ok(json!({"diagnostics":trials,
        "stock":[step(image.bytes(),image.reset_vector(),0)?,step(image.bytes(),image.reset_vector(),1)?],
        "modeled_external_reset":false,"physical_first_instruction":null}))
}
