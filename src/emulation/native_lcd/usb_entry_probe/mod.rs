//! Independent USB-only reset probe. The simulated host supplies individual tokens.
use super::*;
use sha2::{Digest, Sha256};
mod machine;
mod reset_comparison;
include!(concat!(env!("OUT_DIR"), "/usb-entry-probe.rs"));
const PROBE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/usb-entry-probe.bin"));
const DEVICE: [u8; 18] = [18, 1, 0, 2, 0, 0, 0, 64, 9, 18, 1, 0, 5, 0, 1, 2, 0, 1];
const CONFIG: [u8; 18] = [9, 2, 18, 0, 1, 1, 3, 128, 50, 9, 4, 0, 0, 0, 255, 0, 0, 0];

pub(super) fn poll(cpu: &mut Cpu<'_>) -> Result<()> {
    ensure!(
        cpu.reg_read(RegisterARM::PRIMASK)? == 1,
        "Unexpected USB IRQ mode"
    );
    ensure!(
        cpu.reg_read(RegisterARM::PC)? == POLL_START,
        "Lost poll loop"
    );
    machine::run(cpu, POLL_START, POLL_END)?;
    // Single-step the backward branch. An address stop inside a cached
    // translation block can run through the next poll before stopping.
    cpu.emu_start(POLL_END | 1, 0, 500_000, 1)?;
    cpu.ctl_remove_cache(POLL_START, POLL_END + 2)?;
    ensure!(
        cpu.reg_read(RegisterARM::PC)? == POLL_START,
        "Broken polling back edge"
    );
    Ok(())
}

fn read(cpu: &mut Cpu<'_>, packet: [u8; 8]) -> Result<Vec<u8>> {
    usb::transact(cpu, packet, 8)?.context("Entry control request stalled")
}

fn label(cpu: &mut Cpu<'_>, index: u8) -> Result<String> {
    usb::string_value(&read(cpu, [128, 6, index, 3, 9, 4, 255, 0])?)
}

fn enumerate(cpu: &mut Cpu<'_>, mask: u64, control: u64) -> Result<()> {
    usb::reset(cpu)?;
    ensure!(
        read(cpu, [128, 6, 0, 1, 0, 0, 8, 0])? == DEVICE[..8],
        "Short descriptor mismatch"
    );
    usb::reset(cpu)?;
    ensure!(
        read(cpu, [0, 5, 37, 0, 0, 0, 0, 0])?.is_empty() && word(cpu, 0x4000_5c4c)? == 0xa5,
        "Address mismatch"
    );
    ensure!(
        read(cpu, [128, 6, 0, 1, 0, 0, 64, 0])? == DEVICE,
        "Device mismatch"
    );
    for n in [9, 18] {
        ensure!(
            read(cpu, [128, 6, 0, 2, 0, 0, n, 0])? == CONFIG[..n as usize],
            "Configuration mismatch"
        );
    }
    ensure!(
        read(cpu, [128, 6, 0, 3, 0, 0, 255, 0])? == [4, 3, 9, 4],
        "Language mismatch"
    );
    ensure!(
        label(cpu, 1)? == "RackForge" && label(cpu, 2)? == "RackForge Entry 0.0.5",
        "Identity mismatch"
    );
    ensure!(
        read(cpu, [0, 9, 1, 0, 0, 0, 0, 0])?.is_empty()
            && read(cpu, [128, 8, 0, 0, 0, 0, 1, 0])? == [1],
        "Configuration failed"
    );
    ensure!(
        usb::transact(cpu, [128, 6, 4, 3, 9, 4, 255, 0], 8)?.is_none(),
        "Unknown string accepted"
    );
    for count in 1..=2 {
        ensure!(
            label(cpu, 3)? == format!("RF05-{mask:02X}-{control:02X}-00-{count:04X}"),
            "Missing live marker"
        );
    }
    usb::reset(cpu)?;
    ensure!(
        label(cpu, 3)? == format!("RF05-{mask:02X}-{control:02X}-00-0003"),
        "USB reset lost entry state"
    );
    Ok(())
}

pub fn check_usb_entry(image: &ApplicationImage) -> Result<Value> {
    let vectors = inspect_vectors(PROBE, image.bytes())?;
    ensure!(
        vectors.incompatible_slots.is_empty()
            && vectors.stack == SRAM.end
            && vectors.end <= FLASH_PAGES.end,
        "Entry image layout"
    );
    let mut runs = 0;
    for warm in [false, true] {
        for control in [0, 2] {
            for mask in [0, 1] {
                let mut cpu = machine::boot(vectors.reset, control, mask, warm, false)?;
                enumerate(&mut cpu, mask, control)?;
                runs += 1;
            }
        }
    }
    machine::boot(vectors.reset, 2, 1, true, true)?;
    let comparison = reset_comparison::run(vectors.reset)?;
    Ok(json!({
        "version":"0.0.5","payload_sha256":format!("{:x}",Sha256::digest(PROBE)),
        "image_bytes":PROBE.len(),"successful_runs":runs,"device":DEVICE,"configuration":CONFIG,
        "reads_per_run":3,"reset_comparison":comparison,
        "clock_timeout_keeps_detached":true,"loader_present":false,
        "physical_handoff_confirmed":false,"flash_ready":false
    }))
}
