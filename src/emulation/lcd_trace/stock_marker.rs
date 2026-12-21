//! Temporary lab observation point in stock build 746. Only emulated SRAM is edited.
use super::*;
use crate::{
    display::{Framebuffer, WIDTH},
    emulation::cortex_m::create_processor,
    emulation::reset_sequence::boot_on,
    firmware::{
        memory_layout::*,
        routines::{MAIN, WRITE_SPI},
    },
};
use anyhow::bail;
use std::{cell::RefCell, rc::Rc};

mod rust_splash;
#[path = "../../../warm-display-probe/src/stripe.rs"]
mod stripe;
pub(crate) use rust_splash::verify_rust_display;

#[derive(Default)]
struct TestPage {
    original: Option<Vec<u8>>,
    sample: Option<(u64, u64)>,
    restored: bool,
}

impl TestPage {
    fn on_send(&mut self, cpu: &mut Cpu<'_>, baseline: &Framebuffer) -> Result<()> {
        let source = cpu.reg_read(RegisterARM::R1)?;
        let start = u64::from(STARTUP_BUFFER);
        if source == start {
            ensure!(
                self.sample.is_none() && cpu.reg_read(RegisterARM::R2)? == WIDTH as u64,
                "Unexpected logo request"
            );
            let original = cpu.mem_read_as_vec(start, WIDTH)?;
            ensure!(
                original == baseline.bytes()[..WIDTH],
                "Logo source differs from baseline"
            );
            let mask = cpu.reg_read(RegisterARM::PRIMASK)?;
            let control = cpu.reg_read(RegisterARM::CONTROL)?;
            ensure!(
                mask <= 1 && matches!(control, 0 | 2),
                "Unexpected register sample"
            );
            self.sample = Some((mask, control));
            self.original = Some(original);
            cpu.mem_write(start, &stripe::render(mask as u32, control as u32))?;
        } else if source == start + WIDTH as u64 {
            let Some(original) = self.original.take() else {
                bail!("Expected logo first page")
            };
            cpu.mem_write(start, &original)?;
            self.restored = cpu.mem_read_as_vec(start, WIDTH)? == original;
        }
        Ok(())
    }
}

struct Replay {
    trace: Trace,
    frame: Framebuffer,
    path: Vec<u32>,
    sample: Option<(u64, u64)>,
}

fn replay(image: &ApplicationImage, baseline: Option<Framebuffer>) -> Result<Replay> {
    let mut cpu = create_processor(image)?;
    let path = Rc::new(RefCell::new(Vec::new()));
    let log = path.clone();
    cpu.add_code_hook(APPLICATION_START, FLASH_PAGES.end - 1, move |cpu, pc, _| {
        if cpu
            .get_data()
            .lcd
            .as_ref()
            .is_none_or(|lcd| lcd.attachment.is_none())
        {
            log.borrow_mut().push(pc as u32);
        }
    })?;
    let mut cpu = boot_on(cpu, image, false)?;
    prepare(&mut cpu, false)?;
    let state = Rc::new(RefCell::new(TestPage::default()));
    if let Some(original) = baseline {
        let marker = state.clone();
        cpu.add_code_hook(WRITE_SPI.address, WRITE_SPI.address, move |cpu, _, _| {
            let result = marker.borrow_mut().on_send(cpu, &original);
            stop_on_error(cpu, result);
        })?;
    }
    let trace = finish(cpu, MAIN.address, false)?;
    let sample = state.borrow().sample;
    ensure!(
        sample.is_none() || state.borrow().restored,
        "Missing RAM restoration"
    );
    let frame = startup_frame(&trace.bus.transfers)?;
    Ok(Replay {
        trace,
        frame,
        path: path.take(),
        sample,
    })
}

fn compare_events(before: &[Value], after: &[Value]) -> Result<usize> {
    ensure!(before.len() == after.len(), "Different trace lengths");
    let mut changed = 0;
    let mut in_page = false;
    for (a, b) in before.iter().zip(after) {
        if a["kind"] == "send" {
            in_page = a["source"] == format!("{STARTUP_BUFFER:08X}");
        }
        if a == b {
            continue;
        }
        ensure!(
            in_page && a["kind"] == "guest_write" && a["address"] == "4001300C",
            "Unexpected trace difference: {a} vs {b}"
        );
        let mut expected = a.clone();
        expected["value"] = b["value"].clone();
        ensure!(&expected == b, "Changed SPI metadata");
        changed += 1;
    }
    ensure!(
        changed > 0 && changed <= WIDTH,
        "Missing first-page difference"
    );
    Ok(changed)
}

pub fn check_stock_marker(image: &ApplicationImage) -> Result<(Framebuffer, Framebuffer, Value)> {
    let stock = replay(image, None)?;
    let trial = replay(image, Some(stock.frame.clone()))?;
    let Some((mask, control)) = trial.sample else {
        bail!("Marker did not run")
    };
    ensure!(
        trial.frame.bytes()[..WIDTH] == stripe::render(mask as u32, control as u32)
            && trial.frame.bytes()[WIDTH..] == stock.frame.bytes()[WIDTH..],
        "Logo overlay mismatch"
    );
    let (changed, groups) = compare_replays(&stock, &trial)?;
    let report = json!({
        "source":"unicorn_host_callback","application_modified_on_disk":false,
        "loader_present":false,"physical_application_entry":null,"flash_ready":false,
        "primask_at_logo":mask,"control_at_logo":control,"ram_restored":true,
        "same_instruction_path_until_pullup":true,"instruction_entries":trial.path.len(),
        "changed_spi_transfers":groups,"changed_data_bytes":changed,
        "stock":stock.trace.attachment,"with_marker":trial.trace.attachment
    });
    Ok((stock.frame, trial.frame, report))
}

fn compare_replays(stock: &Replay, trial: &Replay) -> Result<(usize, Vec<usize>)> {
    ensure!(
        trial.path == stock.path && trial.path.last() == Some(&0x08014814),
        "Control flow changed before USB"
    );
    let changed = compare_events(&stock.trace.events, &trial.trace.events)?;
    let groups: Vec<_> = stock
        .trace
        .bus
        .transfers
        .iter()
        .zip(&trial.trace.bus.transfers)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(index, _)| index + 1)
        .collect();
    ensure!(groups == [37], "Additional SPI changes");
    Ok((changed, groups))
}

/// Both CPUs start from the images as supplied. No logo callbacks are installed.
pub(crate) fn compare_logo_images(
    original: &ApplicationImage,
    candidate: &ApplicationImage,
    expected: &[u8],
) -> Result<(Framebuffer, Value)> {
    let stock = replay(original, None)?;
    let trial = replay(candidate, None)?;
    let (changed, groups) = compare_replays(&stock, &trial)?;
    ensure!(
        trial.frame.bytes() == expected
            && stock.frame.bytes()[WIDTH..] == trial.frame.bytes()[WIDTH..],
        "Unexpected display image"
    );
    let report = json!({
        "source":"unicorn_package_replay","ram_overlay":false,
        "same_instruction_path_until_pullup":true,"instruction_entries":trial.path.len(),
        "changed_spi_transfers":groups,"changed_data_bytes":changed,
        "stock":stock.trace.attachment,"with_marker":trial.trace.attachment
    });
    Ok((trial.frame, report))
}
