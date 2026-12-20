//! RAM-only installation experiment. No loader, updater or hardware transport.
use super::*;
use crate::firmware::package_audit::{stock_capture, usb_modes};
use sha2::{Digest, Sha256};
use std::ops::Range;

const BASE: u64 = 0x0800_0000;
const START: usize = (APPLICATION_START - BASE) as usize;
const LIMIT: usize = (FLASH_PAGES.end - BASE) as usize;
const PAGE: usize = 2048; // Scenario parameter, not an identified device geometry.
const WRITE_UNIT: usize = 8; // Candidate STM32G0B1 standard programming granularity.

fn extent(length: usize, page: usize) -> Result<Range<usize>> {
    ensure!(
        page.is_power_of_two() && START.is_multiple_of(page),
        "Page crosses loader boundary"
    );
    ensure!(
        (192..=LIMIT - START).contains(&length),
        "Application outside model"
    );
    let end = START + length.next_multiple_of(page);
    ensure!(end <= LIMIT, "Page crosses storage boundary");
    Ok(START..end)
}

// Simulate only erasing the pages needed for the incoming image. Any old
// stock bytes beyond those pages remain in the application window.
fn program(memory: &mut [u8], payload: &[u8], page: usize, pages: usize) -> Result<()> {
    let range = extent(payload.len(), page)?;
    let target = memory.get_mut(range).context("Truncated flash model")?;
    for (dst, src) in target
        .chunks_exact_mut(page)
        .zip(payload.chunks(page))
        .take(pages)
    {
        dst.fill(255);
        dst[..src.len()].copy_from_slice(src);
    }
    Ok(())
}

fn complete(memory: &[u8], expected: &[u8]) -> bool {
    memory.get(START..START + expected.len()) == Some(expected)
}

// A laboratory transport scenario only. The observed wTransferSize bounds
// each chunk. Neither loader framing nor erase policy is known.
fn receive_in_ram(memory: &mut [u8], expected: &[u8], block: usize) -> Result<Value> {
    let span = extent(expected.len(), PAGE)?;
    ensure!(
        block != 0 && PAGE.is_multiple_of(block) && block.is_multiple_of(WRITE_UNIT),
        "Unsupported block size"
    );
    ensure!(span.end <= memory.len(), "Truncated flash model");
    let mut received = 0;
    let mut interrupted = 0;
    for bytes in expected.chunks(block) {
        // Check each prefix of a single incremental transfer before continuing.
        // Compare actual readback as well as tracking delivered byte count.
        ensure!(
            !complete(memory, expected),
            "Partial readback matched at {received}"
        );
        interrupted += 1;
        let start = START + received;
        if received.is_multiple_of(PAGE) {
            memory[start..start + PAGE].fill(255);
        }
        for (i, chunk) in bytes.chunks(WRITE_UNIT).enumerate() {
            let address = start + i * WRITE_UNIT;
            let unit = &mut memory[address..address + WRITE_UNIT];
            ensure!(
                address.is_multiple_of(WRITE_UNIT) && unit.iter().all(|&x| x == 255),
                "Unaligned or unerased program unit"
            );
            let mut padded = [255; WRITE_UNIT];
            padded[..chunk.len()].copy_from_slice(chunk);
            unit.copy_from_slice(&padded);
        }
        received += bytes.len();
    }
    ensure!(
        received == expected.len() && complete(memory, expected),
        "Transfer readback failed"
    );
    Ok(json!({
        "source":"captured update wTransferSize, payload only, hypothetical page erase",
        "program_unit_bytes":WRITE_UNIT,"program_units":received.div_ceil(WRITE_UNIT),
        "erased_padding_bytes":received.next_multiple_of(WRITE_UNIT)-received,
        "block_bytes":block,"blocks":interrupted,"incomplete_prefixes_detected":interrupted,
        "last_block_bytes":(received-1)%block+1,"payload_bytes":received
    }))
}

// A second update can only replace bytes that the recovery file supplies.
// Inject failures in RAM without assuming we could re-enter DFU on hardware.
fn recovery_coverage(baseline: &[u8], stock: &[u8], block: usize) -> Result<Value> {
    let mut interrupted = baseline.to_vec();
    let mut replay = baseline.to_vec();
    let mut restored = 0;
    let mut check = |snapshot: &[u8]| -> Result<()> {
        replay.copy_from_slice(snapshot);
        program(&mut replay, stock, PAGE, usize::MAX)?;
        ensure!(
            replay == baseline,
            "Stock replay failed at checkpoint {restored}"
        );
        restored += 1;
        Ok(())
    };
    for (i, bytes) in IMAGE.chunks(block).enumerate() {
        let offset = START + i * block;
        if offset.is_multiple_of(PAGE) {
            interrupted[offset..offset + PAGE].fill(0xff);
            check(&interrupted)?;
        }
        interrupted[offset..offset + bytes.len()].copy_from_slice(bytes);
        check(&interrupted)?;
    }
    ensure!(
        complete(&interrupted, IMAGE),
        "Failed to simulate full transfer"
    );
    // Negative controls. These are counterexamples, not observed erase policies.
    let mut outside = Vec::new();
    for (name, region) in [
        ("before_application", START - PAGE..START),
        ("storage", LIMIT..LIMIT + PAGE),
    ] {
        let mut changed = interrupted.clone();
        changed[region.clone()].fill(0xff);
        program(&mut changed, stock, PAGE, usize::MAX)?;
        ensure!(complete(&changed, stock), "Missing stock application");
        let lost = changed.iter().zip(baseline).filter(|(x, y)| x != y).count();
        ensure!(
            lost == region.len(),
            "Unexpected change outside erased page"
        );
        outside.push(
            json!({"area":name,"page_start":format!("{:#010X}",BASE+region.start as u64),
           "application_restored":true,"unrecovered_bytes":lost}),
        );
    }
    Ok(json!({
        "assumption":"RAM only, stock reprogramming available after each fault",
        "after_page_erase":extent(IMAGE.len(),PAGE)?.len()/PAGE,
        "after_block_write":IMAGE.len().div_ceil(block),
        "exact_replays":restored,
        "hypothetical_extra_page_erases":outside,
        "physical_dfu_reentry_verified_after_failure":false
    }))
}

pub fn rehearse_install(stock: &ApplicationImage) -> Result<Value> {
    let reference = stock.bytes();
    let span = extent(IMAGE.len(), PAGE)?;
    let pages = span.len() / PAGE;
    let mut baseline = vec![0xff; (FLASH_END - BASE) as usize];
    baseline[..START].fill(0xa5);
    baseline[LIMIT..].fill(0x5a);
    let (_, programs) = crate::emulation::board_profile::storage_experiment(stock)?;
    let slots =
        (USER_PROGRAM_STORAGE.start - BASE) as usize..(USER_PROGRAM_STORAGE.end - BASE) as usize;
    baseline[slots.clone()].copy_from_slice(&programs);
    program(&mut baseline, reference, PAGE, usize::MAX)?;
    let mut flash = baseline.clone();
    // Every interrupted prefix must fail the lab's independent readback.
    // Replaying the reference bytes tests the model only.
    for written in 0..pages {
        program(&mut flash, IMAGE, PAGE, written)?;
        ensure!(
            !complete(&flash, IMAGE),
            "Partial install accepted at page {written}"
        );
        program(&mut flash, reference, PAGE, usize::MAX)?;
        ensure!(flash == baseline, "Restore mismatch at page {written}");
    }
    let observed = usb_modes::observations()?;
    // Reconstruct the stock baseline from scratch under the same alignment
    // rules. The actual loader's final-block handling remains unknown.
    let mut stock_model = baseline.clone();
    stock_model[START..LIMIT].fill(255);
    let stock_transfer = receive_in_ram(&mut stock_model, reference, observed.transfer_size)?;
    ensure!(stock_model == baseline, "Aligned stock baseline mismatch");
    let capture = stock_capture::compare(stock, observed.transfer_size)?;
    ensure!(
        capture["ram_payload_blocks"] == stock_transfer["blocks"]
            && capture["ram_payload_bytes"] == stock_transfer["payload_bytes"],
        "Stock trace comparison differs from RAM readback"
    );
    let transfer = receive_in_ram(&mut flash, IMAGE, observed.transfer_size)?;
    let mut page_model = baseline.clone();
    program(&mut page_model, IMAGE, PAGE, pages)?;
    ensure!(
        flash == page_model,
        "Block transfer and page model disagree"
    );
    ensure!(complete(&flash, IMAGE), "Native readback failed");
    ensure!(
        flash[..START] == baseline[..START] && flash[span.end..] == baseline[span.end..],
        "Unexpected erase outside image"
    );
    // Stale stock bytes past the new application must never validate a vector.
    let installed = &flash[START..START + IMAGE.len()];
    ensure!(
        flash[slots.clone()] == programs,
        "Stored programs changed during installation"
    );
    let expected = CustomFirmware::power_on()?;
    for (fill, control) in [(0xa5, 0), (0x5a, 2)] {
        let mut cpu = boot_from(installed, reference, fill, control, Fault::None)?;
        ensure!(
            &frame(&cpu.get_data().bus)? == expected.display(),
            "Installed LCD mismatch"
        );
        ensure!(
            diagnostic(&mut cpu)?["error"] == 0,
            "Installed startup error"
        );
        interrupt::tick(&mut cpu)?;
        usb::verify(&mut cpu)?;
        music::check(&mut cpu)?;
    }
    program(&mut flash, reference, PAGE, usize::MAX)?;
    ensure!(
        flash == baseline,
        "Restored flash differs from original model"
    );
    let larger_rejected = extent(IMAGE.len(), 4096).is_err();
    Ok(json!({
        "scope":"RAM-only flash scenario, no physical loader or updater",
        "flash_ready":false,
        "usb_profiles":observed.report,
        "ram_transfer":transfer,
        "stock_ram_transfer":stock_transfer,
        "official_usb_comparison":capture,
        "recovery_coverage":recovery_coverage(&baseline,reference,observed.transfer_size)?,
        "entry_checks":[
            {"stack":"MSP","initial_primask":0,"initial_usb":"inactive","initial_higher_priority":"USB"},
            {"stack":"PSP","initial_primask":1,"initial_usb":"pending EP0, EP1 and EP2, nonzero PMA","initial_higher_priority":"SysTick"}
        ],
        "core_handoff":{"source":"synthetic core register values","sleep_control_mask_cleared":"0x16",
            "equal_usb_systick_priority":true,"unrelated_priority_fields_preserved":true},
        "peripheral_reset_checked":true,
        "physical_boot_verified":false,
        "bank_diagnostic":bank_probe::check(reference)?,
        "virtual_user_programs_preserved":programs.len()/1024,
        "native_bytes":IMAGE.len(),"native_sha256":format!("{:x}",Sha256::digest(IMAGE)),
        "scenario_page_bytes":PAGE,"pages":pages,
        "application_start":format!("{APPLICATION_START:#010X}"),
        "erase_end_exclusive":format!("{:#010X}",BASE+span.end as u64),
        "storage_start":format!("{:#010X}",FLASH_PAGES.end),
        "rejected_4096_byte_page_scenario":larger_rejected,
        "incomplete_prefixes_detected":pages,"byte_exact_stock_restorations":pages+1,
        "outside_pages_unchanged":true,"native_boots_with_lcd_systick_and_usb":2,
        "midi_and_pad_feedback_boots":2,
        "unverified":["hardware identity and page geometry","loader handoff and acceptance","device USB and recovery"]
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boot_rejects_stale_or_misaligned_vectors_before_execution() {
        let past_end = (APPLICATION_START + IMAGE.len() as u64).next_multiple_of(2);
        for (index, value) in [
            (0, SRAM.end - 4),
            (1, past_end | 1),
            (1, APPLICATION_START + 192),
            (3, APPLICATION_START - 1),
            (24, past_end | 1),
        ] {
            let mut broken = IMAGE.to_vec();
            broken[index * 4..index * 4 + 4].copy_from_slice(&(value as u32).to_le_bytes());
            let Err(error) = boot_from(&broken, IMAGE, 0xa5, 2, Fault::None) else {
                panic!("bad vector accepted")
            };
            assert!(error.to_string().contains("vector or load bounds"));
        }
    }

    #[test]
    fn partial_last_block_and_page_boundaries_agree() -> Result<()> {
        for size in [192, PAGE - 1, PAGE, PAGE + 1] {
            let payload = vec![0x31; size];
            let mut flash = vec![0xa5; LIMIT];
            let mut other = flash.clone();
            let transfer = receive_in_ram(&mut flash, &payload, 64)?;
            program(&mut other, &payload, PAGE, usize::MAX)?;
            assert_eq!(flash, other);
            assert_eq!(transfer["blocks"], size.div_ceil(64));
            assert_eq!(transfer["last_block_bytes"], (size - 1) % 64 + 1);
            assert_eq!(transfer["program_units"], size.div_ceil(WRITE_UNIT));
            assert_eq!(
                transfer["erased_padding_bytes"],
                size.next_multiple_of(WRITE_UNIT) - size
            );
        }
        let mut short = vec![0xa5; START + 100];
        for block in [0, 3, 4, 64] {
            assert!(receive_in_ram(&mut short, IMAGE, block).is_err());
            assert!(short.iter().all(|&x| x == 0xa5));
        }
        Ok(())
    }
    #[test]
    fn reject_bad_geometry_and_oversize_before_erasing() -> Result<()> {
        let mut flash = vec![0xa5; LIMIT];
        let before = flash.clone();
        for page in [0, 1536, 4096] {
            assert!(program(&mut flash, IMAGE, page, 1).is_err());
        }
        assert!(program(&mut flash, &vec![0; LIMIT - START + 1], PAGE, 1).is_err());
        assert!(program(&mut flash[..START + 128], IMAGE, PAGE, 1).is_err());
        assert_eq!(flash, before);
        program(&mut flash, IMAGE, PAGE, usize::MAX)?;
        assert!(complete(&flash, IMAGE));
        flash[START + IMAGE.len() - 1] ^= 1;
        assert!(!complete(&flash, IMAGE));
        Ok(())
    }
}
